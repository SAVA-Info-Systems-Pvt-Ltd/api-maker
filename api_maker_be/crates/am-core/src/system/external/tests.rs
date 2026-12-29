//! The calls of other servers, from what a call asks for to what it gives : with a place which answers what a
//! test says, and with this server as the place, against a server of the test.

use std::io::Write as _;
use std::net::SocketAddr;

use bson::bson;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::*;

/// What a place answers the request it is asked : the request, and how many it was asked before.
type Answers = Box<dyn Fn(&Document, usize) -> Result<Bson, Wrong> + Send + Sync>;

/// A place which answers what a test says : every request it is asked is kept.
struct Scripted {
    asked: parking_lot::Mutex<Vec<Document>>,
    answers: Answers,
}

impl std::fmt::Debug for Scripted {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Scripted").field("asked", &self.asked.lock().len()).finish_non_exhaustive()
    }
}

impl There for Scripted {
    fn runtime(&self) -> &str {
        "javascript"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            assert_eq!(what, "http");
            let of = of.as_document().cloned().unwrap_or_default();
            let before = {
                let mut asked = self.asked.lock();
                asked.push(of.clone());
                asked.len() - 1
            };
            (self.answers)(&of, before)
        })
    }
}

fn scripted(
    answers: impl Fn(&Document, usize) -> Result<Bson, Wrong> + Send + Sync + 'static,
) -> (Arc<Scripted>, Arc<dyn There>) {
    let place = Arc::new(Scripted { asked: parking_lot::Mutex::default(), answers: Box::new(answers) });
    let there: Arc<dyn There> = Arc::clone(&place) as Arc<dyn There>;
    (place, there)
}

/// An answer with a body which is a text.
fn answer(status: i32, headers: Document, body: &str) -> Result<Bson, Wrong> {
    Ok(bson!({ "statusCode": status, "headers": headers, "trailers": {}, "body": body }))
}

/// An answer with a body which is no text : a place hands it over as the Base64 of its bytes.
fn answer_of_bytes(status: i32, headers: Document, body: &[u8]) -> Result<Bson, Wrong> {
    Ok(
        bson!({ "statusCode": status, "headers": headers, "trailers": {}, "body": "", "bodyBase64": am_value::base64::encode(body) }),
    )
}

fn url_of(of: &Document) -> &str {
    of.get_str("url").unwrap_or_default()
}

/// A place which answers every request with what it was asked, and fails for the host `down`.
fn place() -> (Arc<Scripted>, Arc<dyn There>) {
    scripted(|of, _| {
        let url = url_of(of).to_owned();
        if url.contains("//down") {
            return Err(Wrong::Exception {
                message: "connect ECONNREFUSED".to_owned(),
                stack: Some("Error: connect ECONNREFUSED\n    at x".to_owned()),
            });
        }
        let body = if url.contains("/text") {
            "plain text".to_owned()
        } else {
            am_value::json::to_string(&bson!({ "url": url, "sent": of.get_str("body").unwrap_or_default(), "id": 7 }))
        };
        answer(200, doc! { "content-type": "application/json" }, &body)
    })
}

/// Runs what is asked for, with a folder of the uploads nothing is in.
async fn ran(there: &Arc<dyn There>, asked: Bson) -> Outcome<Bson> {
    let folder = tempfile::tempdir().expect("a folder");
    run(there, folder.path(), &asked).await
}

/// The message of the first of the errors a call is refused with.
async fn refused(there: &Arc<dyn There>, asked: Bson) -> String {
    match ran(there, asked).await {
        Err(Thrown::Errors(errors)) => {
            assert_eq!(errors[0].get("code"), Some(&Bson::Int32(400)), "{errors:?}");
            errors[0].get_str("message").unwrap_or_default().to_owned()
        }
        other => panic!("a bad request, not {other:?}"),
    }
}

/// The message of the exception a call fails with.
async fn failed(there: &Arc<dyn There>, asked: Bson) -> String {
    match ran(there, asked).await {
        Err(Thrown::Exception(exception)) => exception.message,
        other => panic!("an exception, not {other:?}"),
    }
}

fn part<'a>(output: &'a Bson, name: &str) -> &'a Bson {
    output.as_document().and_then(|output| output.get(name)).unwrap_or(&Bson::Undefined)
}

fn binary(bytes: &[u8]) -> Bson {
    Bson::Binary(bson::Binary { subtype: bson::spec::BinarySubtype::Generic, bytes: bytes.to_vec() })
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).expect("compressed");
    encoder.finish().expect("compressed")
}

/// The names of what is in a folder, in order.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .map(|entries| entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    names.sort();
    names
}

#[tokio::test]
async fn a_call_is_sent_as_the_request_it_describes_and_gives_the_answer_with_its_body_read() {
    let (echo, there) = place();
    let asked = bson!({
        "url": "http://one/x", "method": "POST", "body": { "a": 1 },
        "headers": { "authorization": "abc", "x-number": 5 },
        "queryParams": { "page": 2, "find": { "a b": "c&d" }, "q": "é x" }, "timeout": 2000,
    });
    let output = ran(&there, asked).await.expect("an answer");
    assert_eq!(
        output,
        bson!({
            "statusCode": 200, "headers": { "content-type": "application/json" }, "trailers": {}, "opaque": null,
            "body": { "url": "http://one/x?page=2&find=%7B%22a+b%22%3A%22c%26d%22%7D&q=%C3%A9+x", "sent": "{\"a\":1}", "id": 7 },
            "context": Bson::Undefined,
            "ok": true,
        })
    );
    // The keys an answer always had come first, in the order they always had.
    let keys: Vec<&String> = output.as_document().expect("an object").keys().collect();
    assert_eq!(keys, ["statusCode", "headers", "trailers", "opaque", "body", "context", "ok"]);
    let sent = echo.asked.lock()[0].clone();
    assert_eq!(sent.get_str("method").ok(), Some("POST"));
    assert_eq!(sent.get("timeout"), Some(&bson!(2000)));
    assert_eq!(
        sent.get_document("headers").ok(),
        Some(&doc! {
            "x-no-compression": "true", "accept-encoding": "initial", "authorization": "abc", "x-number": "5",
            "x-am-sandbox-timeout": "600000", "content-type": "application/json",
        })
    );
    // The place is asked for the request, and told how long the answer may be : nothing else.
    assert_eq!(sent.keys().collect::<Vec<_>>(), ["method", "url", "headers", "body", "timeout", "most"]);
    assert_eq!(sent.get("most"), Some(&Bson::Int64(64 * 1024 * 1024)));

    // What is not named : a request which reads, without a body and with the longest timeout.
    let (echo, there) = place();
    let output = ran(&there, bson!({ "url": "http://one/text" })).await.expect("an answer");
    assert_eq!(part(&output, "body"), &bson!("plain text"));
    let sent = echo.asked.lock()[0].clone();
    assert_eq!((sent.get_str("method").ok(), sent.get_str("body").ok()), (Some("GET"), Some("")));
    assert_eq!(sent.get("timeout"), Some(&Bson::Int64(600_000)));
    // Every other request always has a body.
    ran(&there, bson!({ "url": "http://one/x", "method": "DELETE" })).await.expect("an answer");
    assert_eq!(echo.asked.lock()[1].get_str("body").ok(), Some("{}"));
}

#[tokio::test]
async fn lists_and_groups_give_their_answers_in_their_shape() {
    let (echo, there) = place();
    let asked = bson!([
        { "url": "http://one/a" },
        { "type": "sequential", "data": [{ "url": "http://one/b" }, { "url": "http://one/c" }] },
        { "type": "parallel", "data": [{ "url": "http://one/d" }, { "url": "http://down/e" }, { "url": "http://one/f" }] },
        { "type": "unknown", "data": [{ "url": "http://one/never" }] },
    ]);
    let output = ran(&there, asked).await.expect("the answers");
    let urls = |node: &Bson| -> Bson {
        fn of(node: &Bson) -> Bson {
            match node {
                Bson::Array(items) => Bson::Array(items.iter().map(of).collect()),
                Bson::Document(output) => {
                    let body = output.get_document("body").ok();
                    body.and_then(|body| body.get("url")).cloned().unwrap_or(Bson::Null)
                }
                other => other.clone(),
            }
        }
        of(node)
    };
    // A call of a parallel group which failed leaves its place empty, a group of an unknown kind gives nothing.
    assert_eq!(
        urls(&output),
        bson!([
            "http://one/a",
            ["http://one/b", "http://one/c"],
            ["http://one/d", Bson::Undefined, "http://one/f"],
            Bson::Undefined
        ])
    );
    assert_eq!(echo.asked.lock().len(), 6);

    // One after the other, the first call which fails ends everything.
    let (echo, there) = place();
    let failing = bson!([{ "url": "http://one/a" }, { "url": "http://down/b" }, { "url": "http://one/c" }]);
    let Err(Thrown::Exception(exception)) = ran(&there, failing).await else { panic!("an exception") };
    assert_eq!(exception.message, "connect ECONNREFUSED");
    assert_eq!(exception.stack.as_deref(), Some("Error: connect ECONNREFUSED\n    at x"));
    assert_eq!(echo.asked.lock().len(), 2);
}

#[tokio::test]
async fn a_call_takes_values_from_the_calls_before_it_and_hands_values_on() {
    let (echo, there) = place();
    let asked = bson!([
        { "id": "first", "url": "http://one/a", "postProcess": [{ "from": "first.output.body.id", "to": "second.body.order.id" }] },
        {
            "id": "second", "url": "http://one/b", "method": "POST", "body": { "kept": true },
            "preProcess": [{ "from": "first.output.statusCode", "to": "second.queryParams.status" }, { "from": "nobody.output.x", "to": "second.body.never" }],
        },
    ]);
    ran(&there, asked).await.expect("the answers");
    let second = echo.asked.lock()[1].clone();
    assert_eq!(second.get_str("url").ok(), Some("http://one/b?status=200"));
    assert_eq!(second.get_str("body").ok(), Some(r#"{"kept":true,"order":{"id":7}}"#));

    // What a call asks for besides its request is read once the call is filled in : a token of one call is who
    // asks in the next, and a value of its answer a part of the path of the next.
    let (echo, there) = place();
    let asked = bson!([
        {
            "id": "login", "url": "http://one/login", "method": "POST",
            "postProcess": [{ "from": "login.output.body.url", "to": "orders.auth.token" }, { "from": "login.output.body.id", "to": "orders.pathParams.customer" }, { "from": "login.output.ok", "to": "orders.throwOnError" }],
        },
        { "id": "orders", "url": "http://one/customers/:customer/orders", "auth": { "type": "bearer" } },
    ]);
    ran(&there, asked).await.expect("the answers");
    let orders = echo.asked.lock()[1].clone();
    assert_eq!(orders.get_str("url").ok(), Some("http://one/customers/7/orders"));
    assert_eq!(
        orders.get_document("headers").expect("headers").get_str("authorization").ok(),
        Some("Bearer http://one/login")
    );
}

#[tokio::test]
async fn what_is_no_call_is_refused_before_anything_is_sent() {
    let (echo, there) = place();
    assert!(matches!(ran(&there, bson!({ "method": "GET" })).await, Err(Thrown::Errors(_))));
    assert!(matches!(ran(&there, bson!([{ "url": "http://one/a" }, 5])).await, Err(Thrown::Errors(_))));
    assert_eq!(echo.asked.lock().len(), 1);

    // The messages of the validation, as they always were. A body which is a text is a body a call can have.
    assert_eq!(
        refused(&there, bson!({ "url": "http://one/a", "body": 5 })).await,
        "Please provide body as ['object', 'array']."
    );
    assert_eq!(
        refused(&there, bson!({ "url": "http://one/a", "method": "FETCH", "body": "a text" })).await,
        "Invalid value for method. Allowed values are [GET, HEAD, POST, PUT, DELETE, CONNECT, OPTIONS, TRACE, PATCH]."
    );
    assert_eq!(
        refused(&there, bson!({ "url": "http://one/a", "timeout": 0, "body": "a text" })).await,
        "You can provide timeout value as positive number greater than or equal to 1."
    );
    // The keys which came since, each with its message.
    for (asked, message) in [
        (
            bson!({ "responseType": "xml" }),
            "Invalid value for responseType. Allowed values are [auto, json, text, base64, buffer].",
        ),
        (
            bson!({ "bodyType": "yaml" }),
            "Invalid value for bodyType. Allowed values are [json, form, multipart, text, xml, binary].",
        ),
        (
            bson!({ "queryArrayFormat": "pipes" }),
            "Invalid value for queryArrayFormat. Allowed values are [json, repeat, brackets, comma].",
        ),
        (bson!({ "pathParams": "7" }), "Please provide pathParams as object."),
        (bson!({ "auth": "secret" }), "Please provide auth as object."),
        (
            bson!({ "auth": { "type": "basic" }, "retry": "often" }),
            "Please provide retry as the number of tries after the first one (1 to 10), or as object.",
        ),
        (bson!({ "bodyType": "text", "body": { "a": 1 } }), "Please provide body as string when bodyType is 'text'."),
        (
            bson!({ "bodyType": "binary", "body": { "file": "none.bin" } }),
            "The file 'none.bin' is not in the folder of the uploads.",
        ),
        (bson!({ "download": "../outside.pdf" }), "'../outside.pdf' is not in the folder of the uploads."),
        // A call which may fail is refused all the same : what is wrong with it is not a failure of its request.
        (bson!({ "allowFailure": true, "throwOnError": "yes" }), "Please provide throwOnError as boolean."),
        (bson!({ "allowFailure": true, "auth": { "type": "bearer" } }), "Please provide auth.token as string."),
    ] {
        let mut call = doc! { "url": "http://one/a", "method": "POST" };
        call.extend(asked.as_document().cloned().unwrap_or_default());
        assert_eq!(refused(&there, Bson::Document(call)).await, message, "{asked}");
    }
    assert_eq!(echo.asked.lock().len(), 1, "nothing of a call which is refused is sent");
}

/// `onlyPublicAddresses` : the backend sends the request itself, to a public address alone, and so does each redirect. What
/// answers behind a refused address is never told, nor asked.
#[tokio::test]
async fn an_address_somebody_typed_leads_to_the_internet_only() {
    /// A server which counts who asks it, and answers with a redirect when it is told where to.
    async fn server(leads_to: Option<String>) -> (SocketAddr, Arc<std::sync::atomic::AtomicUsize>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("its address");
        let asked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = Arc::clone(&asked);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let mut read = [0_u8; 4096];
                let _ = stream.read(&mut read).await;
                let answer = leads_to.as_ref().map_or_else(
                    || "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 6\r\nconnection: close\r\n\r\nsecret".to_owned(),
                    |to| format!("HTTP/1.1 302 Found\r\nlocation: {to}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"),
                );
                let _ = stream.write_all(answer.as_bytes()).await;
            }
        });
        (address, asked)
    }
    let times = |asked: &Arc<std::sync::atomic::AtomicUsize>| asked.load(std::sync::atomic::Ordering::SeqCst);
    let (echo, there) = place();
    let (inside, inside_asked) = server(None).await;
    let fails_with = |asked: Bson| {
        let there = Arc::clone(&there);
        async move { failed(&there, asked).await }
    };
    for (url, host) in [
        (format!("http://{inside}/admin"), "127.0.0.1"),
        ("http://2130706433/".to_owned(), "2130706433"),
        ("http://[::1]/".to_owned(), "::1"),
        ("http://169.254.169.254/latest/meta-data/".to_owned(), "169.254.169.254"),
        (format!("http://localhost:{}/", inside.port()), "localhost"),
    ] {
        let said = fails_with(bson!({ "url": &url, "onlyPublicAddresses": true })).await;
        assert_eq!(said, format!("{host} is no public address : it is not asked"), "{url}");
    }
    // A failure which is an answer says the same, and nothing of what is there.
    let output = ran(
        &there,
        bson!({ "url": format!("http://{inside}/admin"), "onlyPublicAddresses": true, "allowFailure": true }),
    )
    .await
    .expect("an answer");
    assert_eq!(
        output.as_document().and_then(|output| output.get_document("error").ok()),
        Some(&doc! { "message": "127.0.0.1 is no public address : it is not asked" })
    );
    // A public address which leads to one inside : the first one is asked, the second one is not.
    let (outside, outside_asked) = server(Some(format!("http://{inside}/admin"))).await;
    crate::fetch::tests::COUNT_AS_PUBLIC.lock().push(outside);
    let asks = |follows: bool| bson!({ "url": format!("http://{outside}/"), "onlyPublicAddresses": true, "followRedirects": follows });
    assert_eq!(fails_with(asks(true)).await, "127.0.0.1 is no public address : it is not asked");
    let output = ran(&there, asks(false)).await.expect("the redirect itself");
    assert_eq!(output.as_document().and_then(|output| output.get_i32("statusCode").ok()), Some(302));
    assert_eq!((times(&outside_asked), times(&inside_asked)), (2, 0), "nothing inside was asked");
    // The place the code runs in is not asked for such a call : it could not say to which address it connects.
    assert_eq!(echo.asked.lock().len(), 0);
    // Without the option everything is as it was.
    ran(&there, bson!({ "url": format!("http://{inside}/admin"), "onlyPublicAddresses": false }))
        .await
        .expect("an answer");
    assert_eq!(echo.asked.lock().len(), 1);
    assert_eq!(
        refused(&there, bson!({ "url": "http://one/a", "onlyPublicAddresses": "yes" })).await,
        "Please provide onlyPublicAddresses as boolean."
    );
}

#[tokio::test]
async fn the_address_and_the_body_reach_the_place_in_the_form_the_call_names() {
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::write(folder.path().join("scan.png"), [0x89, b'P', b'N', b'G', 0xFF]).expect("a file");
    let (echo, there) = place();
    let asked = bson!([
        {
            "url": "http://{host}/users/:id/tags", "pathParams": { "host": "one", "id": "a b" },
            "queryParams": { "tags": ["x", "y"] }, "queryArrayFormat": "repeat",
            "auth": { "type": "apiKey", "name": "X-Api-Key", "value": "k1" },
        },
        { "url": "http://one/token", "method": "POST", "bodyType": "form", "body": { "grant_type": "client_credentials", "scope": "a b" }, "auth": { "username": "app", "password": "s3" } },
        { "url": "http://one/soap", "method": "POST", "bodyType": "xml", "body": "<Envelope/>", "headers": { "SOAPAction": "urn:get" } },
        { "url": "http://one/upload", "method": "POST", "bodyType": "multipart", "body": { "title": "Scan", "file": { "file": "scan.png" } } },
        { "url": "http://one/raw", "method": "PUT", "bodyType": "binary", "body": { "file": "uploads/scan.png" } },
    ]);
    run(&there, folder.path(), &asked).await.expect("the answers");
    let sent = echo.asked.lock().clone();
    let header = |at: usize, name: &str| {
        sent[at].get_document("headers").ok().and_then(|headers| headers.get_str(name).ok()).map(str::to_owned)
    };

    assert_eq!(sent[0].get_str("url").ok(), Some("http://one/users/a%20b/tags?tags=x&tags=y"));
    assert_eq!(header(0, "X-Api-Key").as_deref(), Some("k1"));
    assert_eq!(sent[1].get_str("body").ok(), Some("grant_type=client_credentials&scope=a+b"));
    assert_eq!(header(1, "content-type").as_deref(), Some("application/x-www-form-urlencoded"));
    assert_eq!(header(1, "authorization").as_deref(), Some("Basic YXBwOnMz"));
    assert_eq!(sent[2].get_str("body").ok(), Some("<Envelope/>"));
    assert_eq!(
        (header(2, "content-type").as_deref(), header(2, "SOAPAction").as_deref()),
        (Some("application/xml; charset=utf-8"), Some("urn:get"))
    );
    // A body which is no text reaches the place as the Base64 of its bytes.
    let content_type = header(3, "content-type").expect("a content type");
    let boundary = content_type.strip_prefix("multipart/form-data; boundary=").expect("a boundary");
    let mut form = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nScan\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    form.extend([0x89, b'P', b'N', b'G', 0xFF]);
    form.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    assert_eq!(
        (sent[3].get_str("body").ok(), sent[3].get_str("bodyBase64").ok()),
        (Some(""), Some(am_value::base64::encode(&form).as_str()))
    );
    assert_eq!(
        (sent[4].get_str("bodyBase64").ok(), header(4, "content-type").as_deref()),
        (Some("iVBOR/8="), Some("image/png"))
    );
    assert!(sent[0].get("bodyBase64").is_none() && sent[1].get("bodyBase64").is_none());
}

#[tokio::test]
async fn the_answer_is_read_as_the_call_asks_for_it() {
    let pdf: &[u8] = b"%PDF-1.7\n\xE2\xE3\xCF\xD3";
    let (_, there) = scripted(move |of, _| match url_of(of).rsplit('/').next().unwrap_or_default() {
        "pdf" => answer_of_bytes(200, doc! { "content-type": "application/pdf" }, pdf),
        "latin" => answer_of_bytes(200, doc! { "Content-Type": "text/plain; charset=ISO-8859-1" }, b"caf\xE9"),
        "gzip" => answer_of_bytes(
            200,
            doc! { "content-type": "application/json", "Content-Encoding": "gzip" },
            &gzip(b"{\"a\":1}"),
        ),
        // A place which unpacked the body itself says so : it is not unpacked twice.
        "unpacked" => Ok(
            bson!({ "statusCode": 200, "headers": { "content-encoding": "gzip" }, "trailers": {}, "body": "", "bodyBase64": am_value::base64::encode(&gzip(b"twice")), "unpacked": true }),
        ),
        "html" => answer(502, doc! { "content-type": "text/html" }, "<html>Bad Gateway</html>"),
        "empty" => answer(204, doc! {}, ""),
        _ => answer(200, doc! { "content-type": "application/json" }, "{\"a\":1}"),
    });
    let body = |name: &'static str, kind: Option<&'static str>| {
        let there = Arc::clone(&there);
        async move {
            let mut call = doc! { "url": format!("http://one/{name}") };
            if let Some(kind) = kind {
                call.insert("responseType", kind);
            }
            part(&ran(&there, Bson::Document(call)).await.expect("an answer"), "body").clone()
        }
    };
    // JSON when it is JSON, the text it is else, and the bytes it is when it is no text.
    assert_eq!(body("json", None).await, bson!({ "a": 1 }));
    assert_eq!(body("json", Some("auto")).await, bson!({ "a": 1 }));
    assert_eq!(body("html", None).await, bson!("<html>Bad Gateway</html>"));
    assert_eq!(body("empty", None).await, bson!({}));
    assert_eq!(body("pdf", None).await, binary(pdf));
    assert_eq!(body("latin", None).await, bson!("café"));
    assert_eq!(body("gzip", None).await, bson!({ "a": 1 }));
    assert_eq!(body("unpacked", None).await, binary(&gzip(b"twice")));
    // What the call asks for.
    assert_eq!(body("json", Some("text")).await, bson!("{\"a\":1}"));
    assert_eq!(body("json", Some("json")).await, bson!({ "a": 1 }));
    assert_eq!(body("json", Some("buffer")).await, binary(b"{\"a\":1}"));
    assert_eq!(body("json", Some("base64")).await, bson!("eyJhIjoxfQ=="));
    assert_eq!(body("pdf", Some("base64")).await, bson!(am_value::base64::encode(pdf)));
    assert_eq!(body("pdf", Some("buffer")).await, binary(pdf));
    assert_eq!(body("gzip", Some("text")).await, bson!("{\"a\":1}"));
    assert_eq!(body("latin", Some("text")).await, bson!("café"));
    assert_eq!(body("empty", Some("text")).await, bson!(""));
    assert_eq!(
        failed(&there, bson!({ "url": "http://one/html", "responseType": "json" })).await,
        "The answer is no JSON : <html>Bad Gateway</html>"
    );
    // Whether the request went well is said with the answer.
    let bad = ran(&there, bson!({ "url": "http://one/html" })).await.expect("an answer");
    assert_eq!((part(&bad, "statusCode"), part(&bad, "ok")), (&bson!(502), &bson!(false)));
    let none = ran(&there, bson!({ "url": "http://one/empty" })).await.expect("an answer");
    assert_eq!((part(&none, "statusCode"), part(&none, "ok")), (&bson!(204), &bson!(true)));
}

#[tokio::test]
async fn an_answer_which_is_longer_than_it_may_be_is_refused() {
    let (place, there) = scripted(|of, _| match url_of(of).rsplit('/').next().unwrap_or_default() {
        "gzip" => answer_of_bytes(200, doc! { "content-encoding": "gzip" }, &gzip(&[b'a'; 5000])),
        _ => answer(200, doc! {}, "0123456789"),
    });
    assert_eq!(
        part(&ran(&there, bson!({ "url": "http://one/x", "maxResponseSize": 10 })).await.expect("an answer"), "body"),
        &bson!("0123456789")
    );
    assert_eq!(place.asked.lock()[0].get("most"), Some(&Bson::Int64(10)));
    assert_eq!(failed(&there, bson!({ "url": "http://one/x", "maxResponseSize": 9 })).await, "length limit exceeded");
    // As it came, and once it is unpacked.
    assert_eq!(
        failed(&there, bson!({ "url": "http://one/gzip", "maxResponseSize": 4999 })).await,
        "length limit exceeded"
    );
    let output = ran(&there, bson!({ "url": "http://one/gzip", "maxResponseSize": 5000, "responseType": "text" }))
        .await
        .expect("an answer");
    assert_eq!(part(&output, "body").as_str().map(str::len), Some(5000));
}

#[tokio::test]
async fn redirects_are_followed_when_the_call_says_so() {
    let (place, there) = scripted(|of, _| match url_of(of) {
        "http://one/start" => answer(302, doc! { "location": "/next?x=1" }, "moved"),
        "http://one/next?x=1" => answer(307, doc! { "Location": "http://two/final" }, ""),
        "http://two/final" => answer(200, doc! { "content-type": "application/json" }, "{\"done\":true}"),
        "http://one/loop" => answer(301, doc! { "location": "/loop" }, ""),
        "http://one/nowhere" => answer(302, doc! { "location": "ftp://files/x" }, ""),
        "http://one/unsaid" => answer(302, doc! {}, "no location"),
        _ => answer(404, doc! {}, ""),
    });
    let call = |more: Document| {
        let mut call = doc! { "url": "http://one/start", "method": "POST", "body": { "a": 1 }, "headers": { "Authorization": "Bearer t", "x-own": "1" } };
        call.extend(more);
        Bson::Document(call)
    };
    // Unless the call says so, a redirect is the answer, as it always was.
    let output = ran(&there, call(doc! {})).await.expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "ok")),
        (&bson!(302), &bson!("moved"), &bson!(false))
    );
    assert!(
        output.as_document().is_some_and(|output| !output.contains_key("url") && !output.contains_key("redirected"))
    );
    assert_eq!(place.asked.lock().len(), 1);
    let output = ran(&there, call(doc! { "followRedirects": false })).await.expect("an answer");
    assert_eq!(part(&output, "statusCode"), &bson!(302));

    // Followed : the answer is the last one, and says where it came from.
    place.asked.lock().clear();
    let output = ran(&there, call(doc! { "followRedirects": true })).await.expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "url"), part(&output, "redirected")),
        (&bson!(200), &bson!({ "done": true }), &bson!("http://two/final"), &bson!(true))
    );
    let sent = place.asked.lock().clone();
    let seen = |at: usize| {
        let headers = sent[at].get_document("headers").expect("headers");
        (
            sent[at].get_str("method").unwrap_or_default(),
            url_of(&sent[at]),
            sent[at].get_str("body").unwrap_or_default(),
            headers.get_str("Authorization").ok(),
            headers.get_str("content-type").ok(),
            headers.get_str("x-own").ok(),
        )
    };
    assert_eq!(
        seen(0),
        ("POST", "http://one/start", "{\"a\":1}", Some("Bearer t"), Some("application/json"), Some("1"))
    );
    // A POST which was redirected by a 302 is a GET without a body ; the same server is still told who asks.
    assert_eq!(seen(1), ("GET", "http://one/next?x=1", "", Some("Bearer t"), None, Some("1")));
    // Another server is not.
    assert_eq!(seen(2), ("GET", "http://two/final", "", None, None, Some("1")));
    assert_eq!(sent.len(), 3);

    // The key `auth` set is for the server it was set for.
    place.asked.lock().clear();
    let with_key = bson!({ "url": "http://one/start", "followRedirects": true, "auth": { "type": "apiKey", "name": "X-Api-Key", "value": "k1" } });
    ran(&there, with_key).await.expect("an answer");
    let keys: Vec<Option<String>> = place
        .asked
        .lock()
        .iter()
        .map(|sent| {
            sent.get_document("headers").ok().and_then(|headers| headers.get_str("X-Api-Key").ok()).map(str::to_owned)
        })
        .collect();
    assert_eq!(keys, [Some("k1".to_owned()), Some("k1".to_owned()), None]);

    // An answer which is no redirect says so.
    let output = ran(&there, bson!({ "url": "http://two/final", "followRedirects": 5 })).await.expect("an answer");
    assert_eq!((part(&output, "url"), part(&output, "redirected")), (&bson!("http://two/final"), &bson!(false)));
    // A redirect which says nowhere to go is the answer.
    let output = ran(&there, bson!({ "url": "http://one/unsaid", "followRedirects": true })).await.expect("an answer");
    assert_eq!((part(&output, "statusCode"), part(&output, "redirected")), (&bson!(302), &bson!(false)));
    // No more redirects are followed than the call says.
    place.asked.lock().clear();
    assert_eq!(
        failed(&there, bson!({ "url": "http://one/loop", "followRedirects": 2 })).await,
        "Too many redirects : 2 were followed, the last one leads to /loop."
    );
    assert_eq!(place.asked.lock().len(), 3);
    let output = ran(&there, bson!({ "url": "http://one/loop", "followRedirects": 0 })).await.expect("an answer");
    assert_eq!(part(&output, "statusCode"), &bson!(301));
    assert_eq!(
        failed(&there, bson!({ "url": "http://one/nowhere", "followRedirects": true })).await,
        "The redirect of http://one/nowhere leads to 'ftp://files/x', which is no address."
    );
}

#[tokio::test]
async fn a_call_which_failed_is_tried_again_when_the_call_says_so() {
    let (place, there) = scripted(|of, before| match url_of(of).rsplit('/').next().unwrap_or_default() {
        "flaky" if before < 2 => answer(503, doc! { "Retry-After": "0" }, "busy"),
        "flaky" => answer(200, doc! {}, "{\"up\":true}"),
        "broken" => answer(500, doc! {}, "broken"),
        "refused" if before < 1 => Err(Wrong::said("connect ECONNREFUSED 127.0.0.1:1")),
        "refused" => answer(200, doc! {}, "{}"),
        "gone" => Err(Wrong::said("getaddrinfo ENOTFOUND gone.invalid")),
        "invalid" => Err(Wrong::said("Invalid URL 'invalid' : an address starts with http:// or https://.")),
        _ => answer(404, doc! {}, "{}"),
    });
    let asked = |place: &Scripted| std::mem::take(&mut *place.asked.lock()).len();
    let quick = bson!({ "count": 3, "delay": 1 });

    // A status which says that the server did not get to the request : until it does.
    let output = ran(&there, bson!({ "url": "http://one/flaky", "retry": quick.clone() })).await.expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "attempts")),
        (&bson!(200), &bson!({ "up": true }), &bson!(3))
    );
    assert_eq!(asked(&place), 3);
    // When every try fails, the answer is the last one.
    let output = ran(&there, bson!({ "url": "http://one/broken", "retry": quick.clone() })).await.expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "attempts"), part(&output, "ok")),
        (&bson!(500), &bson!("broken"), &bson!(4), &bson!(false))
    );
    assert_eq!(asked(&place), 4);
    // A status the call does not name is an answer as any other.
    let output =
        ran(&there, bson!({ "url": "http://one/broken", "retry": { "count": 3, "delay": 1, "statusCodes": [503] } }))
            .await
            .expect("an answer");
    assert_eq!((part(&output, "statusCode"), part(&output, "attempts")), (&bson!(500), &bson!(1)));
    assert_eq!(asked(&place), 1);
    let output = ran(&there, bson!({ "url": "http://one/missing", "retry": quick.clone() })).await.expect("an answer");
    assert_eq!((part(&output, "statusCode"), part(&output, "attempts")), (&bson!(404), &bson!(1)));
    assert_eq!(asked(&place), 1);

    // A request which got no answer at all.
    let output = ran(&there, bson!({ "url": "http://one/refused", "retry": quick.clone() })).await.expect("an answer");
    assert_eq!((part(&output, "statusCode"), part(&output, "attempts")), (&bson!(200), &bson!(2)));
    assert_eq!(asked(&place), 2);
    assert_eq!(
        failed(&there, bson!({ "url": "http://one/gone", "retry": { "count": 2, "delay": 1 } })).await,
        "getaddrinfo ENOTFOUND gone.invalid"
    );
    assert_eq!(asked(&place), 3);
    // Unless the call says that such a request is not tried again.
    assert_eq!(
        failed(
            &there,
            bson!({ "url": "http://one/gone", "retry": { "count": 2, "delay": 1, "onNetworkError": false } })
        )
        .await,
        "getaddrinfo ENOTFOUND gone.invalid"
    );
    assert_eq!(asked(&place), 1);
    // An address which is none is none the next time too.
    assert!(failed(&there, bson!({ "url": "http://one/invalid", "retry": quick })).await.starts_with("Invalid URL"));
    assert_eq!(asked(&place), 1);
    // A call which asks for no tries is sent once, and says nothing of tries.
    let output = ran(&there, bson!({ "url": "http://one/broken" })).await.expect("an answer");
    assert!(output.as_document().is_some_and(|output| !output.contains_key("attempts")));
    assert_eq!(asked(&place), 1);
}

#[test]
fn the_wait_a_server_asks_for_is_read() {
    assert_eq!(seconds_to_wait("120"), Some(120));
    assert_eq!(seconds_to_wait(" 0 "), Some(0));
    assert_eq!(seconds_to_wait("Wed, 21 Oct 2015 07:28:00 GMT"), Some(0), "a moment which is over");
    let soon = (chrono::Utc::now() + chrono::Duration::seconds(90)).to_rfc2822();
    assert!(matches!(seconds_to_wait(&soon), Some(88..=90)), "{soon}");
    assert_eq!(seconds_to_wait("soon"), None);
    assert_eq!(seconds_to_wait("-5"), None);
    assert!(is_worth_another_try(&Thrown::exception("connect ECONNREFUSED 127.0.0.1:1")));
    assert!(!is_worth_another_try(&Thrown::exception("Invalid URL 'x' : an address starts with http:// or https://.")));
}

#[tokio::test]
async fn a_status_which_says_an_error_is_thrown_when_the_call_says_so() {
    let (_, there) = scripted(|of, _| match url_of(of).rsplit('/').next().unwrap_or_default() {
        "missing" => answer(404, doc! { "content-type": "application/json" }, "{\"error\":\"no such customer\"}"),
        "teapot" => answer(418, doc! {}, "short and stout"),
        "moved" => answer(302, doc! { "location": "/x" }, ""),
        _ => answer(200, doc! {}, "{}"),
    });
    // As it always was : a status is an answer.
    let output = ran(&there, bson!({ "url": "http://one/missing" })).await.expect("an answer");
    assert_eq!(part(&output, "statusCode"), &bson!(404));
    let Err(Thrown::Errors(errors)) =
        ran(&there, bson!({ "url": "http://one/missing", "method": "POST", "throwOnError": true })).await
    else {
        panic!("errors")
    };
    assert_eq!(
        errors,
        [doc! {
            "code": 404, "message": "POST http://one/missing answered with the status 404.", "statusCode": 404,
            "headers": { "content-type": "application/json" }, "body": { "error": "no such customer" },
        }]
    );
    let Err(Thrown::Errors(errors)) = ran(&there, bson!({ "url": "http://one/teapot", "throwOnError": true })).await
    else {
        panic!("errors")
    };
    assert_eq!((errors[0].get("code"), errors[0].get("body")), (Some(&bson!(418)), Some(&bson!("short and stout"))));
    // What says no error is no error.
    for name in ["fine", "moved"] {
        ran(&there, bson!({ "url": format!("http://one/{name}"), "throwOnError": true })).await.expect("an answer");
    }
    // A call which may fail gives the answer, with the error.
    let output = ran(&there, bson!({ "url": "http://one/missing", "throwOnError": true, "allowFailure": true }))
        .await
        .expect("an answer");
    assert_eq!(
        output,
        bson!({
            "statusCode": 404, "headers": { "content-type": "application/json" }, "trailers": {}, "opaque": null,
            "body": { "error": "no such customer" }, "context": Bson::Undefined, "ok": false,
            "error": { "code": 404, "message": "GET http://one/missing answered with the status 404." },
        })
    );
}

#[tokio::test]
async fn a_call_which_may_fail_gives_its_error_and_lets_the_others_run() {
    let (echo, there) = place();
    let asked = bson!([
        { "id": "audit", "url": "http://down/audit", "allowFailure": true, "postProcess": [{ "from": "audit.output.error.message", "to": "save.body.audit" }] },
        { "id": "save", "url": "http://one/save", "method": "POST", "body": {} },
        { "type": "parallel", "data": [{ "url": "http://down/a", "allowFailure": true }, { "url": "http://down/b" }] },
    ]);
    let output = ran(&there, asked).await.expect("the answers");
    let outputs = output.as_array().expect("a list");
    assert_eq!(
        outputs[0],
        bson!({
            "statusCode": 0, "headers": {}, "trailers": {}, "opaque": null, "body": null, "context": Bson::Undefined,
            "ok": false, "error": { "message": "connect ECONNREFUSED" },
        })
    );
    assert_eq!(echo.asked.lock()[1].get_str("body").ok(), Some("{\"audit\":\"connect ECONNREFUSED\"}"));
    // In a group which runs at once, a call which failed and may not leaves its place empty, as it always did.
    assert_eq!(
        part(&outputs[2].as_array().expect("a list")[0], "error"),
        &bson!({ "message": "connect ECONNREFUSED" })
    );
    assert_eq!(outputs[2].as_array().expect("a list")[1], Bson::Undefined);
    // An answer which can not be read as the call asks for it is a failure of the call too.
    let (_, there) = scripted(|_, _| answer(200, doc! {}, "not json"));
    let output = ran(&there, bson!({ "url": "http://one/x", "responseType": "json", "allowFailure": true }))
        .await
        .expect("an answer");
    assert_eq!(part(&output, "error"), &bson!({ "message": "The answer is no JSON : not json" }));
    assert_eq!(
        failure(Thrown::Errors(Vec::new())).as_document().and_then(|output| output.get("error")),
        Some(&bson!({ "message": "The call failed." }))
    );
}

#[tokio::test]
async fn a_token_of_oauth_is_asked_for_and_sent_with_the_call() {
    let (place, there) = scripted(|of, before| {
        if url_of(of) == "http://id.test/engine/token" {
            return answer(200, doc! {}, &format!("{{\"access_token\":\"token-{before}\",\"expires_in\":3600}}"));
        }
        let auth = of
            .get_document("headers")
            .ok()
            .and_then(|headers| headers.get_str("authorization").ok())
            .unwrap_or_default();
        // An API which takes the first token no more.
        if url_of(of).ends_with("/strict") && auth == "Bearer token-0" {
            return answer(401, doc! {}, "{\"error\":\"expired\"}");
        }
        if url_of(of).ends_with("/locked") {
            return answer(401, doc! {}, "{\"error\":\"never\"}");
        }
        answer(200, doc! {}, &format!("{{\"auth\":\"{auth}\"}}"))
    });
    let call = |name: &str| {
        bson!({
            "url": format!("http://api.test/{name}"), "timeout": 4000,
            "auth": { "type": "oauth2", "tokenUrl": "http://id.test/engine/token", "clientId": "app", "clientSecret": "s3", "scope": "read" },
        })
    };
    let output = ran(&there, call("data")).await.expect("an answer");
    assert_eq!(part(&output, "body"), &bson!({ "auth": "Bearer token-0" }));
    {
        let asked = place.asked.lock();
        assert_eq!(asked.len(), 2);
        assert_eq!(
            asked[0],
            doc! {
                "method": "POST", "url": "http://id.test/engine/token",
                "headers": { "content-type": "application/x-www-form-urlencoded", "accept": "application/json" },
                "body": "grant_type=client_credentials&client_id=app&client_secret=s3&scope=read", "timeout": 4000,
            }
        );
    }
    // The token is kept : the next call asks for none.
    let output = ran(&there, call("more")).await.expect("an answer");
    assert_eq!(part(&output, "body"), &bson!({ "auth": "Bearer token-0" }));
    assert_eq!(place.asked.lock().len(), 3);
    // A token the API refuses is asked for anew, once : the call is sent again with the new one.
    let output = ran(&there, call("strict")).await.expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body")),
        (&bson!(200), &bson!({ "auth": "Bearer token-4" }))
    );
    assert_eq!(place.asked.lock().len(), 6);
    // An API which refuses the new one too has answered.
    let output = ran(&there, call("locked")).await.expect("an answer");
    assert_eq!((part(&output, "statusCode"), part(&output, "body")), (&bson!(401), &bson!({ "error": "never" })));
    assert_eq!(place.asked.lock().len(), 9, "the call, a new token, the call again");
}

#[tokio::test]
async fn a_file_is_downloaded_into_the_folder_of_the_uploads() {
    let pdf: &[u8] = b"%PDF-1.7\n\xE2\xE3\xCF\xD3 the invoice";
    let folder = tempfile::tempdir().expect("a folder");
    let uploads = folder.path().join("uploads");
    let (place, there) = scripted(move |of, _| match url_of(of) {
        "http://files.test/invoice" => answer_of_bytes(
            200,
            doc! { "content-type": "application/pdf", "Content-Disposition": "attachment; filename=\"invoice 42.pdf\"" },
            pdf,
        ),
        "http://files.test/moved" => answer(302, doc! { "location": "/invoice" }, ""),
        "http://files.test/missing" => {
            answer(404, doc! { "content-type": "application/json" }, "{\"error\":\"no such file\"}")
        }
        "http://files.test/exports/latest" => {
            answer(200, doc! { "content-type": "text/csv; charset=utf-8" }, "a,b\n1,2\n")
        }
        "http://files.test/packed.bin" => {
            answer_of_bytes(200, doc! { "content-encoding": "gzip" }, &gzip(b"unpacked on its way"))
        }
        _ => Err(Wrong::said("connect ECONNREFUSED")),
    });

    // A place of its own in the folder of the uploads, and what the file is.
    let output = run(&there, &uploads, &bson!({ "url": "http://files.test/invoice", "download": true }))
        .await
        .expect("an answer");
    let file = part(&output, "file").as_document().expect("a file").clone();
    let path = file.get_str("path").expect("a place").to_owned();
    assert!(path.len() == 36 && path.ends_with(".pdf"), "{path}");
    assert_eq!(
        file,
        doc! { "path": path.clone(), "name": "invoice 42.pdf", "size": i64::try_from(pdf.len()).expect("a length"), "contentType": "application/pdf" }
    );
    assert_eq!(std::fs::read(uploads.join(&path)).expect("the file"), pdf);
    assert_eq!(
        (
            part(&output, "statusCode"),
            part(&output, "body"),
            part(&output, "ok"),
            part(&output, "url"),
            part(&output, "redirected")
        ),
        (&bson!(200), &Bson::Null, &bson!(true), &bson!("http://files.test/invoice"), &bson!(false))
    );
    assert_eq!(names_in(&uploads), [path.as_str()], "nothing is left of the way there");
    // The place is told where the file goes, and how long a file may be : one which writes files itself does.
    let sent = place.asked.lock()[0].clone();
    assert_eq!(sent.get("most"), Some(&Bson::Int64(2 * 1024 * 1024 * 1024)));
    let written = sent.get_str("saveTo").expect("where the file is written");
    assert!(
        Path::new(written).starts_with(uploads.canonicalize().expect("the folder")) && written.ends_with(".part"),
        "{written}"
    );

    // Where the call says : a redirect is followed, the name is the one the call gives, and the next call is
    // handed the place of the file.
    let asked = bson!([
        { "id": "get", "url": "http://files.test/moved", "download": { "path": "reports/2026/invoice.pdf", "fileName": "Invoice.pdf" },
          "postProcess": [{ "from": "get.output.file.path", "to": "keep.body.path" }] },
        { "id": "keep", "url": "http://files.test/exports/latest", "method": "POST", "body": {}, "download": "exports/" },
    ]);
    let output = run(&there, &uploads, &asked).await.expect("the answers");
    let outputs = output.as_array().expect("a list");
    assert_eq!(
        part(&outputs[0], "file"),
        &bson!({ "path": "reports/2026/invoice.pdf", "name": "Invoice.pdf", "size": i64::try_from(pdf.len()).expect("a length"), "contentType": "application/pdf" })
    );
    assert_eq!(
        (part(&outputs[0], "url"), part(&outputs[0], "redirected")),
        (&bson!("http://files.test/invoice"), &bson!(true))
    );
    assert_eq!(std::fs::read(uploads.join("reports/2026/invoice.pdf")).expect("the file"), pdf);
    assert_eq!(place.asked.lock()[3].get_str("body").ok(), Some("{\"path\":\"reports/2026/invoice.pdf\"}"));
    // A body which is a text is a file all the same, in the folder the call names, by the name of its address.
    assert_eq!(
        part(&outputs[1], "file"),
        &bson!({ "path": "exports/latest.csv", "name": "latest.csv", "size": 8_i64, "contentType": "text/csv" })
    );
    assert_eq!(std::fs::read(uploads.join("exports/latest.csv")).expect("the file"), b"a,b\n1,2\n");
    // What came compressed is the file it was before.
    let output = run(&there, &uploads, &bson!({ "url": "http://files.test/packed.bin", "download": "packed.bin" }))
        .await
        .expect("an answer");
    assert_eq!(
        part(&output, "file"),
        &bson!({ "path": "packed.bin", "name": "packed.bin", "size": 19_i64, "contentType": "application/octet-stream" })
    );
    assert_eq!(std::fs::read(uploads.join("packed.bin")).expect("the file"), b"unpacked on its way");

    // An answer which did not go well is no file : it is an answer as any other, which says why.
    let before = names_in(&uploads);
    let output = run(
        &there,
        &uploads,
        &bson!({ "url": "http://files.test/missing", "download": "missing.pdf", "responseType": "buffer" }),
    )
    .await
    .expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "ok")),
        (&bson!(404), &bson!({ "error": "no such file" }), &bson!(false))
    );
    assert!(output.as_document().is_some_and(|output| !output.contains_key("file")));
    // Redirects are not followed when the call says so : the redirect is the answer.
    let output =
        run(&there, &uploads, &bson!({ "url": "http://files.test/moved", "download": true, "followRedirects": false }))
            .await
            .expect("an answer");
    assert_eq!(part(&output, "statusCode"), &bson!(302));
    assert!(output.as_document().is_some_and(|output| !output.contains_key("file") && !output.contains_key("url")));
    // A file which is longer than it may be, a request which fails, a status which is thrown.
    let refused = run(
        &there,
        &uploads,
        &bson!({ "url": "http://files.test/invoice", "download": "long.pdf", "maxResponseSize": 5 }),
    )
    .await;
    assert!(
        matches!(&refused, Err(Thrown::Exception(exception)) if exception.message == "length limit exceeded"),
        "{refused:?}"
    );
    let refused = run(&there, &uploads, &bson!({ "url": "http://down.test/x", "download": true })).await;
    assert!(
        matches!(&refused, Err(Thrown::Exception(exception)) if exception.message == "connect ECONNREFUSED"),
        "{refused:?}"
    );
    let refused =
        run(&there, &uploads, &bson!({ "url": "http://files.test/missing", "download": true, "throwOnError": true }))
            .await;
    assert!(
        matches!(&refused, Err(Thrown::Errors(errors)) if errors[0].get("code") == Some(&bson!(404))),
        "{refused:?}"
    );
    assert_eq!(names_in(&uploads), before, "a call which gives no file leaves none");
    assert_eq!(names_in(&uploads.join("reports/2026")), ["invoice.pdf"]);
}

#[tokio::test]
async fn the_file_one_call_downloaded_is_the_answer_for_a_caller_over_http() {
    let folder = tempfile::tempdir().expect("a folder");
    let uploads = folder.path().join("uploads");
    let (_, there) = scripted(|of, _| match url_of(of).rsplit('/').next().unwrap_or_default() {
        "missing" => answer(404, doc! {}, "{}"),
        _ => answer_of_bytes(
            200,
            doc! { "content-type": "application/pdf", "content-disposition": "attachment; filename=\"invoice 42.pdf\"" },
            b"%PDF-1.7 \xff",
        ),
    });
    let output = run(&there, &uploads, &bson!({ "url": "http://files.test/invoice", "download": true }))
        .await
        .expect("an answer");
    let path =
        part(&output, "file").as_document().and_then(|file| file.get_str("path").ok()).expect("a place").to_owned();
    let sending = downloaded(&uploads, Some(&output)).await.expect("the file is the answer");
    assert_eq!(
        sending.headers(),
        [
            ("content-filename", b"invoice 42.pdf".to_vec()),
            ("content-disposition", b"attachment; filename=\"invoice 42.pdf\"".to_vec()),
            ("content-type", b"application/pdf".to_vec()),
        ]
    );
    let pieces: Vec<bytes::Bytes> =
        futures_util::TryStreamExt::try_collect(sending.into_pieces()).await.expect("the file is read");
    assert_eq!(pieces.concat(), b"%PDF-1.7 \xff");
    // What went out is removed : it was downloaded for this answer.
    for _ in 0..500 {
        if !uploads.join(&path).exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!uploads.join(&path).exists(), "the file which went out is still there");

    // Every other answer is the answer it is : a call which downloaded nothing, a list of calls, no data at all,
    // a file which is not there, a place outside the folder of the uploads.
    let nothing = run(&there, &uploads, &bson!({ "url": "http://files.test/missing", "download": true }))
        .await
        .expect("an answer");
    assert!(downloaded(&uploads, Some(&nothing)).await.is_none());
    let several = run(&there, &uploads, &bson!([{ "url": "http://files.test/invoice", "download": "kept.pdf" }]))
        .await
        .expect("the answers");
    assert!(downloaded(&uploads, Some(&several)).await.is_none());
    assert!(uploads.join("kept.pdf").exists(), "the file of a list of calls stays where it was put");
    assert!(downloaded(&uploads, None).await.is_none());
    for data in [
        bson!("text"),
        bson!({ "file": "kept.pdf" }),
        bson!({ "file": { "path": "gone.pdf" } }),
        bson!({ "file": { "path": "../kept.pdf" } }),
        bson!({ "file": { "name": "x" } }),
    ] {
        assert!(downloaded(&uploads, Some(&data)).await.is_none(), "{data}");
    }
}

// ─────────────────────────────────────────── this server as the place ───────────────────────────────────────────

/// A request a server of a test was sent.
#[derive(Debug, Clone, Default)]
struct Request {
    /// `POST /orders?a=1 HTTP/1.1`
    line: String,
    /// The headers, their names in small letters.
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(written, _)| written == name).map(|(_, value)| value.as_str())
    }
}

/// A server which answers what a test says : the bytes of an answer for each request it is sent (the request, and
/// how many it was sent before). No bytes : the connection is closed without an answer. Every request is kept.
async fn server(
    answers: impl Fn(&Request, usize) -> Vec<u8> + Send + Sync + 'static,
) -> (SocketAddr, Arc<parking_lot::Mutex<Vec<Request>>>) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a free port");
    let address = listener.local_addr().expect("an address");
    let kept: Arc<parking_lot::Mutex<Vec<Request>>> = Arc::default();
    let seen = Arc::clone(&kept);
    let answers = Arc::new(answers);
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let (seen, answers) = (Arc::clone(&seen), Arc::clone(&answers));
            tokio::spawn(async move {
                let mut read = Vec::new();
                let mut piece = [0_u8; 16 * 1024];
                // The head, then as much of the body as its length says.
                let head_ends = loop {
                    if let Some(at) = read.windows(4).position(|window| window == b"\r\n\r\n") {
                        break at;
                    }
                    match socket.read(&mut piece).await {
                        Ok(count) if count > 0 => read.extend_from_slice(&piece[..count]),
                        _ => return,
                    }
                };
                let head = String::from_utf8_lossy(&read[..head_ends]).into_owned();
                let mut lines = head.split("\r\n");
                let line = lines.next().unwrap_or_default().to_owned();
                let headers: Vec<(String, String)> = lines
                    .filter_map(|line| line.split_once(':'))
                    .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
                    .collect();
                let length: usize = headers
                    .iter()
                    .find(|(name, _)| name == "content-length")
                    .and_then(|(_, length)| length.parse().ok())
                    .unwrap_or(0);
                let mut body = read[head_ends + 4..].to_vec();
                while body.len() < length {
                    match socket.read(&mut piece).await {
                        Ok(count) if count > 0 => body.extend_from_slice(&piece[..count]),
                        _ => break,
                    }
                }
                let request = Request { line, headers, body };
                let before = {
                    let mut seen = seen.lock();
                    seen.push(request.clone());
                    seen.len() - 1
                };
                let answer = answers(&request, before);
                let _ = socket.write_all(&answer).await;
                let _ = socket.shutdown().await;
            });
        }
    });
    (address, kept)
}

/// The bytes of an answer of HTTP.
fn http(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut answer = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n", body.len());
    for (name, value) in headers {
        answer.push_str(&format!("{name}: {value}\r\n"));
    }
    answer.push_str("\r\n");
    let mut answer = answer.into_bytes();
    answer.extend_from_slice(body);
    answer
}

fn here() -> Arc<dyn There> {
    Arc::new(Here)
}

#[tokio::test]
async fn this_server_sends_a_body_of_bytes_and_hands_an_answer_over_as_it_came() {
    let (address, seen) = server(|request, _| match request.line.split(' ').nth(1).unwrap_or_default() {
        "/bytes" => http("200 OK", &[("Content-Type", "application/octet-stream")], &[0, 159, 146, 150, 255]),
        "/cookies" => http(
            "201 Created",
            &[("Set-Cookie", "a=1"), ("X-Two", "one"), ("Set-Cookie", "b=2"), ("x-two", "two"), ("Set-Cookie", "c=3")],
            b"{}",
        ),
        _ => http("200 OK", &[("Content-Type", "text/plain")], "héllo".as_bytes()),
    })
    .await;
    let there = here();
    // A body which is no text is sent as the bytes its Base64 says ; an answer which is a text comes as one.
    let told = there
        .ask("http", bson!({ "method": "PUT", "url": format!("http://{address}/text"), "headers": { "content-type": "image/png" }, "body": "", "bodyBase64": "AJ+Slv8=", "timeout": 5000 }))
        .await
        .expect("an answer");
    assert_eq!(
        told,
        bson!({ "statusCode": 200, "headers": { "content-length": "6", "connection": "close", "content-type": "text/plain" }, "trailers": {}, "body": "héllo", "unpacked": true })
    );
    {
        let seen = seen.lock();
        assert_eq!(
            (
                seen[0].line.as_str(),
                seen[0].body.as_slice(),
                seen[0].header("content-type"),
                seen[0].header("content-length")
            ),
            ("PUT /text HTTP/1.1", [0, 159, 146, 150, 255].as_slice(), Some("image/png"), Some("5"))
        );
    }
    // An answer which is no text comes as the Base64 of its bytes.
    let told = there.ask("http", bson!({ "method": "GET", "url": format!("http://{address}/bytes"), "headers": {}, "body": "{}", "timeout": 5000 })).await.expect("an answer");
    let told = told.as_document().expect("an object");
    assert_eq!((told.get_str("body").ok(), told.get_str("bodyBase64").ok()), (Some(""), Some("AJ+Slv8=")));
    assert_eq!(seen.lock()[1].body, b"", "a request which reads takes no body");
    // A header which came several times : every cookie by itself, anything else as one value.
    let told = there
        .ask(
            "http",
            bson!({ "method": "POST", "url": format!("http://{address}/cookies"), "headers": {}, "body": "{}" }),
        )
        .await
        .expect("an answer");
    let told = told.as_document().expect("an object");
    assert_eq!(told.get_i32("statusCode").ok(), Some(201));
    let headers = told.get_document("headers").expect("headers");
    assert_eq!(
        (headers.get("set-cookie"), headers.get_str("x-two").ok()),
        (Some(&bson!(["a=1", "b=2", "c=3"])), Some("one, two"))
    );
    // What this server does not do, it says.
    assert!(
        matches!(there.ask("rows", bson!({})).await, Err(Wrong::Exception { message, .. }) if message == "The backend does not know how to do 'rows'.")
    );
    assert!(
        matches!(there.ask("http", bson!(5)).await, Err(Wrong::Exception { message, .. }) if message == "A request is an object.")
    );
    assert_eq!(there.runtime(), "backend");
}

#[tokio::test]
async fn a_call_from_this_server_sends_a_form_with_a_file_and_reads_what_comes_back() {
    let folder = tempfile::tempdir().expect("a folder");
    std::fs::write(folder.path().join("scan.png"), [0x89, b'P', b'N', b'G', 0xFF]).expect("a file");
    let (address, seen) = server(|request, _| match request.line.split(' ').nth(1).unwrap_or_default() {
        "/upload" => http("201 Created", &[("Content-Type", "application/json")], b"{\"stored\":true}"),
        "/picture" => http("200 OK", &[("Content-Type", "image/png")], &[0x89, b'P', b'N', b'G', 0xFF]),
        "/latin" => http("200 OK", &[("Content-Type", "text/plain; charset=windows-1252")], b"\x80 5"),
        "/gzip" => http(
            "200 OK",
            &[("Content-Type", "application/json"), ("Content-Encoding", "gzip")],
            &gzip(b"{\"packed\":true}"),
        ),
        _ => http("404 Not Found", &[], b""),
    })
    .await;
    let there = here();
    let asked = bson!([
        { "url": format!("http://{address}/upload"), "method": "POST", "bodyType": "multipart", "body": { "title": "Scan", "file": { "file": "scan.png" } } },
        { "url": format!("http://{address}/picture") },
        { "url": format!("http://{address}/picture"), "responseType": "base64" },
        { "url": format!("http://{address}/latin") },
        { "url": format!("http://{address}/gzip"), "headers": { "accept-encoding": "gzip" } },
    ]);
    let output = run(&there, folder.path(), &asked).await.expect("the answers");
    let outputs = output.as_array().expect("a list");
    assert_eq!(
        (part(&outputs[0], "statusCode"), part(&outputs[0], "body"), part(&outputs[0], "ok")),
        (&bson!(201), &bson!({ "stored": true }), &bson!(true))
    );
    assert_eq!(part(&outputs[1], "body"), &binary(&[0x89, b'P', b'N', b'G', 0xFF]));
    assert_eq!(part(&outputs[2], "body"), &bson!("iVBOR/8="));
    assert_eq!(part(&outputs[3], "body"), &bson!("€ 5"));
    assert_eq!(part(&outputs[4], "body"), &bson!({ "packed": true }));
    // The form as the server got it : its parts, divided by what its content type says.
    let seen = seen.lock();
    let content_type = seen[0].header("content-type").expect("a content type");
    let boundary = content_type.strip_prefix("multipart/form-data; boundary=").expect("a boundary");
    let mut form = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\nScan\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"scan.png\"\r\nContent-Type: image/png\r\n\r\n").into_bytes();
    form.extend([0x89, b'P', b'N', b'G', 0xFF]);
    form.extend(format!("\r\n--{boundary}--\r\n").into_bytes());
    assert_eq!(seen[0].body, form);
    assert_eq!(seen[0].header("content-length"), Some(form.len().to_string().as_str()));
}

#[tokio::test]
async fn a_download_from_this_server_goes_into_its_file_as_it_arrives() {
    // A file which is longer than a piece of an answer, compressed on its way.
    let content: Vec<u8> = (0..300_000_u32).flat_map(|at| at.to_le_bytes()).collect();
    let packed = gzip(&content);
    let folder = tempfile::tempdir().expect("a folder");
    let uploads = folder.path().join("uploads");
    let (address, seen) = {
        let (content, packed) = (content.clone(), packed.clone());
        server(move |request, _| match request.line.split(' ').nth(1).unwrap_or_default() {
            "/big.bin" => {
                http("200 OK", &[("Content-Type", "application/octet-stream"), ("Content-Encoding", "gzip")], &packed)
            }
            "/plain.bin" => http(
                "200 OK",
                &[("Content-Disposition", "attachment; filename*=UTF-8''r%C3%A9sum%C3%A9.bin")],
                &content,
            ),
            "/moved" => http("302 Found", &[("Location", "/big.bin")], b"this way"),
            "/missing" => {
                http("404 Not Found", &[("Content-Type", "application/json")], b"{\"error\":\"no such file\"}")
            }
            _ => Vec::new(),
        })
        .await
    };
    let there = here();
    let size = i64::try_from(content.len()).expect("a length");

    let output =
        run(&there, &uploads, &bson!({ "url": format!("http://{address}/moved"), "download": "files/big.bin" }))
            .await
            .expect("an answer");
    assert_eq!(
        part(&output, "file"),
        &bson!({ "path": "files/big.bin", "name": "big.bin", "size": size, "contentType": "application/octet-stream" })
    );
    assert_eq!(
        (part(&output, "url"), part(&output, "redirected"), part(&output, "body")),
        (&bson!(format!("http://{address}/big.bin")), &bson!(true), &Bson::Null)
    );
    assert!(
        std::fs::read(uploads.join("files/big.bin")).expect("the file") == content,
        "the file is what the server sent"
    );
    assert_eq!(names_in(&uploads), ["files"], "nothing is left of the way there");
    assert_eq!(
        seen.lock().iter().map(|request| request.line.clone()).collect::<Vec<_>>(),
        ["GET /moved HTTP/1.1", "GET /big.bin HTTP/1.1"]
    );

    // The name the server gives the file, for a place of its own.
    let output = run(&there, &uploads, &bson!({ "url": format!("http://{address}/plain.bin"), "download": true }))
        .await
        .expect("an answer");
    let file = part(&output, "file").as_document().expect("a file").clone();
    assert_eq!(
        (file.get_str("name").ok(), file.get_i64("size").ok(), file.get_str("contentType").ok()),
        (Some("résumé.bin"), Some(size), Some("application/octet-stream"))
    );
    let path = file.get_str("path").expect("a place").to_owned();
    assert!(path.ends_with(".bin") && std::fs::read(uploads.join(&path)).expect("the file") == content);

    // What gives no file leaves none : an answer which did not go well, a file which is too long, no answer.
    let before = names_in(&uploads);
    let output =
        run(&there, &uploads, &bson!({ "url": format!("http://{address}/missing"), "download": "missing.bin" }))
            .await
            .expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body")),
        (&bson!(404), &bson!({ "error": "no such file" }))
    );
    assert!(output.as_document().is_some_and(|output| !output.contains_key("file")));
    let refused = run(
        &there,
        &uploads,
        &bson!({ "url": format!("http://{address}/big.bin"), "download": "long.bin", "maxResponseSize": 1000 }),
    )
    .await;
    assert!(
        matches!(&refused, Err(Thrown::Exception(exception)) if exception.message == "length limit exceeded"),
        "{refused:?}"
    );
    let refused =
        run(&there, &uploads, &bson!({ "url": format!("http://{address}/closed"), "download": "closed.bin" })).await;
    assert!(matches!(&refused, Err(Thrown::Exception(_))), "{refused:?}");
    assert_eq!(names_in(&uploads), before);
    // The longest file a call allows is a file.
    let output = run(
        &there,
        &uploads,
        &bson!({ "url": format!("http://{address}/big.bin"), "download": "exact.bin", "maxResponseSize": size }),
    )
    .await
    .expect("an answer");
    assert_eq!(part(&output, "file").as_document().and_then(|file| file.get_i64("size").ok()), Some(size));
}

#[tokio::test]
async fn a_call_from_this_server_is_tried_again_and_answered() {
    let (address, seen) =
        server(|request, before| match (request.line.split(' ').nth(1).unwrap_or_default(), before) {
            // The connection is closed without an answer, then the server is busy, then it answers.
            ("/flaky", 0) => Vec::new(),
            ("/flaky", 1) => http("503 Service Unavailable", &[("Retry-After", "0")], b"busy"),
            _ => http("200 OK", &[("Content-Type", "application/json")], b"{\"up\":true}"),
        })
        .await;
    let there = here();
    let output = ran(&there, bson!({ "url": format!("http://{address}/flaky"), "method": "POST", "body": { "n": 1 }, "retry": { "count": 3, "delay": 1 }, "throwOnError": true }))
        .await
        .expect("an answer");
    assert_eq!(
        (part(&output, "statusCode"), part(&output, "body"), part(&output, "attempts")),
        (&bson!(200), &bson!({ "up": true }), &bson!(3))
    );
    let seen = seen.lock();
    assert_eq!(seen.len(), 3);
    assert!(seen.iter().all(|request| request.line == "POST /flaky HTTP/1.1" && request.body == b"{\"n\":1}"));
}

#[test]
fn values_are_set_through_objects_and_lists() {
    let mut holder = bson!({ "a": 5, "list": [{ "x": 1 }, { "x": 2 }] });
    let keys = |path: &str| path.split('.').map(str::to_owned).collect::<Vec<String>>();
    set(&mut holder, &keys("a.b.c"), &bson!(1));
    set(&mut holder, &keys("list.y"), &bson!("all"));
    set(&mut holder, &keys("new"), &bson!([1]));
    assert_eq!(
        holder,
        bson!({ "a": { "b": { "c": 1 } }, "list": [{ "x": 1, "y": "all" }, { "x": 2, "y": "all" }], "new": [1] })
    );
    let mut lists = bson!({ "arr": [{}, { "one": 1 }] });
    set(&mut lists, &keys("arr[1].one"), &bson!(2));
    assert_eq!(lists, bson!({ "arr": [{}, { "one": 2 }] }), "a key on the way is a path of lodash");
    let mut made = bson!({});
    set(&mut made, &keys("list[2].x"), &bson!(1));
    assert_eq!(made, bson!({ "list": [null, null, { "x": 1 }] }), "a list is made for an index");
    assert_eq!(lodash_steps("a[0][\"b c\"]"), vec!["a", "0", "b c"]);
}
