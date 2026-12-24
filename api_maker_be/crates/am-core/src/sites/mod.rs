//! The APIs of the admin panel (`/api/sites/...`) : API Maker's own collections, read and written by the people
//! who run an installation.
//!
//! The Node.js backend gives every model the same twelve routes (`MongooseModelUtils.initBasicRoutesForModel`)
//! and lets each model add steps before and after them : here the routes are `generic.rs`, the models
//! `models.rs` and their steps `hooks/`. The pages which are no route of a model (signing in, the instances…) are
//! found in the table of `router.rs`, which matches paths the way fastify does. What mongoose
//! does with a document comes from `am-models`, the JavaScript of code which is saved from `am-tsc`.
//!
//! Where the Node.js backend answers a mistake of a caller with an exception and the lines of its own files, the
//! answer here is the error with its message, without the lines.

use std::sync::{Arc, LazyLock};

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_value::js::value::is_truthy;

use crate::app::{App, collection};
use crate::consts::{header, status};
use crate::error::ResponseError;
use crate::instance::Handled;
use crate::request::ApiRequest;
use crate::response::{self, Answer, ByCode, Failed, Form, Slot};

pub mod api_docs;
pub mod code_samples;
pub mod configuration;
pub mod dashboards;
pub mod defaults;
pub(crate) mod definitions;
pub mod deploy;
pub mod engine_hooks;
pub mod generic;
pub mod hooks;
pub mod instances;
pub mod interfaces;
pub mod log_explorer;
pub mod models;
pub mod operate_by_api;
pub mod owner;
pub(crate) mod packages;
pub(crate) mod payload;
pub mod reach;
pub mod router;
pub mod sandbox;
pub mod schedulers;
pub mod schema_tables;
pub mod server_pages;
pub mod settings;
pub mod test_tokens;
pub mod types;
pub mod users;

/// A request for a route of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// The model.
    pub model: models::Model,
    /// What is asked of it.
    pub operation: generic::Operation,
}

impl Route {
    /// The name the requests of the route go by in the log : the method and the path of the model.
    #[must_use]
    pub fn id(self) -> &'static str {
        router::model_route_id(self.model, self.operation)
    }
}

/// The route of a model a request is for, and the parameters of its path (`id`, `field`, `order`). `None` for a
/// path which is no route of a model, or which a page takes before the routes of its model.
#[must_use]
pub fn route(method: &str, path: &str) -> Option<(Route, Document)> {
    match router::find(method, path)? {
        (router::Target::Model(model, operation), params) => Some((Route { model, operation }, params)),
        (router::Target::Page(_) | router::Target::Other, _) => None,
    }
}

fn refused(status: u16, message: &str) -> Answer {
    let body = doc! { "success": false, "errors": [{ "code": i32::from(status), "message": message }] };
    Answer {
        status,
        headers: Vec::new(),
        more: Vec::new(),
        body: am_value::json::document_to_string(&body).into_bytes(),
        kept_as: None,
    }
}

/// A route of a page of the admin panel which is no route of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// `GET /api/sites/instances/:apiPath/get-full-system-information` : the processes of the installation.
    SystemInformation,
    /// `/api/sites/am-test-cases/:apiPath/...` : the runs of the test cases.
    TestCases(crate::test_cases::routes::Name),
    /// `POST /api/sites/am-security-reports/:apiPath/...` : the API Security Report.
    Security(crate::security::routes::Name),
    /// `POST /api/sites/git/:apiPath/...` : the Git page.
    Git(crate::git::routes::Name),
    /// `POST /api/sites/ssr/:apiPath/...` : the SSR Websites page.
    Ssr(crate::ssr::routes::Name),
    /// `POST /api/sites/product-tour/:apiPath/...` : the product tour.
    ProductTour(crate::product_tour::Route),
    /// `POST /api/sites/appearance/:apiPath/...` : the appearance of the panel for a person.
    Appearance(crate::appearance::Route),
    /// `POST /api/sites/database-installer/:apiPath/...` : the Database Installer.
    DatabaseInstaller(crate::db_installer::pages::Route),
    /// `POST /api/sites/secrets-environment/:apiPath/cards` : the secrets of the environment, read-only.
    EnvironmentSecrets,
    /// `POST /api/sites/supabase/:apiPath/...` : the Supabase section of a project's account.
    Supabase(crate::supabase::pages::Route),
    /// A page of the table of routes (`router.rs`).
    Page(router::Page),
}

impl Panel {
    /// Whether the answer of the route is compressed : the routes the Node.js backend gives the
    /// `compressionSettings` of `FastifyUtils` (a threshold of 1024 bytes, and the encodings of `@fastify/compress`
    /// with zstd first).
    #[must_use]
    pub fn compresses(self) -> bool {
        match self {
            Self::Page(router::Page::Types(name)) => name.compresses(),
            Self::Page(router::Page::Instances(name)) => {
                matches!(name, instances::Name::ApiLogs | instances::Name::ConsoleLogs)
            }
            _ => false,
        }
    }

    /// Whether the route takes the files of a form of several parts (`multer` before its handler) : the package of a
    /// version of API Maker sent to the page of its updates.
    #[must_use]
    pub fn takes_files(self) -> bool {
        matches!(self, Self::Page(router::Page::Instances(instances::Name::DeployApiMaker)))
    }

    /// Whether the route is given its body as it came, beside the body read : the deployment hook, whose Git hosts
    /// sign the body they send.
    #[must_use]
    pub fn keeps_raw_body(self) -> bool {
        matches!(self, Self::Page(router::Page::Deploy | router::Page::DeployByPost))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::SystemInformation => "GET /api/sites/instances/get-full-system-information",
            Self::TestCases(name) => name.id(),
            Self::Security(name) => name.id(),
            Self::Git(name) => name.id(),
            Self::Ssr(name) => name.id(),
            Self::ProductTour(route) => route.id(),
            Self::Appearance(route) => route.id(),
            Self::DatabaseInstaller(route) => route.id(),
            Self::EnvironmentSecrets => crate::env_secrets::pages::ID,
            Self::Supabase(route) => route.id(),
            Self::Page(page) => page.id(),
        }
    }
}

/// The route of a page of the admin panel a request is for, with the parameters of its path (`apiPath`).
#[must_use]
pub fn panel_route(method: &str, path: &str) -> Option<(Panel, Document)> {
    if let Some((router::Target::Page(page), params)) = router::find(method, path) {
        return Some((Panel::Page(page), params));
    }
    if let Some((name, params)) = crate::test_cases::routes::Name::of_path(method, path) {
        return Some((Panel::TestCases(name), params));
    }
    if let Some((name, api_path)) = crate::security::routes::Name::of_path(method, path) {
        return Some((Panel::Security(name), doc! { "apiPath": api_path }));
    }
    if let Some((name, api_path)) = crate::git::routes::Name::of_path(method, path) {
        return Some((Panel::Git(name), doc! { "apiPath": api_path }));
    }
    if let Some((name, api_path)) = crate::ssr::routes::Name::of_path(method, path) {
        return Some((Panel::Ssr(name), doc! { "apiPath": api_path }));
    }
    if let Some((route, api_path)) = crate::product_tour::Route::of_path(method, path) {
        return Some((Panel::ProductTour(route), doc! { "apiPath": api_path }));
    }
    if let Some((route, api_path)) = crate::appearance::Route::of_path(method, path) {
        return Some((Panel::Appearance(route), doc! { "apiPath": api_path }));
    }
    if let Some((route, api_path)) = crate::db_installer::pages::Route::of_path(method, path) {
        return Some((Panel::DatabaseInstaller(route), doc! { "apiPath": api_path }));
    }
    if let Some(api_path) = crate::env_secrets::pages::of_path(method, path) {
        return Some((Panel::EnvironmentSecrets, doc! { "apiPath": api_path }));
    }
    if let Some((route, api_path)) = crate::supabase::pages::Route::of_path(method, path) {
        return Some((Panel::Supabase(route), doc! { "apiPath": api_path }));
    }
    if method == "GET"
        && let Some(api_path) = path
            .strip_prefix("/api/sites/instances/")
            .and_then(|rest| rest.strip_suffix("/get-full-system-information"))
            .filter(|api_path| !api_path.is_empty() && !api_path.contains('/'))
    {
        return Some((Panel::SystemInformation, doc! { "apiPath": api_path }));
    }
    None
}

/// A secret value the admin panel sent (a password, the code of a secret) : as it is when it came inside the
/// encrypted channel of the panel, else encrypted for the way with `passCommunication`
/// (`getDecryptedStringAESRandom`). `None` when it can not be read.
pub(crate) fn from_the_panel(app: &App, secure: bool, sent: &str) -> Option<String> {
    if secure {
        return Some(sent.to_owned());
    }
    am_crypto::passphrase::decrypt(am_crypto::passphrase::Cipher::Aes, sent, &app.settings.am.pass_communication).ok()
}

/// A secret value for the admin panel : as it is inside its encrypted channel, else encrypted for the way with
/// `passCommunication` (`getEncryptedStringAESRandom`).
///
/// # Errors
///
/// When the value can not be encrypted.
pub(crate) fn for_the_panel(app: &App, secure: bool, plain: &str) -> Result<String, crate::error::Thrown> {
    if secure {
        return Ok(plain.to_owned());
    }
    am_crypto::passphrase::encrypt(am_crypto::passphrase::Cipher::Aes, plain, &app.settings.am.pass_communication)
        .map_err(|error| crate::error::Thrown::exception(error.to_string()))
}

/// A refusal of the admin panel, kept on the heap : it is the rare way out.
fn boxed(status: u16, message: &str) -> Box<Answer> {
    Box::new(refused(status, message))
}

/// Whether the caller of a route of the admin panel may call it (`JWTVerifyOnRequest`) : the token the process
/// was started with, or the token of a person of the admin panel (signed with `passJWT`) whose password did not
/// change since and whose session stands : what its token says of it. Gives the answer of a refusal.
async fn admitted(app: &App, request: &ApiRequest) -> Result<Option<Document>, Box<Answer>> {
    let authorization = request.header(header::AUTHORIZATION).unwrap_or_default();
    if app.is_access_token(authorization) {
        return Ok(None);
    }
    match person_of_token(app, authorization).await {
        Ok(claims) => {
            users::sessions::seen(app, &claims, &crate::throttle::address_of(request));
            Ok(Some(claims))
        }
        Err(PersonRefused::Text(text)) => Err(boxed(401, text)),
        Err(PersonRefused::Refresh) => Err(boxed(401, "Refresh token can not be used for authorization.")),
        // A token of a person who is not there any more is refused as the Node.js backend refuses it : its check
        // throws on the missing person.
        Err(PersonRefused::Gone) => Err(boxed(401, "Invalid JWT token provided.")),
    }
}

/// Why the token of a person of the admin panel is refused (`validateAuthorizationHeaderOnly`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PersonRefused {
    /// What is thrown, a text.
    Text(&'static str),
    /// The token is a refresh token.
    Refresh,
    /// The person of the token is not there (or could not be read).
    Gone,
}

/// What is refused of a token of a person of the admin panel : no token.
const NO_TOKEN: &str = "Please provide 'authorization' header.";
/// What is refused of a token of a person of the admin panel : not one of this installation, or no more valid.
const EXPIRED: &str = "Please provide valid 'authorization' header. Provided token might be expired.";
/// What is refused of a token of a person of the admin panel : made before its password changed.
const PASSWORD_CHANGED: &str = "Password changed.";

/// What the token of a person who still has its first password ([`users::MUST_CHANGE_PASSWORD`]) is refused : it
/// chooses a password of its own ([`chooses_own_password`]) and reads itself, nothing else. The pages of the panel, the
/// routes of the models, the APIs and the web sockets of the panel all refuse it so.
pub(crate) const CHANGE_PASSWORD_FIRST: &str =
    "Please choose a password of your own first : the password you signed in with works once.";

/// Whether the claims of a token of the panel say that its person still has its first password.
pub(crate) fn must_change_password(claims: Option<&Document>) -> bool {
    claims.and_then(|claims| claims.get(users::MUST_CHANGE_PASSWORD)).is_some_and(is_truthy)
}

/// What a person who still has its first password may ask of the routes of the models : a change of itself which
/// carries a new password (`PUT /api/sites/users/:id`, its own id).
fn chooses_own_password(request: &ApiRequest, route: Route, claims: Option<&Document>) -> bool {
    let own = claims.and_then(|claims| id_of(claims.get("_id")));
    let asked = request.param("id").and_then(|id| ObjectId::parse_str(id).ok());
    route.model == models::Model::Users
        && route.operation == generic::Operation::Change
        && own.is_some()
        && asked == own
        && request.body.as_document().and_then(|body| body.get("password")).is_some_and(is_truthy)
}

impl PersonRefused {
    /// The refusal as a server tells it to its agent ([`person_for_an_agent`]).
    fn said(self) -> Document {
        match self {
            Self::Text(text) => doc! { "refused": "text", "text": text },
            Self::Refresh => doc! { "refused": "refresh" },
            Self::Gone => doc! { "refused": "gone" },
        }
    }

    /// The refusal a server told its agent ([`Self::said`]) : `None` when the server refused nothing. What is not a
    /// refusal the agent knows is taken for a person who is not there.
    pub(crate) fn of_said(said: &Document) -> Option<Self> {
        let refused = said.get_str("refused").ok()?;
        Some(match refused {
            "text" => {
                let text = said.get_str("text").unwrap_or_default();
                let known = [NO_TOKEN, EXPIRED, PASSWORD_CHANGED, users::sessions::ENDED]
                    .into_iter()
                    .find(|known| *known == text);
                known.map_or(Self::Gone, Self::Text)
            }
            "refresh" => Self::Refresh,
            _ => Self::Gone,
        })
    }
}

/// The claims of the token of a person of the admin panel (signed with `passJWT`) whose password did not change
/// since the token was made (`validateAuthorizationHeaderOnly`).
///
/// An agent is given no password of a person ([`crate::data_store`] hides it from what its server answers it) : it
/// checks the token itself, and asks its server to check the person of the token ([`crate::agent::PERSON_ELSEWHERE`]).
/// The code a request of the panel runs (API Testing) calls APIs with the token of the panel (`g.sys`) : its agent
/// answered those calls « Password changed. ».
pub(crate) async fn person_of_token(app: &App, token: &str) -> Result<Document, PersonRefused> {
    person_now(app, token).await.map(|(claims, _)| claims)
}

/// A person of the admin panel, as it is kept now : what its token says is as old as the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PersonNow {
    id: ObjectId,
    is_root: bool,
}

impl PersonNow {
    /// Whether the person reaches this account : it is its own, or the person is the root user ([`reach`]).
    pub(crate) fn reaches(self, account: Option<ObjectId>) -> bool {
        self.is_root || account == Some(self.id)
    }
}

/// [`person_of_token`], with the person as it is now.
pub(crate) async fn person_now(app: &App, token: &str) -> Result<(Document, PersonNow), PersonRefused> {
    let claims = claims_of_person(app, token)?;
    let is_root = match app.agent.as_deref() {
        Some(agent) => agent.is_root_elsewhere(token).await?,
        None => is_root_now(app, &claims).await?,
    };
    let id = id_of(claims.get("_id")).ok_or(PersonRefused::Gone)?;
    Ok((claims, PersonNow { id, is_root }))
}

/// The claims of a token of a person of the admin panel : signed with `passJWT`, still valid, no refresh token, and
/// with what a token of a person says.
fn claims_of_person(app: &App, token: &str) -> Result<Document, PersonRefused> {
    if token.is_empty() {
        return Err(PersonRefused::Text(NO_TOKEN));
    }
    let expired = PersonRefused::Text(EXPIRED);
    let now = bson::DateTime::now().timestamp_millis() / 1000;
    let Ok(payload) = am_crypto::jwt::verify(token, app.settings.am.pass_jwt.as_bytes(), &app.token_checks(), now)
    else {
        return Err(expired);
    };
    let Bson::Document(claims) = am_value::json5::from_json(payload) else { return Err(expired) };
    if claims.get("__isRefreshToken").is_some_and(is_truthy) {
        return Err(PersonRefused::Refresh);
    }
    let field = |name: &str| claims.get(name).filter(|value| is_truthy(value));
    let (Some(_), Some(_), Some(email)) = (field("_id"), field("active"), field("email")) else {
        return Err(expired);
    };
    // The email is a text : a token is read as JSON, and what it holds goes to the database as it is.
    if !matches!(email, Bson::String(_)) {
        return Err(expired);
    }
    Ok(claims)
}

/// Refuses the claims of a token ([`claims_of_person`]) unless the person they were made for is still there, in use, with the
/// password the token says, and the session of the token stands ([`users::sessions::stands`]) : one which
/// ended is refused with [`users::sessions::ENDED`] before its token runs out. Gives whether the person is the root user.
async fn is_root_now(app: &App, claims: &Document) -> Result<bool, PersonRefused> {
    let (Some(id), Ok(email)) = (claims.get("_id"), claims.get_str("email")) else {
        return Err(PersonRefused::Text(EXPIRED));
    };
    let person = app
        .find_one(collection::USERS, doc! { "email": email, "active": true })
        .await
        .map_err(|_| PersonRefused::Gone)?;
    let Some(person) = person else { return Err(PersonRefused::Gone) };
    // The person of that email is the one the token was made for : not somebody who has the email now.
    if id_of(person.get("_id")).is_none() || id_of(person.get("_id")) != id_of(Some(id)) {
        return Err(PersonRefused::Gone);
    }
    if !is_password_of(app, claims.get_str("password").ok(), &person) {
        return Err(PersonRefused::Text(PASSWORD_CHANGED));
    }
    users::sessions::stands(app, claims, &person).await?;
    Ok(person.get_str("userType").ok() == Some("ROOT"))
}

/// What a server answers the agent of a runner which asks it to check the person of a token of the admin panel
/// ([`crate::agent::PERSON_ELSEWHERE`]) : whether the person is the root user, when the token stands for its person as it is
/// now, else the refusal ([`PersonRefused::said`]). The server checks the whole token itself, as for a request it answers, and
/// nothing else of the person goes back.
///
/// `agent` is what the server started the agent for ([`am_sandbox::There::agent`] of its runner).
///
/// # Errors
///
/// The ask of no agent the server started, or of the agent of a sandbox started for no account.
pub(crate) async fn person_for_an_agent(
    app: &App,
    agent: Option<&am_sandbox::AgentOf>,
    asked: &Document,
) -> Result<Document, String> {
    let Some(agent) = agent else {
        return Err(
            "The server checks the person of a token of the admin panel only for the agent of a runner it started."
                .to_owned(),
        );
    };
    if !agent.native && ObjectId::parse_str(&agent.account).is_err() {
        return Err("The agent of this sandbox was started for no account : no token is checked for it.".to_owned());
    }
    let checked = match claims_of_person(app, asked.get_str("token").unwrap_or_default()) {
        Ok(claims) => is_root_now(app, &claims).await,
        Err(refused) => Err(refused),
    };
    Ok(match checked {
        Ok(true) => doc! { crate::agent::IS_ROOT: true },
        Ok(false) => Document::new(),
        Err(refused) => refused.said(),
    })
}

/// What marks what a token of a person says of its password, and the letters of the hash after it.
const PASSWORD_STAMP: &str = "amfp1:";
const PASSWORD_STAMP_LETTERS: usize = 64;

/// What the token of a person says of its password : a keyed hash (HMAC-SHA256, its key the secret the tokens are
/// signed with) of what the database keeps of the password. It changes when the password does, which is all a
/// token needs to know of it. Nothing for a person without a password.
///
/// A token is read by whoever holds it (the browser keeps it, and what the sign in answers), so it holds neither
/// the password nor the text the database keeps of it : that text is the password, encrypted with a key of the
/// installation, and the same for the same password.
pub(crate) fn password_stamp(app: &App, stored: Option<&str>) -> Option<String> {
    let stored = stored.filter(|stored| !stored.is_empty())?;
    let hashed = format!("am-panel-password:{stored}");
    let hash = am_crypto::hash::hmac_sha256_hex(app.settings.am.pass_jwt.as_bytes(), hashed.as_bytes());
    Some(format!("{PASSWORD_STAMP}{hash}"))
}

/// Whether what a token says of the password of its person is the password the person has now.
///
/// A token made before tokens carried a stamp says the password as the database keeps it : it is compared as it
/// was then, decrypted, so who signed in before an update of the server stays signed in. Its refresh token gives
/// tokens of today ([`users::Name::RefreshToken`]).
pub(crate) fn is_password_of(app: &App, said: Option<&str>, person: &Document) -> bool {
    let stored = person.get_str("password").ok();
    let is_stamp = said
        .and_then(|said| said.strip_prefix(PASSWORD_STAMP))
        .is_some_and(|hash| hash.len() == PASSWORD_STAMP_LETTERS && hash.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if is_stamp {
        let now = password_stamp(app, stored).unwrap_or_default();
        return !now.is_empty() && am_crypto::hash::same_secret(now.as_bytes(), said.unwrap_or_default().as_bytes());
    }
    let key = &app.settings.am.pass_db_encrypt_decrypt;
    let plain =
        |kept: Option<&str>| kept.and_then(|kept| am_crypto::fixed_iv::decrypt(kept, key).ok()).unwrap_or_default();
    am_crypto::hash::same_secret(plain(said).as_bytes(), plain(stored).as_bytes())
}

/// The answer to a request whose headers API Maker gives a meaning to are not what they can be
/// (`ValidateHeadersOnRequest`) : checked after the token, as that hook runs after `JWTVerifyOnRequest`.
fn refused_headers(app: &Arc<App>, request: &ApiRequest) -> Option<Handled> {
    let refused = crate::instance::refuse_invalid_headers(request)?;
    let wanted = request.header(header::CONTENT_TYPE_RESPONSE);
    Some(match refused.into_answer_as(app, wanted) {
        Ok(answer) => Handled::Answer(answer),
        Err(what) => Handled::NotDone(what),
    })
}

/// Who asks a page of the admin panel, once the page lets it through.
struct Admitted {
    /// The person of the token : nobody for the token of the process, and on a page open to all.
    person: Option<Document>,
    /// What it reaches.
    asker: reach::Asker,
}

/// Lets the caller of a page of the admin panel through : its token, its headers, then the account its path
/// names. Nothing of the body is read for this. Gives the answer of a refusal.
async fn admit(app: &Arc<App>, request: &ApiRequest, panel: Panel) -> Result<Admitted, Box<Handled>> {
    let public = matches!(panel, Panel::Page(page) if page.is_public());
    let person = if public {
        None
    } else {
        match admitted(app, request).await {
            Ok(person) => person,
            Err(refusal) => return Err(Box::new(Handled::Answer(*refusal))),
        }
    };
    // A person who still has its first password reads itself, and chooses its own (a route of the model of the
    // people) : no other page.
    if must_change_password(person.as_ref()) && panel != Panel::Page(router::Page::Users(users::Name::UserInfo)) {
        return Err(Box::new(Handled::Answer(*boxed(403, CHANGE_PASSWORD_FIRST))));
    }
    if let Some(refused) = refused_headers(app, request) {
        return Err(Box::new(refused));
    }
    // Who asks, as it is kept today : a person of the panel asks for its own account only. A page open to all has
    // nobody who asks : what it gives is guarded by what its address holds (a token, a secret).
    let asker = if public {
        reach::Asker::everything()
    } else {
        match reach::Asker::of_person(app, person.as_ref()).await {
            Ok(asker) => asker,
            Err(_) => return Err(Box::new(Handled::Answer(*boxed(401, "Invalid JWT token provided.")))),
        }
    };
    if let Err(refused) = asker.admit_page(&request.params) {
        return Err(Box::new(answer_of(request, panel, Err(refused), &[])));
    }
    Ok(Admitted { person, asker })
}

/// The answer to a caller a page of the admin panel does not let through, `None` for one it lets through. It is
/// known before the body of the request is used : the files of a form are written for a caller of the page only
/// (the Node.js backend checks the token `onRequest`, multer is a step of the route after it).
pub async fn refused_caller(app: &Arc<App>, request: &ApiRequest, panel: Panel) -> Option<Handled> {
    admit(app, request, panel).await.err().map(|refused| *refused)
}

/// Answers a request for a route of a page of the admin panel.
pub async fn panel(app: &Arc<App>, request: ApiRequest, panel: Panel) -> Handled {
    let Admitted { person, asker } = match admit(app, &request, panel).await {
        Ok(admitted) => admitted,
        Err(refused) => return *refused,
    };
    let api_path = request.param("apiPath").unwrap_or_default().to_owned();
    let mut warnings: Vec<Document> = Vec::new();
    // Boxed : the future of every page of the panel together is 16 KB, which would be moved at every level.
    let done = crate::boxed(page(app, &request, panel, person.as_ref(), &asker, &api_path, &mut warnings)).await;
    answer_of(&request, panel, done, &warnings)
}

/// The answer of a page : what it gave, or what was thrown, as the pages of its kind answer it.
fn answer_of(
    request: &ApiRequest,
    panel: Panel,
    done: Result<Answered, crate::error::Thrown>,
    warnings: &[Document],
) -> Handled {
    let done = match done {
        Ok(Answered::Data(data)) => Ok(data),
        Ok(Answered::File(sending)) => return Handled::File(sending),
        Err(thrown) => Err(thrown),
    };
    if matches!(&done, Ok(Bson::String(text)) if text == NOTHING) {
        return Handled::Answer(Answer {
            status: 200,
            headers: vec![("content-type", String::new())],
            more: Vec::new(),
            body: Vec::new(),
            kept_as: None,
        });
    }
    if let Ok(Bson::Document(answer)) = &done
        && answer.len() == 1
        && let Some(value) = answer.get(RAW)
    {
        let body = am_value::json::to_string(value).into_bytes();
        let headers = vec![("content-type", "application/json; charset=utf-8".to_owned())];
        return Handled::Answer(Answer { status: 200, headers, more: Vec::new(), body, kept_as: None });
    }
    let mut envelope = match done {
        Ok(data) => response::success(Slot::Value(data), Slot::Absent, &[], &Document::new(), warnings),
        Err(crate::error::Thrown::NotDone(what)) => return Handled::NotDone(what),
        // The pages of the instances and of the settings answer what was thrown as every API does
        // (`getErrorResponse`) : with its stack and the fields of the error of a driver.
        // The pull answers what it caught as it is, with the status 400 (`syncBranchApi`).
        Err(crate::error::Thrown::Errors(mut errors))
            if matches!(panel, Panel::Git(_))
                && errors.first().is_some_and(|first| first.contains_key(crate::git::routes::RAW_400)) =>
        {
            if let Some(first) = errors.first_mut() {
                first.remove(crate::git::routes::RAW_400);
            }
            let mut envelope = response::Envelope::new();
            envelope.insert("success", false);
            envelope.insert("statusCode", 400);
            envelope.insert("data", Bson::Null);
            envelope.insert("logs", Bson::Null);
            envelope.insert("errors", errors);
            envelope.insert("warnings", Bson::Null);
            envelope
        }
        // The Git page answers what it caught with its stack (`getErrorsFromException`).
        Err(thrown) if matches!(panel, Panel::Git(_)) => response::failure(instances::errors_of(thrown), Failed::EARLY),
        Err(thrown) if matches!(panel, Panel::Page(page) if page.catches().is_some()) => match thrown {
            crate::error::Thrown::Exception(exception) if matches!(panel, Panel::Page(page) if page.catches() == Some(false)) =>
            {
                return Handled::Answer(instances::uncaught(*exception));
            }
            thrown => response::failure(instances::errors_of(thrown), Failed::EARLY),
        },
        Err(thrown) => {
            // The errors as the routes of the panel answer them : without the lines of a stack.
            let mut errors = match thrown {
                crate::error::Thrown::Errors(errors) => errors,
                other => vec![doc! { "message": crate::system::indexes::said(&other) }],
            };
            for error in &mut errors {
                error.remove("stack");
            }
            response::failure(errors, Failed::EARLY)
        }
    };
    let form = Form {
        with_meta: false,
        request_id: None,
        code_exec_id: None,
        wanted: request.header(header::CONTENT_TYPE_RESPONSE),
        by_code: &ByCode::default(),
        must_answer: true,
        fills: None,
    };
    match response::write_as(&mut envelope, &form) {
        Ok(answer) => Handled::Answer(answer),
        Err(what) => Handled::NotDone(what),
    }
}

/// What a page gives : the data of its answer, or a file which is sent as it is.
enum Answered {
    /// The data of the answer.
    Data(Bson),
    /// A file of the server.
    File(Box<crate::files::Sending>),
}

/// Does what a page of the admin panel asks, for an asker who was let through to the account of its path.
#[am_boxed::boxed]
async fn page(
    app: &Arc<App>,
    request: &ApiRequest,
    panel: Panel,
    person: Option<&Document>,
    asker: &reach::Asker,
    api_path: &str,
    warnings: &mut Vec<Document>,
) -> Result<Answered, crate::error::Thrown> {
    let data = match panel {
        Panel::SystemInformation => crate::nodes::full_system_information(app, api_path).await,
        Panel::TestCases(name) => crate::test_cases::routes::handle(app, request, name, api_path).await,
        Panel::Security(name) => crate::security::routes::handle(app, request, name, api_path, person).await,
        Panel::Git(name) => crate::git::routes::handle(app, request, name, api_path).await,
        Panel::Ssr(name) => crate::ssr::routes::handle(app, request, name, api_path, person).await,
        Panel::ProductTour(route) => {
            crate::boxed(crate::product_tour::handle(app, request, route, api_path, person)).await
        }
        Panel::Appearance(route) => {
            crate::boxed(crate::appearance::handle(app, request, route, api_path, person)).await
        }
        Panel::DatabaseInstaller(route) => {
            crate::boxed(crate::db_installer::pages::handle(app, request, route, person)).await
        }
        Panel::EnvironmentSecrets => crate::env_secrets::pages::handle(app, api_path).await,
        Panel::Supabase(route) => {
            crate::boxed(crate::supabase::pages::handle(app, request, route, api_path, person)).await
        }
        Panel::Page(router::Page::Users(name)) => users::handle(app, request, name, person).await,
        Panel::Page(router::Page::Instances(name)) => {
            instances::handle(app, request, name, person, asker, warnings).await
        }
        Panel::Page(router::Page::Settings(name)) => settings::handle(app, request, name, person).await,
        Panel::Page(router::Page::Configuration(name)) => configuration::handle(app, request, name, person).await,
        Panel::Page(router::Page::Types(name)) => types::handle(app, request, name).await,
        Panel::Page(router::Page::Defaults(name)) => defaults::handle(app, request, name, asker).await,
        Panel::Page(router::Page::Logs(name)) => log_explorer::handle(app, request, name, person).await,
        Panel::Page(router::Page::Dashboards(name)) => dashboards::handle(app, request, name).await,
        Panel::Page(router::Page::TestTokens(name)) => test_tokens::handle(app, request, name, person).await,
        Panel::Page(router::Page::Sandbox(name)) => sandbox::handle(app, request, name, person).await,
        Panel::Page(router::Page::Servers(server_pages::Name::DownloadLogs)) => {
            return server_pages::download(app, request).await.map(|sending| Answered::File(Box::new(sending)));
        }
        Panel::Page(router::Page::Servers(name)) => server_pages::handle(app, request, name).await,
        Panel::Page(router::Page::CodeSamples(name)) => code_samples::handle(app, request, name).await,
        Panel::Page(router::Page::Deploy | router::Page::DeployByPost) => deploy::handle(app, request).await,
        Panel::Page(router::Page::EngineHooks(name)) => engine_hooks::handle(app, request, name, person).await,
        Panel::Page(router::Page::OperateByApi) => operate_by_api::handle(app, request).await,
    };
    data.map(Answered::Data)
}

/// Answers a request for a route of a model : the token of the panel, then the route with the steps of its
/// model (`generic::run`).
pub async fn handle(app: &Arc<App>, request: ApiRequest, route: Route) -> Handled {
    let person = match admitted(app, &request).await {
        Ok(person) => person,
        Err(refusal) => return Handled::Answer(*refusal),
    };
    if must_change_password(person.as_ref()) && !chooses_own_password(&request, route, person.as_ref()) {
        return Handled::Answer(refused(403, CHANGE_PASSWORD_FIRST));
    }
    if let Some(refused) = refused_headers(app, &request) {
        return refused;
    }
    let mut call = generic::Call::new(route.model, route.operation);
    call.id = request.param("id").map(str::to_owned);
    call.field = request.param("field").map(str::to_owned);
    call.order = request.param("order").map(str::to_owned);
    call.query = request.query.as_document().cloned().unwrap_or_default();
    call.body = request.body.clone();
    call.headers = request.headers.clone();
    call.person = person;
    call.secure = request.secure;
    let mut envelope = generic::run(app, &mut call).await;
    let form = Form {
        with_meta: false,
        request_id: None,
        code_exec_id: None,
        wanted: request.header(header::CONTENT_TYPE_RESPONSE),
        by_code: &ByCode::default(),
        must_answer: true,
        fills: None,
    };
    match response::write_as(&mut envelope, &form) {
        Ok(answer) => Handled::Answer(answer),
        Err(what) => Handled::NotDone(what),
    }
}

/// The time the models were loaded, which a schema can have as a default.
static STARTED: LazyLock<bson::DateTime> = LazyLock::new(bson::DateTime::now);

/// Runs `work` with what `am-models` needs to make documents.
pub(crate) fn with_models<T>(work: impl FnOnce(&mut am_models::Context<'_>) -> T) -> T {
    let mut new_id = ObjectId::new;
    let mut context = am_models::Context { now: bson::DateTime::now(), started: *STARTED, new_id: &mut new_id };
    work(&mut context)
}

/// An id a caller wrote, when it is one (24 hex digits).
pub(crate) fn id_of(value: Option<&Bson>) -> Option<ObjectId> {
    match value {
        Some(Bson::ObjectId(id)) => Some(*id),
        Some(Bson::String(text)) if text.len() == 24 => ObjectId::parse_str(text).ok(),
        _ => None,
    }
}

/// Tells every process, this one too, that a collection was written.
#[am_boxed::boxed]
pub(crate) async fn written(app: &App, collection: &str) {
    app.meta.cache().invalidate(collection);
    crate::db::forget(collection);
    app.events.collection_written(collection).await;
}

/// A new id for a document which has none, as the Node.js backend makes them (a ULID) : the time, then chance.
pub(crate) fn new_guid() -> String {
    const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let mut out = String::with_capacity(26);
    let millis = u64::try_from(bson::DateTime::now().timestamp_millis()).unwrap_or(0);
    for position in (0..10).rev() {
        out.push(char::from(LETTERS[((millis >> (position * 5)) & 31) as usize]));
    }
    let mut chance = [0_u8; 16];
    if getrandom::fill(&mut chance).is_err() {
        // Without the random numbers of the system : the ones two new ids are made of.
        let (first, second) = (ObjectId::new().bytes(), ObjectId::new().bytes());
        chance[..12].copy_from_slice(&first);
        chance[12..].copy_from_slice(&second[8..]);
    }
    for byte in chance {
        out.push(char::from(LETTERS[usize::from(byte & 31)]));
    }
    out
}

/// A new UUID made by chance (`crypto.randomUUID`) : version 4, in lower case.
pub(crate) fn new_uuid() -> String {
    let mut bytes = [0_u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        // Without the random numbers of the system : the ones two new ids are made of.
        let (first, second) = (ObjectId::new().bytes(), ObjectId::new().bytes());
        bytes[..12].copy_from_slice(&first);
        bytes[12..].copy_from_slice(&second[8..]);
    }
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &hex[..8], &hex[8..12], &hex[12..16], &hex[16..20], &hex[20..])
}

/// What a page gives when the Node.js backend answers nothing at all (a route which returns without a reply) :
/// an empty answer, without a kind of content.
pub(crate) const NOTHING: &str = "\u{0}nothing";

/// The field of the answer of a page which is written as it is, as JSON, without the envelope of the APIs : a route
/// of the Node.js backend which returns its object to fastify ([`raw`]).
pub(crate) const RAW: &str = "\u{0}raw";

/// An answer written as it is ([`RAW`]).
pub(crate) fn raw(value: Bson) -> Bson {
    Bson::Document(doc! { RAW: value })
}

/// Letters and digits picked by chance (`randomstring.generate(length)`).
pub(crate) fn random_text(length: usize) -> String {
    const LETTERS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let mut out = String::with_capacity(length);
    while out.len() < length {
        let mut chance = [0_u8; 32];
        if getrandom::fill(&mut chance).is_err() {
            chance[..12].copy_from_slice(&ObjectId::new().bytes());
        }
        // Only the bytes which fall evenly on the letters : 248 is 4 times 62.
        for byte in chance.into_iter().filter(|byte| *byte < 248) {
            if out.len() == length {
                break;
            }
            out.push(char::from(LETTERS[usize::from(byte % 62)]));
        }
    }
    out
}

/// What the Node.js backend says when a unique index refuses a document, index by index, in the order it looks
/// (`IndexUtils.indexMap` : `assets/index_messages.json`, where the message of a new unique index is added).
static INDEX_MESSAGES: LazyLock<Vec<(String, String)>> = LazyLock::new(|| {
    let Ok(entries) = serde_json::from_str::<Vec<serde_json::Value>>(include_str!("../../assets/index_messages.json"))
    else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| Some((entry["index"].as_str()?.to_owned(), entry["message"].as_str()?.to_owned())))
        .collect()
});

/// What a caller is told when API Maker's own database refuses a write (`getErrorsArray`) : for a document a
/// unique index refuses, the words of that index.
pub(crate) fn refused_by_database(error: &am_internal_db::Error) -> ResponseError {
    let refused = error.code().map(|code| (code, error.message()));
    match refused {
        Some((11000, text)) => {
            let message = INDEX_MESSAGES
                .iter()
                .find(|(index, _)| text.contains(index.as_str()))
                .map_or_else(|| text.clone(), |(_, message)| message.clone());
            doc! { "message": message, "code": status::BAD_REQUEST }
        }
        Some((_, text)) => doc! { "message": text },
        None => doc! { "message": error.to_string() },
    }
}

#[cfg(test)]
mod installation_tests;

#[cfg(test)]
mod accounts_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_uuid_is_of_version_4() {
        let uuid = new_uuid();
        assert_eq!(uuid.len(), 36);
        let parts: Vec<&str> = uuid.split('-').collect();
        assert_eq!(parts.iter().map(|part| part.len()).collect::<Vec<_>>(), [8, 4, 4, 4, 12]);
        assert!(parts[2].starts_with('4'), "{uuid}");
        assert!(matches!(parts[3].as_bytes()[0], b'8' | b'9' | b'a' | b'b'), "{uuid}");
        assert!(uuid.bytes().all(|byte| byte == b'-' || byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase()));
        assert_ne!(uuid, new_uuid());
    }

    #[test]
    fn a_new_guid_is_a_ulid() {
        let guid = new_guid();
        assert_eq!(guid.len(), 26);
        assert!(guid.bytes().all(|byte| b"0123456789ABCDEFGHJKMNPQRSTVWXYZ".contains(&byte)), "{guid}");
        assert_ne!(guid, new_guid());
        assert!(guid.starts_with("01"), "the time of now starts with 01 : {guid}");
    }
}
