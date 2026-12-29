//! Edge Functions : `/functions/v1/<name>`, answered as Supabase's gateway answers, the function run by Deno ([`worker`]),
//! in a sandbox of the project or as a process of this machine ([`home`], [`deno`]).
//!
//! What the gateway does, before the function (recorded against Supabase CLI 3.6) :
//! - A CORS preflight is answered there, as for every endpoint (`super::gateway_preflight`) ; another `OPTIONS` goes
//!   to the function.
//! - A name no function has : `404`, `Function not found`.
//! - `verify_jwt` (the default) : a JWT of the project in `Authorization: Bearer`, or in `apikey` when there is no
//!   `Authorization` ; a publishable or secret key in `apikey` passes as well. Else `401` with `sb-error-code`.
//!
//! A function is found in `api_maker/edge_functions/<name>/` (what the importer writes : Edge Functions are not
//! custom APIs, so they are outside `src/`), then in `supabase/functions/<name>/` (a project not imported yet), or
//! where `[functions.<name>] entrypoint` says. Its packages (`npm:`, `jsr:`, `https:`) are the ones its code names, with
//! the settings it has on Supabase : `[functions.<name>] import_map`, its `deno.json`, its `import_map.json`, the
//! `import_map.json` or `deno.json` of all functions, the `deno.json` beside Supabase's settings.
//!
//! An answer is sent on as the function makes it (server-sent events, a long text of a model), and a function may be
//! a WebSocket ([`socket`]).

pub mod deno;
pub mod files;
pub mod home;
pub mod process;
pub mod settings;
pub mod worker;

use std::path::{Path, PathBuf};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::{BodyExt as _, Full};
use serde_json::{Value, json};

use super::{Answer, Asked, Context, Reply};
use worker::{Code, NotUp, Place};

/// How long a function may take until it answers, unless `[edge_runtime] timeout` says it (Supabase's limit : 150 s).
const PATIENCE: i64 = 150;
/// How long a function which did not answer in time may take to say that it still runs.
const ALIVE_WITHIN: Duration = Duration::from_secs(3);
/// The folder of the Edge Functions in the project folder (`api_maker/edge_functions/`).
pub const FOLDER: &str = "edge_functions";
/// The files a function may start from.
pub(super) const ENTRIES: [&str; 6] = ["index.ts", "index.js", "index.mts", "index.mjs", "index.tsx", "index.jsx"];

/// Answers a request below `/functions/v1/`.
pub async fn handle(context: &Context, asked: &Asked, now: i64) -> Answer {
    let (name, code) = match admitted(context, asked, now) {
        Ok(found) => found,
        Err(refused) => return refused.into(),
    };
    // Twice : a function which had nothing to do may end while it is asked.
    for last in [false, true] {
        let at = match context.functions.place(context, &name, &code).await {
            Ok(at) => at,
            Err(why) => return not_started(&name, &why).into(),
        };
        match forward(context, &at, asked).await {
            Ok(answer) => return answer,
            Err(Failed::NotThere) if !last => context.functions.ends(&name, &at).await,
            Err(Failed::TooLong(patience)) => {
                tracing::warn!(function = %name, "functions : no answer within {} s", patience.as_secs());
                if !is_alive(&at).await {
                    tracing::warn!(function = %name, "functions : it does not give way any more : it is ended");
                    context.functions.kill(&name, &at).await;
                }
                let message = "Worker failed to respond due to a resource limit (please check logs)";
                return failed_with(546, "WORKER_LIMIT", message).into();
            }
            Err(failed) => {
                tracing::warn!(?failed, function = %name, "functions : the call failed");
                if matches!(failed, Failed::NotThere) {
                    // It runs and listens no more : the next call starts it.
                    context.functions.kill(&name, &at).await;
                }
                break;
            }
        }
    }
    exited().into()
}

/// The answer in place of a function which gave none.
fn failed_with(status: u16, code: &str, message: &str) -> Reply {
    let mut reply = Reply::json(status, &json!({ "code": code, "message": message }));
    // (Supabase's says no charset.)
    reply.headers.iter_mut().for_each(|(_, kind)| "application/json".clone_into(kind));
    reply
}

fn exited() -> Reply {
    failed_with(500, "WORKER_ERROR", "Function exited due to an error (please check logs)")
}

fn not_started(name: &str, why: &NotUp) -> Reply {
    tracing::warn!(function = name, "functions : it does not start : {why}");
    match why {
        NotUp::Threw(_) => exited(),
        NotUp::Broken(_) => failed_with(503, "BOOT_ERROR", "Function failed to start (please check logs)"),
    }
}

/// The function a request is for, once the gateway lets it through.
fn admitted(context: &Context, asked: &Asked, now: i64) -> Result<(String, Code), Reply> {
    let rest = asked.path.strip_prefix("/functions/v1").unwrap_or_default();
    if rest.is_empty() {
        return Err(super::no_service());
    }
    let name = rest.trim_start_matches('/').split('/').next().unwrap_or_default();
    let code = code_of(context, name).ok_or_else(not_found)?;
    // A preflight is answered before (`super::gateway_preflight`) ; another `OPTIONS` goes to the function, unchecked.
    let verify =
        asked.method != "OPTIONS" && context.project.functions.get(name).is_none_or(|settings| settings.verify_jwt);
    if verify {
        verify_jwt(context, asked, now)?;
    }
    Ok((name.to_owned(), code))
}

/// Has a function ready to be called : what calls one within a time of its own (a hook of Auth, a webhook) does not count
/// its start, which may fetch packages.
///
/// # Errors
///
/// Why it does not start.
pub async fn ready(context: &Context, name: &str) -> Result<(), String> {
    let code = code_of(context, name).ok_or_else(|| format!("no function is named {name}"))?;
    context.functions.place(context, name, &code).await.map(|_| ()).map_err(|why| why.to_string())
}

/// Fetches what the functions of a project need, one after the other : their sandbox or Deno, then the packages of each.
/// Said in the log of the engine, where a function which can not be loaded is seen before somebody calls it.
pub async fn fetch(context: &Context) {
    let names = names(context);
    if names.is_empty() {
        return;
    }
    let home = match context.functions.prepare(context).await {
        Ok(home) => home,
        Err(why) => {
            tracing::warn!("functions : {why}");
            return;
        }
    };
    for name in &names {
        let Some(code) = code_of(context, name) else { continue };
        if let Err(why) = context.functions.fetch(context, name, &code).await {
            tracing::warn!(function = %name, "functions : it can not be loaded : {why}");
        }
    }
    tracing::info!("✅ Edge Functions of the project, {home} : {}", names.join(", "));
}

fn not_found() -> Reply {
    Reply {
        status: 404,
        headers: vec![
            ("content-type".to_owned(), "text/plain; charset=UTF-8".to_owned()),
            ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ],
        body: Bytes::from_static(b"Function not found"),
    }
}

/// A refusal of the gateway : `401`, its code in the body and in `sb-error-code`.
fn refusal(code: &str, message: &str) -> Reply {
    Reply {
        status: 401,
        headers: vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("sb-error-code".to_owned(), code.to_owned()),
            ("access-control-expose-headers".to_owned(), "sb-error-code".to_owned()),
            ("access-control-allow-origin".to_owned(), "*".to_owned()),
        ],
        body: Bytes::from(json!({ "code": code, "message": message, "msg": message }).to_string()),
    }
}

/// `verify_jwt` : the caller has a JWT of the project, or a publishable or secret key.
fn verify_jwt(context: &Context, asked: &Asked, now: i64) -> Result<(), Reply> {
    let after_the_word = |value: &str| -> Option<String> {
        let rest = value.strip_prefix("Bearer").or_else(|| value.strip_prefix("bearer"))?;
        rest.starts_with(char::is_whitespace).then(|| rest.trim().to_owned())
    };
    let token = match asked.header("authorization") {
        Some("") => return Err(refusal("UNAUTHORIZED_NO_AUTH_HEADER", "Missing authorization header")),
        Some(value) => match after_the_word(value) {
            Some(token) => token,
            // (Supabase's gateway takes a token which stands there alone.)
            None if value.split('.').count() == 3 && !value.contains(' ') => value.to_owned(),
            None => return Err(refusal("UNAUTHORIZED_INVALID_JWT_FORMAT", "Invalid JWT format")),
        },
        None => match asked.header("apikey").map(str::trim) {
            None | Some("") => return Err(refusal("UNAUTHORIZED_NO_AUTH_HEADER", "Missing authorization header")),
            Some(key) if context.keys.publishable.iter().chain(&context.keys.secret).any(|known| known == key) => {
                return Ok(());
            }
            Some(key) => key.to_owned(),
        },
    };
    // A key of the project in `Authorization`, with a key of the project in `apikey` : Supabase's gateway gives the
    // function the JWT it stands for. Without `apikey` it passes the key on as it came, and the key is no JWT.
    let opaque = |text: &str| context.keys.publishable.iter().chain(&context.keys.secret).any(|known| known == text);
    if opaque(&token) && asked.header("apikey").map(str::trim).is_some_and(opaque) {
        return Ok(());
    }
    context.keys.function_claims(&token, now).map(|_| ()).map_err(|refused| refusal(refused.code(), &refused.message()))
}

/// The file a function starts from, when there is such a function.
#[must_use]
pub fn entry_of(context: &Context, name: &str) -> Option<PathBuf> {
    if name.is_empty()
        || name.starts_with('_')
        || name.starts_with('.')
        || name.contains(['\\', ':'])
        || name.contains("..")
    {
        return None;
    }
    let app = context.folder.parent()?;
    let settings = context.project.functions.get(name);
    if settings.is_some_and(|settings| !settings.enabled) {
        return None;
    }
    if let Some(entry) = settings.and_then(|settings| settings.entrypoint.as_deref())
        && let Some(file) = named_file(context, entry)
    {
        return Some(file);
    }
    [context.folder.join(FOLDER).join(name), app.join("supabase").join("functions").join(name)]
        .into_iter()
        .filter(|folder| is_named(folder, name))
        .find_map(|folder| ENTRIES.iter().map(|entry| folder.join(entry)).find(|file| file.is_file()))
}

/// Whether a folder has this very name : macOS and Windows find `Mail` when `mail` is asked for, and the server of tomorrow does
/// not.
fn is_named(folder: &Path, name: &str) -> bool {
    if !cfg!(any(target_os = "macos", windows)) || folder.is_symlink() {
        return true;
    }
    folder.canonicalize().is_ok_and(|real| real.file_name().is_some_and(|real| real == name))
}

/// The names of the functions of a project.
#[must_use]
pub fn names(context: &Context) -> Vec<String> {
    let Some(app) = context.folder.parent() else { return Vec::new() };
    let mut found: Vec<String> = [context.folder.join(FOLDER), app.join("supabase").join("functions")]
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| entry_of(context, name).is_some())
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The folders the functions of a project are in : what the importer wrote, what is not imported yet.
fn roots(context: &Context) -> Vec<PathBuf> {
    let mut roots = vec![context.folder.join(FOLDER)];
    roots.extend(context.folder.parent().map(|app| app.join("supabase").join("functions")));
    roots
}

/// A file Supabase's settings name (`./functions/x/main.ts`, a path of the folder of those settings) : the one the importer
/// wrote from it, else itself.
fn named_file(context: &Context, path: &str) -> Option<PathBuf> {
    let path = Path::new(path).components().filter(|part| !matches!(part, std::path::Component::CurDir));
    let path: PathBuf = path.collect();
    let imported = path.strip_prefix("functions").ok().map(|rest| context.folder.join(FOLDER).join(rest));
    let supabase = context.folder.parent().map(|app| app.join("supabase").join(&path));
    imported.into_iter().chain(supabase).find(|file| file.is_file())
}

/// A function as it is started : its entry, its settings of Deno, what it may read.
#[must_use]
pub fn code_of(context: &Context, name: &str) -> Option<Code> {
    let entry = entry_of(context, name)?;
    let own = entry.parent()?.to_path_buf();
    let folder = roots(context).into_iter().find(|root| entry.starts_with(root)).unwrap_or_else(|| own.clone());
    let said = context.project.functions.get(name);
    // A path of Supabase's settings is one of the folder of those settings.
    let supabase = context.folder.parent().map(|app| app.join("supabase"));
    let at = |path: &str| supabase.as_ref().map(|supabase| supabase.join(path));
    let settings = said
        .and_then(|said| said.import_map.as_deref())
        .and_then(|path| named_file(context, path))
        .into_iter()
        .chain(["deno.json", "deno.jsonc", "import_map.json"].map(|file| own.join(file)))
        .chain(["import_map.json", "deno.json", "deno.jsonc"].map(|file| folder.join(file)))
        // (`supabase/deno.json`, which `supabase functions serve` finds : the importer writes it as the one of all functions.)
        .chain(
            supabase
                .iter()
                .filter(|supabase| folder.starts_with(supabase))
                .flat_map(|supabase| ["deno.json", "deno.jsonc"].map(|file| supabase.join(file))),
        )
        .find(|file| file.is_file());
    // `./functions/mail/*.html` : its folder.
    let files = said.map(|said| said.static_files.as_slice()).unwrap_or_default().iter();
    let files = files.filter_map(|path| {
        let named = path.split(['*', '?', '[']).next().unwrap_or_default();
        let whole = named == path;
        let named = at(named)?;
        if whole || named.is_dir() { Some(named) } else { named.parent().map(Path::to_path_buf) }
    });
    Some(Code { files: files.collect(), entry, folder, settings })
}

/// Where a secret of the functions comes from, in the words of the panel.
pub mod source {
    /// A name Supabase gives its functions, set to the engine's value (`SUPABASE_URL`, the keys…).
    pub const ENGINE: &str = "Set by the engine";
    /// A name `[secrets] env` allows, read from the process or the project's `.env` files.
    pub const ENVIRONMENT: &str = "Environment of the project";
    /// `api_maker/edge_functions/.env`.
    pub const FUNCTIONS_ENV: &str = "api_maker/edge_functions/.env";
    /// `supabase/functions/.env`.
    pub const SUPABASE_ENV: &str = "supabase/functions/.env";
    /// `[edge_runtime.secrets]` of the settings, of API Maker or of Supabase.
    pub const CONFIG: &str = "Settings of the project [edge_runtime.secrets]";
}

/// What the functions read from their environment, with where each value comes from : Supabase's names (the URL of
/// the engine, its keys, the database), the names `[secrets] env` allows, the secrets of `supabase/functions/.env`,
/// `api_maker/edge_functions/.env` and `[edge_runtime.secrets]`, the later over the earlier. The account of the
/// project reads the same values with `g.sys.system.getSecret` ([`crate::env_secrets`]).
#[must_use]
pub fn secrets(context: &Context) -> Vec<crate::env_secrets::EnvSecret> {
    use crate::env_secrets::EnvSecret;
    let keys = &context.keys;
    let engine =
        |name: &str, value: String| EnvSecret { name: name.to_owned(), value, source: source::ENGINE.to_owned() };
    let mut values: Vec<EnvSecret> = vec![
        // Where the engine listens : one in the process of an app took a port itself.
        engine(
            "SUPABASE_URL",
            format!("http://127.0.0.1:{}", context.functions.homes.port().unwrap_or(context.project.port)),
        ),
        engine("SUPABASE_ANON_KEY", keys.anon_key.clone()),
        engine("SUPABASE_SERVICE_ROLE_KEY", keys.service_role_key.clone()),
        engine("SUPABASE_DB_URL", context.db_url.clone()),
        engine("SUPABASE_JWKS", keys.jwks().to_string()),
        engine("SB_JWT_ISSUER", super::auth::Settings::of(context).token_issuer.clone()),
    ];
    if let Some(publishable) = keys.publishable.first() {
        values.push(engine("SUPABASE_PUBLISHABLE_KEY", publishable.clone()));
        values.push(engine("SUPABASE_PUBLISHABLE_KEYS", json!({ "default": publishable }).to_string()));
    }
    if let Some(secret) = keys.secret.first() {
        values.push(engine("SUPABASE_SECRET_KEY", secret.clone()));
        values.push(engine("SUPABASE_SECRET_KEYS", json!({ "default": secret }).to_string()));
    }
    let mut set = |name: String, value: String, from: &str| match values.iter_mut().find(|found| found.name == name) {
        Some(found) => {
            found.value = value;
            from.clone_into(&mut found.source);
        }
        None => values.push(EnvSecret { name, value, source: from.to_owned() }),
    };
    let environment = super::environment_of(&context.folder);
    for (name, value) in &environment {
        if context.project.env_allowed(name) && !name.starts_with("SUPABASE_") {
            set(name.clone(), value.clone(), source::ENVIRONMENT);
        }
    }
    if let Some(app) = context.folder.parent() {
        for (file, from) in [
            (app.join("supabase").join("functions").join(".env"), source::SUPABASE_ENV),
            (context.folder.join(FOLDER).join(".env"), source::FUNCTIONS_ENV),
        ] {
            if let Ok(text) = std::fs::read_to_string(&file) {
                for (name, value) in am_supabase::env_file::parse(&text) {
                    set(name, value, from);
                }
            }
        }
    }
    if let Some(secrets) = context.project.table("edge_runtime.secrets") {
        for (name, value) in secrets {
            let value = match value {
                am_supabase::toml::Value::String(text) => text.clone(),
                am_supabase::toml::Value::Integer(number) => number.to_string(),
                am_supabase::toml::Value::Float(number) => number.to_string(),
                am_supabase::toml::Value::Boolean(flag) => flag.to_string(),
                _ => continue,
            };
            set(name.clone(), value, source::CONFIG);
        }
    }
    values
}

/// What the functions read from their environment ([`secrets`]), by name and value.
#[must_use]
pub fn environment(context: &Context) -> Vec<(String, String)> {
    secrets(context).into_iter().map(|secret| (secret.name, secret.value)).collect()
}

/// What one function reads from its environment : what every function reads ([`environment`]), and over it the
/// `.env` file of its own folder (`supabase/functions/<name>/.env`, then `api_maker/edge_functions/<name>/.env`), as
/// `supabase functions serve` reads it. A name which begins with `SUPABASE_` is not taken from there, as by the CLI.
/// `SUPABASE_FUNCTION_SLUG` is its own name, `SB_REGION` where it runs and `DENO_DEPLOYMENT_ID` which version of it runs, as at
/// supabase.com.
#[must_use]
pub fn environment_for(context: &Context, name: &str) -> Vec<(String, String)> {
    let mut values = environment(context);
    let mut files = Vec::new();
    if let Some(app) = context.folder.parent() {
        files.push(app.join("supabase").join("functions").join(name).join(".env"));
    }
    files.push(context.folder.join(FOLDER).join(name).join(".env"));
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        for (variable, value) in am_supabase::env_file::parse(&text) {
            if variable.starts_with("SUPABASE_") {
                tracing::warn!(function = name, "Env name cannot start with SUPABASE_, skipping: {variable}");
                continue;
            }
            match values.iter_mut().find(|(known, _)| *known == variable) {
                Some(found) => found.1 = value,
                None => values.push((variable, value)),
            }
        }
    }
    // What the settings give this function alone (`[functions.<name>.env]`).
    for (variable, value) in context.project.functions.get(name).map(|said| &said.env).into_iter().flatten() {
        match values.iter_mut().find(|(known, _)| known == variable) {
            Some(found) => found.1.clone_from(value),
            None => values.push((variable.clone(), value.clone())),
        }
    }
    values.push(("SUPABASE_FUNCTION_SLUG".to_owned(), name.to_owned()));
    let version = || {
        let entry = entry_of(context, name).and_then(|entry| std::fs::read(entry).ok()).unwrap_or_default();
        format!("{}_{name}_{}", context.project.name, &crate::s3::sign::sha256_hex(&entry)[..8])
    };
    let told: [(&str, &dyn Fn() -> String); 2] =
        [("SB_REGION", &|| super::s3::REGION.to_owned()), ("DENO_DEPLOYMENT_ID", &version)];
    for (variable, value) in told {
        // (A project names its own region.)
        if !values.iter().any(|(known, _)| known == variable) {
            values.push((variable.to_owned(), value()));
        }
    }
    values
}

/// Why a function gave no answer.
#[derive(Debug)]
enum Failed {
    /// It does not listen (any more) : nothing was asked.
    NotThere,
    /// It did not answer in time.
    TooLong(Duration),
    /// It broke off.
    Broken(#[expect(dead_code, reason = "said in the log")] String),
}

/// The headers of a request which are the connection's, not the function's.
fn is_of_connection(name: &str) -> bool {
    matches!(name, "host" | "connection" | "keep-alive" | "transfer-encoding" | "content-length" | "upgrade")
}

/// A request of the gateway, as a function is sent it.
fn sent(at: &Place, asked: &Asked) -> Result<hyper::Request<Full<Bytes>>, Failed> {
    let rest = asked.path.strip_prefix("/functions/v1").unwrap_or(&asked.path);
    let path = if asked.query.is_empty() { rest.to_owned() } else { format!("{rest}?{}", asked.query) };
    let mut request =
        hyper::Request::builder().method(asked.method.as_str()).uri(format!("http://127.0.0.1:{}{path}", at.port));
    for (header, value) in &asked.headers {
        if !is_of_connection(header)
            && !header.starts_with("x-am-")
            && let Some(value) = super::header_of(value)
        {
            request = request.header(header.as_str(), value);
        }
    }
    for (header, value) in asked.forwarded("/functions/v1/") {
        request = request.header(header, value);
    }
    request
        .header("x-am-function-token", &at.token)
        .header("x-am-host", asked.header("host").unwrap_or("127.0.0.1"))
        .body(Full::new(asked.body.clone()))
        .map_err(|error| Failed::Broken(error.to_string()))
}

/// The headers of an answer, without the connection's.
fn headers_of(headers: &hyper::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter(|(name, _)| !is_of_connection(name.as_str()) && name.as_str() != "date")
        .map(|(name, value)| (name.as_str().to_owned(), super::letters_of(value.as_bytes())))
        .collect()
}

/// Asks a function, and gives its answer as it comes.
async fn forward(context: &Context, at: &Place, asked: &Asked) -> Result<Answer, Failed> {
    let patience = super::auth::seconds_of(context.project.text("edge_runtime.timeout"), PATIENCE).max(1);
    let patience = Duration::from_secs(patience.unsigned_abs());
    let answered = tokio::time::timeout(patience, at.client().request(sent(at, asked)?)).await;
    let answer = answered
        .map_err(|_| Failed::TooLong(patience))?
        .map_err(|error| if error.is_connect() { Failed::NotThere } else { Failed::Broken(why_of(&error)) })?;
    let (head, body) = answer.into_parts();
    Ok(Answer::Streamed {
        status: head.status.as_u16(),
        headers: headers_of(&head.headers),
        body: body.map_err(Into::into).boxed_unsync(),
    })
}

/// An error with the ones behind it.
fn why_of(error: &dyn std::error::Error) -> String {
    let mut why = error.to_string();
    let mut source = error.source();
    while let Some(error) = source {
        why.push_str(&format!(" : {error}"));
        source = error.source();
    }
    why
}

/// Whether a function still gives way to another request : a loop without an end does not.
async fn is_alive(at: &Place) -> bool {
    let request = hyper::Request::builder()
        .uri(format!("http://127.0.0.1:{}/", at.port))
        .header("x-am-function-token", &at.token)
        .header("x-am-alive", "?")
        .body(Full::new(Bytes::new()));
    let Ok(request) = request else { return false };
    let answered = tokio::time::timeout(ALIVE_WITHIN, at.client().request(request)).await;
    answered.is_ok_and(|answer| answer.is_ok())
}

/// A WebSocket a function opened : the headers of its `101`, and the connection behind them.
#[derive(Debug)]
pub struct Socket {
    /// The headers of the answer (`sec-websocket-accept`, `sec-websocket-protocol`).
    pub headers: Vec<(String, String)>,
    /// The connection to the function.
    pub connection: hyper_util::rt::TokioIo<hyper::upgrade::Upgraded>,
}

/// Asks a function for a WebSocket (`Deno.upgradeWebSocket`) : the handshake is the function's own.
///
/// # Errors
///
/// What the gateway or the function answered instead.
pub async fn socket(context: &Context, asked: &Asked, now: i64) -> Result<Socket, Answer> {
    let broken = |why: String| {
        tracing::warn!(%why, "functions : a WebSocket could not be opened");
        Answer::from(exited())
    };
    let (name, code) = admitted(context, asked, now)?;
    let at = context.functions.place(context, &name, &code).await.map_err(|why| not_started(&name, &why))?;
    let mut request = sent(&at, asked).map_err(|failed| broken(format!("{failed:?}")))?;
    let path = request.uri().path_and_query().map_or("/", hyper::http::uri::PathAndQuery::as_str).to_owned();
    *request.uri_mut() = path.parse().map_err(|_| broken("its address".to_owned()))?;
    let headers = request.headers_mut();
    headers.insert("host", hyper::header::HeaderValue::from_static("127.0.0.1"));
    headers.insert("connection", hyper::header::HeaderValue::from_static("Upgrade"));
    headers.insert("upgrade", hyper::header::HeaderValue::from_static("websocket"));
    let stream = at.connect().await.map_err(|why| broken(why.to_string()))?;
    let (mut sender, connection) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(stream))
        .await
        .map_err(|why| broken(why.to_string()))?;
    tokio::spawn(connection.with_upgrades());
    let mut answer = tokio::time::timeout(Duration::from_secs(PATIENCE.unsigned_abs()), sender.send_request(request))
        .await
        .map_err(|_| broken("no answer".to_owned()))?
        .map_err(|why| broken(why.to_string()))?;
    let headers = headers_of(answer.headers());
    if answer.status() != hyper::StatusCode::SWITCHING_PROTOCOLS {
        let status = answer.status().as_u16();
        return Err(Answer::Streamed { status, headers, body: answer.into_body().map_err(Into::into).boxed_unsync() });
    }
    let upgraded = hyper::upgrade::on(&mut answer).await.map_err(|why| broken(why.to_string()))?;
    Ok(Socket { headers, connection: hyper_util::rt::TokioIo::new(upgraded) })
}

/// The settings a function has, for the panel and the CLI : its name, its file, whether it needs a JWT.
#[must_use]
pub fn listed(context: &Context) -> Value {
    Value::Array(
        names(context)
            .into_iter()
            .map(|name| {
                let file = entry_of(context, &name).map(|file| file.to_string_lossy().into_owned());
                let verify_jwt = context.project.functions.get(&name).is_none_or(|settings| settings.verify_jwt);
                let settings = code_of(context, &name).and_then(|code| code.settings);
                let settings = settings.map(|file| file.to_string_lossy().into_owned());
                json!({ "name": name, "file": file, "verify_jwt": verify_jwt, "settings": settings })
            })
            .collect(),
    )
}

#[cfg(test)]
pub(crate) mod tests;
