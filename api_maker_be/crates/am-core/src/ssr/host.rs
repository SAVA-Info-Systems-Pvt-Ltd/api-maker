//! What the server does for the calls of a page (`am_ssr::Host`) :
//!
//! - `db.<method>` : `ctx.db`, the tables of the website ([`super::rules`]), as the account calls them (`g.sys.db`)
//!   once the rule of the table is in the call.
//! - `api.db.<method>`, `api.custom` : `ctx.api`, as the visitor ([`crate::sys::Sys::as_visitor`]) : the tokens of the
//!   visitor and of the API user of the website are the headers of the call.
//! - `sys.<path>` : `ctx.sys`, `g.sys` itself, when the website turned it on.
//! - `auth.login`, `auth.logout`, `auth.setToken` : the session of the visitor.
//! - `cache.get`, `cache.set`, `cache.remove` : keys of the website in Redis ; `cache.find`, `cache.keep` : a value which is
//!   made when there is none (`ctx.cache.getOrSet`).
//! - `fetch` : a request to a host the website lists.
//! - `pages.revalidate` : the kept answers of some tags go, on every server.
//!
//! An answer is the JSON of what the call gives ; a refusal the JSON of `{ status, message, errors }`.

use std::sync::Arc;

use am_sandbox::{Calls as _, There, Wrong};
use bson::{Bson, Document, doc};
use futures_util::future::BoxFuture;
use parking_lot::Mutex;
use serde_json::{Value, json};

use super::build::Build;
use super::rules::{self, Links};
use super::session::Session;
use crate::app::{App, collection};
use crate::sys::Sys;

/// The longest a request of `ctx.fetch` waits.
const FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);
/// The largest answer `ctx.fetch` reads.
const FETCH_MOST: usize = 10 << 20;

/// What a render changed of the session of its visitor.
#[derive(Debug, Default)]
pub struct SessionChange {
    /// The session as it is now.
    pub session: Session,
    /// The session changed : its cookie is written again.
    pub changed: bool,
    /// The code of the page changed it : somebody signed in or out. What the page shows is for this request alone.
    pub by_page: bool,
    /// The code of the page dropped kept pages (`ctx.revalidate`).
    pub dropped_pages: bool,
}

/// Who the visitor of a render is.
#[derive(Debug, Clone)]
pub struct Visitor {
    /// What pages and rules know of it (`ctx.user`, `$user.<field>`).
    pub user: Value,
    /// The provider it signed in with.
    pub provider: String,
    /// Its groups.
    pub groups: Vec<String>,
    /// The kind of its token.
    pub kind: &'static str,
}

/// The server of the calls of one render : what its calls share (the visitor a login makes is the one of the calls
/// after it).
pub struct Host(pub(super) Arc<Inner>);

/// What the calls of one render share.
pub struct Inner {
    pub(super) app: Arc<App>,
    pub(super) build: Arc<Build>,
    /// The account of the website.
    pub(super) account: Arc<Document>,
    /// Its default secret.
    pub(super) secret: Option<Arc<Document>>,
    pub(super) visitor: Mutex<Option<Visitor>>,
    pub(super) session: Arc<Mutex<SessionChange>>,
    /// The number of the render : the statements of its calls are the ones of one sender ([`Sys::for_request`]).
    pub(super) number: u64,
}

impl Drop for Inner {
    /// No code of the page can ask for anything any more.
    fn drop(&mut self) {
        self.app.request_is_over(self.number);
    }
}

impl am_ssr::Host for Host {
    fn call(&self, operation: String, args: String) -> BoxFuture<'static, Result<String, String>> {
        let inner = Arc::clone(&self.0);
        Box::pin(async move {
            let args: Vec<Value> = match serde_json::from_str::<Value>(&args) {
                Ok(Value::Array(args)) => args,
                Ok(other) => vec![other],
                Err(_) => Vec::new(),
            };
            inner.dispatch(&operation, args).await.map_err(|refused| refused.to_string())
        })
    }
}

/// A refusal of a call : what the page catches as an `HttpError`.
#[derive(Debug, Clone, PartialEq)]
pub struct Refusal {
    status: u16,
    message: String,
    errors: Option<Value>,
}

impl Refusal {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into(), errors: None }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut said = json!({ "status": self.status, "message": self.message });
        if let Some(errors) = &self.errors {
            said["errors"] = errors.clone();
        }
        write!(formatter, "{said}")
    }
}

impl From<rules::Refused> for Refusal {
    fn from(refused: rules::Refused) -> Self {
        Self::new(refused.status, refused.message)
    }
}

/// The refusal of the errors an API answered : the status and the message of the first one, all of them as they are.
fn refusal_of_errors(errors: &[Bson]) -> Refusal {
    let first = errors.first().and_then(Bson::as_document);
    let status = first
        .and_then(|error| error.get("code"))
        .and_then(am_value::js::value::as_number)
        .filter(|code| (400.0..600.0).contains(code))
        .map_or(500, |code| {
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a status of HTTP")]
            let code = code as u16;
            code
        });
    let message = first.and_then(|error| error.get_str("message").ok()).unwrap_or("The call failed.").to_owned();
    Refusal { status, message, errors: Some(super::json_of(&Bson::Array(errors.to_vec()))) }
}

/// Where the calls of a page are made from, for the APIs which ask : nothing runs there.
#[derive(Debug)]
struct Page;

impl There for Page {
    fn runtime(&self) -> &str {
        "ssr"
    }

    fn ask<'a>(&'a self, what: &'a str, of: Bson) -> BoxFuture<'a, Result<Bson, Wrong>> {
        Box::pin(async move {
            if what == "http" {
                return crate::system::external::Here.ask(what, of).await;
            }
            Err(Wrong::said(&format!(
                "A page of an SSR website can not do '{what}' : rows as they arrive are read with `query` and pages."
            )))
        })
    }

    fn is_plain(&self) -> bool {
        true
    }
}

impl Inner {
    async fn dispatch(&self, operation: &str, args: Vec<Value>) -> Result<String, Refusal> {
        if let Some(method) = operation.strip_prefix("db.") {
            return self.db(method, args).await;
        }
        if let Some(method) = operation.strip_prefix("api.db.") {
            return self.call_sys(&format!("db.{method}"), args, true).await;
        }
        if operation == "api.custom" {
            return self.custom_api(args).await;
        }
        if let Some(path) = operation.strip_prefix("sys.") {
            if !self.build.config.allow_sys {
                return Err(Refusal::new(
                    403,
                    "ctx.sys is off for this website : it is everything the account may do. Turn it on with `data: { allowSys: true }` in site.config.ts, or use ctx.db and ctx.api.",
                ));
            }
            return self.call_sys(path, args, false).await;
        }
        match operation {
            "auth.login" => self.login(args).await,
            "auth.logout" => {
                let mut change = self.session.lock();
                change.session.tokens.clear();
                change.session.refresh.clear();
                change.changed = true;
                change.by_page = true;
                *self.visitor.lock() = None;
                Ok(String::new())
            }
            "auth.setToken" => self.set_token(args).await,
            "cache.get" | "cache.find" | "cache.set" | "cache.keep" | "cache.remove" => {
                self.cache(operation, args).await
            }
            "fetch" => self.fetch(args).await,
            "pages.revalidate" => {
                let tags: Vec<String> = args
                    .first()
                    .and_then(Value::as_array)
                    .map(|tags| tags.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                    .unwrap_or_default();
                let dropped = self.app.ssr.drop_pages(&self.app, &self.build.id.to_hex(), &tags).await;
                self.session.lock().dropped_pages = true;
                Ok(dropped.to_string())
            }
            other => Err(Refusal::new(400, format!("`{other}` is no call of a page."))),
        }
    }

    /// The fields of the visitor, for the rules.
    fn visitor_user(&self) -> Option<Value> {
        self.visitor.lock().as_ref().map(|visitor| visitor.user.clone())
    }

    /// `ctx.db` : the rule of the table goes into the call, the call is made as the account.
    async fn db(&self, method: &str, mut args: Vec<Value>) -> Result<String, Refusal> {
        let asked = args.first().cloned().unwrap_or(Value::Null);
        let Bson::Document(query) = am_value::json5::from_json(asked) else {
            return Err(Refusal::new(
                400,
                format!("ctx.db.{method} takes a query : {{ instance, database, table, ... }}."),
            ));
        };
        let links = self.links_of(&query).await;
        let visitor = self.visitor_user();
        let plan = rules::plan(&self.build.config.rules, method, &query, visitor.as_ref(), &links)?;
        let call = format!("db.{method}");
        if plan.row_condition.is_some() {
            // The row of a call by id is read first : a row of another visitor is not found.
            let mut by_id = plan.query.clone();
            for key in ["updateData", "saveData"] {
                by_id.remove(key);
            }
            let get = if method.starts_with("gen.") { "db.gen.getByIdGen" } else { "db.getById" };
            let found = self.sys_value(get, vec![Bson::Document(by_id)], false).await;
            let row = match found {
                Ok(row) => row,
                Err(refusal) if refusal.status == 404 => Bson::Null,
                Err(refusal) => return Err(refusal),
            };
            if !plan.check_row(&row) {
                return Err(Refusal::new(404, "The row is not there."));
            }
            if method.ends_with("getById") || method.ends_with("getByIdGen") {
                return Ok(am_value::json::to_string(&keep_fields(row, plan.fields.as_deref())));
            }
        }
        args[0] = super::json_of(&Bson::Document(plan.query));
        let json = self.call_sys(&call, args, false).await?;
        Ok(json)
    }

    /// The tables a table leads to by its columns : what its schema says.
    async fn links_of(&self, query: &Document) -> Links {
        let text = |key: &str| query.get_str(key).ok().filter(|text| !text.is_empty());
        let (Some(instance), Some(database), Some(table)) =
            (text("instance"), text("database"), text("table").or_else(|| text("collection")))
        else {
            return Links::default();
        };
        let filter = doc! { "instanceName": instance, "databaseName": database, "collectionName": table, "user": self.build.account };
        let schema = self.app.find_one(collection::SCHEMAS, filter).await.ok().flatten();
        Links::of(schema.as_ref().and_then(|schema| schema.get_document("properties").ok()), instance, database)
    }

    /// A call of `g.sys`, as the account, or as the visitor : the JSON it gives.
    async fn call_sys(&self, api: &str, args: Vec<Value>, as_visitor: bool) -> Result<String, Refusal> {
        let args: Vec<Bson> = args.into_iter().map(am_value::json5::from_json).collect();
        let sys = self.sys(as_visitor).await?;
        let called = sys.call(api, args, Arc::new(Page)).await;
        match called.outcome {
            Ok(value) => Ok(match called.written {
                Some(written) => String::from_utf8_lossy(&written.json).into_owned(),
                None if matches!(value, Bson::Undefined) => String::new(),
                None => am_value::json::to_string(&value),
            }),
            Err(errors) => Err(refusal_of_errors(&errors)),
        }
    }

    /// [`Inner::call_sys`] read back as a value.
    async fn sys_value(&self, api: &str, args: Vec<Bson>, as_visitor: bool) -> Result<Bson, Refusal> {
        let sys = self.sys(as_visitor).await?;
        let called = sys.call(api, args, Arc::new(Page)).await;
        match called.outcome {
            Ok(value) => Ok(match called.written {
                Some(written) => am_value::json::parse(&String::from_utf8_lossy(&written.json)).unwrap_or(Bson::Null),
                None => value,
            }),
            Err(errors) => Err(refusal_of_errors(&errors)),
        }
    }

    /// `g.sys` of the account, or of the visitor : the headers of its calls carry the tokens of the visitor and of the
    /// API user of the website.
    async fn sys(&self, as_visitor: bool) -> Result<Sys, Refusal> {
        let api_path = self.account.get_str("apiPath").unwrap_or_default().to_owned();
        let mut headers = Document::new();
        if as_visitor {
            for (kind, token) in &self.session.lock().session.tokens {
                if let Some(header) = crate::instance::providers::header_of_word(kind) {
                    headers.insert(header, token.clone());
                }
            }
            if let Some(token) = self.api_user_token().await? {
                headers.insert(crate::consts::header::AUTHORIZATION_AM, token);
            }
        }
        let req = doc! { "params": { "apiPath": &api_path }, "headers": headers };
        let sys = Sys::new(Arc::clone(&self.app), "SSR", &api_path, &req).quiet(true).for_request(Some(self.number));
        Ok(if as_visitor { sys.for_visitor() } else { sys })
    }

    /// The token of the API user of the website (`data.apiUser`), made by this server : the groups of that user are
    /// the APIs `ctx.api` reaches.
    async fn api_user_token(&self) -> Result<Option<String>, Refusal> {
        let Some(name) = &self.build.config.api_user else { return Ok(None) };
        let filter = doc! { "username": name.as_str(), "user": self.build.account, "active": true };
        let api_user = self
            .app
            .find_one(collection::API_USERS, filter)
            .await
            .map_err(|thrown| Refusal::new(500, said(&thrown)))?;
        let Some(api_user) = api_user else {
            return Err(Refusal::new(
                403,
                format!("data.apiUser of site.config.ts names `{name}`, which is no API user of the account."),
            ));
        };
        crate::system::token::for_api_user(&self.app, &api_user)
            .await
            .map_err(|thrown| Refusal::new(500, said(&thrown)))
    }

    /// `ctx.api.customApi(path, { method, body, query, headers })`, as the visitor.
    async fn custom_api(&self, args: Vec<Value>) -> Result<String, Refusal> {
        let path = args.first().and_then(Value::as_str).unwrap_or_default();
        let options = args.get(1).cloned().unwrap_or(Value::Null);
        let method = options.get("method").and_then(Value::as_str).unwrap_or("GET").to_uppercase();
        if !["GET", "POST", "PUT", "DELETE"].contains(&method.as_str()) {
            return Err(Refusal::new(400, format!("A custom API answers GET, POST, PUT and DELETE, not {method}.")));
        }
        let tail = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
        let api_path = self.account.get_str("apiPath").unwrap_or_default().to_owned();
        let mut headers = Document::new();
        if let Some(Value::Object(asked)) = options.get("headers") {
            for (name, value) in asked {
                if let Some(value) = value.as_str() {
                    headers.insert(name.to_ascii_lowercase(), value);
                }
            }
        }
        for (kind, token) in &self.session.lock().session.tokens {
            if let Some(header) = crate::instance::providers::header_of_word(kind) {
                headers.insert(header, token.clone());
            }
        }
        if let Some(token) = self.api_user_token().await? {
            headers.insert(crate::consts::header::AUTHORIZATION_AM, token);
        }
        headers.insert("content-type", "application/json");
        let query = match options.get("query") {
            Some(Value::Object(query)) => Bson::Document(
                query
                    .iter()
                    .map(|(name, value)| {
                        (name.clone(), Bson::String(value.as_str().map_or_else(|| value.to_string(), str::to_owned)))
                    })
                    .collect(),
            ),
            _ => Bson::Document(Document::new()),
        };
        let request_id = uuid::Uuid::new_v4().to_string();
        let request = crate::request::ApiRequest {
            method: method.clone(),
            url: format!("{}/{api_path}{tail}", crate::consts::path::CUSTOM_API),
            headers,
            params: doc! { "apiPath": &api_path, "tail": &tail },
            query,
            body: options.get("body").cloned().map_or(Bson::Undefined, am_value::json5::from_json),
            internals: crate::request::Internals::default(),
            request_id,
            request_time: crate::instance::now_millis(),
            remote_ip: "127.0.0.1".to_owned(),
            there: None,
            files: None,
            secure: false,
        };
        let given = crate::custom::call(&self.app, request).await.map_err(|thrown| match thrown {
            crate::error::Thrown::Errors(errors) => {
                refusal_of_errors(&errors.into_iter().map(Bson::Document).collect::<Vec<_>>())
            }
            other => Refusal::new(500, said(&other)),
        })?;
        crate::sys::data_json(given).map_err(|thrown| match thrown {
            crate::error::Thrown::Errors(errors) => {
                refusal_of_errors(&errors.into_iter().map(Bson::Document).collect::<Vec<_>>())
            }
            other => Refusal::new(500, said(&other)),
        })
    }

    /// `ctx.auth.login({ provider, username, password })` : a token of the provider (the token API), kept in the
    /// session once it stands for a user.
    async fn login(&self, args: Vec<Value>) -> Result<String, Refusal> {
        let options = args.first().cloned().unwrap_or(Value::Null);
        let provider = options.get("provider").and_then(Value::as_str).unwrap_or_default().to_owned();
        if provider.is_empty() {
            return Err(Refusal::new(400, "ctx.auth.login names the `provider` the visitor signs in with."));
        }
        if !self.build.config.providers.contains(&provider) {
            return Err(Refusal::new(
                403,
                format!("`{provider}` is no provider of this website : add it to auth.providers of site.config.ts."),
            ));
        }
        let filter = doc! { "user": self.build.account, "name": provider.as_str(), "active": true };
        let found = self
            .app
            .find_one(collection::AUTH_PROVIDERS, filter)
            .await
            .map_err(|thrown| Refusal::new(500, said(&thrown)))?;
        let Some(found) = found else {
            return Err(Refusal::new(403, format!("The account has no auth provider `{provider}`.")));
        };
        let word = crate::instance::providers::word_of_generator(found.get_str("generatorType").unwrap_or_default())
            .ok_or_else(|| Refusal::new(400, format!("`{provider}` makes no tokens a website signs in with.")))?;
        let mut asked = Document::new();
        asked.insert("name", provider.as_str());
        if let Value::Object(fields) = &options {
            for (key, value) in fields {
                match key.as_str() {
                    "provider" => {}
                    "username" => {
                        asked.insert("u", am_value::json5::from_json(value.clone()));
                    }
                    "password" => {
                        asked.insert("p", am_value::json5::from_json(value.clone()));
                    }
                    other => {
                        asked.insert(other, am_value::json5::from_json(value.clone()));
                    }
                }
            }
        }
        let given = self.sys_value("system.getToken", vec![Bson::Document(asked)], false).await;
        let tokens = match given {
            Ok(Bson::Document(tokens)) => tokens,
            Ok(_) => return Err(Refusal::new(401, "The name or the password is not right.")),
            Err(refusal) if (400..500).contains(&refusal.status) => {
                return Err(Refusal { status: 401, message: refusal.message, errors: refusal.errors });
            }
            Err(refusal) => return Err(refusal),
        };
        let token = tokens.get_str("token").unwrap_or_default().to_owned();
        if token.is_empty() {
            return Err(Refusal::new(401, "The name or the password is not right."));
        }
        let user = self.keep_token(word, &token).await?;
        if let Ok(refresh) = tokens.get_str("refresh_token") {
            self.session.lock().session.refresh.insert(word.to_owned(), refresh.to_owned());
        }
        Ok(user.to_string())
    }

    /// `ctx.auth.setToken(kind, token)` : a token the visitor got elsewhere, kept once a provider of the website takes
    /// it.
    async fn set_token(&self, args: Vec<Value>) -> Result<String, Refusal> {
        let asked = args.first().cloned().unwrap_or(Value::Null);
        let kind = asked.get("kind").and_then(Value::as_str).unwrap_or_default();
        let token = asked.get("token").and_then(Value::as_str).unwrap_or_default();
        let Some(word) = crate::instance::providers::kind_of_word(kind) else {
            return Err(Refusal::new(400, format!("`{kind}` is none of db, custom, aws, google, azure.")));
        };
        let user = self.keep_token(word, token).await?;
        Ok(user.to_string())
    }

    /// Keeps a token in the session when a provider of the website takes it : the user it stands for.
    async fn keep_token(&self, word: &'static str, token: &str) -> Result<Value, Refusal> {
        let visitor = super::visitor::of_token(
            &self.app,
            &self.build,
            Arc::clone(&self.account),
            self.secret.clone(),
            word,
            token,
        )
        .await
        .map_err(|thrown| Refusal::new(500, said(&thrown)))?;
        let Some(visitor) = visitor else {
            return Err(Refusal::new(401, "The token is no token of a provider of this website."));
        };
        let user = visitor.user.clone();
        {
            let mut change = self.session.lock();
            change.session.tokens.insert(word.to_owned(), token.to_owned());
            change.changed = true;
            change.by_page = true;
        }
        *self.visitor.lock() = Some(visitor);
        Ok(user)
    }

    /// `ctx.cache` : keys of the website in Redis (`AM:ssr:<website>:<key>`), values as JSON.
    async fn cache(&self, operation: &str, args: Vec<Value>) -> Result<String, Refusal> {
        let key = args.first().and_then(Value::as_str).unwrap_or_default();
        if key.is_empty() || key.len() > 512 {
            return Err(Refusal::new(400, "A key of ctx.cache is a text of 1 to 512 characters."));
        }
        let website = self.build.id.to_hex();
        // (Which writing of the key was the last one : `getOrSet` keeps nothing which was made before it.)
        let (key, written) = (format!("AM:ssr:{website}:{key}"), format!("AM:ssr-written:{website}:{key}"));
        match operation {
            "cache.get" => Ok(crate::kv::get(&self.app, &key).await.unwrap_or_default()),
            "cache.find" => {
                let mut found = crate::kv::values(&self.app, &[key, written]).await.into_iter();
                let value = found.next().flatten().filter(|value| !value.is_empty());
                let writing = found.next().flatten().unwrap_or_default();
                Ok(format!("[{},{}]", value.as_deref().unwrap_or("null"), Value::String(writing)))
            }
            "cache.set" | "cache.keep" => {
                let value = args.get(1).cloned().unwrap_or(Value::Null).to_string();
                if value.len() > 1 << 20 {
                    return Err(Refusal::new(413, "A value of ctx.cache is 1 MiB at most."));
                }
                #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "seconds, bounded")]
                let seconds = args
                    .get(2)
                    .and_then(Value::as_f64)
                    .filter(|seconds| *seconds > 0.0)
                    .map_or(3600, |seconds| seconds.min(31_536_000.0) as u64);
                if operation == "cache.keep" {
                    // (Who made it has it, whether it is kept or not.)
                    let writing = args.get(3).and_then(Value::as_str).unwrap_or_default();
                    crate::kv::keep_made(&self.app, &key, &written, writing, &value, seconds).await;
                } else if !crate::kv::write_made(&self.app, &key, &written, Some((&value, seconds))).await {
                    return Err(Refusal::new(503, "The cache of the website can not be written : Redis is not there."));
                }
                Ok(String::new())
            }
            _ => {
                crate::kv::write_made(&self.app, &key, &written, None).await;
                Ok(String::new())
            }
        }
    }

    /// `ctx.fetch(address, { method, headers, body, timeout })` : to a host `data.fetch` lists.
    async fn fetch(&self, args: Vec<Value>) -> Result<String, Refusal> {
        let address = args.first().and_then(Value::as_str).unwrap_or_default();
        let options = args.get(1).cloned().unwrap_or(Value::Null);
        let Some(host) = host_of(address) else {
            return Err(Refusal::new(400, format!("`{address}` is no address : it starts with https:// or http://.")));
        };
        if !self.build.config.fetch.iter().any(|allowed| host_allowed(allowed, &host)) {
            return Err(Refusal::new(
                403,
                format!("The website does not call `{host}` : add it to data.fetch of site.config.ts."),
            ));
        }
        let method = options.get("method").and_then(Value::as_str).unwrap_or("GET").to_uppercase();
        let mut headers: Vec<(String, String)> = match options.get("headers") {
            Some(Value::Object(headers)) => headers
                .iter()
                .filter_map(|(name, value)| value.as_str().map(|value| (name.clone(), value.to_owned())))
                .collect(),
            _ => Vec::new(),
        };
        let body = match options.get("body") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::String(text)) => text.clone().into_bytes(),
            Some(other) => {
                if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("content-type")) {
                    headers.push(("content-type".to_owned(), "application/json".to_owned()));
                }
                other.to_string().into_bytes()
            }
        };
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "milliseconds, bounded")]
        let timeout = options
            .get("timeout")
            .and_then(Value::as_f64)
            .filter(|millis| *millis > 0.0)
            .map_or(FETCH_TIMEOUT, |millis| std::time::Duration::from_millis(millis.min(120_000.0) as u64));
        let asked = crate::fetch::Asked { method, url: address.to_owned(), headers, body };
        let answered = crate::fetch::request(asked, timeout, FETCH_MOST)
            .await
            .map_err(|error| Refusal::new(502, error.to_string()))?;
        let text = String::from_utf8_lossy(&answered.body).into_owned();
        let parsed = serde_json::from_str::<Value>(&text).ok();
        let headers: serde_json::Map<String, Value> =
            answered.headers.into_iter().map(|(name, value)| (name, Value::String(value))).collect();
        let mut answer = json!({ "status": answered.status, "headers": headers, "body": text });
        if let Some(parsed) = parsed {
            answer["json"] = parsed;
        }
        Ok(answer.to_string())
    }
}

/// The columns of a row a rule gives.
fn keep_fields(row: Bson, fields: Option<&[String]>) -> Bson {
    let (Some(fields), Bson::Document(row)) = (fields, &row) else { return row };
    Bson::Document(
        row.iter()
            .filter(|(name, _)| fields.iter().any(|field| field == *name))
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect(),
    )
}

/// The host of an address of HTTP, in small letters.
fn host_of(address: &str) -> Option<String> {
    let rest = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?.split(':').next()?.to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Whether a host is one a pattern of `data.fetch` names : itself, or `*.example.com` for the hosts under it.
fn host_allowed(pattern: &str, host: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    match pattern.strip_prefix("*.") {
        Some(domain) => host.ends_with(&format!(".{domain}")),
        None => pattern == host,
    }
}

/// What an error says, for a refusal.
fn said(thrown: &crate::error::Thrown) -> String {
    crate::system::indexes::said(thrown)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_fetches_from_the_hosts_its_website_lists() {
        assert_eq!(host_of("https://api.stripe.com/v1/charges").as_deref(), Some("api.stripe.com"));
        assert_eq!(host_of("http://user:pass@Example.com:8080/x").as_deref(), Some("example.com"));
        assert_eq!(host_of("ftp://x"), None);
        assert!(host_allowed("api.stripe.com", "api.stripe.com"));
        assert!(host_allowed("*.example.com", "api.example.com"));
        assert!(!host_allowed("*.example.com", "example.com"));
        assert!(!host_allowed("*.example.com", "evil-example.com"));
        assert!(!host_allowed("api.stripe.com", "api.stripe.com.evil.io"));
    }

    #[test]
    fn the_errors_of_an_api_are_a_refusal_with_their_status() {
        let refusal = refusal_of_errors(&[Bson::Document(doc! { "code": 403, "message": "Not for you." })]);
        assert_eq!((refusal.status, refusal.message.as_str()), (403, "Not for you."));
        assert_eq!(refusal_of_errors(&[Bson::Document(doc! { "message": "x" })]).status, 500);
        let said: Value = serde_json::from_str(&refusal.to_string()).expect("JSON");
        assert_eq!(said["status"], 403);
        assert_eq!(said["errors"][0]["message"], "Not for you.");
    }

    #[test]
    fn a_rule_of_columns_keeps_them_in_a_row_read_by_its_id() {
        let row = Bson::Document(doc! { "a": 1, "b": 2, "password": "x" });
        assert_eq!(
            keep_fields(row.clone(), Some(&["a".to_owned(), "b".to_owned()])),
            Bson::Document(doc! { "a": 1, "b": 2 })
        );
        assert_eq!(keep_fields(row.clone(), None), row);
    }
}
