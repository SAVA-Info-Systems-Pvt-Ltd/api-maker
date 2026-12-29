//! Calls of other servers for the code of an account (`callExternalApi`).
//!
//! What is asked for is one call, a list of calls, or a group of calls which run one after the other or all at
//! once. A call can take values from the calls which ran before it (`preProcess`), and hand values on once it
//! is answered (`postProcess`) : each names a call by its `id`. The answer of a call is kept in the call itself,
//! as its `output`.
//!
//! A call is a request of HTTP to any API : its address with the values of its path and of its query, who asks
//! (`auth`), and a body of JSON, a form, a form of several parts with files, a text or bytes ([`sent`]). Its
//! answer is read as JSON, as a text or as bytes, or written to a file of the folder of the uploads ([`read`]).
//! Redirects are followed and a call which failed is tried again when the call says so ([`asked`]).
//!
//! The requests leave from where the code runs ([`There`]) : a sandbox reaches other machines than the backend
//! does, `host.docker.internal` among them. Such a place sends a request and hands its answer over as it came
//! (`http`) ; everything else of a call is done here, the same way wherever the request leaves from.
//!
//! An address somebody typed (the webhook of a customer, a domain) must not reach the machines next to this one. With
//! `onlyPublicAddresses` the backend sends the request itself ([`Here`]) : it looks the name up once, refuses it when one of
//! its addresses is not on the internet, and connects to the address it looked at. Code can not do that as surely : the name
//! would be looked up once more by the call.

mod asked;
mod oauth;
mod read;
pub(crate) mod sent;

use std::path::Path;
use std::sync::Arc;

use am_sandbox::{There, Wrong};
use am_value::js::value::{as_number, is_truthy, to_text};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;

use self::asked::{Reads, Wishes};
use self::read::Saving;
use self::sent::{DEFAULT_TIMEOUT_MS, Sent, header_of};
use super::apis::get;
use crate::error::{Exception, Outcome, Thrown};
use crate::validation;

/// A step on the way to a call in what was asked for : a position in a list, or the calls of a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    At(usize),
    Data,
}

/// What was asked for, shared by the calls which run at once : each changes it when it starts and when it is
/// answered.
type Root = Arc<tokio::sync::Mutex<Bson>>;

/// Where the calls of a request run.
struct Around<'a> {
    /// The place their requests leave from.
    there: &'a Arc<dyn There>,
    /// The folder of the uploads : where the files a call sends are read, and where a file it downloads goes.
    uploads: &'a Path,
}

/// Runs what `body` asks for, and gives the answers in its shape (`processBackendCallArrayItem`). `uploads` is the
/// folder of the uploads, as it is where this runs.
///
/// # Errors
///
/// What is wrong with a call, and what kept a request from being answered.
pub(super) async fn run(there: &Arc<dyn There>, uploads: &Path, body: &Bson) -> Outcome<Bson> {
    let root: Root = Arc::new(tokio::sync::Mutex::new(body.clone()));
    process(&Around { there, uploads }, &root, Vec::new()).await
}

fn at<'a>(root: &'a Bson, path: &[Step]) -> Option<&'a Bson> {
    path.iter().try_fold(root, |node, step| match (step, node) {
        (Step::At(index), Bson::Array(items)) => items.get(*index),
        (Step::Data, Bson::Document(group)) => group.get("data"),
        _ => None,
    })
}

fn at_mut<'a>(root: &'a mut Bson, path: &[Step]) -> Option<&'a mut Bson> {
    path.iter().try_fold(root, |node, step| match (step, node) {
        (Step::At(index), Bson::Array(items)) => items.get_mut(*index),
        (Step::Data, Bson::Document(group)) => group.get_mut("data"),
        _ => None,
    })
}

/// What the node at `path` is.
enum Kind {
    /// A list : its items run one after the other.
    List(usize),
    /// One call.
    Call,
    /// A group whose calls run one after the other, or all at once : how many there are.
    Group { parallel: bool, calls: usize },
    /// Nothing which is run.
    Nothing,
}

fn process<'a>(around: &'a Around<'a>, root: &'a Root, path: Vec<Step>) -> BoxFuture<'a, Outcome<Bson>> {
    Box::pin(async move {
        let kind = {
            let root = root.lock().await;
            match at(&root, &path) {
                Some(Bson::Array(items)) => Kind::List(items.len()),
                Some(Bson::Document(node)) if !node.get("type").is_some_and(is_truthy) => Kind::Call,
                Some(Bson::Document(group)) => {
                    let calls = group.get_array("data").map_or(0, Vec::len);
                    match group.get_str("type") {
                        Ok("parallel") => Kind::Group { parallel: true, calls },
                        Ok("sequential") => Kind::Group { parallel: false, calls },
                        _ => Kind::Nothing,
                    }
                }
                // What is no object has no type : it is taken for a call, and refused as one.
                Some(_) => Kind::Call,
                None => Kind::Nothing,
            }
        };
        let below = |step: Step| {
            let mut path = path.clone();
            path.push(step);
            path
        };
        match kind {
            Kind::List(count) => {
                let mut outputs = Vec::with_capacity(count);
                for index in 0..count {
                    outputs.push(process(around, root, below(Step::At(index))).await?);
                }
                Ok(Bson::Array(outputs))
            }
            Kind::Call => call(around, root, &path).await,
            Kind::Group { parallel: false, calls } => {
                let mut outputs = Vec::with_capacity(calls);
                for index in 0..calls {
                    let mut path = below(Step::Data);
                    path.push(Step::At(index));
                    outputs.push(process(around, root, path).await?);
                }
                Ok(Bson::Array(outputs))
            }
            Kind::Group { parallel: true, calls } => {
                let running = (0..calls).map(|index| {
                    let mut path = below(Step::Data);
                    path.push(Step::At(index));
                    process(around, root, path)
                });
                // A call which fails leaves its place empty : the others are answered all the same.
                let outputs = futures_util::future::join_all(running).await;
                Ok(Bson::Array(outputs.into_iter().map(|output| output.unwrap_or(Bson::Undefined)).collect()))
            }
            Kind::Nothing => Ok(Bson::Undefined),
        }
    })
}

/// The option of a call whose address has to be on the internet.
const ONLY_PUBLIC: &str = "onlyPublicAddresses";

/// This server as the place a request of `callExternalApi` leaves from, for a caller outside the code of an account :
/// the request is sent by the backend itself, no runner is needed.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Here;

impl There for Here {
    fn runtime(&self) -> &str {
        "backend"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> futures_util::future::BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            if what != "http" {
                return Err(Wrong::said(&format!("The backend does not know how to do '{what}'.")));
            }
            let Bson::Document(request) = of else { return Err(Wrong::said("A request is an object.")) };
            let text = |name: &str| request.get(name).map(to_text).unwrap_or_default();
            let headers: Vec<(String, String)> = request
                .get_document("headers")
                .map(|headers| headers.iter().map(|(name, value)| (name.clone(), to_text(value))).collect())
                .unwrap_or_default();
            let method = text("method").to_uppercase();
            // A request which reads takes no body. The body of another one is a text, or the bytes its Base64 says.
            let body = if matches!(method.as_str(), "GET" | "HEAD") {
                Vec::new()
            } else {
                match request.get("bodyBase64") {
                    Some(Bson::String(bytes)) => am_value::base64::decode_like_node(bytes),
                    _ => text("body").into_bytes(),
                }
            };
            let whole = |name: &str| {
                let number = request.get(name).and_then(as_number).filter(|number| *number > 0.0)?;
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "a positive number of milliseconds or of bytes"
                )]
                let whole = number as u64;
                Some(whole)
            };
            let timeout =
                std::time::Duration::from_millis(whole("timeout").unwrap_or(DEFAULT_TIMEOUT_MS.unsigned_abs()));
            // What is kept in memory of an answer never is more than an answer may be, whatever a file may be.
            let most = whole("most").unwrap_or(asked::MOST_ANSWER);
            let in_memory = usize::try_from(most.min(asked::MOST_ANSWER)).unwrap_or(usize::MAX);
            let asked = crate::fetch::Asked { method, url: text("url"), headers, body };
            let said = |error: crate::fetch::Error| Wrong::said(&error.to_string());
            let only_public = request.get_bool(ONLY_PUBLIC).unwrap_or(false);
            // The body of an answer which went well goes into the file the call downloads, as it arrives.
            let (answered, saved) = match request.get_str("saveTo") {
                Ok(file) if only_public => {
                    let file = Path::new(file);
                    crate::fetch::once_into_from_the_internet(asked, timeout, in_memory, file, most)
                        .await
                        .map_err(said)?
                }
                Ok(file) => {
                    crate::fetch::once_into(asked, timeout, in_memory, Path::new(file), most).await.map_err(said)?
                }
                Err(_) if only_public => {
                    (crate::fetch::once_on_the_internet(asked, timeout, in_memory).await.map_err(said)?, None)
                }
                Err(_) => (crate::fetch::once(asked, timeout, in_memory).await.map_err(said)?, None),
            };
            let mut headers = Document::new();
            for (name, value) in answered.headers {
                match headers.get_mut(&name) {
                    None => {
                        headers.insert(name, value);
                    }
                    // A header which came several times : every cookie by itself, anything else as one value.
                    Some(Bson::Array(values)) => values.push(Bson::String(value)),
                    Some(first) if name == "set-cookie" => {
                        *first = Bson::Array(vec![first.clone(), Bson::String(value)]);
                    }
                    Some(Bson::String(first)) => {
                        first.push_str(", ");
                        first.push_str(&value);
                    }
                    Some(_) => {}
                }
            }
            let mut answer = doc! { "statusCode": i32::from(answered.status), "headers": headers, "trailers": {} };
            match (saved, String::from_utf8(answered.body)) {
                (Some(saved), _) => {
                    answer.insert("body", "");
                    answer.insert("saved", i64::try_from(saved).unwrap_or(i64::MAX));
                }
                (None, Ok(text)) => {
                    answer.insert("body", text);
                }
                // A body which is no text is handed over as the bytes it is.
                (None, Err(bytes)) => {
                    answer.insert("body", "");
                    answer.insert("bodyBase64", am_value::base64::encode(bytes.as_bytes()));
                }
            }
            // The body is unpacked already : what its `Content-Encoding` says was undone as it was read.
            answer.insert("unpacked", true);
            Ok(Bson::Document(answer))
        })
    }
}

/// The file one call downloaded (`download`), as the answer of the request itself, for a caller who asked over
/// HTTP : a place in the folder of the uploads of this server says nothing to such a caller. `data` is what the
/// call gave. `None` for every other answer : a list of calls, a call which downloaded nothing, a file which is
/// not there any more.
pub(super) async fn downloaded(uploads: &Path, data: Option<&Bson>) -> Option<crate::files::Sending> {
    let file = data?.as_document()?.get_document("file").ok()?;
    let place = file.get_str("path").ok()?;
    let name = file.get_str("name").unwrap_or("download");
    let kind = file.get_str("contentType").unwrap_or_default();
    crate::files::Sending::of_download(uploads, place, name, kind).await.ok()
}

/// What a place could not do, as what is thrown for it.
fn thrown_of(wrong: Wrong) -> Thrown {
    match wrong {
        Wrong::Exception { message, stack } => {
            let mut exception = Exception::new(message);
            exception.stack = stack;
            Thrown::from(exception)
        }
        Wrong::Errors(errors) => Thrown::Errors(errors.iter().filter_map(Bson::as_document).cloned().collect()),
    }
}

/// The status of what a place answered, 0 when it names none.
#[expect(clippy::cast_possible_truncation, reason = "a number from 0 to 999")]
fn status_of(answered: &Document) -> i32 {
    let status = answered.get("statusCode").and_then(as_number).filter(|status| (0.0..1000.0).contains(status));
    status.map_or(0, |status| status as i32)
}

/// A call as the validation of the Node.js backend knows it (`CallApiFromBackend`) : a body is an object or a
/// list there. A body which is a text (XML, JSON which is written already, the Base64 of bytes) is checked with the
/// form of the body it belongs to ([`Sent::of`]).
fn known_to_the_validation(asked: &Bson) -> std::borrow::Cow<'_, Bson> {
    match asked {
        Bson::Document(call) if matches!(call.get("body"), Some(Bson::String(_))) => {
            let mut call = call.clone();
            call.remove("body");
            std::borrow::Cow::Owned(Bson::Document(call))
        }
        other => std::borrow::Cow::Borrowed(other),
    }
}

/// One call (`callExternalApiInternal`).
async fn call(around: &Around<'_>, root: &Root, path: &[Step]) -> Outcome<Bson> {
    let call = {
        let mut root = root.lock().await;
        let asked = at(&root, path).cloned().unwrap_or(Bson::Undefined);
        validation::validate("CallApiFromBackend", &known_to_the_validation(&asked), true)
            .map_err(Thrown::validation)?;
        let before = asked.as_document().and_then(|call| call.get("preProcess")).cloned();
        hand_on(&mut root, before.as_ref());
        // The call as it is now : what ran before it may have filled it in.
        at(&root, path).and_then(Bson::as_document).cloned().unwrap_or_default()
    };
    // What is wrong with the call itself is thrown, whatever the call says of its failures.
    let wishes = Wishes::of(&call)?;
    let mut sent = Sent::of(around.uploads, &call).await?;
    let output = match answered(around, &mut sent, &wishes).await {
        Ok(output) => output,
        Err(thrown) if wishes.may_fail && !matches!(thrown, Thrown::NotDone(_)) => failure(thrown),
        Err(thrown) => return Err(thrown),
    };

    let mut root = root.lock().await;
    let mut after = None;
    if let Some(Bson::Document(call)) = at_mut(&mut root, path) {
        call.insert("output", output.clone());
        after = call.get("postProcess").cloned();
    }
    hand_on(&mut root, after.as_ref());
    // What the calls which followed handed to this one is part of its answer.
    Ok(at(&root, path).and_then(Bson::as_document).and_then(|call| call.get("output")).cloned().unwrap_or(output))
}

/// What a call which may fail gives when it failed (`allowFailure`) : an answer without a status, with the error.
fn failure(thrown: Thrown) -> Bson {
    let error = match thrown {
        Thrown::Errors(mut errors) if !errors.is_empty() => errors.swap_remove(0),
        Thrown::Errors(_) => doc! { "message": "The call failed." },
        Thrown::Exception(exception) => doc! { "message": exception.message },
        Thrown::NotDone(what) => doc! { "message": what },
    };
    // An answer which was thrown for its status (`throwOnError`) is still the answer it was.
    let part = |name: &str, or: Bson| error.get(name).cloned().unwrap_or(or);
    let mut output = Document::new();
    output.insert("statusCode", part("statusCode", Bson::Int32(0)));
    output.insert("headers", part("headers", Bson::Document(Document::new())));
    output.insert("trailers", Document::new());
    output.insert("opaque", Bson::Null);
    output.insert("body", part("body", Bson::Null));
    output.insert("context", Bson::Undefined);
    output.insert("ok", false);
    let mut said = Document::new();
    for name in ["code", "message"] {
        if let Some(value) = error.get(name) {
            said.insert(name, value.clone());
        }
    }
    output.insert("error", said);
    Bson::Document(output)
}

/// Sends the request of a call, and gives what the call gives : the answer of the other server, read as the call
/// asks for it.
async fn answered(around: &Around<'_>, sent: &mut Sent, wishes: &Wishes) -> Outcome<Bson> {
    // The file a call downloads is written next to where it goes, and is in its place once it is whole.
    let saving = match &wishes.download {
        Some(download) => Some(Saving::begin(around.uploads, download).await?),
        None => None,
    };
    let told = match tried(around, sent, wishes, saving.as_ref()).await {
        Ok(told) => told,
        Err(thrown) => {
            if let Some(saving) = saving {
                saving.discard().await;
            }
            return Err(thrown);
        }
    };
    let Told { answered, tries, hops } = told;
    let Bson::Document(mut answered) = answered else {
        if let Some(saving) = saving {
            saving.discard().await;
        }
        return Ok(answered);
    };
    let status = status_of(&answered);
    let ok = (200..300).contains(&status);
    let headers = answered.get_document("headers").cloned().unwrap_or_default();
    let was_unpacked = answered.get("unpacked").is_some_and(is_truthy);
    let wrote_the_file = answered.get("saved").is_some();
    let came = read::came(&mut answered);

    let mut file = None;
    let body = match (saving, &wishes.download) {
        // An answer which went well is the file. Any other answer is an answer as any other : what it says is
        // why there is no file.
        (Some(saving), Some(download)) if ok => {
            let bytes = if wrote_the_file {
                None
            } else {
                let came = if was_unpacked { came } else { read::unpacked(&headers, came, wishes.most)? };
                if u64::try_from(came.len()).unwrap_or(u64::MAX) > wishes.most {
                    saving.discard().await;
                    return Err(Thrown::exception("length limit exceeded"));
                }
                Some(came.into_bytes())
            };
            file = Some(saving.finish(around.uploads, download, &headers, &sent.url, bytes).await?);
            Bson::Null
        }
        (saving, download) => {
            if let Some(saving) = saving {
                saving.discard().await;
            }
            let came = if was_unpacked { came } else { read::unpacked(&headers, came, wishes.most)? };
            if u64::try_from(came.len()).unwrap_or(u64::MAX) > wishes.most {
                return Err(Thrown::exception("length limit exceeded"));
            }
            read::body_of(if download.is_some() { Reads::Auto } else { wishes.reads }, &headers, came)?
        }
    };

    let part = |name: &str| answered.get(name).cloned().unwrap_or(Bson::Undefined);
    let mut output = Document::new();
    output.insert("statusCode", part("statusCode"));
    output.insert("headers", part("headers"));
    output.insert("trailers", part("trailers"));
    output.insert("opaque", Bson::Null);
    output.insert("body", body);
    // What the client of the Node.js backend leaves in its answers : a place for nothing.
    output.insert("context", Bson::Undefined);
    output.insert("ok", ok);
    if wishes.redirects > 0 {
        output.insert("url", sent.url.clone());
        output.insert("redirected", hops > 0);
    }
    if wishes.retry.is_some() {
        output.insert("attempts", i32::try_from(tries).unwrap_or(i32::MAX));
    }
    if let Some(file) = file {
        output.insert("file", file);
    }
    if wishes.throws && status >= 400 {
        let mut error = doc! {
            "code": status,
            "message": format!("{} {} answered with the status {status}.", sent.method, sent.url),
        };
        for name in ["statusCode", "headers", "body"] {
            error.insert(name, output.get(name).cloned().unwrap_or(Bson::Null));
        }
        return Err(Thrown::Errors(vec![error]));
    }
    Ok(Bson::Document(output))
}

/// What a request was answered for good.
struct Told {
    answered: Bson,
    /// How many times the request was sent, redirects not counted.
    tries: u32,
    /// How many redirects were followed.
    hops: u32,
}

/// Sends a request until it is answered for good : a redirect is followed, a token which was refused is asked for
/// anew, and a request which failed is tried again, each as far as the call says.
async fn tried(around: &Around<'_>, sent: &mut Sent, wishes: &Wishes, saving: Option<&Saving>) -> Outcome<Told> {
    let (mut tries, mut hops, mut renewed) = (0_u32, 0_u32, false);
    loop {
        if let Some(asked) = &sent.oauth {
            let token = oauth::token(around.there, asked).await?;
            sent::set_header(&mut sent.headers, "authorization", format!("Bearer {token}"));
        }
        tries += 1;
        let mut frame = sent.frame();
        frame.insert("most", i64::try_from(wishes.most).unwrap_or(i64::MAX));
        if let Some(saving) = saving {
            frame.insert("saveTo", saving.written.to_string_lossy().into_owned());
        }
        let answered = if wishes.only_public {
            frame.insert(ONLY_PUBLIC, true);
            Here.ask("http", Bson::Document(frame)).await
        } else {
            around.there.ask("http", Bson::Document(frame)).await
        };
        let answered = match answered {
            Ok(answered) => answered,
            Err(wrong) => {
                let thrown = thrown_of(wrong);
                let wait = wishes
                    .retry
                    .as_ref()
                    .filter(|retry| retry.unanswered && is_worth_another_try(&thrown))
                    .and_then(|retry| retry.wait(tries, None));
                match wait {
                    Some(wait) => tokio::time::sleep(std::time::Duration::from_millis(wait)).await,
                    None => return Err(thrown),
                }
                continue;
            }
        };
        let Bson::Document(answer) = &answered else { return Ok(Told { answered, tries, hops }) };
        let status = status_of(answer);
        let header =
            |name: &str| answer.get_document("headers").ok().and_then(|headers| header_of(headers, name)).map(to_text);

        // The API refuses the token which was kept : it is asked for anew, once.
        if status == 401
            && !renewed
            && let Some(asked) = &sent.oauth
        {
            oauth::forget(asked);
            renewed = true;
            tries -= 1;
            continue;
        }
        if wishes.redirects > 0
            && matches!(status, 301 | 302 | 303 | 307 | 308)
            && let Some(location) = header("location").filter(|location| !location.trim().is_empty())
        {
            if hops >= wishes.redirects {
                return Err(Thrown::exception(format!(
                    "Too many redirects : {} were followed, the last one leads to {location}.",
                    wishes.redirects
                )));
            }
            sent.follow(status, &location)?;
            hops += 1;
            tries -= 1;
            continue;
        }
        let wait = wishes
            .retry
            .as_ref()
            .filter(|retry| retry.statuses.contains(&status))
            .and_then(|retry| retry.wait(tries, header("retry-after").as_deref().and_then(seconds_to_wait)));
        match wait {
            Some(wait) => tokio::time::sleep(std::time::Duration::from_millis(wait)).await,
            None => return Ok(Told { answered, tries, hops }),
        }
    }
}

/// Whether a request which got no answer may get one when it is sent again : not one whose address is no address.
fn is_worth_another_try(thrown: &Thrown) -> bool {
    !matches!(thrown, Thrown::Exception(exception) if exception.message.starts_with("Invalid URL"))
}

/// The seconds a server asks to wait before the next try (`Retry-After`) : a number of seconds, or a moment.
fn seconds_to_wait(written: &str) -> Option<u64> {
    let written = written.trim();
    if let Ok(seconds) = written.parse::<u64>() {
        return Some(seconds);
    }
    let moment = chrono::DateTime::parse_from_rfc2822(written).ok()?;
    let left = moment.signed_duration_since(chrono::Utc::now()).num_seconds();
    Some(u64::try_from(left).unwrap_or(0))
}

/// The path of the call with this id (`FindCallBackendApiFromId`) : the first one, looking through lists and
/// groups in their order.
fn find(node: &Bson, id: &str, path: &mut Vec<Step>) -> bool {
    match node {
        Bson::Array(items) => items.iter().enumerate().any(|(index, item)| {
            path.push(Step::At(index));
            let found = find(item, id, path);
            if !found {
                path.pop();
            }
            found
        }),
        Bson::Document(call) if call.get("url").is_some_and(is_truthy) => {
            call.get("id").map(to_text).as_deref() == Some(id)
        }
        Bson::Document(group) if group.get("type").is_some_and(is_truthy) => {
            path.push(Step::Data);
            let found = group.get("data").is_some_and(|data| find(data, id, path));
            if !found {
                path.pop();
            }
            found
        }
        _ => false,
    }
}

/// Hands values from one call to another (`setDataByPreOrPostProcess`) : `from` is `<id>.<part>.<path>` (the
/// part is `output`, `body`, ...), `to` is `<id>.<path>`.
fn hand_on(root: &mut Bson, steps: Option<&Bson>) {
    let Some(Bson::Array(steps)) = steps else { return };
    for step in steps.iter().filter_map(Bson::as_document) {
        let (Ok(from), Ok(to)) = (step.get_str("from"), step.get_str("to")) else { continue };
        if from.is_empty() || to.is_empty() {
            continue;
        }
        let from: Vec<&str> = from.split('.').collect();
        let to: Vec<&str> = to.split('.').collect();
        if from[0].is_empty() || to[0].is_empty() {
            continue;
        }
        let (mut source, mut target) = (Vec::new(), Vec::new());
        if !find(root, from[0], &mut source) || !find(root, to[0], &mut target) {
            continue;
        }
        let part = at(root, &source).and_then(Bson::as_document).and_then(|call| call.get(*from.get(1).unwrap_or(&"")));
        let Some(part) = part.filter(|part| !matches!(part, Bson::Undefined)) else { continue };
        let value =
            get(part, &from[2.min(from.len())..].join(".")).filter(|value| !matches!(value, Bson::Undefined)).cloned();
        let Some(value) = value else { continue };
        if let Some(call) = at_mut(root, &target) {
            let keys: Vec<String> = to[1..].iter().map(|key| (*key).to_owned()).collect();
            set(call, &keys, &value);
        }
    }
}

/// Sets a value in an object (`SetValueInObject`) : objects on the way are made, and in a list every item gets
/// the value. A key on the way is a path of lodash (`items[0]` is the first item of `items`) ; the last key is
/// the name of a field as it is.
pub(crate) fn set(holder: &mut Bson, keys: &[String], value: &Bson) {
    let Some((key, rest)) = keys.split_first() else { return };
    if (key.is_empty() && rest.is_empty()) || matches!(value, Bson::Undefined) {
        return;
    }
    if rest.is_empty() {
        match holder {
            Bson::Array(items) => {
                for item in items {
                    set(item, keys, value);
                }
            }
            Bson::Document(object) => {
                object.insert(key.clone(), value.clone());
            }
            _ => {}
        }
        return;
    }
    if !matches!(holder, Bson::Document(_) | Bson::Array(_)) {
        return;
    }
    let steps = lodash_steps(key);
    // What is on the way and is no object is replaced by one (`_.set`).
    if !matches!(step_into(holder, &steps), Some(Bson::Document(_) | Bson::Array(_))) {
        put_at(holder, &steps, Bson::Document(Document::new()));
    }
    match step_into_mut(holder, &steps) {
        Some(Bson::Array(items)) => {
            for item in items {
                set(item, rest, value);
            }
        }
        Some(below) => set(below, rest, value),
        None => {}
    }
}

/// The steps of a key as lodash reads it (`_.toPath`) : `items[0]` is `items`, `0` ; `["a b"]` is `a b`.
fn lodash_steps(key: &str) -> Vec<String> {
    let mut steps = Vec::new();
    let mut name = String::new();
    let mut letters = key.chars().peekable();
    while let Some(letter) = letters.next() {
        if letter != '[' {
            name.push(letter);
            continue;
        }
        if !name.is_empty() {
            steps.push(std::mem::take(&mut name));
        }
        let mut inside = String::new();
        match letters.peek().copied() {
            Some(quote @ ('"' | '\'')) => {
                letters.next();
                for letter in letters.by_ref() {
                    if letter == quote {
                        break;
                    }
                    inside.push(letter);
                }
                // To the closing bracket.
                for letter in letters.by_ref() {
                    if letter == ']' {
                        break;
                    }
                }
            }
            _ => {
                for letter in letters.by_ref() {
                    if letter == ']' {
                        break;
                    }
                    inside.push(letter);
                }
            }
        }
        steps.push(inside);
    }
    if !name.is_empty() || steps.is_empty() {
        steps.push(name);
    }
    steps
}

/// An index of a list, as JavaScript takes a key for one.
fn index_of(step: &str) -> Option<usize> {
    (!step.is_empty() && step.chars().all(|letter| letter.is_ascii_digit()) && (step == "0" || !step.starts_with('0')))
        .then(|| step.parse().ok())
        .flatten()
}

/// `_.get(holder, steps)`
fn step_into<'a>(holder: &'a Bson, steps: &[String]) -> Option<&'a Bson> {
    steps.iter().try_fold(holder, |current, step| match current {
        Bson::Document(object) => object.get(step),
        Bson::Array(items) => index_of(step).and_then(|index| items.get(index)),
        _ => None,
    })
}

fn step_into_mut<'a>(holder: &'a mut Bson, steps: &[String]) -> Option<&'a mut Bson> {
    steps.iter().try_fold(holder, |current, step| match current {
        Bson::Document(object) => object.get_mut(step),
        Bson::Array(items) => index_of(step).and_then(|index| items.get_mut(index)),
        _ => None,
    })
}

/// `_.set(holder, steps, value)` : what is missing on the way is made, a list when the next step is an index.
fn put_at(holder: &mut Bson, steps: &[String], value: Bson) {
    let Some((step, rest)) = steps.split_first() else { return };
    let made = |next: Option<&String>| {
        if next.and_then(|next| index_of(next)).is_some() {
            Bson::Array(Vec::new())
        } else {
            Bson::Document(Document::new())
        }
    };
    let slot = match holder {
        Bson::Document(object) => {
            if rest.is_empty() {
                object.insert(step.clone(), value);
                return;
            }
            if !matches!(object.get(step), Some(Bson::Document(_) | Bson::Array(_))) {
                object.insert(step.clone(), made(rest.first()));
            }
            object.get_mut(step)
        }
        Bson::Array(items) => {
            let Some(index) = index_of(step) else { return };
            if items.len() <= index {
                items.resize(index + 1, Bson::Null);
            }
            if rest.is_empty() {
                items[index] = value;
                return;
            }
            if !matches!(items[index], Bson::Document(_) | Bson::Array(_)) {
                items[index] = made(rest.first());
            }
            items.get_mut(index)
        }
        _ => None,
    };
    if let Some(slot) = slot {
        put_at(slot, rest, value);
    }
}

#[cfg(test)]
mod tests;
