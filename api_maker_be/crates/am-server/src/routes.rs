//! What answers a request.

use std::net::SocketAddr;
use std::sync::Arc;

use bytes::Bytes;
use http::{Method, Request, Response, StatusCode};
use hyper::body::Incoming;

use am_core::consts::InstanceApi;
use am_core::consts::header;
use am_core::custom;
use am_core::instance::{self, Handled};
use am_core::system::{self, SystemApi};

use crate::AppState;
use crate::api;
use crate::body::Body;
use crate::cors;
use crate::envelope::{ResponseError, error_response, json_bytes_response};
use crate::intake::Whole;

const PONG: Bytes = Bytes::from_static(br#"{"ping":"pong"}"#);

/// How long a request which waits for the work behind the answers waits for the agent of a sandbox.
const SETTLE_PATIENCE: std::time::Duration = std::time::Duration::from_secs(10);

/// The body of a request : as it arrives on the connection, or read already (a request which came inside the
/// encrypted channel of the admin panel, [`crate::secure`]).
#[derive(Debug)]
pub enum Inbound {
    /// The body as it arrives.
    Incoming(Incoming),
    /// The body, read.
    Read(Bytes),
}

/// The mark of a request which came inside the encrypted channel of the admin panel : what the panel sends in it is
/// plain ([`am_core::request::ApiRequest::secure`]). Only the server sets it, a caller can not.
#[derive(Debug, Clone, Copy)]
pub struct Secured;

/// The mark of an answer which carries headers of CORS of its own, not the ones every API carries (`server.rs`) : the
/// pages of an SSR website.
#[derive(Debug, Clone, Copy)]
pub struct WebsiteAnswer;

/// What the connection of a request is : known once per connection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Came {
    /// The request came over TLS : the connection is TLS, or a proxy in front says so.
    pub tls: bool,
    /// One address (one domain, HTTPS on the address of the server) : the admin panel's files answer what no route
    /// takes.
    pub one_address: bool,
}

/// Answers one request. Never fails : whatever goes wrong becomes an answer.
pub async fn route(state: Arc<AppState>, request: Request<Inbound>, remote: SocketAddr, came: Came) -> Response<Body> {
    // The pages of the SSR websites : every method, `OPTIONS` too, is theirs.
    if let Some(address) = am_core::ssr::route(request.uri().path()) {
        let site = Site { account: address.account.to_owned(), name: address.site.to_owned() };
        let tail = address.tail.to_owned();
        return website(&state, request, remote, site, tail, came.tls).await;
    }
    if request.method() == Method::OPTIONS {
        // The Supabase-compatible endpoints answer their own, as Supabase's gateway does.
        if crate::supabase::is_for(&state, request.uri().path()) {
            return Box::pin(crate::supabase::serve(&state, request, remote, came.tls)).await;
        }
        return cors::preflight(request.headers());
    }

    let path = without_trailing_slash(request.uri().path());
    let reads = matches!(*request.method(), Method::GET | Method::HEAD);
    if reads && path == "/ping" {
        return json_bytes_response(StatusCode::OK, PONG);
    }
    // The Supabase-compatible endpoints of the project this server runs (`am__project`).
    if crate::supabase::is_for(&state, request.uri().path()) {
        return Box::pin(crate::supabase::serve(&state, request, remote, came.tls)).await;
    }

    // A caller which wants to see what earlier requests left behind waits until that is written.
    if request.headers().contains_key(header::WAIT_BACKGROUND_TASKS) {
        Box::pin(async {
            // What the agents of the sandboxes left behind the requests they answered is theirs to finish.
            state.core.sandboxes.settle(SETTLE_PATIENCE).await;
            state.core.background.wait_for_all().await;
            state.core.logs.write_all(&state.core).await;
            // What code printed after its request was answered waits a moment to be written : it is written now.
            state.core.console.flush_all(&state.core).await;
        })
        .await;
    }

    if let Some(found) = api::instance_route(request.method(), request.uri().path()) {
        return api_call(&state, request, remote, Found::Table(found.api), found.params).await;
    }
    if let Some((found, params)) = api::system_route(request.method(), request.uri().path()) {
        return api_call(&state, request, remote, Found::System(found), params).await;
    }
    if let Some(params) = api::custom_route(request.method(), request.uri().path()) {
        return api_call(&state, request, remote, Found::Custom, params).await;
    }

    // The API of API Maker Launchpad.
    if let Some((found, params)) = am_core::local_run::Route::of(request.method().as_str(), path) {
        return api_call(&state, request, remote, Found::LocalRun(found), params).await;
    }
    // The routes of the models of the admin panel which are served here.
    if let Some((found, params)) = am_core::sites::route(request.method().as_str(), path) {
        return api_call(&state, request, remote, Found::Sites(found), params).await;
    }
    // The routes of pages of the admin panel which are no routes of a model.
    if let Some((found, params)) = am_core::sites::panel_route(request.method().as_str(), path) {
        return api_call(&state, request, remote, Found::Panel(found), params).await;
    }

    // The page of the process and the files of the public folder of the installation.
    if reads {
        let path_and_query = request.uri().path_and_query().map_or_else(|| request.uri().path(), |all| all.as_str());
        if let Some(response) = crate::public::serve(&state, request.method(), path_and_query, request.headers()).await
        {
            return response;
        }
    }

    not_found(request.method())
}

/// The API a request is for.
#[derive(Debug, Clone, Copy)]
enum Found {
    /// An API of a table.
    Table(InstanceApi),
    /// A system API.
    System(SystemApi),
    /// A custom API of an account.
    Custom,
    /// A route of a model of the admin panel.
    Sites(am_core::sites::Route),
    /// A route of a page of the admin panel.
    Panel(am_core::sites::Panel),
    /// A route of the API of API Maker Launchpad.
    LocalRun(am_core::local_run::Route),
}

impl Found {
    fn id(self) -> &'static str {
        match self {
            Self::Table(api) => api.id(),
            Self::System(api) => api.id(),
            Self::Custom => "CUSTOM_API",
            Self::Sites(route) => route.id(),
            Self::Panel(panel) => panel.id(),
            Self::LocalRun(route) => route.id(),
        }
    }
}

/// Answers a request for an API which is served here.
async fn api_call(
    state: &Arc<AppState>,
    request: Request<Inbound>,
    remote: SocketAddr,
    found: Found,
    params: bson::Document,
) -> Response<Body> {
    let path_and_query =
        request.uri().path_and_query().map_or_else(|| request.uri().path(), |all| all.as_str()).to_owned();
    let now = bson::DateTime::now().timestamp_millis();
    let api_id = found.id();
    // The answers of APIs are compressed as the caller takes them; the pages of the admin panel are not, but the
    // few with options of their own.
    let (encoding, threshold) = match found {
        Found::Table(_) | Found::System(_) | Found::Custom => {
            (crate::compress::wanted(request.headers()), state.settings.am.compress_threshold)
        }
        Found::Panel(panel) if panel.compresses() => (
            crate::compress::wanted_of(request.headers(), &crate::compress::ROUTE_ENCODINGS),
            crate::compress::ROUTE_THRESHOLD,
        ),
        Found::Sites(_) | Found::Panel(_) | Found::LocalRun(_) => (None, 0),
    };
    let mut api_request = api::api_request(request.method(), &path_and_query, request.headers(), params, remote, now);
    api_request.secure = request.extensions().get::<Secured>().is_some();
    // What refuses a request before its body is read (`onRequest`) : the API of API Maker Launchpad, and a page of
    // the admin panel which takes files. Such a page reads nothing of a caller it does not let through : neither
    // the body, nor a file of its form (multer is a step of the route, after the token).
    let refused = match found {
        Found::LocalRun(_) => am_core::local_run::refused(&state.core, &api_request),
        Found::Panel(panel) if panel.takes_files() => {
            Box::pin(am_core::sites::refused_caller(&state.core, &api_request, panel)).await
        }
        _ => None,
    };
    if let Some(Handled::Answer(refused)) = refused {
        return api::response_of(refused);
    }

    // The files a form of several parts left in the folder of the uploads.
    let mut uploaded: Vec<String> = Vec::new();
    // The memory of the bodies which is held for the body of this request : given back when it is answered.
    let mut _held = crate::intake::Held::default();
    if *request.method() != Method::GET {
        let (parts, body) = request.into_parts();
        let body_limit = crate::intake::body_limit(state.settings.am.body_limit);
        let said = parts
            .headers
            .get(http::header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok())
            .and_then(|length| length.trim().parse::<u64>().ok());
        if api::is_form_of_parts(&parts.headers) {
            // A form of several parts is read while it arrives, never kept whole. The files of a custom API are
            // written where its code reads them ; any other API gets no body, and what it was sent is thrown away.
            let limits = crate::upload::Limits {
                size: crate::intake::upload_limit(state.settings.am.upload_limit),
                files: crate::intake::upload_files(state.settings.am.upload_max_files),
                fields: body_limit,
            };
            let takes_files =
                matches!(found, Found::Custom) || matches!(found, Found::Panel(panel) if panel.takes_files());
            let read = match body {
                // A form which says it is longer than a form may be is refused before a byte of it is read.
                Inbound::Incoming(_) if said.is_some_and(|said| said > limits.size) => {
                    return too_large(api_id, &path_and_query, "uploadLimit");
                }
                Inbound::Incoming(body) if takes_files => {
                    let kind = content_type_of(&parts.headers);
                    let folder = am_core::files::folder_of(&state.settings.app_root);
                    crate::upload::read(kind, state.intake.pieces(body), &folder, limits).await.map(Some)
                }
                Inbound::Incoming(body) => match state.intake.discard(body, limits.size).await {
                    Ok(true) => Ok(None),
                    Ok(false) => Err(crate::upload::Refused::TooLarge),
                    Err(crate::intake::Gone::TooSlow) => Err(crate::upload::Refused::TooSlow),
                    Err(crate::intake::Gone::Failed(error)) => {
                        tracing::debug!(%error, "the body of a request could not be read");
                        return could_not_be_read();
                    }
                },
                // A request which came inside the encrypted channel : its form is in memory already.
                Inbound::Read(bytes) if bytes.len() as u64 > limits.size => Err(crate::upload::Refused::TooLarge),
                Inbound::Read(bytes) if takes_files => {
                    let kind = content_type_of(&parts.headers);
                    let folder = am_core::files::folder_of(&state.settings.app_root);
                    crate::upload::read_bytes(kind, bytes, &folder, limits).await.map(Some)
                }
                Inbound::Read(_) => Ok(None),
            };
            match read {
                Ok(Some(read)) => {
                    uploaded = crate::upload::paths_of(&read.files);
                    api_request.body = bson::Bson::Document(read.body);
                    api_request.files = Some(read.files);
                }
                Ok(None) => api_request.body = bson::Bson::Undefined,
                Err(crate::upload::Refused::TooLarge) => return too_large(api_id, &path_and_query, "uploadLimit"),
                Err(crate::upload::Refused::TooSlow) => return too_slow(api_id, &path_and_query),
                Err(refused) => {
                    let (status, envelope) = refused.envelope();
                    return refused_here(status, &envelope);
                }
            }
        } else {
            // Any other body is kept in memory while its request is answered : one longer than `bodyLimit` is
            // refused, before it is read when it says its length, else at the byte which is one too many.
            let bytes = match body {
                Inbound::Read(bytes) if bytes.len() > body_limit => {
                    return too_large(api_id, &path_and_query, "bodyLimit");
                }
                // Its memory is held by the request of the encrypted channel it came in.
                Inbound::Read(bytes) => bytes,
                Inbound::Incoming(body) => match state.intake.read_whole(body, said, body_limit).await {
                    Whole::Read(bytes, held) => {
                        _held = held;
                        bytes
                    }
                    Whole::TooLong => return too_large(api_id, &path_and_query, "bodyLimit"),
                    Whole::TooSlow => return too_slow(api_id, &path_and_query),
                    Whole::Busy => return busy(api_id, &path_and_query),
                    Whole::Failed(error) => {
                        tracing::debug!(%error, "the body of a request could not be read");
                        return could_not_be_read();
                    }
                },
            };
            match api::read_body(&parts.method, &parts.headers, &bytes) {
                api::ReadBody::Body(body) => api_request.body = body,
                api::ReadBody::Refused(status, envelope) => return refused_here(status, &envelope),
                // A form is read above.
                api::ReadBody::Multipart => api_request.body = bson::Bson::Undefined,
            }
            // A custom API may ask for its body as it came (`keepRawBody`) : the same bytes, let go when it does not. A
            // deployment hook checks the signature a Git host made of them.
            let keeps =
                matches!(found, Found::Custom) || matches!(found, Found::Panel(panel) if panel.keeps_raw_body());
            if keeps && !bytes.is_empty() {
                api_request.internals.raw_body = Some(bytes);
            }
        }
    }

    // The API runs as a task of its own : a caller who goes away does not stop it half way. What it began
    // (a row it locked, statements it sent, what it noted about the request) is brought to its end.
    let handled = start(Arc::clone(&state.core), found, api_request).await;
    // A page of the admin panel read what it takes of its form : what is left of it goes with the answer.
    if matches!(found, Found::Panel(_)) {
        remove(&uploaded).await;
    }
    let handled = match handled {
        Ok(handled) => handled,
        Err(error) => {
            tracing::error!(%error, api = api_id, "the handler of a request did not finish");
            return error_response(&[ResponseError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error.")]);
        }
    };
    let response = match handled {
        Handled::Answer(answer) => compressed(api::response_of(answer), encoding, threshold).await,
        // Rows sent while they are read go out as they are.
        Handled::Stream(streamed) => api::streamed_response_of(streamed),
        Handled::File(sending) => compressed(api::file_response_of(*sending), encoding, threshold).await,
        Handled::NotDone(what) => {
            // Nothing was changed for the request, and nothing reads the files of its form : they go, and the
            // caller is told what is missing. It is no request for an API which is not there.
            remove(&uploaded).await;
            tracing::warn!(api = api_id, path = %path_and_query, what, "a request needs what this server does not do");
            return not_done(what);
        }
    };
    // Which request was answered how shows with `AM_LOG=am_server=debug`.
    tracing::debug!(api = api_id, path = %path_and_query, status = response.status().as_u16(), "a request is answered");
    response
}

/// The website of an address : the path of its account and its name.
struct Site {
    account: String,
    name: String,
}

/// Answers a request for a page of an SSR website (`am_core::ssr`) : its body read as the APIs read theirs (a form of
/// several parts writes its files to the folder of the uploads), the page rendered as a task of its own, its answer
/// compressed when it is a text.
async fn website(
    state: &Arc<AppState>,
    request: Request<Inbound>,
    remote: SocketAddr,
    site: Site,
    tail: String,
    tls: bool,
) -> Response<Body> {
    let method = request.method().as_str().to_owned();
    let query = request.uri().query().unwrap_or_default().to_owned();
    let headers: Vec<(String, String)> = request
        .headers()
        .iter()
        .filter_map(|(name, value)| value.to_str().ok().map(|value| (name.as_str().to_owned(), value.to_owned())))
        .collect();
    let encoding = crate::compress::wanted(request.headers());
    let mut body = bson::Bson::Undefined;
    let mut files = None;
    let mut uploaded = Vec::new();
    let mut _held = crate::intake::Held::default();
    if !matches!(*request.method(), Method::GET | Method::HEAD | Method::OPTIONS) {
        let (parts, inbound) = request.into_parts();
        let body_limit = crate::intake::body_limit(state.settings.am.body_limit);
        let said = parts
            .headers
            .get(http::header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok())
            .and_then(|length| length.trim().parse::<u64>().ok());
        if api::is_form_of_parts(&parts.headers) {
            let limits = crate::upload::Limits {
                size: crate::intake::upload_limit(state.settings.am.upload_limit),
                files: crate::intake::upload_files(state.settings.am.upload_max_files),
                fields: body_limit,
            };
            if said.is_some_and(|said| said > limits.size) {
                return too_large("SSR", &tail, "uploadLimit");
            }
            let kind = content_type_of(&parts.headers).to_owned();
            let folder = am_core::files::folder_of(&state.settings.app_root);
            let read = match inbound {
                Inbound::Incoming(incoming) => {
                    crate::upload::read(&kind, state.intake.pieces(incoming), &folder, limits).await
                }
                Inbound::Read(bytes) => crate::upload::read_bytes(&kind, bytes, &folder, limits).await,
            };
            match read {
                Ok(read) => {
                    uploaded = crate::upload::paths_of(&read.files);
                    body = bson::Bson::Document(read.body);
                    files = Some(read.files);
                }
                Err(crate::upload::Refused::TooLarge) => return too_large("SSR", &tail, "uploadLimit"),
                Err(crate::upload::Refused::TooSlow) => return too_slow("SSR", &tail),
                Err(refused) => {
                    let (status, envelope) = refused.envelope();
                    return refused_here(status, &envelope);
                }
            }
        } else {
            let bytes = match inbound {
                Inbound::Read(bytes) if bytes.len() > body_limit => return too_large("SSR", &tail, "bodyLimit"),
                Inbound::Read(bytes) => bytes,
                Inbound::Incoming(incoming) => match state.intake.read_whole(incoming, said, body_limit).await {
                    Whole::Read(bytes, held) => {
                        _held = held;
                        bytes
                    }
                    Whole::TooLong => return too_large("SSR", &tail, "bodyLimit"),
                    Whole::TooSlow => return too_slow("SSR", &tail),
                    Whole::Busy => return busy("SSR", &tail),
                    Whole::Failed(error) => {
                        tracing::debug!(%error, "the body of a request could not be read");
                        return could_not_be_read();
                    }
                },
            };
            match api::read_body(&parts.method, &parts.headers, &bytes) {
                api::ReadBody::Body(read) => body = read,
                api::ReadBody::Refused(status, envelope) => return refused_here(status, &envelope),
                api::ReadBody::Multipart => {}
            }
        }
    }
    let asked = am_core::ssr::Request {
        method,
        account: site.account,
        site: site.name,
        path: tail,
        query,
        headers,
        body,
        files,
        ip: remote.ip().to_string(),
        tls,
    };
    let core = Arc::clone(&state.core);
    // The page renders as a task of its own : a visitor who goes away does not stop what it writes.
    let answered = tokio::spawn(async move { am_core::ssr::serve(&core, asked).await }).await;
    let answer = match answered {
        Ok(answer) => answer,
        Err(error) => {
            tracing::error!(%error, "the render of a page did not finish");
            remove(&uploaded).await;
            return error_response(&[ResponseError::new(StatusCode::INTERNAL_SERVER_ERROR, "Internal server error.")]);
        }
    };
    let mut response = Response::new(Body::full(answer.body.to_vec()));
    *response.status_mut() = StatusCode::from_u16(answer.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    for (name, value) in answer.headers {
        if let (Ok(name), Ok(value)) =
            (http::HeaderName::from_bytes(name.as_bytes()), http::HeaderValue::from_str(&value))
        {
            response.headers_mut().append(name, value);
        }
    }
    response.extensions_mut().insert(WebsiteAnswer);
    match encoding {
        Some(encoding) if answer.compressible => {
            Box::pin(crate::compress::apply(response, encoding, state.settings.am.compress_threshold)).await
        }
        _ => response,
    }
}

/// What a request says its body is (`content-type`), as it wrote it.
fn content_type_of(headers: &http::HeaderMap) -> &str {
    headers.get(http::header::CONTENT_TYPE).and_then(|value| value.to_str().ok()).unwrap_or_default()
}

/// The answer to a request whose body is longer than the setting `limit` allows (`bodyLimit`, or `uploadLimit` for a
/// form of several parts) : nothing of it was kept, and the connection ends with the answer.
fn too_large(api_id: &str, path_and_query: &str, limit: &'static str) -> Response<Body> {
    tracing::warn!(api = api_id, path = %path_and_query, "a request is refused : its body is longer than '{limit}'");
    let (status, envelope) = api::body_too_large();
    let mut response = refused_here(status, &envelope);
    response.headers_mut().insert(http::header::CONNECTION, http::HeaderValue::from_static("close"));
    response
}

/// The answer to a request whose body did not arrive in the time a body has : `408` and nothing else, and the
/// connection ends with it, as Node.js answers a request which passes its `requestTimeout`.
fn too_slow(api_id: &str, path_and_query: &str) -> Response<Body> {
    tracing::warn!(
        api = api_id, path = %path_and_query,
        "a request is given up : its body did not arrive in {} seconds", crate::intake::REQUEST_TIMEOUT.as_secs()
    );
    let mut response = Response::new(Body::Empty);
    *response.status_mut() = StatusCode::REQUEST_TIMEOUT;
    response.headers_mut().insert(http::header::CONNECTION, http::HeaderValue::from_static("close"));
    response
}

/// The answer to a request whose body found no memory : the bodies of other requests hold all the bodies may take
/// together (`bodyMemoryLimit`), for longer than a body waits. Nothing of it was read : it can be sent again.
fn busy(api_id: &str, path_and_query: &str) -> Response<Body> {
    tracing::warn!(
        api = api_id, path = %path_and_query,
        "a request is refused : the bodies of other requests hold the memory of the bodies ('bodyMemoryLimit')"
    );
    let mut response = error_response(&[ResponseError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "The server is busy with the bodies of other requests. Send the request again in a moment.",
    )]);
    response.headers_mut().insert(http::header::RETRY_AFTER, http::HeaderValue::from_static("5"));
    response.headers_mut().insert(http::header::CONNECTION, http::HeaderValue::from_static("close"));
    response
}

/// The answer to a request whose connection gave its body up half way.
fn could_not_be_read() -> Response<Body> {
    error_response(&[ResponseError::new(StatusCode::BAD_REQUEST, "The request body could not be read.")])
}

/// Removes files a form left in the folder of the uploads.
async fn remove(uploaded: &[String]) {
    for path in uploaded {
        let _ = tokio::fs::remove_file(path).await;
    }
}

/// The answer of a request refused before its API ran (a body fastify does not read, files multer refuses).
fn refused_here(status: u16, envelope: &bson::Document) -> Response<Body> {
    let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    json_bytes_response(status, am_value::json::document_to_string(envelope))
}

/// Starts the API of a request as a task of its own. A plain function : the future of the API is built here and
/// moved to the task, never kept in the future of the request, which stays small.
///
/// The future of an API is some thousands of bytes. It stands on the heap by itself, and the task holds where it is :
/// tokio moves what a task holds when it starts it and when it takes what it gave, each time as many bytes as the
/// future is long.
fn start(
    core: Arc<am_core::app::App>,
    found: Found,
    api_request: am_core::request::ApiRequest,
) -> tokio::task::JoinHandle<Handled> {
    let api: futures_util::future::BoxFuture<'static, Handled> = match found {
        Found::Table(api) => Box::pin(async move { instance::handle(&core, api_request, api).await }),
        Found::System(api) => Box::pin(async move { system::handle(&core, api_request, api).await }),
        Found::Custom => Box::pin(async move { custom::handle(&core, api_request).await }),
        Found::Sites(route) => Box::pin(async move { am_core::sites::handle(&core, api_request, route).await }),
        // The pages of the panel make a future of more than 16 KB : boxed where it is made.
        Found::Panel(panel) => {
            Box::pin(async move { Box::pin(am_core::sites::panel(&core, api_request, panel)).await })
        }
        Found::LocalRun(route) => Box::pin(async move { am_core::local_run::handle(&core, api_request, route).await }),
    };
    tokio::spawn(api)
}

/// The answer, compressed when the caller takes an encoding.
async fn compressed(
    response: Response<Body>,
    encoding: Option<crate::compress::Encoding>,
    threshold: u64,
) -> Response<Body> {
    match encoding {
        Some(encoding) => Box::pin(crate::compress::apply(response, encoding, threshold)).await,
        None => response,
    }
}

/// The answer to a URL whose path has an escape which is no UTF-8 (`%E0%A4`, `%zz`) : the router of fastify
/// (`find-my-way`, `safeDecodeURI`) refuses it before anything else runs, with the whole URL in its message.
#[must_use]
pub fn bad_url(uri: &http::Uri) -> Option<Response<Body>> {
    let target = uri.path_and_query().map_or_else(|| uri.path(), |all| all.as_str());
    let path = target.split(['?', '#']).next().unwrap_or_default();
    if !path.contains('%') || crate::public::is_decodable(path) {
        return None;
    }
    let message = format!("'{target}' is not a valid url component");
    let body =
        serde_json::json!({ "error": "Bad Request", "code": "FST_ERR_BAD_URL", "message": message, "statusCode": 400 });
    let mut response = Response::new(Body::full(body.to_string()));
    *response.status_mut() = StatusCode::BAD_REQUEST;
    response.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
    Some(response)
}

/// The methods the HTTP parser of Node.js takes (`http.METHODS` of Node.js 22).
const METHODS_OF_NODE: [&str; 35] = [
    "ACL",
    "BIND",
    "CHECKOUT",
    "CONNECT",
    "COPY",
    "DELETE",
    "GET",
    "HEAD",
    "LINK",
    "LOCK",
    "M-SEARCH",
    "MERGE",
    "MKACTIVITY",
    "MKCALENDAR",
    "MKCOL",
    "MOVE",
    "NOTIFY",
    "OPTIONS",
    "PATCH",
    "POST",
    "PROPFIND",
    "PROPPATCH",
    "PURGE",
    "PUT",
    "QUERY",
    "REBIND",
    "REPORT",
    "SEARCH",
    "SOURCE",
    "SUBSCRIBE",
    "TRACE",
    "UNBIND",
    "UNLINK",
    "UNLOCK",
    "UNSUBSCRIBE",
];

/// The answer to a request whose method the HTTP parser of Node.js does not know (`SELECT /api/...`) : such a
/// request never reaches fastify, whose handler of client errors answers it and closes the connection.
#[must_use]
#[inline]
pub fn unknown_method(method: &Method) -> Option<Response<Body>> {
    // The methods of every request : known at once, without the list and its comparisons of texts.
    if *method == Method::GET
        || *method == Method::POST
        || *method == Method::PUT
        || *method == Method::DELETE
        || *method == Method::PATCH
        || *method == Method::OPTIONS
        || *method == Method::HEAD
    {
        return None;
    }
    refused_method(method)
}

/// [`unknown_method`] for a method of another name : found in the list of Node.js, else refused.
#[cold]
#[inline(never)]
fn refused_method(method: &Method) -> Option<Response<Body>> {
    if METHODS_OF_NODE.contains(&method.as_str()) {
        return None;
    }
    let mut response =
        Response::new(Body::full(r#"{"error":"Bad Request","message":"Client Error","statusCode":400}"#));
    *response.status_mut() = StatusCode::BAD_REQUEST;
    response.headers_mut().insert(http::header::CONTENT_TYPE, http::HeaderValue::from_static("application/json"));
    response.headers_mut().insert(http::header::CONNECTION, http::HeaderValue::from_static("close"));
    Some(response)
}

/// The answer to a request which needs what this server does not do : a 501 which names it.
#[must_use]
pub fn not_done(what: &str) -> Response<Body> {
    error_response(&[ResponseError::new(
        StatusCode::NOT_IMPLEMENTED,
        format!("This request needs what this server does not do yet : {what}."),
    )])
}

/// The answer for a URL no API is served at.
#[must_use]
pub fn not_found(method: &Method) -> Response<Body> {
    let message = if method == Method::GET { "API not found." } else { "Method not allowed." };
    error_response(&[ResponseError::new(StatusCode::NOT_FOUND, message)])
}

/// `/ping/` is `/ping`. The root stays `/`.
fn without_trailing_slash(path: &str) -> &str {
    match path.strip_suffix('/') {
        Some(stripped) if !stripped.is_empty() => stripped,
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_trailing_slash_is_ignored() {
        assert_eq!(without_trailing_slash("/ping"), "/ping");
        assert_eq!(without_trailing_slash("/ping/"), "/ping");
        assert_eq!(without_trailing_slash("/"), "/");
        assert_eq!(without_trailing_slash("/a//"), "/a/");
        assert_eq!(without_trailing_slash(""), "");
    }

    #[test]
    fn unknown_urls_say_not_found_for_get_and_not_allowed_otherwise() {
        assert_eq!(not_found(&Method::GET).status(), StatusCode::NOT_FOUND);
        assert_eq!(not_found(&Method::POST).status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn a_method_the_parser_of_node_does_not_know_is_a_client_error() {
        for known in ["GET", "POST", "PROPFIND", "M-SEARCH", "QUERY"] {
            assert!(unknown_method(&Method::from_bytes(known.as_bytes()).expect("a method")).is_none(), "{known}");
        }
        for unknown in ["SELECT", "get", "FOO"] {
            let refused = unknown_method(&Method::from_bytes(unknown.as_bytes()).expect("a method")).expect("refused");
            assert_eq!(refused.status(), StatusCode::BAD_REQUEST, "{unknown}");
            let closes = refused.headers().get(http::header::CONNECTION).and_then(|value| value.to_str().ok());
            assert_eq!(closes, Some("close"), "{unknown}");
        }
    }
}
