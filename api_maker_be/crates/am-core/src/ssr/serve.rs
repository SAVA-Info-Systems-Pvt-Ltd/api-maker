//! A request for a website, from its address to its answer.
//!
//! 1. The website of the address (`/ssr/<apiPath>/<name>/...` : the path of its account, as the APIs of the account
//!    have it, then its name), built for its version.
//! 2. Its base path : `/ssr/<apiPath>/<name>`, or nothing for a request of one of its domains, or which a reverse proxy
//!    says it shows at the root of an address of its own ([`Shown`]).
//! 3. What answers before any code : the preview of the panel, the redirects of the settings, the maintenance, the
//!    files of `public/`, `/robots.txt` and `/sitemap.xml`.
//!
//! The preview (a person of the panel, with the pass of the website : [`Preview`]) shows a website which is off
//! too, says what fails, and loads itself again once the website changes : its pages carry a script which asks
//! `/_am/live` whether the version of the website moved ([`live_reload_script`]). Only a tab which is seen asks, so
//! that the tabs a person leaves open keep no connection to the server ; the tabs of one browser tell each other
//! what one of them learnt. Visitors get neither the script nor `/_am/live`.
//! 4. The route of the path, the visitor of the session, who may open the route ([`super::config::Access`] of its
//!    layouts and of itself), the CSRF token of a form, the kept answer.
//! 5. The render ([`am_ssr::Pool`]), then its answer : the markers written, the head of the page, the CSP, the
//!    cookies, how long it is kept.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bson::{Bson, Document};
use serde_json::{Map, Value, json};

use super::build::Build;
use super::cache::{self, Found, Kept, Making};
use super::config::{Access, Decision, Scope, Who};
use super::host::{Host, Inner, SessionChange, Visitor};
use super::session::{self, Place, Preview, Session};
use crate::app::{App, collection};

/// A request for a page of a website, as the HTTP server hands it over.
#[derive(Debug, Clone, Default)]
pub struct Request {
    /// `GET`, `POST`... in capitals.
    pub method: String,
    /// The path of the account of the website (`apiPath`).
    pub account: String,
    /// The name of the website.
    pub site: String,
    /// The path after `/ssr/<apiPath>/<website>`, as it was sent (`/products/42`) ; empty for the root.
    pub path: String,
    /// The query, without its `?`.
    pub query: String,
    /// The headers, their names in small letters.
    pub headers: Vec<(String, String)>,
    /// The body, read : a form, JSON, a text, or `undefined`.
    pub body: Bson,
    /// The files of a form of several parts, written to the folder of the uploads.
    pub files: Option<Document>,
    /// The address of the caller.
    pub ip: String,
    /// The request came over TLS (a proxy says so).
    pub tls: bool,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
    }
}

/// The answer to a request for a website.
#[derive(Debug, Clone)]
pub struct Response {
    /// Its status.
    pub status: u16,
    /// Its headers, `set-cookie` as often as there are cookies.
    pub headers: Vec<(String, String)>,
    /// Its body.
    pub body: bytes::Bytes,
    /// Its body may be compressed : a text.
    pub compressible: bool,
}

impl Response {
    fn new(status: u16, kind: &str, body: impl Into<bytes::Bytes>) -> Self {
        Self {
            status,
            headers: vec![("content-type".to_owned(), kind.to_owned())],
            body: body.into(),
            compressible: true,
        }
    }

    fn plain(status: u16, text: &str) -> Self {
        let mut response = Self::new(status, "text/plain; charset=utf-8", text.to_owned());
        response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
        response.headers.push(("x-content-type-options".to_owned(), "nosniff".to_owned()));
        response
    }

    fn redirect(status: u16, location: &str) -> Self {
        let mut response = Self::new(status, "text/plain; charset=utf-8", String::new());
        response.headers.push(("location".to_owned(), location.to_owned()));
        response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
        response
    }
}

/// The header by which a reverse proxy says that it shows the website at the root of an address of its own : the host
/// the visitor asked for, with its port when the proxy can tell it (`shop.example.com`, `203.0.113.7:8090`).
const SHOWN_HOST: &str = "x-am-ssr-host";
/// The scheme the visitor used, next to [`SHOWN_HOST`] : `http` or `https`.
const SHOWN_PROTO: &str = "x-am-ssr-proto";
/// The port the visitor used, for a proxy whose host has none (Pingap).
const SHOWN_PORT: &str = "x-am-ssr-port";

/// The address a reverse proxy shows a website at, whatever `site.config.ts` lists : the visitor reads it as a website
/// of its own, whose addresses have no `/ssr/<apiPath>/<name>`.
///
/// These are headers and not `x-forwarded-*` because they pass through another reverse proxy on the way (the gateway
/// of an installation writes those again for itself). A visitor who sends them by hand only changes what is written
/// in the answer to that request, which is kept apart in the cache ([`cache::key_of`] gets the origin).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Shown {
    /// The host, with its port unless it is the one of its scheme.
    host: String,
    tls: bool,
}

impl Shown {
    fn of(request: &Request) -> Option<Self> {
        let said = request.header(SHOWN_HOST)?.trim().to_ascii_lowercase();
        let (name, port) = host_and_port(&said)?;
        let tls = request.header(SHOWN_PROTO).map_or(request.tls, |proto| proto.trim().eq_ignore_ascii_case("https"));
        let port = port.or_else(|| request.header(SHOWN_PORT).and_then(|port| port.trim().parse::<u16>().ok()));
        let host = match port {
            Some(port) if port != 0 && port != if tls { 443 } else { 80 } => format!("{name}:{port}"),
            _ => name.to_owned(),
        };
        Some(Self { host, tls })
    }

    fn origin(&self) -> String {
        format!("{}://{}", if self.tls { "https" } else { "http" }, self.host)
    }
}

/// A host as a browser writes it, cut in its name and its port : a name, an IPv4 address or `[an IPv6 address]`, then
/// perhaps `:port`. Anything else is none : what is read here goes into the pages.
fn host_and_port(host: &str) -> Option<(&str, Option<u16>)> {
    if host.is_empty() || host.len() > 255 {
        return None;
    }
    let (name, port) = if host.starts_with('[') {
        let end = host.find(']')?;
        let (name, rest) = host.split_at(end + 1);
        let inside = &name[1..name.len() - 1];
        if inside.is_empty() || !inside.bytes().all(|byte| byte.is_ascii_hexdigit() || byte == b':' || byte == b'.') {
            return None;
        }
        (name, if rest.is_empty() { None } else { Some(rest.strip_prefix(':')?) })
    } else {
        let (name, port) = host.split_once(':').map_or((host, None), |(name, port)| (name, Some(port)));
        if name.is_empty()
            || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
        {
            return None;
        }
        (name, port)
    };
    match port {
        None => Some((name, None)),
        Some(port) => Some((name, Some(port.parse::<u16>().ok().filter(|port| *port != 0)?))),
    }
}

/// An address of a website : `/ssr/<apiPath>/<name><path>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Address<'a> {
    /// The path of the account (`apiPath`), as the APIs of the account have it.
    pub account: &'a str,
    /// The name of the website in the account.
    pub site: &'a str,
    /// The rest of the path, as it was sent : `/products/42`, `/` or nothing.
    pub tail: &'a str,
}

/// The account, the website and the rest of the path of an address of `/ssr/` : `/ssr/acme/shop/products` is the
/// website `shop` of the account of the path `acme`, at `/products`.
#[must_use]
pub fn route(path: &str) -> Option<Address<'_>> {
    let rest = path.strip_prefix("/ssr/")?;
    let (account, rest) = rest.split_once('/')?;
    let (site, tail) = rest.find('/').map_or((rest, ""), |at| (&rest[..at], &rest[at..]));
    (!account.is_empty() && crate::app::is_account_path(account) && super::store::is_name(site)).then_some(Address {
        account,
        site,
        tail,
    })
}

/// Answers a request for a website. Never fails : what goes wrong is an answer.
pub async fn serve(app: &Arc<App>, mut request: Request) -> Response {
    let shown = Shown::of(&request);
    if let Some(shown) = &shown {
        request.tls = shown.tls;
    }
    // The path of the account as the APIs read it (`decodeURIComponent`) ; the base path keeps it as it was sent.
    let account = percent_encoding::percent_decode_str(&request.account).decode_utf8_lossy();
    let website = match super::store::website_at(app, &account, &request.site).await {
        // A website which is off answers 404 to everyone, and its preview still shows it.
        Ok(Some(website)) if website.get_bool("active").unwrap_or(true) || previews(app, &request, &website) => website,
        Ok(_) => return Response::plain(404, &format!("No website is named '{}'.", request.site)),
        Err(thrown) => {
            tracing::warn!(error = %crate::system::indexes::said(&thrown), "the website of a request could not be read");
            return Response::plain(503, "The website can not be read right now.");
        }
    };
    let build = match app.ssr.build(app, &website).await {
        Ok(build) => build,
        Err(thrown) => {
            tracing::warn!(error = %crate::system::indexes::said(&thrown), site = %request.site, "a website could not be built");
            return Response::plain(503, "The website can not be read right now.");
        }
    };
    // A page hands the files of its form to an API of its account : the code of a sandbox finds them in the folder of the
    // account.
    if let Some(files) = &mut request.files {
        let own = crate::files::own_folder(&crate::files::folder_of(&app.settings.app_root), build.account);
        if let Err(error) = crate::files::hand_over(files, &own).await {
            tracing::warn!(%error, site = %request.site, "the files of a form could not be handed to a website");
            return Response::plain(500, "The files of the form could not be kept.");
        }
    }
    Serving::new(app, build, request, shown.as_ref()).answer().await
}

/// Whether a request comes with the pass of the preview of a website : the one of its cookie, or of the address the
/// panel opens.
fn previews(app: &App, request: &Request, website: &Document) -> bool {
    let (Ok(id), Ok(name)) = (website.get_object_id("_id"), website.get_str("name")) else { return false };
    let account = match website.get("user") {
        Some(Bson::ObjectId(account)) => account.to_hex(),
        _ => return false,
    };
    let cookies = session::cookies_of(request.header("cookie").unwrap_or_default());
    let place = Place { site: name.to_owned(), path: String::new(), secure: request.tls };
    let now = crate::instance::now_millis() / 1000;
    [query_value(&request.query, "__am_preview"), cookies.get(&place.preview_name()).cloned()]
        .into_iter()
        .flatten()
        .any(|sealed| {
            Preview::open(&sealed, &app.settings.am.pass_jwt, &id.to_hex(), now)
                .is_some_and(|preview| preview.account == account)
        })
}

/// One request being answered.
struct Serving<'a> {
    app: &'a Arc<App>,
    build: Arc<Build>,
    request: Request,
    /// The base path : `/ssr/<apiPath>/<name>` or nothing.
    base: String,
    /// `https://host`.
    origin: String,
    place: Place,
    cookies: BTreeMap<String, String>,
    now: i64,
    /// The answer goes to the preview of the panel.
    dev: bool,
    /// The cookies the answer sets.
    set_cookies: Vec<String>,
    /// The secret of the CSRF token of the visitor.
    csrf_secret: String,
    nonce: String,
}

impl<'a> Serving<'a> {
    fn new(app: &'a Arc<App>, build: Arc<Build>, mut request: Request, shown: Option<&Shown>) -> Self {
        let forwarded = request
            .header("x-forwarded-host")
            .map(|hosts| hosts.split(',').next().unwrap_or_default().trim().to_owned());
        let host =
            forwarded.or_else(|| request.header("host").map(str::to_owned)).unwrap_or_default().to_ascii_lowercase();
        let host_name = host
            .rsplit_once(':')
            .filter(|(_, port)| port.bytes().all(|byte| byte.is_ascii_digit()))
            .map_or(host.as_str(), |(name, _)| name);
        let on_domain = build.config.domains.iter().any(|domain| domain == host_name || *domain == host);
        let base = if on_domain || shown.is_some() {
            String::new()
        } else {
            format!("/ssr/{}/{}", request.account, build.name)
        };
        let origin =
            shown.map_or_else(|| format!("{}://{host}", if request.tls { "https" } else { "http" }), Shown::origin);
        // At the root of an address, a path which starts with two slashes would be another host in the `location` of a
        // redirect : `//evil.example`, and `/\evil.example` for a browser.
        if base.is_empty() && (request.path.starts_with("//") || request.path.starts_with("/\\")) {
            request.path = format!("/{}", request.path.trim_start_matches(['/', '\\']));
        }
        let place = Place {
            site: build.name.clone(),
            path: if base.is_empty() { "/".to_owned() } else { base.clone() },
            secure: request.tls,
        };
        let cookies = session::cookies_of(request.header("cookie").unwrap_or_default());
        let now = crate::instance::now_millis() / 1000;
        let secret = &app.settings.am.pass_jwt;
        let site_id = build.id.to_hex();
        let dev = cookies
            .get(&place.preview_name())
            .and_then(|sealed| Preview::open(sealed, secret, &site_id, now))
            .is_some_and(|preview| preview.account == build.account.to_hex());
        let csrf_secret =
            cookies.get(&place.csrf_name()).filter(|secret| secret.len() == 32).cloned().unwrap_or_default();
        Self {
            app,
            build,
            request,
            base,
            origin,
            place,
            cookies,
            now,
            dev,
            set_cookies: Vec::new(),
            csrf_secret,
            nonce: session::nonce(),
        }
    }

    fn secret(&self) -> &str {
        &self.app.settings.am.pass_jwt
    }

    fn site_id(&self) -> String {
        self.build.id.to_hex()
    }

    /// The path of the request in the website, `/` for its root.
    fn path(&self) -> String {
        if self.request.path.is_empty() { "/".to_owned() } else { self.request.path.clone() }
    }

    /// The path and the query, as a page sees them.
    fn url(&self) -> String {
        if self.request.query.is_empty() { self.path() } else { format!("{}?{}", self.path(), self.request.query) }
    }

    async fn answer(mut self) -> Response {
        let path = self.path();
        // The address the panel opens the preview with : its pass goes into a cookie.
        if let Some(sealed) = query_value(&self.request.query, "__am_preview") {
            return self.preview(&sealed);
        }
        // The preview reloads itself when the website changes : for the people of the panel only. Anybody else is
        // told so at once (a preview whose pass ended stops asking), and no page renders for it.
        if path == "/_am/live" {
            if self.dev {
                return self.live().await;
            }
            let mut response = Response::new(403, "application/json; charset=utf-8", "{\"live\":false}");
            response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
            return response;
        }
        if let Some(response) = self.old_address(&path) {
            return response;
        }
        if let Some(response) = self.trailing_slash(&path) {
            return response;
        }
        if let Some(response) = self.configured_redirect(&path) {
            return response;
        }
        let reads = matches!(self.request.method.as_str(), "GET" | "HEAD");
        if reads && let Some(file) = self.build.routes.public_file(&path).map(str::to_owned) {
            return self.asset(&file);
        }
        let found = self.build.routes.find(&path).map(|found| {
            (
                found.route.file.clone(),
                found.route.kind,
                found
                    .params
                    .iter()
                    .map(|(name, value)| (name.clone(), serde_json::to_value(value).unwrap_or(Value::Null)))
                    .collect::<Map<_, _>>(),
                found.layouts.clone(),
                found.middlewares.clone(),
                found.error_page.clone(),
            )
        });
        if found.is_none() && reads {
            if path == "/robots.txt" {
                return self.robots();
            }
            if path == "/sitemap.xml" && self.build.config.sitemap {
                return self.sitemap();
            }
        }

        // The visitor.
        let (account, secret) = match self.account().await {
            Ok(found) => found,
            Err(response) => return response,
        };
        let mut session = self
            .place
            .session_names()
            .iter()
            .find_map(|name| self.cookies.get(name))
            .and_then(|sealed| Session::open(sealed, self.secret(), &self.site_id(), self.now));
        let had_session = session.is_some();
        let mut changed = false;
        let mut visitor: Option<Visitor> = None;
        // What a page which is not open to the visitor says while nobody knows who that is : a sign-in would be asked of
        // somebody who may be signed in.
        let mut unread: Option<String> = None;
        if let Some(open) = &mut session {
            let whose = super::visitor::of_session(self.app, &self.build, &account, secret.as_ref(), open).await;
            for word in whose.gone {
                open.tokens.remove(&word);
                open.refresh.remove(&word);
                changed = true;
            }
            visitor = whose.visitor;
            if let Some(thrown) = whose.unread {
                let why = crate::system::indexes::said(&thrown);
                tracing::warn!(error = %why, "the visitor of a website could not be read");
                unread = Some(format!("The visitor could not be read : {why}"));
            }
        }
        let session = session.unwrap_or_else(|| Session {
            ends: self.now + i64::from(self.build.config.session_days) * 86_400,
            ..Session::default()
        });

        // Maintenance.
        if let Some((message, groups)) = self.build.config.maintenance.clone()
            && !self.dev
            && !visitor.as_ref().is_some_and(|visitor| visitor.groups.iter().any(|group| groups.contains(group)))
        {
            let mut response = Response::new(503, "text/html; charset=utf-8", maintenance_page(&message));
            response.headers.push(("retry-after".to_owned(), "300".to_owned()));
            response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
            return response;
        }

        // The CSRF secret of the visitor.
        if self.csrf_secret.is_empty() {
            self.csrf_secret = session::new_secret();
            let cookie = self.place.cookie(&self.place.csrf_name(), &self.csrf_secret, Some(365 * 86_400));
            self.set_cookies.push(cookie);
        }

        let mut kind = "notFound";
        let mut status_refused: Option<(u16, String)> = None;
        let mut checks = Vec::new();
        let mut cache_config = None;
        let mut libraries_choice: Option<Vec<String>> = None;
        let (file, layouts, middlewares, params, error_page) = match &found {
            Some((file, route_kind, params, layouts, middlewares, error_page)) => {
                kind = if *route_kind == am_ssr::routes::Kind::Page { "page" } else { "endpoint" };
                (Some(file.clone()), layouts.clone(), middlewares.clone(), params.clone(), error_page.clone())
            }
            None => (None, Vec::new(), Vec::new(), Map::new(), self.build.routes.root_error_page()),
        };
        if let Some(file) = &file {
            // Who may open it : what its layouts ask, and what it says (or the website by default).
            let who = Who {
                signed_in: visitor.is_some(),
                groups: visitor.as_ref().map_or(&[][..], |visitor| visitor.groups.as_slice()),
                provider: visitor.as_ref().map_or("", |visitor| visitor.provider.as_str()),
            };
            let mut decision = Decision::Allowed;
            for layout in &layouts {
                let Some(facts) = self.build.facts(layout) else { continue };
                if let Some(access) = &facts.config.access {
                    decision = worst(decision, access.decide(who));
                }
                if facts.config.checks {
                    checks.push(layout.clone());
                }
                if facts.config.cache.is_some() {
                    cache_config.clone_from(&facts.config.cache);
                }
                if facts.config.libraries.is_some() {
                    libraries_choice.clone_from(&facts.config.libraries);
                }
            }
            let facts = self.build.facts(file).cloned().unwrap_or_default();
            let own: &Access = facts.config.access.as_ref().unwrap_or(&self.build.config.default_access);
            decision = worst(decision, own.decide(who));
            if facts.config.checks {
                checks.push(file.clone());
            }
            if facts.config.cache.is_some() {
                cache_config.clone_from(&facts.config.cache);
            }
            if facts.config.libraries.is_some() {
                libraries_choice.clone_from(&facts.config.libraries);
            }
            // A file of the route which does not compile : what the compiler said, in the page of the error (the
            // preview shows it ; a visitor reads that something went wrong).
            if !self.build.pages.contains_key(file.as_str())
                && let Some(problem) = self.build.problems.iter().find(|problem| problem.file == *file)
            {
                status_refused = Some((500, format!("{} does not compile : {}", problem.file, problem.message)));
            }
            match decision {
                Decision::Allowed => {}
                _ if unread.is_some() => status_refused = unread.clone().map(|why| (503, why)),
                Decision::SignIn => {
                    let login = self.build.config.login_path.clone();
                    if kind == "page"
                        && reads
                        && let Some(login) = login.filter(|login| *login != path)
                    {
                        let next =
                            percent_encoding::utf8_percent_encode(&self.url(), percent_encoding::NON_ALPHANUMERIC)
                                .to_string();
                        return self.finish_redirect(302, &format!("{login}?next={next}"), &[], false);
                    }
                    status_refused = Some((401, "Please sign in to open this page.".to_owned()));
                }
                Decision::Forbidden => status_refused = Some((403, "This page is not open to you.".to_owned())),
            }
            // A form needs the CSRF token of its visitor.
            let unsafe_method = !matches!(self.request.method.as_str(), "GET" | "HEAD" | "OPTIONS");
            if unsafe_method && status_refused.is_none() && facts.config.csrf {
                let sent = body_text(&self.request.body, "_csrf").or_else(|| {
                    self.request
                        .header("x-csrf-token")
                        .or_else(|| self.request.header("x-xsrf-token"))
                        .map(str::to_owned)
                });
                if !session::csrf_matches(
                    self.secret(),
                    &self.site_id(),
                    &self.csrf_secret,
                    sent.as_deref().unwrap_or_default(),
                ) {
                    status_refused = Some((403, "The form expired. Reload the page, then send it again.".to_owned()));
                }
            }
        }
        if let Bson::Document(body) = &mut self.request.body {
            body.remove("_csrf");
        }

        // The kept answer.
        let scope = cache_config.as_ref().or(self.build.config.cache.as_ref()).map_or(Scope::None, |cache| cache.scope);
        // A request with messages of `ctx.flash` gets a page of its own : they are its visitor's.
        let has_flash = self.cookies.contains_key(&self.place.flash_name());
        let cacheable = reads
            && !self.dev
            && !has_flash
            && status_refused.is_none()
            && file.is_some()
            && self.app.ssr.pages_enabled();
        let cache_config = cache_config.or_else(|| self.build.config.cache.clone()).unwrap_or_default();
        let whom = match (&visitor, scope) {
            _ if !cacheable => None,
            // (The user behind a token can not be read at times. The calls of the page carry the token all the same.)
            (None, Scope::Public) if session.tokens.is_empty() => Some("anon".to_owned()),
            (Some(visitor), Scope::User) => super::visitor::whom(visitor, &session),
            _ => None,
        };
        let key = whom.map(|whom| {
            // (An endpoint which answers `HEAD` itself says something else than for a `GET`.)
            let has_own_head = self.request.method == "HEAD"
                && file.as_deref().is_some_and(|file| kind == "endpoint" && self.build.exports(file, "HEAD"));
            cache::key_of(
                &self.site_id(),
                self.build.version,
                &format!("{}{}{}", if has_own_head { "HEAD " } else { "" }, self.origin, self.base),
                &path,
                &self.request.query,
                cache_config.query.as_deref(),
                &whom,
            )
        });
        let making = match key.map(|key| self.app.ssr.pages.look_up(key, &self.site_id(), &cache_config.tags)) {
            Some(Found::Kept(kept)) => return self.answer_from_cache(&kept),
            Some(Found::Making(making)) => Some(making),
            None => None,
        };

        // The render.
        let flash_name = self.place.flash_name();
        let flash = self
            .cookies
            .get(&flash_name)
            .map(|sealed| session::open_flash(sealed, self.secret(), &self.site_id()))
            .unwrap_or_default();
        if self.cookies.contains_key(&flash_name) {
            self.set_cookies.push(self.place.cookie(&flash_name, "", Some(0)));
        }
        let not_found = self.build.routes.not_found(&path);
        let error_layouts = error_page
            .as_deref()
            .and_then(|page| page.strip_prefix(am_ssr::routes::PAGES))
            .map(|inside| self.build.routes.layouts_of(inside.rsplit_once('/').map_or("", |(folder, _)| folder)))
            .unwrap_or_default();
        let csrf_token = session::csrf_token(self.secret(), &self.site_id(), &self.csrf_secret);
        let request_json = json!({
            "kind": if status_refused.is_some() { "error" } else { kind },
            "status": status_refused.as_ref().map(|(status, _)| *status),
            "message": status_refused.as_ref().map(|(_, message)| message.clone()),
            "file": file,
            "layouts": layouts,
            "middlewares": if status_refused.is_some() { Vec::new() } else { middlewares },
            "checks": checks,
            "errorPage": error_page,
            "errorLayouts": if error_page_is_root(error_page.as_deref()) { self.build.routes.layouts_of("") } else { error_layouts },
            "notFoundPage": not_found.as_ref().map(|found| found.page.clone()),
            "notFoundLayouts": not_found.as_ref().map(|found| found.layouts.clone()).unwrap_or_default(),
            "params": params,
            "method": self.request.method,
            "path": path,
            "url": self.url(),
            "query": query_object(&self.request.query),
            "headers": self.page_headers(),
            "cookies": self.page_cookies(),
            "body": super::json_of(&self.request.body),
            "files": self.request.files.as_ref().map(|files| super::json_of(&Bson::Document(files.clone()))),
            "ip": self.request.ip,
            "user": visitor.as_ref().map(|visitor| visitor.user.clone()),
            "unread": unread,
            "base": self.base,
            "origin": self.origin,
            "locale": locale_of(self.request.header("accept-language").unwrap_or_default()),
            "csrf": csrf_token,
            "dev": self.dev,
            "flash": flash,
        })
        .to_string();
        let change = SessionChange { session, changed, ..SessionChange::default() };
        let change = Arc::new(parking_lot::Mutex::new(change));
        let host = Host(Arc::new(Inner {
            app: Arc::clone(self.app),
            build: Arc::clone(&self.build),
            account: Arc::clone(&account),
            secret: secret.clone(),
            visitor: parking_lot::Mutex::new(visitor.clone()),
            session: Arc::clone(&change),
            number: crate::request::Sender::number_of_a_run(),
        }));
        let started = Instant::now();
        let rendered =
            self.app.ssr.pool(self.app).render(Arc::clone(&self.build.site), request_json, Arc::new(host)).await;
        // A page which is made anew and fails : the one of before may still be sent, and it is better than an error.
        let before = making.as_ref().and_then(Making::before);
        let rendered = match (rendered, &before) {
            (Ok(rendered), _) => rendered,
            (Err(failure), Some(before)) => {
                self.log_error(&failure.to_string(), "");
                return self.answer_from_cache(before);
            }
            (Err(failure), None) => return self.failed(&failure),
        };
        if let Some(error) = &rendered.meta.error {
            self.log_error(&error.message, &error.stack);
        }
        // The session the render left.
        let change = change.lock();
        let signed_in_now = !change.session.tokens.is_empty();
        if change.changed {
            if change.session.tokens.is_empty() {
                if had_session {
                    for name in self.place.session_names() {
                        self.set_cookies.push(self.place.cookie(&name, "", Some(0)));
                    }
                }
            } else {
                match change.session.seal(self.secret(), &self.site_id()) {
                    Ok(sealed) => {
                        let seconds = (change.session.ends - self.now).max(60);
                        self.set_cookies.push(self.place.cookie(&self.place.session_name(), &sealed, Some(seconds)));
                    }
                    Err(said) => self.log_error(&said, ""),
                }
            }
        }
        // Somebody signed in or out while the page was made : it is for this request alone.
        let making = making.filter(|_| !change.by_page);
        if let Some(before) = before.filter(|_| making.is_some() && rendered.meta.status >= 500) {
            drop(change);
            return self.answer_from_cache(&before);
        }
        // What the browser of this visitor keeps can be what the code just dropped.
        if change.dropped_pages && (visitor.is_some() || signed_in_now) {
            let cookie = self.place.cookie(&self.place.dropped_name(), &session::new_secret(), Some(365 * 86_400));
            self.set_cookies.push(cookie);
        }
        drop(change);
        if !rendered.meta.flash.is_empty() {
            match session::seal_flash(&rendered.meta.flash, self.secret(), &self.site_id()) {
                Ok(sealed) => {
                    // The cookie which went away a moment ago comes back with the new messages.
                    self.set_cookies.retain(|cookie| !cookie.starts_with(&format!("{flash_name}=")));
                    self.set_cookies.push(self.place.cookie(&flash_name, &sealed, Some(300)));
                }
                Err(said) => self.log_error(&said, ""),
            }
        }
        for cookie in &rendered.meta.cookies {
            match session::page_cookie(&self.place, cookie) {
                Ok(cookie) => self.set_cookies.push(cookie),
                Err(said) => self.log_error(&format!("A cookie was not set : {said}"), ""),
            }
        }
        let signed_in = visitor.is_some() || signed_in_now;
        let name = self.build.name.clone();
        let response =
            self.respond(rendered, &path, libraries_choice.as_deref(), signed_in, making, &cache_config, scope);
        tracing::debug!(site = %name, path = %path, status = response.status, took = ?started.elapsed(), "a page of a website was rendered");
        response
    }

    /// The account of the website, and its default secret.
    async fn account(&self) -> Result<(Arc<Document>, Option<Arc<Document>>), Response> {
        let found =
            self.app.find_one(collection::USERS, bson::doc! { "_id": self.build.account, "active": true }).await;
        let Ok(Some(account)) = found else {
            return Err(Response::plain(404, &format!("No website is named '{}'.", self.build.name)));
        };
        let secret = crate::instance::context::default_secret(self.app, self.build.account).await.ok().flatten();
        Ok((account, secret))
    }

    /// The answer of a render, with what the server writes into it.
    #[expect(clippy::too_many_arguments, reason = "what decides the answer of a render")]
    fn respond(
        self,
        rendered: am_ssr::Rendered,
        path: &str,
        chosen: Option<&[String]>,
        signed_in: bool,
        making: Option<Making>,
        cache_config: &super::config::Cache,
        scope: Scope,
    ) -> Response {
        let meta = rendered.meta;
        if meta.kind == "redirect" {
            if let Some(making) = making {
                making.leave_out();
            }
            let location = meta.location.clone().unwrap_or_else(|| "/".to_owned());
            return self.finish_redirect(meta.status, &location, &meta.headers, meta.external);
        }
        let mut body = rendered.body;
        let content_type = match meta.kind.as_str() {
            "json" => "application/json; charset=utf-8",
            "text" => "text/plain; charset=utf-8",
            "empty" => "text/plain; charset=utf-8",
            _ => "text/html; charset=utf-8",
        };
        let html = meta.kind == "html";
        let mut libraries = am_ssr::libraries::Tags::default();
        if html {
            libraries = am_ssr::libraries::tags(&self.build.libraries.for_page(path, chosen));
            let mut head = String::with_capacity(meta.head.len() + libraries.head.len() + 512);
            head.push_str(&meta.head);
            head.push_str("<meta name=\"csrf-token\" content=\"\0C\">");
            head.push_str(&libraries.head);
            // The markers are written as they are : JSON would write them `\u0000`, which no marker is. The base path
            // and the token hold no quote nor backslash.
            head.push_str(&format!(
                "<script nonce=\"\0N\">window.__AM_SSR__={{\"base\":\"\0B\",\"site\":{},\"csrf\":\"\0C\"}}</script>",
                am_ssr::html::script_json(&Value::String(self.build.name.clone()).to_string())
            ));
            am_ssr::html::inject_head(&mut body, &head);
            if self.dev {
                let script = live_reload_script(self.build.version, self.request.method != "GET");
                am_ssr::html::append_to_body(&mut body, &script);
            }
            am_ssr::html::with_doctype(&mut body);
        }
        let has_csrf = body.contains("\0C");
        // A page kept for everyone shows nothing of its visitor : one which read its cookies, its headers... is not kept.
        let personal = meta.personal && scope == Scope::Public;
        let csrf = session::csrf_token(self.secret(), &self.site_id(), &self.csrf_secret);
        let filled =
            am_ssr::html::fill(&body, &am_ssr::html::Markers { base: &self.base, csrf: &csrf, nonce: &self.nonce });
        let mut response = Response::new(meta.status, content_type, filled);
        let mut page_headers: Vec<(String, String)> = Vec::new();
        for (name, value) in &meta.headers {
            let lower = name.to_ascii_lowercase();
            if matches!(lower.as_str(), "set-cookie" | "content-length" | "transfer-encoding" | "connection")
                || lower.bytes().any(|byte| !(byte.is_ascii_alphanumeric() || byte == b'-'))
                || value.contains(['\r', '\n', '\0'])
            {
                continue;
            }
            page_headers.push((lower, value.clone()));
        }
        let page_says_cache = page_headers.iter().any(|(name, _)| name == "cache-control");
        let can_be_kept = making.is_some();
        if page_headers.iter().any(|(name, _)| name == "content-type") {
            response.headers.retain(|(name, _)| name != "content-type");
        }
        response.headers.extend(page_headers.clone());
        self.security(&mut response, &libraries.csp, html);
        if !page_says_cache {
            let cache_control = if meta.status != 200 || !self.set_cookies.is_empty() && !can_be_kept {
                "no-store".to_owned()
            } else if can_be_kept && scope == Scope::Public && !has_csrf && !personal {
                format!(
                    "public, max-age={}, stale-while-revalidate={}",
                    cache_config.max_age, cache_config.stale_while_revalidate
                )
            } else if can_be_kept && scope == Scope::User {
                format!("private, max-age={}", cache_config.max_age)
            } else if signed_in {
                "private, no-store".to_owned()
            } else {
                "no-cache".to_owned()
            };
            response.headers.push(("cache-control".to_owned(), cache_control));
        }
        if can_be_kept && scope == Scope::User {
            // The browser keeps it for this visitor, not for the next one who signs in there.
            response.headers.push(("vary".to_owned(), "cookie".to_owned()));
        }
        let says_public = |(name, value): &(String, String)| name == "cache-control" && value.contains("public");
        let for_anybody = !has_csrf && !meta.personal && response.headers.iter().any(says_public);
        if can_be_kept && personal {
            response.headers.push(("x-am-cache".to_owned(), "BYPASS".to_owned()));
        }
        if let Some(making) = making {
            if meta.status == 200 && meta.cookies.is_empty() && meta.flash.is_empty() && !personal {
                making.keep(Kept {
                    status: meta.status,
                    headers: response.headers.clone(),
                    body: bytes::Bytes::from(body),
                    nonce: self.nonce.clone(),
                    at: Instant::now(),
                    fresh: Duration::from_secs(u64::from(cache_config.max_age)),
                    stale: Duration::from_secs(u64::from(cache_config.stale_while_revalidate)),
                    tags: cache_config.tags.clone(),
                    site: self.site_id(),
                    for_anybody,
                });
                response.headers.push(("x-am-cache".to_owned(), "MISS".to_owned()));
            } else {
                making.leave_out();
            }
        }
        self.finish(response, for_anybody)
    }

    /// The end of an answer : its cookies, and no body for a request which asks for none.
    fn finish(mut self, mut response: Response, for_anybody: bool) -> Response {
        let mut cookies = std::mem::take(&mut self.set_cookies);
        // An answer who stands between may keep and give to others carries no secret of this visitor : the one of its forms
        // comes with the first page which has a form.
        if for_anybody {
            let csrf = format!("{}=", self.place.csrf_name());
            cookies.retain(|cookie| !cookie.starts_with(&csrf));
        }
        response.headers.extend(cookies.into_iter().map(|cookie| ("set-cookie".to_owned(), cookie)));
        if self.request.method == "HEAD" {
            response.body = bytes::Bytes::new();
        }
        response
    }

    /// The answer kept for this request : its markers written for this visitor.
    fn answer_from_cache(self, kept: &Kept) -> Response {
        let csrf = session::csrf_token(self.secret(), &self.site_id(), &self.csrf_secret);
        let text = String::from_utf8_lossy(&kept.body);
        let filled =
            am_ssr::html::fill(&text, &am_ssr::html::Markers { base: &self.base, csrf: &csrf, nonce: &kept.nonce });
        let mut response = Response {
            status: kept.status,
            headers: kept.headers.clone(),
            body: bytes::Bytes::from(filled),
            compressible: true,
        };
        // Who keeps it for a while too counts from when it was made (`max-age` is its whole life).
        if kept.headers.iter().any(|(name, value)| name == "cache-control" && value.contains("max-age=")) {
            response.headers.push(("age".to_owned(), kept.at.elapsed().as_secs().to_string()));
        }
        response.headers.push(("x-am-cache".to_owned(), "HIT".to_owned()));
        self.finish(response, kept.for_anybody)
    }

    /// The security headers and the CSP of an answer.
    fn security(&self, response: &mut Response, libraries: &am_ssr::libraries::Sources, html: bool) {
        for (name, value) in super::security::headers(self.request.tls, &self.build.config.frame_ancestors, self.dev) {
            if !response.headers.iter().any(|(known, _)| *known == name) {
                response.headers.push((name, value));
            }
        }
        for (name, value) in &self.build.config.headers {
            response.headers.retain(|(known, _)| known != name);
            response.headers.push((name.clone(), value.clone()));
        }
        if html
            && let Some(policy) = super::security::csp(
                &self.build.config.csp,
                &self.nonce,
                libraries,
                &self.build.config.frame_ancestors,
                self.dev,
            )
        {
            response.headers.retain(|(name, _)| name != "content-security-policy");
            response.headers.push(("content-security-policy".to_owned(), policy));
        }
    }

    /// A redirect : an address of the website with the base path in front of it ; another host only when the code
    /// said so (`{ external: true }`), else the root of the website : `?next=https://evil.example` goes nowhere else.
    fn finish_redirect(
        mut self,
        status: u16,
        location: &str,
        headers: &[(String, String)],
        external: bool,
    ) -> Response {
        let filled = am_ssr::html::fill(location, &am_ssr::html::Markers { base: &self.base, csrf: "", nonce: "" });
        let trimmed = filled.trim();
        let lower = trimmed.to_ascii_lowercase();
        let location = if trimmed.is_empty() {
            format!("{}/", self.base)
        } else if am_code::ssr::html::is_of_the_website(trimmed) {
            if !self.base.is_empty() && (trimmed == self.base || trimmed.starts_with(&format!("{}/", self.base))) {
                trimmed.to_owned()
            } else {
                format!("{}{trimmed}", self.base)
            }
        } else if lower.starts_with(&format!("{}/", self.origin.to_ascii_lowercase()))
            || (external && (lower.starts_with("https://") || lower.starts_with("http://")))
        {
            // An address of this origin, or of another site the code let through.
            trimmed.to_owned()
        } else if !lower.starts_with("//")
            && !lower.starts_with("/\\")
            && !lower.contains(':')
            && !trimmed.starts_with('/')
        {
            // A relative address (`../cart`) : the browser reads it against the page.
            trimmed.to_owned()
        } else {
            tracing::warn!(site = %self.build.name, location = %trimmed, "a redirect to another host was refused : `{{ external: true }}` lets it through");
            format!("{}/", self.base)
        };
        let status = if [301, 302, 303, 307, 308].contains(&status) { status } else { 302 };
        let mut response = Response::redirect(status, &location);
        for (name, value) in headers {
            let lower = name.to_ascii_lowercase();
            if !matches!(
                lower.as_str(),
                "location" | "set-cookie" | "content-length" | "transfer-encoding" | "connection"
            ) && !value.contains(['\r', '\n'])
            {
                response.headers.push((lower, value.clone()));
            }
        }
        for cookie in std::mem::take(&mut self.set_cookies) {
            response.headers.push(("set-cookie".to_owned(), cookie));
        }
        response
    }

    /// The answer of a render which gave nothing : the page of last resort, what failed shown in the preview only.
    fn failed(&self, failure: &am_ssr::Failure) -> Response {
        self.log_error(&failure.to_string(), "");
        let status = match failure {
            am_ssr::Failure::TimedOut(_) | am_ssr::Failure::TooLong(_) => 504,
            am_ssr::Failure::Stopped => 503,
            _ => 500,
        };
        let shown = if self.dev {
            failure.to_string()
        } else {
            "Something went wrong. It is written in the logs of the website.".to_owned()
        };
        let mut page = last_resort(status, &shown);
        // The preview loads itself again once the code which failed is changed.
        if self.dev {
            let script = live_reload_script(self.build.version, self.request.method != "GET");
            let markers = am_ssr::html::Markers { base: &self.base, csrf: "", nonce: &self.nonce };
            am_ssr::html::append_to_body(&mut page, &am_ssr::html::fill(&script, &markers));
        }
        let mut response = Response::new(status, "text/html; charset=utf-8", page);
        response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
        for cookie in &self.set_cookies {
            response.headers.push(("set-cookie".to_owned(), cookie.clone()));
        }
        response
    }

    /// Writes what failed to the console of the account.
    fn log_error(&self, message: &str, stack: &str) {
        tracing::warn!(site = %self.build.name, path = %self.request.path, %message, "a page of a website failed");
        use am_sandbox::Output as _;
        let line = format!(
            "[ssr {}] error : {} {} : {message}{}\n",
            self.build.name,
            self.request.method,
            self.url(),
            if stack.is_empty() { String::new() } else { format!("\n{stack}") }
        );
        self.app.console.printed(&self.build.account.to_hex(), &line);
    }

    /// The headers a page sees : not the cookies, nor the tokens.
    fn page_headers(&self) -> Map<String, Value> {
        self.request
            .headers
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "cookie" | "authorization") && !name.starts_with("x-am-"))
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect()
    }

    /// The cookies a page sees : not the ones of API Maker.
    fn page_cookies(&self) -> Map<String, Value> {
        self.cookies
            .iter()
            .filter(|(name, _)| !name.starts_with("am_") && !name.starts_with("__Host-am_"))
            .map(|(name, value)| (name.clone(), Value::String(value.clone())))
            .collect()
    }

    /// The address of the panel opens the preview : its pass goes into a cookie, then the page itself.
    fn preview(mut self, sealed: &str) -> Response {
        let valid = Preview::open(sealed, self.secret(), &self.site_id(), self.now)
            .filter(|preview| preview.account == self.build.account.to_hex());
        let mut query: Vec<&str> = self
            .request
            .query
            .split('&')
            .filter(|pair| !pair.starts_with("__am_preview=") && !pair.is_empty())
            .collect();
        query.sort_unstable();
        let path = self.path();
        let target = if query.is_empty() {
            format!("{}{path}", self.base)
        } else {
            format!("{}{path}?{}", self.base, query.join("&"))
        };
        if valid.is_some() {
            let same_site = if self.request.tls { "None" } else { "Lax" };
            let mut cookie = format!(
                "{}={sealed}; Path={}; HttpOnly; SameSite={same_site}",
                self.place.preview_name(),
                self.place.path
            );
            if self.request.tls {
                cookie.push_str("; Secure");
            }
            cookie.push_str("; Max-Age=43200");
            self.set_cookies.push(cookie);
        }
        let mut response = Response::redirect(302, &target);
        for cookie in std::mem::take(&mut self.set_cookies) {
            response.headers.push(("set-cookie".to_owned(), cookie));
        }
        response
    }

    /// `/_am/live?v=<version>` : waits until the website changes (25 seconds at most), for the preview.
    async fn live(&self) -> Response {
        let known: i64 =
            query_value(&self.request.query, "v").and_then(|v| v.parse().ok()).unwrap_or(self.build.version);
        let started = Instant::now();
        let mut version = self.build.version;
        while version == known && started.elapsed() < Duration::from_secs(25) {
            tokio::time::sleep(Duration::from_millis(400)).await;
            if let Ok(Some(website)) = super::store::website_named(self.app, self.build.account, &self.build.name).await
            {
                version = match website.get("version") {
                    Some(Bson::Int64(version)) => *version,
                    Some(Bson::Int32(version)) => i64::from(*version),
                    _ => version,
                };
            }
        }
        let mut response =
            Response::new(200, "application/json; charset=utf-8", json!({ "version": version }).to_string());
        response.headers.push(("cache-control".to_owned(), "no-store".to_owned()));
        response
    }

    /// At the root of an address, the address the website has on the server (a link people kept, a path written in its
    /// code) goes to the same page without `/ssr/<apiPath>/<name>` : the reverse proxy put that in front of it again.
    fn old_address(&self, path: &str) -> Option<Response> {
        if !self.base.is_empty() || !matches!(self.request.method.as_str(), "GET" | "HEAD") {
            return None;
        }
        let rest = path.strip_prefix(&format!("/ssr/{}/{}", self.request.account, self.build.name))?;
        if !rest.is_empty() && !rest.starts_with('/') {
            return None;
        }
        let rest = rest.trim_start_matches(['/', '\\']);
        let query = if self.request.query.is_empty() { String::new() } else { format!("?{}", self.request.query) };
        Some(Response::redirect(308, &format!("/{rest}{query}")))
    }

    fn trailing_slash(&self, path: &str) -> Option<Response> {
        if path == "/" || !matches!(self.request.method.as_str(), "GET" | "HEAD") {
            return None;
        }
        let query = if self.request.query.is_empty() { String::new() } else { format!("?{}", self.request.query) };
        match self.build.config.trailing_slash.as_str() {
            "never" if path.ends_with('/') => {
                Some(Response::redirect(308, &format!("{}{}{query}", self.base, path.trim_end_matches('/'))))
            }
            "always" if !path.ends_with('/') && !path.rsplit('/').next().unwrap_or_default().contains('.') => {
                Some(Response::redirect(308, &format!("{}{path}/{query}", self.base)))
            }
            _ => None,
        }
    }

    fn configured_redirect(&self, path: &str) -> Option<Response> {
        for (from, to, status) in &self.build.config.redirects {
            let matches = match from.strip_suffix("/*") {
                Some(prefix) => path == prefix || path.starts_with(&format!("{prefix}/")),
                None => from == path,
            };
            if matches {
                let location =
                    if am_code::ssr::html::is_of_the_website(to) { format!("{}{to}", self.base) } else { to.clone() };
                return Some(Response::redirect(*status, &location));
            }
        }
        None
    }

    /// A file of `public/` : its `ETag`, kept a year when its address has its hash (`asset()`), else asked again.
    fn asset(&self, file: &str) -> Response {
        let Some(asset) = self.build.assets.get(file) else { return Response::plain(404, "Not found.") };
        let etag = format!("\"{}\"", asset.hash);
        let versioned = query_value(&self.request.query, "v")
            .is_some_and(|version| asset.hash.starts_with(&version) && !version.is_empty());
        let cache_control =
            if versioned { "public, max-age=31536000, immutable" } else { "public, max-age=0, must-revalidate" };
        let mut headers = vec![
            ("etag".to_owned(), etag.clone()),
            ("cache-control".to_owned(), cache_control.to_owned()),
            ("x-content-type-options".to_owned(), "nosniff".to_owned()),
        ];
        if self
            .request
            .header("if-none-match")
            .is_some_and(|sent| sent.split(',').any(|tag| tag.trim().trim_start_matches("W/") == etag))
        {
            return Response { status: 304, headers, body: bytes::Bytes::new(), compressible: false };
        }
        headers.insert(0, ("content-type".to_owned(), asset.kind.to_owned()));
        let body = if self.request.method == "HEAD" { bytes::Bytes::new() } else { asset.bytes.clone() };
        Response { status: 200, headers, body, compressible: am_ssr::mime::compresses(asset.kind) }
    }

    fn robots(&self) -> Response {
        let config = &self.build.config;
        let text = match config.robots.as_str() {
            "disallow" => "User-agent: *\nDisallow: /\n".to_owned(),
            "allow" | "" => {
                let mut text = "User-agent: *\nAllow: /\n".to_owned();
                if config.sitemap {
                    text.push_str(&format!("Sitemap: {}{}/sitemap.xml\n", self.origin, self.base));
                }
                text
            }
            own => format!("{own}\n"),
        };
        Response::new(200, "text/plain; charset=utf-8", text)
    }

    /// `/sitemap.xml` : the pages whose paths take no value, but the ones which say otherwise. A page says it with its
    /// layouts, as when it is served : `index: false` of a layout leaves its pages out, `sitemap` of the page (else of
    /// its nearest layout which says one) decides, and a page which a layout, its own `access` or the website's
    /// `defaultAccess` closes to some visitors is left out unless it says `sitemap: true`.
    fn sitemap(&self) -> Response {
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n",
        );
        for route in self.build.routes.all() {
            if route.kind != am_ssr::routes::Kind::Page || route.path.contains('[') {
                continue;
            }
            let folder = am_ssr::routes::folder_of(&route.file);
            // The layouts, the outermost first, then the page itself
            let layouts = self.build.routes.layouts_of(folder);
            let configs: Vec<_> = layouts
                .iter()
                .chain([&route.file])
                .filter_map(|file| self.build.facts(file))
                .map(|f| &f.config)
                .collect();
            if configs.iter().any(|config| !config.index) {
                continue;
            }
            let sitemap = configs.iter().rev().find_map(|config| config.sitemap);
            if sitemap == Some(false) {
                continue;
            }
            let own = self.build.facts(&route.file).and_then(|facts| facts.config.access.as_ref());
            let public = own.unwrap_or(&self.build.config.default_access) == &Access::Public
                && layouts
                    .iter()
                    .filter_map(|layout| self.build.facts(layout).and_then(|facts| facts.config.access.as_ref()))
                    .all(|access| *access == Access::Public);
            if !public && sitemap != Some(true) {
                continue;
            }
            let path = if route.path == "/" && !self.base.is_empty() { String::new() } else { route.path.clone() };
            xml.push_str(&format!(
                "  <url><loc>{}</loc></url>\n",
                am_ssr::html::escape(&format!("{}{}{path}", self.origin, self.base))
            ));
        }
        xml.push_str("</urlset>\n");
        Response::new(200, "application/xml; charset=utf-8", xml)
    }
}

/// The harder of two decisions.
fn worst(first: Decision, second: Decision) -> Decision {
    match (first, second) {
        (Decision::Forbidden, _) | (_, Decision::Forbidden) => Decision::Forbidden,
        (Decision::SignIn, _) | (_, Decision::SignIn) => Decision::SignIn,
        _ => Decision::Allowed,
    }
}

fn error_page_is_root(page: Option<&str>) -> bool {
    page == Some("pages/_error.tsx") || page == Some("pages/_error.jsx")
}

/// A value of a query, decoded.
fn query_value(query: &str, name: &str) -> Option<String> {
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (decode(key) == name).then(|| decode(value))
    })
}

/// A query as a page reads it : every name with its value, or the list of its values.
fn query_object(query: &str) -> Map<String, Value> {
    let mut object = Map::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        let (key, value) = (decode(key), Value::String(decode(value)));
        match object.get_mut(&key) {
            Some(Value::Array(values)) => values.push(value),
            Some(first) => {
                let first = first.take();
                object.insert(key, Value::Array(vec![first, value]));
            }
            None => {
                object.insert(key, value);
            }
        }
    }
    object
}

fn decode(text: &str) -> String {
    let text = text.replace('+', " ");
    percent_encoding::percent_decode_str(&text).decode_utf8_lossy().into_owned()
}

/// A text field of a form.
fn body_text(body: &Bson, name: &str) -> Option<String> {
    body.as_document().and_then(|body| body.get(name)).map(am_value::js::value::to_text)
}

/// The language the visitor prefers : the first of `accept-language`, `en` without one.
fn locale_of(accept: &str) -> String {
    accept
        .split(',')
        .next()
        .map(|first| first.split(';').next().unwrap_or_default().trim().to_owned())
        .filter(|language| !language.is_empty() && language.len() < 36 && language != "*")
        .unwrap_or_else(|| "en".to_owned())
}

/// The script of the preview which loads the page again once the website changes (`version` is the one the page
/// shows ; `post` : the page answered a form, which is asked again without it).
///
/// - It asks `/_am/live` while the tab is seen : the answer comes when the version moves, or after 25 seconds. A tab
///   which is hidden gives its connection back at once (a browser has six for a server, the panel among them), and
///   asks again when it is seen.
/// - The tabs of the browser tell each other the version one of them learnt (`BroadcastChannel`) : a tab which is
///   seen loads its page again, a hidden one does when it is seen.
/// - A server which does not answer is asked again later and later (up to 30 seconds) ; one which says that the pass
///   of the preview ended (403) is not asked any more.
fn live_reload_script(version: i64, post: bool) -> String {
    format!(
        "<script nonce=\"\0N\">(function(){{var base='\0B',page={version},seen={version},post={post},stale=false,stop=false,busy=null,wait=0,timer=0,bc=window.BroadcastChannel?new BroadcastChannel('am-ssr-live'+base):null;\
function hidden(){{return document.visibilityState==='hidden'}}\
function load(){{if(post){{location.replace(location.href)}}else{{location.reload()}}}}\
function news(v){{if(typeof v!=='number'||v===seen)return;seen=v;if(v!==page){{stale=true;if(!hidden())load()}}}}\
function next(ms){{clearTimeout(timer);timer=setTimeout(poll,ms)}}\
function poll(){{if(stop||busy||stale||hidden())return;var c=window.AbortController?new AbortController():null;busy=c||true;\
fetch(base+'/_am/live?v='+seen,{{cache:'no-store',credentials:'same-origin',signal:c?c.signal:undefined}}).then(function(r){{if(r.status===403||r.status===404){{stop=true;return null}}if(!r.ok)throw new Error(r.status);return r.json()}}).then(function(d){{busy=null;wait=0;if(d&&typeof d.version==='number'&&d.version!==seen){{if(bc)bc.postMessage(d.version);news(d.version)}}next(0)}},function(e){{busy=null;if(e&&e.name==='AbortError')return;wait=Math.min(wait?wait*2:1000,30000);next(wait)}})}}\
if(bc)bc.onmessage=function(e){{news(e.data)}};\
document.addEventListener('visibilitychange',function(){{if(hidden()){{if(busy&&busy.abort)busy.abort();busy=null}}else if(stale){{load()}}else{{next(0)}}}});\
poll()}})();</script>"
    )
}

fn maintenance_page(message: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Back soon</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font-family:system-ui,sans-serif;background:#f8fafc;color:#0f172a}}main{{max-width:40rem;padding:2rem;text-align:center}}h1{{font-size:2.4rem;margin:0 0 1rem}}</style></head><body><main><h1>Back soon</h1><p>{}</p></main></body></html>",
        am_ssr::html::escape(message)
    )
}

fn last_resort(status: u16, message: &str) -> String {
    format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{status}</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;font-family:system-ui,sans-serif;background:#f8fafc;color:#0f172a}}main{{max-width:46rem;padding:2rem}}h1{{margin:0;font-size:4.5rem;color:#4f46e5}}pre{{white-space:pre-wrap}}</style></head><body><main><h1>{status}</h1><pre>{}</pre></main></body></html>",
        am_ssr::html::escape(message)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_ssr_names_its_website_and_its_path() {
        let at = |account, site, tail| Some(Address { account, site, tail });
        assert_eq!(route("/ssr/acme/shop"), at("acme", "shop", ""));
        assert_eq!(route("/ssr/acme/shop/"), at("acme", "shop", "/"));
        assert_eq!(route("/ssr/acme/shop/products/42"), at("acme", "shop", "/products/42"));
        assert_eq!(route("/ssr/Acme_2/shop/x"), at("Acme_2", "shop", "/x"), "a path of an account is as it is");
        assert_eq!(route("/ssr/acme/Shop/x"), None);
        assert_eq!(route("/ssr/shop"), None, "a website is named after the path of its account");
        assert_eq!(route("/ssr/shop/"), None);
        assert_eq!(route("/ssr//shop/"), None);
        assert_eq!(route("/ssr/"), None);
        assert_eq!(route("/api/ssr/acme/shop"), None);
        assert_eq!(route(&format!("/ssr/{}/shop", "a".repeat(400))), None, "no account has so long a path");
    }

    fn asked(headers: &[(&str, &str)], tls: bool) -> Request {
        Request {
            headers: headers.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
            tls,
            ..Request::default()
        }
    }

    #[test]
    fn a_reverse_proxy_says_the_address_it_shows_a_website_at() {
        let shown = |headers: &[(&str, &str)]| Shown::of(&asked(headers, false)).map(|shown| shown.origin());
        // No header : the address of the website on the server.
        assert_eq!(shown(&[]), None);
        // Caddy and Ferron know the port of the visitor, Pingap says it apart.
        assert_eq!(
            shown(&[(SHOWN_HOST, "203.0.113.42:8090"), (SHOWN_PROTO, "http")]).as_deref(),
            Some("http://203.0.113.42:8090")
        );
        assert_eq!(
            shown(&[(SHOWN_HOST, "203.0.113.42"), (SHOWN_PROTO, "http"), (SHOWN_PORT, "8090")]).as_deref(),
            Some("http://203.0.113.42:8090")
        );
        // The port of the host wins : a visitor can not change it with the other header.
        assert_eq!(
            shown(&[(SHOWN_HOST, "shop.example.com:8090"), (SHOWN_PORT, "1")]).as_deref(),
            Some("http://shop.example.com:8090")
        );
        // The port of the scheme is not written, and the host is in small letters.
        assert_eq!(
            shown(&[(SHOWN_HOST, "Shop.Example.COM:443"), (SHOWN_PROTO, "https")]).as_deref(),
            Some("https://shop.example.com")
        );
        assert_eq!(
            shown(&[(SHOWN_HOST, "shop.example.com"), (SHOWN_PROTO, "http"), (SHOWN_PORT, "80")]).as_deref(),
            Some("http://shop.example.com")
        );
        assert_eq!(shown(&[(SHOWN_HOST, "[2001:db8::1]:8090")]).as_deref(), Some("http://[2001:db8::1]:8090"));
        assert_eq!(shown(&[(SHOWN_HOST, "[2001:db8::1]")]).as_deref(), Some("http://[2001:db8::1]"));
        // Without a scheme, what the request came over.
        assert_eq!(
            Shown::of(&asked(&[(SHOWN_HOST, "shop.example.com")], true)).map(|shown| shown.origin()).as_deref(),
            Some("https://shop.example.com")
        );
    }

    #[test]
    fn what_is_no_host_shows_nothing() {
        for host in [
            "",
            " ",
            "evil.example/path",
            "evil.example\\path",
            "a b",
            "<script>",
            "\"quoted\"",
            "user@host",
            ":8090",
            "host:",
            "host:port",
            "host:99999",
            "host:0",
            "a:b:c",
            "[]",
            "[zz]",
            "[::1",
            "[::1]x",
            "[::1]:x",
        ] {
            assert_eq!(Shown::of(&asked(&[(SHOWN_HOST, host)], false)), None, "{host}");
        }
        assert_eq!(Shown::of(&asked(&[(SHOWN_HOST, &"a".repeat(300))], false)), None);
        // A port which is none is left out.
        assert_eq!(
            Shown::of(&asked(&[(SHOWN_HOST, "a.example"), (SHOWN_PORT, "nothing")], false)).map(|shown| shown.origin()),
            Some("http://a.example".to_owned())
        );
    }

    #[test]
    fn the_script_of_the_preview_asks_while_the_tab_is_seen_and_stops_when_the_pass_ends() {
        let script = live_reload_script(42, false);
        // The nonce and the base path are written by the markers of the answer.
        assert!(script.starts_with("<script nonce=\"\0N\">") && script.ends_with("</script>"), "{script}");
        assert!(script.contains("var base='\0B',page=42,seen=42,post=false"), "{script}");
        // Only a tab which is seen asks ; a hidden one gives its connection back.
        assert!(script.contains("visibilitychange") && script.contains("abort()"), "{script}");
        assert!(script.contains("new BroadcastChannel('am-ssr-live'+base)"), "{script}");
        assert!(script.contains("r.status===403||r.status===404){stop=true"), "{script}");
        assert!(script.contains("Math.min(wait?wait*2:1000,30000)"), "{script}");
        // A page which answered a form is asked again without it.
        assert!(live_reload_script(1, true).contains("post=true"));
        assert!(!script.contains('\n'), "one line");
    }

    #[test]
    fn a_query_is_read_as_a_page_reads_it() {
        let query = query_object("a=1&b=x+y&a=2&c&d=%C3%A9");
        assert_eq!(query.get("a"), Some(&json!(["1", "2"])));
        assert_eq!(query.get("b"), Some(&json!("x y")));
        assert_eq!(query.get("c"), Some(&json!("")));
        assert_eq!(query.get("d"), Some(&json!("é")));
        assert_eq!(query_value("x=1&__am_preview=abc", "__am_preview").as_deref(), Some("abc"));
        assert_eq!(locale_of("fr-FR,fr;q=0.9,en;q=0.8"), "fr-FR");
        assert_eq!(locale_of(""), "en");
    }

    #[test]
    fn the_harder_decision_wins() {
        assert_eq!(worst(Decision::Allowed, Decision::SignIn), Decision::SignIn);
        assert_eq!(worst(Decision::SignIn, Decision::Forbidden), Decision::Forbidden);
        assert_eq!(worst(Decision::Allowed, Decision::Allowed), Decision::Allowed);
    }
}
