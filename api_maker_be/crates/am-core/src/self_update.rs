//! API Maker updated from its admin panel (`POST /api/sites/instances/:apiPath/deploy-api-maker`, `deployAPIMaker` of
//! api_maker_be) : every server of the installation installs a version of API Maker v4 and starts it.
//!
//! What the installer (`https://apimaker.dev/v4/install.sh`) does for a new version, each server does for itself :
//! - the package of its own machine (`@sava-info-systems/api-maker-linux-<x64|arm64>` of npm, its SHA-512 checked),
//!   or the package sent to the page (`.tgz` of npm, or the `.tar.gz` of a release) : the page sends it in pieces of
//!   4 MiB, a request each, which wait in the Redis of the installation as they are until the page asks for the
//!   deployment ([`keep_piece`], [`gathered`]), so that no request carries a package of more than 100 MB whole, and an
//!   upload which stopped goes on with the pieces which are missing ([`pieces_kept`]);
//! - unpacked next to the running version as it is read, never whole in memory, its program checked (the machine it is
//!   built for, `--version`);
//! - a server the installer laid out (`releases/<version>` next to a `current` link) and systemd runs : the `current`
//!   link moved to it at once, the oldest versions removed (3 are kept), systemd starts it, and a watchdog outside of
//!   API Maker (`systemd-run`) moves `current` back and starts the version which ran before when the new one does not
//!   answer within two and a half minutes;
//! - every other server, whatever laid it out (a folder of one's own, API Maker Launchpad, npm, the installer's layout
//!   started by something else) and whatever runs it (systemd, PM2, Docker, the `api-maker` command, a terminal) : the
//!   new version takes the place of the running one in the same process when the server starts again, and goes back
//!   to it when it does not start ([`switch`]);
//! - a server API Maker Launchpad installed : the copy of the admin panel its reverse proxy serves is made for the new
//!   version and switches with it, and the record Launchpad reads says the new version ([`launchpad`]).
//!
//! A server run from the sources of API Maker (a build of cargo), and a server of macOS or Windows, refuse. So does a
//! server in a container whose image holds its program (the image of Docker Hub, [`crate::product::DOCKER_REPOSITORY`],
//! which API Maker Launchpad and API Maker Cloud run too) : its version is the version of the image, a new image is a
//! new version ([`refusal_here`] ; the admin panel says so on its page, `selfUpdateRefusal` of the settings of the
//! backend). The progress goes to the page as it happens (`BROWSER_DEPLOY_API_MAKER_PROGRESS`).

mod latest;
mod launchpad;
mod origin;
mod switch;

pub use latest::engine_version;
pub use origin::{InstalledBy, container_run_by, installed_by};
pub use switch::{at_start, become_program, become_program_with, exec_failed, program_to_start, serving, start_failed};

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bson::{Bson, Document, doc};
use sha2::Digest as _;

use am_value::js::value::{is_truthy, to_number, to_text};
// The version of this program.
use am_version::version as this_version;

use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// The operation of a server (`EProcessBasedCodeExecutionType.DEPLOY_API_MAKER`).
pub const OPERATION: &str = "DEPLOY_API_MAKER";
/// The program of a package : the server.
const PROGRAM: &str = "api_maker_be";
/// The event of the page.
const EVENT: &str = "BROWSER_DEPLOY_API_MAKER_PROGRESS";
/// How many versions stay in `releases/`.
const KEEP_RELEASES: usize = 3;
/// How long a server may take : a download of a few tens of MB, unpacked and checked.
const SERVER_WAIT: Duration = Duration::from_secs(20 * 60);
/// The most bytes of a package.
const MOST_PACKAGE: usize = 512 * 1024 * 1024;
/// How long the watchdog waits for the new version to answer : 75 tries, 2 seconds apart.
const WATCH_TRIES: u32 = 75;
/// The most bytes of a piece of an uploaded package kept in Redis for the other servers : a message of Redis to a
/// subscriber may not be that large (`client-output-buffer-limit pubsub 32mb`), a key may.
const PIECE_BYTES: usize = 4 * 1024 * 1024;
/// How long the pieces of an uploaded package stay in Redis.
const PIECES_FOR_SECONDS: u64 = 60 * 60;
/// How many pieces a server reads from Redis at the same time : a Redis which is not on this machine answers in time.
const PIECES_READ_AT_ONCE: usize = 4;
/// The version from which a server reads the pieces of a package as they are, without Base64.
const READS_PIECES_AS_THEY_ARE: (u64, u64, u64) = (4, 1, 0);
/// The most pieces of a package the page sends in pieces : a package of [`MOST_PACKAGE`] bytes. The page knows both
/// numbers (`maxBundleBytes`, `BUNDLE_PIECE_BYTES` of `deploy-api-maker.c.ts`).
const MOST_PIECES: usize = MOST_PACKAGE / PIECE_BYTES;

/// The stages and how far each one is (`EDeployAPIMakerStage`, `stagePercent`).
mod stage {
    pub(super) const PREPARING: (&str, i32) = ("PREPARING", 0);
    pub(super) const DOWNLOADING: (&str, i32) = ("DOWNLOADING", 2);
    pub(super) const DISPATCHING: (&str, i32) = ("DISPATCHING", 8);
    pub(super) const WRITING_TAR: (&str, i32) = ("WRITING_TAR", 12);
    pub(super) const EXTRACTING: (&str, i32) = ("EXTRACTING", 20);
    pub(super) const BACKUP: (&str, i32) = ("BACKUP", 30);
    pub(super) const COPYING: (&str, i32) = ("COPYING", 42);
    pub(super) const CLEANUP: (&str, i32) = ("CLEANUP", 96);
    pub(super) const COMPLETED: (&str, i32) = ("COMPLETED", 100);
    pub(super) const FAILED: (&str, i32) = ("FAILED", 100);
}

/// The name of the package of a machine.
#[must_use]
pub fn package_name(arch: &str) -> String {
    let scope = std::env::var("AM_NPM_SCOPE")
        .ok()
        .filter(|scope| !scope.is_empty())
        .unwrap_or_else(|| "@sava-info-systems".to_owned());
    format!("{scope}/api-maker-linux-{arch}")
}

/// The machine of this server as npm names it : `x64`, `arm64`.
#[must_use]
pub fn this_arch() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        other => other,
    }
}

/// The registry of npm, as npm is told it (`npm_config_registry`).
fn registry() -> String {
    std::env::var("npm_config_registry")
        .or_else(|_| std::env::var("NPM_CONFIG_REGISTRY"))
        .ok()
        .filter(|registry| !registry.is_empty())
        .unwrap_or_else(|| "https://registry.npmjs.org".to_owned())
        .trim_end_matches('/')
        .to_owned()
}

// ────────────────────────────── progress ──────────────────────────────

/// Who is told how a deployment goes : the tabs of the panel of an account, about one server or all of them.
#[derive(Clone)]
struct Reporter {
    deploy_id: String,
    user_id: String,
    server: Option<(String, String)>,
}

impl Reporter {
    async fn publish(&self, app: &App, mut event: Document) {
        if self.deploy_id.is_empty() || self.user_id.is_empty() {
            return;
        }
        let mut progress = doc! { "deployId": self.deploy_id.as_str() };
        if let Some((id, name)) = &self.server {
            progress.insert("serverId", id.as_str());
            progress.insert("serverName", name.as_str());
        }
        progress.insert("at", crate::instance::now_millis());
        progress.extend(std::mem::take(&mut event));
        crate::git::files::publish_to_browser_tabs(app, &self.user_id, EVENT, Bson::Document(progress)).await;
    }

    async fn stage(&self, app: &App, (name, percent): (&str, i32), message: &str, extra: Document) {
        let mut event = doc! { "eventType": "STAGE", "stage": name, "message": message, "percent": percent };
        event.extend(extra);
        self.publish(app, event).await;
    }

    async fn log(&self, app: &App, line: &str, is_error: bool) {
        self.publish(app, doc! { "eventType": "LOG", "logLines": [line], "isErrorLog": is_error }).await;
    }
}

// ────────────────────────────── the page ──────────────────────────────

/// Answers the route : every server deploys, the answers of all of them.
///
/// # Errors
///
/// An unknown account, nothing to deploy, a package of the Node.js edition.
#[am_boxed::boxed]
pub async fn handle(app: &Arc<App>, request: &ApiRequest, api_path: &str) -> Result<Bson, Thrown> {
    let body = request.body.as_document().cloned().unwrap_or_default();
    let query = request.query.as_document().cloned().unwrap_or_default();
    let deploy_id = body
        .get("deployId")
        .or_else(|| query.get("deployId"))
        .filter(|id| is_truthy(id))
        .map(to_text)
        .unwrap_or_default();
    let uploaded = request.files.as_ref().and_then(|files| {
        files.values().filter_map(Bson::as_array).flatten().filter_map(Bson::as_document).next().cloned()
    });
    let asked_version = body.get("version").filter(|version| is_truthy(version)).map(to_text);
    let tar_path = body.get("tarPath").filter(|path| is_truthy(path)).map(to_text);
    let user = app.account_of_path(api_path).await?;
    // What names the pieces of a package : the file (the page asks which of its pieces are there, so that an upload goes
    // on where it stopped), or the deployment for who says nothing else.
    let bundle_id = body.get("bundleId").filter(|id| is_truthy(id)).map_or_else(|| deploy_id.clone(), to_text);
    let mut reporter = Reporter { deploy_id: deploy_id.clone(), user_id: String::new(), server: None };
    let failed = |reporter: Reporter, app: Arc<App>, message: String| async move {
        reporter.publish(&app, doc! { "eventType": "FINISHED", "success": false, "message": "Deployment failed", "error": message.as_str() }).await;
        Thrown::exception(message)
    };
    let Some(user) = user else {
        return Err(failed(reporter, Arc::clone(app), format!("Invalid user path '{api_path}' provided.")).await);
    };
    reporter.user_id = user.get("_id").map(to_text).unwrap_or_default();
    // A server in a container of an image (Docker Hub, API Maker Launchpad) : refused before anything is sent to it.
    if let Some(refused) = refusal_here(&app.settings) {
        return Err(failed(reporter, Arc::clone(app), refused).await);
    }
    // A piece of a package the page sends in pieces : kept until the page asks for the deployment.
    if body.contains_key("piece") {
        return keep_piece(app, &reporter.user_id, &bundle_id, &body, uploaded.as_ref()).await;
    }
    if body.contains_key("askKept") {
        return pieces_kept(app, &reporter.user_id, &bundle_id, &body).await;
    }
    // What is deployed : a package the page sent in pieces, a file sent, else a version of npm (`version`, or the
    // address of a package the page made).
    let mut data =
        doc! { "operationType": OPERATION, "deployId": deploy_id.as_str(), "deployUserId": reporter.user_id.as_str() };
    // The pieces the page sent stay when the deployment fails, for an hour : the next try sends none of them again.
    let may_try_again = body.contains_key("uploadedPieces");
    match (&uploaded, asked_version, tar_path) {
        _ if may_try_again => match gathered_upload(app, &reporter, &bundle_id, &body).await {
            Ok(pieces) => data.extend(pieces),
            Err(message) => return Err(failed(reporter, Arc::clone(app), message).await),
        },
        (Some(file), _, _) => {
            let path = file.get_str("path").unwrap_or_default().to_owned();
            let bytes = tokio::fs::read(&path)
                .await
                .map_err(|error| Thrown::exception(format!("The uploaded package could not be read : {error}")))?;
            let _ = tokio::fs::remove_file(&path).await;
            reporter.stage(app, stage::PREPARING, "Uploaded bundle received", Document::new()).await;
            match hand_out(app, &bytes).await {
                Ok(pieces) => data.extend(pieces),
                Err(message) => return Err(failed(reporter, Arc::clone(app), message).await),
            }
        }
        (None, Some(version), _) => {
            data.insert("version", version);
        }
        (None, None, Some(path)) => match version_of_tar_path(&path) {
            Some(version) => {
                data.insert("version", version);
            }
            None => {
                let message = format!(
                    "'{path}' is no package of version 4 : this server deploys {}, versions of the Node.js edition (api-maker, api-maker-with-extensions) can not run on it.",
                    package_name(this_arch())
                );
                return Err(failed(reporter, Arc::clone(app), message).await);
            }
        },
        (None, None, None) => {
            return Err(failed(reporter, Arc::clone(app), "Please provide tar file or tarPath.".to_owned()).await);
        }
    }
    if data.contains_key("packageKey")
        && let Some(message) = refused_by_an_older_server(app).await
    {
        return Err(failed(reporter, Arc::clone(app), message).await);
    }
    deploy_everywhere(app, &reporter, &data, may_try_again).await
}

/// Who can not read the pieces of a package as this version keeps them : a server of an older version, which would fail
/// on them after the others restarted on the new version.
async fn refused_by_an_older_server(app: &App) -> Option<String> {
    let older = older_server_among(crate::servers::live(app).await, &app.server.id)?;
    Some(format!(
        "Server {} runs version {}, which can not read a bundle uploaded from this version : deploy a version from NPM, or update that server first.",
        if older.name.is_empty() { older.id.as_str() } else { older.name.as_str() },
        older.version
    ))
}

/// The first of the servers, other than this one, which can not read the pieces of a package as they are kept.
fn older_server_among(servers: Vec<crate::servers::Server>, this: &str) -> Option<crate::servers::Server> {
    servers.into_iter().find(|server| server.id != this && reads_only_base64(&server.version))
}

/// Whether a server of this version keeps the pieces of a package in Base64 : a version older than
/// [`READS_PIECES_AS_THEY_ARE`], other than this one (a build of the sources may still have the number of the last
/// release). A server which said no version yet is not refused.
fn reads_only_base64(version: &str) -> bool {
    version != this_version() && numbers_of(version).is_some_and(|numbers| numbers < READS_PIECES_AS_THEY_ARE)
}

/// The three numbers of a version (`4.0.0-beta.3` is 4, 0, 0).
fn numbers_of(version: &str) -> Option<(u64, u64, u64)> {
    let mut numbers = version.split(['-', '+']).next()?.split('.').map(|number| number.parse::<u64>().ok());
    Some((numbers.next()??, numbers.next()??, numbers.next()??))
}

/// The exact version of npm a version asked for is (`latest`, or the version itself) : what an engine webhook checks before
/// it asks anything of the servers.
///
/// # Errors
///
/// A registry which can not be reached, a package or a version it does not have : said in words.
pub(crate) async fn version_of_registry(asked: &str) -> Result<String, String> {
    let name = package_name(this_arch());
    let address = format!("{}/{}", registry(), name.replacen('/', "%2F", 1));
    let fetched = crate::fetch::get(&address, Duration::from_secs(60))
        .await
        .map_err(|error| format!("The registry {} could not be reached : {error}", registry()))?;
    if fetched.status == 404 {
        return Err(format!("The registry has no package {name}."));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&fetched.body)
        .map_err(|_| format!("The registry answered {} for {name}.", fetched.status))?;
    let version = if asked == "latest" { metadata["dist-tags"]["latest"].as_str().unwrap_or_default() } else { asked };
    if metadata["versions"][version].is_null() {
        return Err(format!("{name} has no version '{asked}'."));
    }
    Ok(version.to_owned())
}

/// Whether a version comes before another one : by its three numbers, then a version with something after them
/// (`4.1.0-beta.2`) before the one without, then by what follows, numbers as numbers. What is no version comes before
/// nothing.
#[must_use]
pub(crate) fn is_older(version: &str, than: &str) -> bool {
    let (Some(numbers), Some(numbers_than)) = (numbers_of(version), numbers_of(than)) else { return false };
    if numbers != numbers_than {
        return numbers < numbers_than;
    }
    let rest = |version: &'_ str| version.split_once('-').map(|(_, rest)| rest.to_owned());
    match (rest(version), rest(than)) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(rest), Some(rest_than)) => {
            let parts = |rest: &str| -> Vec<(u64, String)> {
                rest.split('.')
                    .map(|part| {
                        part.parse::<u64>()
                            .map_or_else(|_| (u64::MAX, part.to_owned()), |number| (number, String::new()))
                    })
                    .collect()
            };
            parts(&rest) < parts(&rest_than)
        }
    }
}

/// Every server of the installation deploys a version of npm, each one restarting on its own, its progress told to the
/// tabs of an account : the answers of all of them, nothing for a server which did not answer.
pub(crate) async fn deploy_version(
    app: &Arc<App>,
    user_id: &str,
    deploy_id: &str,
    version: &str,
) -> Vec<Option<Document>> {
    let reporter = Reporter { deploy_id: deploy_id.to_owned(), user_id: user_id.to_owned(), server: None };
    let data = doc! { "operationType": OPERATION, "deployId": deploy_id, "deployUserId": user_id, "version": version };
    match deploy_everywhere(app, &reporter, &data, false).await {
        Ok(Bson::Array(answers)) => answers.into_iter().map(|answer| answer.as_document().cloned()).collect(),
        _ => Vec::new(),
    }
}

/// Every server deploys what `data` names : the answers of all of them. The pieces of an uploaded package go once every
/// server took it, or whatever happened when the caller can not try again.
async fn deploy_everywhere(
    app: &Arc<App>,
    reporter: &Reporter,
    data: &Document,
    may_try_again: bool,
) -> Result<Bson, Thrown> {
    let live = crate::servers::live_ids(app).await;
    let names = crate::servers::described(app, &live).await;
    let roster: Vec<Bson> = live
        .iter()
        .map(|id| Bson::Document(doc! { "serverId": id.as_str(), "serverName": names.get(id).map_or(id.as_str(), |server| server.name.as_str()) }))
        .collect();
    reporter.publish(app, doc! { "eventType": "PLAN", "servers": roster }).await;
    let count = live.len();
    let message =
        if count == 1 { "Sending bundle to 1 server".to_owned() } else { format!("Sending bundle to {count} servers") };
    reporter.stage(app, stage::DISPATCHING, &message, Document::new()).await;
    // Every server at once : each other one restarts on its own once it answered; this one restarts once all of them
    // answered, so that it answers the page first.
    let local: parking_lot::Mutex<Option<Pending>> = parking_lot::Mutex::new(None);
    let asked = live.iter().map(|server| {
        let (data, local) = (data.clone(), &local);
        async move {
            if *server == app.server.id {
                let (answer, pending) = prepared(app, &data).await;
                *local.lock() = pending;
                return Some(answer);
            }
            let json: serde_json::Value =
                serde_json::from_str(&am_value::json::document_to_string(&data)).unwrap_or(serde_json::Value::Null);
            let answered =
                crate::servers::ask_server(app, server, crate::servers::Question::Operation, json, SERVER_WAIT).await?;
            am_value::json5::from_json(answered).as_document().cloned()
        }
    });
    let mut answers: Vec<Option<Document>> = futures_util::future::join_all(asked).await;
    let took_it = answers.iter().all(|answer| answer.as_ref().is_some_and(|answer| !answer.contains_key("error")));
    if took_it || !may_try_again {
        forget(app, data).await;
    }
    let pending = local.lock().take();
    if let Some(pending) = pending
        && let Some(error) = restarted(app, pending).await
        && let Some(answer) =
            answers.iter_mut().flatten().find(|answer| answer.get_str("serverId").ok() == Some(app.server.id.as_str()))
    {
        answer.remove("deployedVersion");
        answer.insert("error", error);
    }
    let answered: Vec<&Document> = answers.iter().flatten().collect();
    let failed_count = answered.iter().filter(|answer| answer.get("error").is_some_and(is_truthy)).count();
    let missing = answers.len() - answered.len();
    let deployed = answered.iter().find_map(|answer| answer.get_str("deployedVersion").ok());
    if failed_count > 0 || missing > 0 {
        let mut parts = Vec::new();
        if failed_count > 0 {
            parts.push(format!("{failed_count} server(s) reported an error"));
        }
        if missing > 0 {
            parts.push(format!("{missing} server(s) did not answer in time"));
        }
        reporter.publish(app, doc! { "eventType": "FINISHED", "success": false, "message": "Deployment did not complete on every server", "error": parts.join(" and ") }).await;
    } else {
        let message = match deployed {
            Some(version) => format!("Version {version} deployed on {} server(s)", answered.len()),
            None => format!("Deployment finished on {} server(s)", answered.len()),
        };
        reporter.publish(app, doc! { "eventType": "FINISHED", "success": true, "message": message }).await;
    }
    Ok(Bson::Array(answers.into_iter().map(|answer| answer.map_or(Bson::Null, Bson::Document)).collect()))
}

/// The uploaded package put in Redis in pieces for every server : the key of the pieces, their number and what checks
/// each, for the request to the servers.
async fn hand_out(app: &App, bytes: &[u8]) -> Result<Document, String> {
    let key = format!("{}:deploy-package:{}", crate::kv::TEMP_INTERNAL, uuid::Uuid::new_v4().simple());
    let mut digests = Vec::with_capacity(bytes.len().div_ceil(PIECE_BYTES));
    for (at, piece) in bytes.chunks(PIECE_BYTES).enumerate() {
        if !crate::kv::set_bytes(app, &format!("{key}:{at}"), piece, PIECES_FOR_SECONDS).await {
            return Err("The uploaded package could not be handed to the servers : the Redis of the installation did not take it.".to_owned());
        }
        digests.push(Bson::String(sha256_of(piece)));
    }
    Ok(
        doc! { "packageKey": key, "packagePieces": crate::num::saturating_i64(digests.len()), "packageDigests": digests },
    )
}

/// Keeps a piece of a package the page sends in pieces (`piece` of `pieces`, the file of its form) in Redis for an
/// hour, as it is, under the account and the name of the package : the page asks for the deployment once every piece
/// is kept ([`gathered_upload`]). A piece is a request of its own, so that a package of hundreds of MB is never one :
/// no request holds it whole in memory, on the server or in the browser which seals it, and a slow connection does
/// not run out of the five minutes a request has. What checks the piece stays next to it, so that nothing has to read
/// a package whole before the servers do.
async fn keep_piece(
    app: &App,
    user_id: &str,
    bundle_id: &str,
    body: &Document,
    file: Option<&Document>,
) -> Result<Bson, Thrown> {
    let key = uploaded_key(user_id, bundle_id).map_err(Thrown::bad_request)?;
    let place = whole_number(body.get("piece")).zip(whole_number(body.get("pieces")));
    let Some((at, count)) = place.filter(|(at, count)| (1..=MOST_PIECES).contains(count) && at < count) else {
        return Err(Thrown::bad_request(format!(
            "A bundle is sent in 1 to {MOST_PIECES} pieces, each one named by its place : 'piece' from 0, of 'pieces'."
        )));
    };
    let Some(path) = file.and_then(|file| file.get_str("path").ok()) else {
        return Err(Thrown::bad_request("A piece of a bundle is the file of its form."));
    };
    // A file the form says is too large is not read.
    let said = file.and_then(|file| file.get("size")).map_or(0.0, to_number);
    let too_large = format!("A piece of a bundle has {PIECE_BYTES} bytes at most : piece {at} has more.");
    let read = if said > PIECE_BYTES as f64 { Err(None) } else { tokio::fs::read(path).await.map_err(Some) };
    let _ = tokio::fs::remove_file(path).await;
    let bytes = match read {
        Ok(bytes) if bytes.len() <= PIECE_BYTES => bytes,
        Ok(_) | Err(None) => return Err(Thrown::bad_request(too_large)),
        Err(Some(error)) => {
            return Err(Thrown::exception(format!("A piece of the bundle could not be read : {error}")));
        }
    };
    let digest = sha256_of(&bytes);
    let kept = crate::kv::set_bytes(app, &format!("{key}:{at}"), &bytes, PIECES_FOR_SECONDS).await
        && crate::kv::set_field(app, &digests_key(&key), &at.to_string(), &digest, PIECES_FOR_SECONDS).await;
    if !kept {
        return Err(Thrown::exception("The piece could not be kept : the Redis of the installation did not take it."));
    }
    Ok(Bson::Document(doc! {
        "piece": crate::num::saturating_i64(at),
        "pieces": crate::num::saturating_i64(count),
        "bytes": crate::num::saturating_i64(bytes.len()),
    }))
}

/// Which pieces of a package the servers have already, whole, for the file the page is about to send
/// (`askKept`, `uploadedPieces`, `uploadedBytes`) : an upload which stopped, or a deployment which failed, sends only what
/// is missing. Each piece which is there is given an hour from now.
async fn pieces_kept(app: &App, user_id: &str, bundle_id: &str, body: &Document) -> Result<Bson, Thrown> {
    let key = uploaded_key(user_id, bundle_id).map_err(Thrown::bad_request)?;
    let (Some(count), Some(bytes)) =
        (whole_number(body.get("uploadedPieces")), whole_number(body.get("uploadedBytes")))
    else {
        return Err(Thrown::bad_request("'uploadedPieces' and 'uploadedBytes' say which file is meant."));
    };
    if !(1..=MOST_PIECES).contains(&count) || bytes > MOST_PACKAGE {
        return Ok(Bson::Document(doc! { "kept": [] }));
    }
    let names = piece_keys(&key, count);
    let digests: std::collections::HashSet<String> =
        crate::kv::fields(app, &digests_key(&key)).await.into_iter().map(|(at, _)| at).collect();
    let lengths = crate::kv::lengths(app, &names).await;
    let kept: Vec<usize> = lengths
        .iter()
        .enumerate()
        .filter(|(at, length)| {
            **length == piece_length(*at, count, bytes) && **length > 0 && digests.contains(&at.to_string())
        })
        .map(|(at, _)| at)
        .collect();
    if !kept.is_empty() {
        let mut keys: Vec<String> = kept.iter().map(|at| names[*at].clone()).collect();
        keys.push(digests_key(&key));
        crate::kv::expire(app, &keys, PIECES_FOR_SECONDS).await;
    }
    let kept: Vec<Bson> = kept.into_iter().map(|at| Bson::Int64(crate::num::saturating_i64(at))).collect();
    Ok(Bson::Document(doc! { "kept": kept }))
}

/// How many bytes a piece of a package has, by its place.
fn piece_length(at: usize, count: usize, bytes: usize) -> usize {
    if at + 1 == count { bytes.saturating_sub(PIECE_BYTES.saturating_mul(count - 1)) } else { PIECE_BYTES }
}

/// The package the page sent in pieces for this deployment ([`keep_piece`]; `uploadedPieces` pieces, `uploadedBytes`
/// bytes) : what the servers are asked to read from Redis. Its pieces stay when it is refused : the page sends again
/// what is missing.
async fn gathered_upload(app: &App, reporter: &Reporter, bundle_id: &str, body: &Document) -> Result<Document, String> {
    let key = uploaded_key(&reporter.user_id, bundle_id)?;
    let Some(count) = whole_number(body.get("uploadedPieces")).filter(|count| (1..=MOST_PIECES).contains(count)) else {
        return Err(format!("A bundle is sent in 1 to {MOST_PIECES} pieces : 'uploadedPieces' says how many it was."));
    };
    let Some(bytes) = whole_number(body.get("uploadedBytes")).filter(|bytes| *bytes <= MOST_PACKAGE) else {
        return Err(format!("A bundle has {MOST_PACKAGE} bytes at most : 'uploadedBytes' says how many it has."));
    };
    let message = format!("Gathering the uploaded bundle : {count} piece(s)");
    reporter.stage(app, stage::PREPARING, &message, Document::new()).await;
    let found = gathered(app, &key, count, bytes).await?;
    let message = format!("Uploaded bundle received : {bytes} bytes");
    reporter.stage(app, stage::PREPARING, &message, Document::new()).await;
    Ok(found)
}

/// The pieces of a package the page sent ([`keep_piece`]), checked : every one of them kept, as many bytes as the file
/// has. No piece is read : Redis says their lengths, and what checks them was kept with them. Each one is given an hour
/// from now, so that the servers find them however long the upload took. Their key, their number and what checks each,
/// as [`hand_out`] gives them : the servers read it as they read a package which was handed out.
async fn gathered(app: &App, key: &str, count: usize, bytes: usize) -> Result<Document, String> {
    let names = piece_keys(key, count);
    let digests_of_pieces = digests_key(key);
    let mut keys = names.clone();
    keys.push(digests_of_pieces.clone());
    let kept = crate::kv::expire(app, &keys, PIECES_FOR_SECONDS).await;
    if kept.len() != keys.len() {
        return Err("The pieces of the bundle could not be looked for : the Redis of the installation did not answer."
            .to_owned());
    }
    let missing = |at: usize| {
        format!(
            "Piece {} of {count} of the bundle is not on the servers (it never arrived, or it waited for more than an hour) : upload the bundle again.",
            at + 1
        )
    };
    if let Some(at) = kept[..count].iter().position(|kept| !kept) {
        return Err(missing(at));
    }
    let lengths = crate::kv::lengths(app, &names).await;
    let length: usize = lengths.iter().sum();
    if length != bytes {
        return Err(format!("The bundle arrived with {length} bytes, the file has {bytes} : upload it again."));
    }
    let mut digests: std::collections::HashMap<String, String> =
        crate::kv::fields(app, &digests_of_pieces).await.into_iter().collect();
    let mut in_order = Vec::with_capacity(count);
    for at in 0..count {
        let digest = digests.remove(&at.to_string()).ok_or_else(|| missing(at))?;
        in_order.push(Bson::String(digest));
    }
    Ok(doc! { "packageKey": key, "packagePieces": crate::num::saturating_i64(count), "packageDigests": in_order })
}

/// The hash of what checks the pieces of a package, by their places.
fn digests_key(key: &str) -> String {
    format!("{key}:digests")
}

/// Where the pieces of a package the page sends are kept : under the account and the name the page gave it (its
/// `bundleId`, made from the file, or its `deployId`, a UUID) : 8 to 64 letters, digits and hyphens, nothing which would
/// name another key.
fn uploaded_key(user_id: &str, bundle_id: &str) -> Result<String, String> {
    let named = (8..=64).contains(&bundle_id.len())
        && bundle_id.chars().all(|character| character.is_ascii_alphanumeric() || character == '-');
    if !named || user_id.is_empty() {
        return Err(
            "A bundle sent in pieces is named by its deployId : 8 to 64 letters, digits and hyphens.".to_owned()
        );
    }
    Ok(format!("{}:deploy-upload:{user_id}:{bundle_id}", crate::kv::TEMP_INTERNAL))
}

/// A whole number of 0 or more a request sent (`3` of JSON, `"3"` of a form) : none for anything else.
fn whole_number(value: Option<&Bson>) -> Option<usize> {
    let number = value.map_or(f64::NAN, to_number);
    (number.is_finite() && number.fract() == 0.0)
        .then(|| crate::num::whole_i64(number))
        .and_then(|whole| usize::try_from(whole).ok())
}

/// The uploaded package as [`hand_out`] or the page ([`keep_piece`]) put it in Redis, a few pieces at a time and each
/// one checked, so that it is in memory once, and its SHA-256. A server of an older version hands out its pieces in
/// Base64 : they are read as such.
async fn taken(app: &App, data: &Document) -> Result<(Vec<u8>, String), String> {
    let names = piece_keys_of(data);
    let Ok(digests) = data.get_array("packageDigests") else {
        let mut joined = Joined::keeping(names.len());
        for name in &names {
            let piece = crate::kv::get(app, name)
                .await
                .ok_or("The uploaded package is not in Redis any more : deploy it again.")?;
            joined.push(&piece);
        }
        let sha256 = data.get_str("packageSha256").unwrap_or_default();
        return joined.checked(sha256).map(|bytes| (bytes, sha256.to_owned()));
    };
    if digests.len() != names.len() {
        return Err("The uploaded package did not arrive whole (SHA-256) : it was not installed.".to_owned());
    }
    let mut bytes = Vec::with_capacity(names.len().min(MOST_PIECES).saturating_mul(PIECE_BYTES));
    let mut whole = sha2::Sha256::new();
    let mut at = 0;
    for group in names.chunks(PIECES_READ_AT_ONCE) {
        let read = futures_util::future::join_all(group.iter().map(|name| crate::kv::get_bytes(app, name))).await;
        for piece in read {
            let piece = piece.ok_or("The uploaded package is not in Redis any more : deploy it again.")?;
            if digests[at].as_str() != Some(sha256_of(&piece).as_str()) {
                return Err("The uploaded package did not arrive whole (SHA-256) : it was not installed.".to_owned());
            }
            whole.update(&piece);
            bytes.extend_from_slice(&piece);
            at += 1;
        }
    }
    Ok((bytes, hex::encode(whole.finalize())))
}

/// The pieces of an uploaded package removed from Redis.
async fn forget(app: &App, data: &Document) {
    let mut keys = piece_keys_of(data);
    if let Ok(key) = data.get_str("packageKey") {
        keys.push(digests_key(key));
    }
    let names: Vec<&str> = keys.iter().map(String::as_str).collect();
    crate::kv::remove(app, &names).await;
}

/// A package put back together from pieces in Base64, as a server of an older version keeps them, a piece at a time.
struct Joined {
    hasher: sha2::Sha256,
    bytes: Vec<u8>,
}

impl Joined {
    /// With room for `pieces` pieces from the start : the package is never copied while it grows.
    fn keeping(pieces: usize) -> Self {
        let room = pieces.min(MOST_PIECES).saturating_mul(PIECE_BYTES);
        Self { hasher: sha2::Sha256::new(), bytes: Vec::with_capacity(room) }
    }

    fn push(&mut self, piece: &str) {
        let decoded = am_value::base64::decode_like_node(piece);
        self.hasher.update(&decoded);
        self.bytes.extend_from_slice(&decoded);
    }

    /// The bytes, refused when they are not the package which was handed out.
    fn checked(self, sha256: &str) -> Result<Vec<u8>, String> {
        if hex::encode(self.hasher.finalize()) == sha256 {
            Ok(self.bytes)
        } else {
            Err("The uploaded package did not arrive whole (SHA-256) : it was not installed.".to_owned())
        }
    }
}

fn sha256_of(bytes: &[u8]) -> String {
    hex::encode(sha2::Sha256::digest(bytes))
}

fn piece_keys(key: &str, count: usize) -> Vec<String> {
    (0..count).map(|at| format!("{key}:{at}")).collect()
}

/// The keys of the pieces a request names : none when it names no uploaded package.
fn piece_keys_of(data: &Document) -> Vec<String> {
    let Ok(key) = data.get_str("packageKey") else { return Vec::new() };
    let count = data.get("packagePieces").map_or(0.0, am_value::js::value::to_number);
    // At most what 4 GiB of package makes : a request does not make this server ask for more keys.
    piece_keys(key, crate::num::count_up_to(count, 1024))
}

/// The version in the address of a package of API Maker v4 the page made (`…/api-maker-linux-x64-4.0.1.tgz`).
fn version_of_tar_path(path: &str) -> Option<String> {
    let file = path.rsplit('/').next()?;
    let rest = file.strip_prefix("api-maker-linux-")?.strip_suffix(".tgz")?;
    let (_, version) = rest.split_once('-')?;
    (!version.is_empty()).then(|| version.to_owned())
}

// ────────────────────────────── one server ──────────────────────────────

/// Where this server runs from, as the installer laid it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// `~/projects/api_maker` : what stays from one version to the next.
    pub app_root: PathBuf,
    /// `releases/` : a folder per version.
    pub releases: PathBuf,
    /// The `current` link.
    pub current: PathBuf,
    /// The folder of the running version.
    pub running: PathBuf,
}

/// The layout of an installation from the program which runs (`releases/<version>/api_maker_be`, `current` pointing
/// at it).
///
/// # Errors
///
/// Another layout : said in words.
pub fn layout_of(program: &Path) -> Result<Layout, String> {
    let refused = || {
        format!(
            "This server runs '{}', not a version installed by the installer of version 4 (releases/<version> next to a 'current' link) : update it by hand.",
            program.display()
        )
    };
    let running = program.parent().ok_or_else(refused)?.to_path_buf();
    let releases = running
        .parent()
        .filter(|folder| folder.file_name().is_some_and(|name| name == "releases"))
        .ok_or_else(refused)?
        .to_path_buf();
    let app_root = releases.parent().ok_or_else(refused)?.to_path_buf();
    let current = app_root.join("current");
    let pointed = std::fs::canonicalize(&current).map_err(|_| refused())?;
    if pointed != std::fs::canonicalize(&running).map_err(|_| refused())? {
        return Err(refused());
    }
    Ok(Layout { app_root, releases, current, running })
}

/// Where the files of the running version are, and so how a new version takes their place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installed {
    /// The installer's layout : `releases/<version>` next to a `current` link (the installer of API Maker v4, the
    /// steps by hand of its documentation).
    Releases(Layout),
    /// Any other : the files of the version in the folder of the program, next to what else that folder holds (a
    /// folder of one's own, `~/projects/sava_api_maker` of API Maker Launchpad, the package of npm in `node_modules`).
    Folder(PathBuf),
}

impl Installed {
    /// The program which starts this installation : `current/api_maker_be`, or the one of the folder.
    #[must_use]
    pub fn program(&self) -> PathBuf {
        match self {
            Self::Releases(layout) => layout.current.join(PROGRAM),
            Self::Folder(folder) => folder.join(PROGRAM),
        }
    }

    /// The folder of the work of its deployments : `.am-deploy` of the installation, or of the folder.
    #[must_use]
    pub fn work(&self) -> PathBuf {
        match self {
            Self::Releases(layout) => layout.app_root.join(switch::WORK),
            Self::Folder(folder) => folder.join(switch::WORK),
        }
    }
}

/// Whether the folder of a program is a folder cargo builds into : `target/<profile>/api_maker_be`, the tests of cargo
/// in `target/<profile>/deps`, and in `target/<profile>/build/<package>/<hash>/out` (the layout of the nightly cargo of
/// November 2026, which has no `.fingerprint` folder in the profile). The folder of the profile holds the fingerprints
/// of cargo, or its lock.
fn built_by_cargo(folder: &Path) -> bool {
    folder
        .ancestors()
        .take(5)
        .any(|profile| profile.join(".fingerprint").is_dir() || profile.join(".cargo-lock").is_file())
}

/// How the program which runs was installed : the installer's layout, else the folder of the program.
///
/// # Errors
///
/// A program cargo built (the sources of API Maker, a test), a program named otherwise than the one of a package, the
/// installer's layout whose `current` points at another version than the running one : said in words.
pub fn installed_of(program: &Path) -> Result<Installed, String> {
    let program = std::fs::canonicalize(program).unwrap_or_else(|_| program.to_path_buf());
    let folder = program
        .parent()
        .ok_or_else(|| format!("The folder of the program of this server ('{}') is not known.", program.display()))?;
    if built_by_cargo(folder) {
        return Err(format!(
            "This server runs a build of cargo ('{}') : it is updated by building its sources, not from here.",
            program.display()
        ));
    }
    if program.file_name().is_none_or(|name| name != PROGRAM) {
        return Err(format!(
            "This server runs '{}' : a package puts its program in the place of '{PROGRAM}'. Run it as '{PROGRAM}', then deploy.",
            program.display()
        ));
    }
    let releases = folder.parent().filter(|parent| parent.file_name().is_some_and(|name| name == "releases"));
    if let Some(current) = releases.and_then(Path::parent).map(|app_root| app_root.join("current"))
        && current.symlink_metadata().is_ok()
    {
        return layout_of(&program).map(Installed::Releases).map_err(|_| {
            let pointed = std::fs::canonicalize(&current).map_or_else(|_| "nothing".to_owned(), |to| to.display().to_string());
            format!(
                "'{}' points at {pointed}, not at the version this server runs ('{}') : start the server again so that it runs the version of 'current', then deploy.",
                current.display(),
                folder.display()
            )
        });
    }
    Ok(Installed::Folder(folder.to_path_buf()))
}

/// The unit of systemd this process runs in (`api_maker_be.service`), none when systemd did not start it.
fn systemd_unit() -> Option<String> {
    std::env::var_os("INVOCATION_ID")?;
    let cgroup = std::fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let unit = cgroup
        .lines()
        .filter_map(|line| line.rsplit('/').next())
        .find(|part| part.ends_with(".service"))
        .map(str::to_owned);
    Some(unit.unwrap_or_else(|| "api_maker_be.service".to_owned()))
}

/// The unit of systemd whose main process this one is : none when systemd did not start this process itself, though it
/// runs in a unit (PM2 or the `api-maker` command of npm started by a unit, a terminal of a session).
async fn systemd_unit_of_this_process() -> Option<String> {
    let unit = systemd_unit()?;
    let asked = tokio::process::Command::new("systemctl")
        .args(["show", "--property=MainPID", "--value", &unit])
        .stdin(std::process::Stdio::null())
        .output();
    let said = tokio::time::timeout(Duration::from_secs(10), asked).await.ok()?.ok()?;
    is_main_process(&String::from_utf8_lossy(&said.stdout), std::process::id()).then_some(unit)
}

/// Whether `systemctl show --property=MainPID --value` said this process.
fn is_main_process(said: &str, process: u32) -> bool {
    said.trim().parse::<u32>().is_ok_and(|main| main == process)
}

/// Who starts the new version on this server.
#[derive(Debug)]
enum Start {
    /// systemd, the unit of the installer's layout : a watchdog outside of API Maker restarts it.
    BySystemd { unit: String, layout: Layout },
    /// This process itself, as it starts again ([`switch`]).
    InPlace,
}

/// A version in place on this server, which still has to start.
struct Pending {
    start: Start,
    version: String,
    reporter: Reporter,
}

/// Deploys on this server and answers the request with what happened (`deployedVersion`, or `error`) : the server
/// restarts a few seconds after it answered.
pub async fn run_here(app: &Arc<App>, data: &Document) -> Document {
    let (mut answer, pending) = prepared(app, data).await;
    if let Some(pending) = pending
        && let Some(error) = restarted(app, pending).await
    {
        answer.remove("deployedVersion");
        answer.insert("error", error);
    }
    answer
}

/// Puts the version in place on this server : the answer, and what is left to do (the start by systemd).
async fn prepared(app: &Arc<App>, data: &Document) -> (Document, Option<Pending>) {
    let mut answer = data.clone();
    let reporter = Reporter {
        deploy_id: data.get_str("deployId").unwrap_or_default().to_owned(),
        user_id: data.get_str("deployUserId").unwrap_or_default().to_owned(),
        server: Some((app.server.id.clone(), app.server.name.clone())),
    };
    answer.insert("serverId", app.server.id.as_str());
    match deploy_here(app, data, &reporter).await {
        Ok(pending) => {
            answer.insert("deployedVersion", pending.version.as_str());
            (answer, Some(pending))
        }
        Err(error) => {
            reporter
                .stage(app, stage::FAILED, &format!("Deployment failed : {error}"), doc! { "error": error.as_str() })
                .await;
            answer.insert("error", error);
            (answer, None)
        }
    }
}

/// The new version starts in a few seconds : the watchdog of systemd started, or this process asked to start again. The
/// error when it could not be started.
async fn restarted(app: &Arc<App>, pending: Pending) -> Option<String> {
    let Pending { start, version, reporter } = pending;
    let started = match &start {
        Start::BySystemd { unit, layout } => restart_with_watchdog(app, unit, layout, &version),
        Start::InPlace => {
            start_again_soon(app);
            Ok(())
        }
    };
    match started {
        Ok(()) => {
            let message = format!("Version {version} installed : this server restarts in a few seconds");
            reporter.stage(app, stage::COMPLETED, &message, doc! { "deployedVersion": version.as_str() }).await;
            None
        }
        Err(error) => {
            let message = format!("{version} is in place but the server could not be restarted : {error}");
            reporter
                .stage(
                    app,
                    stage::FAILED,
                    &format!("Deployment failed : {message}"),
                    doc! { "error": message.as_str() },
                )
                .await;
            Some(message)
        }
    }
}

/// Whether a deployment runs on this server now : one at a time.
static DEPLOYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The deployment of this server, as long as it runs.
struct Deploying;

impl Deploying {
    fn start() -> Option<Self> {
        DEPLOYING
            .compare_exchange(false, true, std::sync::atomic::Ordering::SeqCst, std::sync::atomic::Ordering::SeqCst)
            .is_ok()
            .then_some(Self)
    }
}

impl Drop for Deploying {
    fn drop(&mut self) {
        DEPLOYING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

async fn deploy_here(app: &Arc<App>, data: &Document, reporter: &Reporter) -> Result<Pending, String> {
    if !cfg!(target_os = "linux") {
        return Err("The server updates itself on Linux only.".to_owned());
    }
    let program =
        std::env::current_exe().map_err(|error| format!("The program of this server can not be found : {error}"))?;
    // A container of an image : its version is the one of the image.
    if let Some(refused) = container_refusal(&program, &app.settings) {
        return Err(refused);
    }
    let installed = installed_of(&program)?;
    if let Some((version, from)) = switch::waiting() {
        return Err(format!(
            "Version {version} waits already to take the place of {from} on this server : it does when the server starts again."
        ));
    }
    let Some(_deploying) = Deploying::start() else {
        return Err("A deployment runs already on this server : wait for its end.".to_owned());
    };
    // Who starts the new version : systemd for the installer's layout it runs itself, else this process.
    let start = match &installed {
        Installed::Releases(layout) => match systemd_unit_of_this_process().await {
            Some(unit) => Start::BySystemd { unit, layout: layout.clone() },
            None => Start::InPlace,
        },
        Installed::Folder(_) => Start::InPlace,
    };
    // The package is unpacked next to the running version, on its file system : in `releases/`, or in the folder of
    // the work of the deployments, in the folder of the program.
    let unpack_in = match &installed {
        Installed::Releases(layout) => layout.releases.clone(),
        Installed::Folder(folder) => {
            let work = installed.work();
            prepare_work(&work).map_err(|error| {
                format!(
                    "The folder '{}' can not be written by this server : {error}. Run the server as the user the folder belongs to, then deploy.",
                    folder.display()
                )
            })?;
            work
        }
    };
    let arch = this_arch();
    // The package, and the integrity npm gives it (none for a package sent to the page).
    let (bytes, asked, integrity) = match data.get_str("packageKey") {
        Ok(_) => {
            let (bytes, sha256) = taken(app, data).await?;
            reporter
                .stage(
                    app,
                    stage::WRITING_TAR,
                    &format!("Bundle received : {} bytes, SHA-256 {sha256}", bytes.len()),
                    Document::new(),
                )
                .await;
            (bytes, None, None)
        }
        Err(_) => {
            let version = data.get_str("version").unwrap_or("latest").to_owned();
            let (bytes, exact, integrity) = download(app, reporter, arch, &version).await?;
            (bytes, Some(exact), Some(integrity))
        }
    };
    reporter.stage(app, stage::EXTRACTING, &format!("Unpacking {} bytes", bytes.len()), Document::new()).await;
    let unpacked = tokio::task::spawn_blocking(move || unpack(bytes.as_slice(), &unpack_in))
        .await
        .map_err(|error| error.to_string())??;
    let version = unpacked.version.clone();
    if let Some(asked) = &asked
        && *asked != version
    {
        let _ = std::fs::remove_dir_all(&unpacked.folder);
        return Err(format!("The package of {asked} says it is {version}."));
    }
    // The version which runs : the folder of its release, or what its folder says.
    let (from, runs_already) = match &installed {
        Installed::Releases(layout) => {
            let same = std::fs::canonicalize(layout.releases.join(&version))
                .is_ok_and(|folder| Some(folder) == std::fs::canonicalize(&layout.running).ok());
            (folder_name(&layout.running), same)
        }
        Installed::Folder(folder) => {
            let from = version_in(folder);
            let same = from == version;
            (from, same)
        }
    };
    if runs_already {
        let _ = std::fs::remove_dir_all(&unpacked.folder);
        return Err(format!("Version {version} runs already on this server."));
    }
    check_program(&unpacked.folder, &version).await?;
    reporter.log(app, &format!("api_maker_be {version} : built for this machine, it starts."), false).await;
    let (unit, layout) = match (start, installed) {
        (Start::BySystemd { unit, layout }, _) => (unit, layout),
        (Start::InPlace, installed) => return staged_here(app, reporter, installed, unpacked, from, integrity).await,
    };
    // systemd starts it : in place now, `current` moved to it at once.
    let final_folder = layout.releases.join(&version);
    let previous = layout.running.clone();
    reporter
        .stage(
            app,
            stage::BACKUP,
            &format!("The version running now ({}) stays : a failed start goes back to it", folder_name(&previous)),
            Document::new(),
        )
        .await;
    // The new version in place, then `current` moved to it at once.
    let (staged, current, releases) = (unpacked.folder.clone(), layout.current.clone(), layout.releases.clone());
    let target = final_folder.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if target.exists() {
            std::fs::remove_dir_all(&target)
                .map_err(|error| format!("{} could not be replaced : {error}", target.display()))?;
        }
        std::fs::rename(&staged, &target)
            .map_err(|error| format!("{} could not be put in place : {error}", target.display()))?;
        switch_current(&current, &target)
    })
    .await
    .map_err(|error| error.to_string())??;
    reporter
        .stage(
            app,
            stage::COPYING,
            &format!("'current' points at {version}"),
            doc! { "deployedVersion": version.as_str() },
        )
        .await;
    let pruned = tokio::task::spawn_blocking(move || prune(&releases, &[final_folder, previous.clone()]))
        .await
        .unwrap_or_default();
    reporter
        .stage(
            app,
            stage::CLEANUP,
            &format!("{pruned} older version(s) removed, {KEEP_RELEASES} kept"),
            Document::new(),
        )
        .await;
    Ok(Pending { start: Start::BySystemd { unit, layout }, version, reporter: reporter.clone() })
}

/// A version unpacked and checked, kept for the next start of this process, which it takes the place of the running
/// one in ([`switch`]).
async fn staged_here(
    app: &App,
    reporter: &Reporter,
    installed: Installed,
    unpacked: Unpacked,
    from: String,
    integrity: Option<String>,
) -> Result<Pending, String> {
    let version = unpacked.version.clone();
    let mut by_launchpad = launchpad::Staged::default();
    let files = match &installed {
        Installed::Releases(layout) => {
            reporter
                .stage(
                    app,
                    stage::BACKUP,
                    &format!("The version running now ({from}) stays : a failed start goes back to it"),
                    Document::new(),
                )
                .await;
            // The new version next to it : `current` moves to it when this process starts again.
            let (staged, releases) = (unpacked.folder.clone(), layout.releases.clone());
            let target = layout.releases.join(&version);
            let running = layout.running.clone();
            let moved = target.clone();
            let pruned = tokio::task::spawn_blocking(move || -> Result<usize, String> {
                if moved.exists() {
                    std::fs::remove_dir_all(&moved)
                        .map_err(|error| format!("{} could not be replaced : {error}", moved.display()))?;
                }
                std::fs::rename(&staged, &moved)
                    .map_err(|error| format!("{} could not be put in place : {error}", moved.display()))?;
                Ok(prune(&releases, &[moved, running]))
            })
            .await
            .map_err(|error| error.to_string())??;
            let message =
                format!("{version} is in place next to {from} : 'current' points at it when this server starts again");
            reporter.stage(app, stage::COPYING, &message, doc! { "deployedVersion": version.as_str() }).await;
            let message = format!("{pruned} older version(s) removed, {KEEP_RELEASES} kept");
            reporter.stage(app, stage::CLEANUP, &message, Document::new()).await;
            target
        }
        Installed::Folder(folder) => {
            let previous = installed.work().join(switch::PREVIOUS);
            let message = format!(
                "The version running now ({from}) goes to '{}' as the new one takes its place : a failed start goes back to it",
                previous.display()
            );
            reporter.stage(app, stage::BACKUP, &message, Document::new()).await;
            let message = format!(
                "{version} waits next to {from} : it takes its place in '{}' when this server starts again",
                folder.display()
            );
            reporter.stage(app, stage::COPYING, &message, doc! { "deployedVersion": version.as_str() }).await;
            if launchpad::installed_by_launchpad(folder) || launchpad::installed_by_cloud(folder) {
                by_launchpad = for_launchpad(app, reporter, folder, &unpacked, &from, integrity).await;
            }
            reporter
                .stage(
                    app,
                    stage::CLEANUP,
                    "The files of the person in the folder (.env, uploads…) stay where they are",
                    Document::new(),
                )
                .await;
            unpacked.folder
        }
    };
    let staged =
        switch::Staged { installed, files: files.clone(), version: version.clone(), from, launchpad: by_launchpad };
    if let Err(error) = switch::stage(staged) {
        let _ = std::fs::remove_dir_all(&files);
        return Err(error);
    }
    Ok(Pending { start: Start::InPlace, version, reporter: reporter.clone() })
}

/// What a deployment of a server API Maker Launchpad installed does besides the files of the new version : a copy of
/// its admin panel for each reverse proxy of this server, made now and switched with the program, and what the record
/// of Launchpad says once it is in place. What could not be done is said : the new version is installed all the same.
/// The same for a server of API Maker Cloud, which looks after its servers by itself : its words are other ones.
async fn for_launchpad(
    app: &App,
    reporter: &Reporter,
    folder: &Path,
    unpacked: &Unpacked,
    from: &str,
    integrity: Option<String>,
) -> launchpad::Staged {
    let version = unpacked.version.clone();
    let (found, admin_panel, making) =
        (launchpad::served_panels(folder), unpacked.folder.join("admin-panel"), version.clone());
    let (panels, failed) = tokio::task::spawn_blocking(move || {
        let (mut made, mut failed) = (Vec::new(), Vec::new());
        for panel in found {
            match launchpad::prepare_panel(&panel, &admin_panel, &making) {
                Ok(prepared) => made.push(prepared),
                Err(error) => failed.push((panel, error)),
            }
        }
        (made, failed)
    })
    .await
    .unwrap_or_default();
    for panel in &panels {
        let message = format!(
            "The admin panel the reverse proxy of this server serves ('{}') is made for {version} : it changes with the program",
            panel.folder.join(&panel.served).display()
        );
        reporter.log(app, &message, false).await;
    }
    for (panel, error) in &failed {
        let message = format!(
            "The admin panel the reverse proxy of this server serves ('{}') stays at {from} : {error}",
            panel.folder.join(&panel.served).display()
        );
        reporter.log(app, &message, true).await;
    }
    let serves_its_own = !app.settings.am.admin_panel.folder.trim().is_empty();
    if panels.is_empty() && failed.is_empty() && !serves_its_own {
        // The container of the Full Docker installation reaches the admin panels of its server once a Launchpad of
        // November 2026 deployed it.
        let proxy = if Path::new("/.dockerenv").exists() {
            "a reverse proxy this container does not reach (on another server, or the container was made by an older Launchpad : deploy the environment from Launchpad once)"
        } else {
            "a reverse proxy of another server (the gateway of the environment)"
        };
        let message = if launchpad::installed_by_cloud(folder) {
            format!(
                "The admin panel of this installation is served by the web server of another server : it shows version {from} until API Maker Cloud brings it the new one, by itself, within some minutes."
            )
        } else {
            format!(
                "The admin panel of this installation is served by {proxy} : it shows version {from} until the environment is deployed from API Maker Launchpad."
            )
        };
        reporter.log(app, &message, false).await;
    }
    if launchpad::installed_by_cloud(folder) {
        // API Maker Cloud looks at its servers some times an hour, and takes over what it finds there.
        let message = if integrity.is_some() {
            format!(
                "API Maker Cloud runs this server : it sees version {version} by itself within some minutes, and keeps it."
            )
        } else {
            format!(
                "API Maker Cloud runs this server : it shows version {version} within some minutes. It keeps released versions only."
            )
        };
        reporter.log(app, &message, false).await;
        return launchpad::Staged { integrity, panels };
    }
    // A package of npm is the one Launchpad would install : it keeps the version. A package sent to the page is not.
    let kept = if integrity.is_some() {
        "Launchpad keeps that version".to_owned()
    } else {
        format!("Launchpad keeps it once {version} is chosen in the settings of the environment")
    };
    let message = format!(
        "API Maker Launchpad installed this server : its record ('{}') says {version} once it is in place, and {kept}.",
        folder.join(launchpad::RECORD).display()
    );
    reporter.log(app, &message, false).await;
    launchpad::Staged { integrity, panels }
}

/// This process starts again in a few seconds, once it answered : as the version staged.
fn start_again_soon(app: &Arc<App>) {
    let app = Arc::clone(app);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(3)).await;
        tracing::info!("[DEPLOY] 👉 Restarting the process : a new version takes its place.");
        app.restart.ask();
    });
}

/// The folder of the work of the deployments of a folder, made, without what a deployment which did not end left
/// there (the way back of the last switch and its note stay).
fn prepare_work(work: &Path) -> Result<(), String> {
    std::fs::create_dir_all(work).map_err(|error| format!("{} could not be made ({error})", work.display()))?;
    let probe = work.join(format!(".probe-{}", uuid::Uuid::new_v4().simple()));
    std::fs::write(&probe, b"").map_err(|error| format!("nothing can be written in {} ({error})", work.display()))?;
    let _ = std::fs::remove_file(&probe);
    for entry in std::fs::read_dir(work).map_err(|error| error.to_string())?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        // A staged version waits in the memory of a process : one left in this folder waits for nothing any more.
        if name.starts_with(".unpacking-") || name.ends_with(".new") {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

/// The version a folder holds : its `VERSION`, else the one of this program.
fn version_in(folder: &Path) -> String {
    std::fs::read_to_string(folder.join("VERSION"))
        .ok()
        .map(|text| text.trim().to_owned())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| this_version().to_owned())
}

// ────────────────────────────── a container of an image ──────────────────────────────

use crate::product::DOCKER_REPOSITORY;

/// The image of API Maker this server runs from : `AM_DOCKER_IMAGE`, which the image of Docker Hub sets
/// (`<repository>:4.6.0`). None outside of it.
#[must_use]
pub fn docker_image() -> Option<String> {
    std::env::var("AM_DOCKER_IMAGE").ok().map(|image| image.trim().to_owned()).filter(|image| !image.is_empty())
}

/// Why this server does not update itself from its admin panel, when it runs in a container whose image holds its
/// program : the image of Docker Hub (`AM_DOCKER_IMAGE`), or a program on the file system of the container itself.
/// A new version would last only as long as the container : the next container of the image runs the version of the
/// image again. A program in a folder of the machine mounted into a container updates itself as before.
#[must_use]
pub fn refusal_here(settings: &am_settings::Settings) -> Option<String> {
    let program = std::env::current_exe().ok()?;
    container_refusal(&program, settings)
}

fn container_refusal(program: &Path, settings: &am_settings::Settings) -> Option<String> {
    let image = docker_image();
    let inside = image.is_some() || program.parent().is_some_and(runs_in_the_container_itself);
    refusal_of_container(image.as_deref(), inside, container_run_by(settings))
}

/// The words of [`refusal_here`] : what runs this server, and how its version changes.
fn refusal_of_container(image: Option<&str>, inside: bool, run_by: InstalledBy) -> Option<String> {
    if !inside {
        return None;
    }
    let runs = image.map_or_else(
        || "a Docker container, its program inside the container".to_owned(),
        |image| format!("a Docker container of the image {image}"),
    );
    if run_by == InstalledBy::Cloud {
        return Some(format!(
            "This server runs in {runs}, which API Maker Cloud runs : API Maker Cloud brings it new versions of API Maker. The admin panel does not change the version of a container."
        ));
    }
    if run_by == InstalledBy::Launchpad {
        return Some(format!(
            "This server runs in {runs}, which API Maker Launchpad runs : choose the version of API Maker in Launchpad (the settings of the project, or of the environment). Launchpad pulls the image of that version and starts it. The admin panel does not change the version of a container."
        ));
    }
    let repository =
        image.and_then(|image| image.rsplit_once(':')).map_or(DOCKER_REPOSITORY, |(repository, _)| repository);
    Some(format!(
        "This server runs in {runs} : its version is the version of the image. Upgrade by pulling the image of the new version and making the container again : `docker compose pull && docker compose up -d`, or `docker pull {repository}:<version>` then `docker run` as before. The data stays in its folder (/var/lib/api-maker) ; its SQLite files are copied before the new version opens them."
    ))
}

/// Whether this process runs in a container with its program in the container itself : on the file system of the
/// container, not in a folder of the machine mounted into it.
fn runs_in_the_container_itself(folder: &Path) -> bool {
    let in_a_container = Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists();
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        let device = |path: &Path| std::fs::metadata(path).map(|found| found.dev()).ok();
        in_a_container && device(folder).is_some() && device(folder) == device(Path::new("/"))
    }
    #[cfg(not(unix))]
    {
        let _ = folder;
        in_a_container
    }
}

fn folder_name(folder: &Path) -> String {
    folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The package of a version for this machine, its SHA-512 checked : its bytes, the exact version and the integrity npm
/// gives it.
async fn download(
    app: &App,
    reporter: &Reporter,
    arch: &str,
    asked: &str,
) -> Result<(Vec<u8>, String, String), String> {
    let name = package_name(arch);
    let address = format!("{}/{}", registry(), name.replacen('/', "%2F", 1));
    reporter.stage(app, stage::DOWNLOADING, &format!("Reading the versions of {name}"), Document::new()).await;
    let fetched = crate::fetch::get(&address, Duration::from_secs(60))
        .await
        .map_err(|error| format!("The registry {} could not be reached : {error}", registry()))?;
    if fetched.status == 404 {
        return Err(format!("The registry has no package {name}."));
    }
    let metadata: serde_json::Value = serde_json::from_slice(&fetched.body)
        .map_err(|_| format!("The registry answered {} for {name}.", fetched.status))?;
    let version = if asked == "latest" {
        metadata["dist-tags"]["latest"].as_str().unwrap_or_default().to_owned()
    } else {
        asked.to_owned()
    };
    let dist = &metadata["versions"][&version]["dist"];
    let (Some(tarball), Some(integrity)) = (dist["tarball"].as_str(), dist["integrity"].as_str()) else {
        return Err(format!("{name} has no version '{asked}'."));
    };
    reporter
        .stage(
            app,
            stage::DOWNLOADING,
            &format!("Downloading {name}@{version}"),
            doc! { "downloaded": { "bytes": 0, "total": 0 } },
        )
        .await;
    let asked_package = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: tarball.to_owned(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    let package = crate::fetch::request(asked_package, Duration::from_secs(15 * 60), MOST_PACKAGE)
        .await
        .map_err(|error| format!("{tarball} could not be downloaded : {error}"))?;
    if package.status != 200 {
        return Err(format!("{tarball} answered {}.", package.status));
    }
    let size = package.body.len() as f64;
    if !integrity_matches(integrity, &package.body) {
        return Err(format!(
            "The package of {version} is not the one the registry describes (SHA-512) : it was not installed."
        ));
    }
    let total = crate::num::js_number(size);
    reporter
        .stage(
            app,
            stage::DOWNLOADING,
            &format!("Downloaded {name}@{version} : {size} bytes, SHA-512 checked"),
            doc! { "downloaded": { "bytes": total.clone(), "total": total } },
        )
        .await;
    Ok((package.body, version, integrity.to_owned()))
}

/// Whether bytes are the ones an integrity of npm (`sha512-<base64>`) describes.
#[must_use]
pub fn integrity_matches(integrity: &str, bytes: &[u8]) -> bool {
    let Some(expected) = integrity.split_whitespace().find_map(|part| part.strip_prefix("sha512-")) else {
        return false;
    };
    am_value::base64::encode(&sha2::Sha512::digest(bytes)) == expected
}

/// A version unpacked into `releases/<version>.new`.
#[derive(Debug)]
struct Unpacked {
    folder: PathBuf,
    version: String,
}

/// Unpacks a package (`.tgz` of npm, `.tar.gz` of a release : the files under one folder) into
/// `releases/<version>.new`. The version is the one of its `VERSION` file.
///
/// It is unpacked as it is read : each file goes from the archive to the disk, so the archive is never whole in
/// memory (a package of 120 MB is 300 MB of programs). Until its `VERSION` was read it is written under a name of its
/// own, and a package which is refused leaves nothing behind.
fn unpack(package: impl Read, releases: &Path) -> Result<Unpacked, String> {
    let staging = releases.join(format!(".unpacking-{}", uuid::Uuid::new_v4().simple()));
    let unpacked = unpack_into(package, &staging).and_then(|version| {
        let folder = releases.join(format!("{version}.new"));
        if folder.exists() {
            std::fs::remove_dir_all(&folder)
                .map_err(|error| format!("{} could not be emptied : {error}", folder.display()))?;
        }
        std::fs::rename(&staging, &folder)
            .map_err(|error| format!("{} could not be put in place : {error}", folder.display()))?;
        Ok(Unpacked { folder, version })
    });
    if unpacked.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    unpacked
}

/// Writes the files of a package into `folder` : its version.
fn unpack_into(package: impl Read, folder: &Path) -> Result<String, String> {
    use std::io::Write as _;

    let mut archive = tar::Reader::new(flate2::read::GzDecoder::new(package));
    let mut version: Option<String> = None;
    let mut has_program = false;
    let mut buffer = vec![0_u8; 256 * 1024];
    while let Some(entry) = archive.next()? {
        // The first folder (`package/`, `api-maker-<version>-linux-<arch>/`) is the package itself.
        let Some((_, inner)) = entry.path.split_once('/') else { continue };
        if inner.is_empty() || entry.kind != tar::Kind::File {
            continue;
        }
        if inner.split('/').any(|part| part == ".." || part.is_empty()) || inner.starts_with('/') {
            return Err(format!("The package holds a file outside of itself : {}", entry.path));
        }
        let target = folder.join(inner);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("{} could not be made : {error}", parent.display()))?;
        }
        let not_written = |error: std::io::Error| format!("{} could not be written : {error}", target.display());
        let mut file = std::fs::File::create(&target).map_err(not_written)?;
        // The text of the first `VERSION`, a few bytes : kept while it is written.
        let keeps_text = inner == "VERSION" && version.is_none() && entry.size <= 4096;
        let mut text = Vec::new();
        let mut content = archive.content();
        loop {
            let read = match content.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error.to_string()),
            };
            if keeps_text {
                text.extend_from_slice(&buffer[..read]);
            }
            file.write_all(&buffer[..read]).map_err(not_written)?;
        }
        drop(file);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = if entry.mode & 0o111 != 0 { 0o755 } else { 0o644 };
            let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(mode));
        }
        if keeps_text {
            version = Some(String::from_utf8_lossy(&text).trim().to_owned());
        }
        has_program |= inner == "api_maker_be";
    }
    let version = version
        .filter(|version| {
            !version.is_empty()
                && version.chars().all(|character| character.is_ascii_alphanumeric() || ".-+".contains(character))
        })
        .ok_or("The package has no VERSION : it is no package of version 4.")?;
    if !has_program {
        return Err("The package has no program api_maker_be : it is no package of version 4.".to_owned());
    }
    Ok(version)
}

/// The machine a program of Linux is built for (`e_machine` of its ELF header) : `x64`, `arm64`.
#[must_use]
pub fn elf_arch(header: &[u8]) -> Option<&'static str> {
    if header.len() < 20 || &header[..4] != b"\x7fELF" {
        return None;
    }
    match u16::from_le_bytes([header[18], header[19]]) {
        62 => Some("x64"),
        183 => Some("arm64"),
        _ => Some("other"),
    }
}

/// The program of a version : built for this machine, and saying its version.
async fn check_program(folder: &Path, version: &str) -> Result<(), String> {
    let program = folder.join("api_maker_be");
    let mut header = [0_u8; 20];
    std::fs::File::open(&program)
        .and_then(|mut file| file.read_exact(&mut header))
        .map_err(|error| format!("{} can not be read : {error}", program.display()))?;
    let built_for = elf_arch(&header).ok_or("api_maker_be of the package is no program of Linux.")?;
    if built_for != this_arch() {
        let _ = std::fs::remove_dir_all(folder);
        return Err(format!(
            "The package is built for {built_for}, this server is {} : it was not installed.",
            this_arch()
        ));
    }
    let said =
        tokio::time::timeout(Duration::from_secs(20), tokio::process::Command::new(&program).arg("--version").output())
            .await;
    match said {
        Ok(Ok(output)) => {
            let checked = version_said(
                version,
                output.status.success(),
                &String::from_utf8_lossy(&output.stdout),
                &String::from_utf8_lossy(&output.stderr),
                output.status.code(),
            );
            if checked.is_err() {
                let _ = std::fs::remove_dir_all(folder);
            }
            checked
        }
        Ok(Err(error)) => {
            let _ = std::fs::remove_dir_all(folder);
            Err(format!("api_maker_be {version} does not start here : {error}"))
        }
        Err(_) => {
            let _ = std::fs::remove_dir_all(folder);
            Err(format!("api_maker_be {version} did not say its version in 20 seconds."))
        }
    }
}

/// What `api_maker_be --version` answered (`api_maker_be 4.0.1`), checked against the version of the package.
fn version_said(version: &str, success: bool, stdout: &str, stderr: &str, code: Option<i32>) -> Result<(), String> {
    let said = stdout.lines().next().and_then(|line| line.split_whitespace().last()).unwrap_or_default();
    if success && said == version {
        return Ok(());
    }
    if success && !said.is_empty() {
        return Err(format!("The package says it is {version} but its program is {said} : it was not installed."));
    }
    let cause = match (stderr.trim(), code) {
        ("", Some(code)) => format!("it ended with the code {code}"),
        ("", None) => "it was stopped by a signal".to_owned(),
        (stderr, _) => stderr.to_owned(),
    };
    Err(format!("api_maker_be {version} does not start here : {cause}"))
}

/// `current` pointed at a folder, at once (a new link renamed over the old one).
fn switch_current(current: &Path, target: &Path) -> Result<(), String> {
    let next = current.with_file_name("current.next");
    let _ = std::fs::remove_file(&next);
    link(current, target, &next)?;
    std::fs::rename(&next, current).map_err(|error| format!("{} could not be moved : {error}", current.display()))
}

/// `next` made a link to `target`, which [`switch_current`] renames into `current`.
#[cfg(unix)]
fn link(_current: &Path, target: &Path, next: &Path) -> Result<(), String> {
    std::os::unix::fs::symlink(target, next).map_err(|error| format!("{} could not be made : {error}", next.display()))
}

/// No link is made here : `current` can not point at another folder.
#[cfg(not(unix))]
fn link(current: &Path, target: &Path, _next: &Path) -> Result<(), String> {
    Err(format!("{} can not point at {} here", current.display(), target.display()))
}

/// Removes the oldest versions : the newest [`KEEP_RELEASES`] stay, and so do `keep`. How many went.
fn prune(releases: &Path, keep: &[PathBuf]) -> usize {
    let keep: Vec<PathBuf> = keep.iter().filter_map(|folder| std::fs::canonicalize(folder).ok()).collect();
    let mut folders: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(releases)
        .map(|entries| {
            entries
                .flatten()
                .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
                .collect()
        })
        .unwrap_or_default();
    folders.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    let mut removed = 0;
    for (_, folder) in folders.into_iter().skip(KEEP_RELEASES) {
        if std::fs::canonicalize(&folder).is_ok_and(|real| keep.contains(&real)) {
            continue;
        }
        if std::fs::remove_dir_all(&folder).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// A text for a shell, in single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The work of the watchdog : systemd restarts API Maker, then the new version must answer on its port (its page, with
/// curl ; a connection, on a server without curl); else `current` goes back to `previous` and that one is started.
#[must_use]
pub fn watchdog_script(unit: &str, port: u16, current: &Path, previous: &Path) -> String {
    let (unit, current_text, previous_text) =
        (quoted(unit), quoted(&current.display().to_string()), quoted(&previous.display().to_string()));
    let next = quoted(&current.with_file_name("current.next").display().to_string());
    format!(
        "sleep 3\nsystemctl restart {unit}\nfor try in $(seq 1 {WATCH_TRIES}); do\n    sleep 2\n    if command -v curl >/dev/null 2>&1; then\n        if curl -fsS -o /dev/null --max-time 3 http://127.0.0.1:{port}/; then exit 0; fi\n    elif timeout 3 bash -c 'exec 3<>/dev/tcp/127.0.0.1/{port}' 2>/dev/null; then exit 0; fi\ndone\necho \"The server did not answer after the update : going back to {}\"\nln -sfn {previous_text} {next} && mv -T {next} {current_text} && systemctl restart {unit}\n",
        folder_name(previous),
    )
}

/// Starts the watchdog outside of API Maker's own unit : stopping API Maker stops everything of its unit.
fn restart_with_watchdog(app: &App, unit: &str, layout: &Layout, version: &str) -> Result<(), String> {
    let script = watchdog_script(unit, app.settings.am.port, &layout.current, &layout.running);
    let name =
        format!("api_maker_be-update-{}", version.replace(|character: char| !character.is_ascii_alphanumeric(), "-"));
    let started = std::process::Command::new("systemd-run")
        .args([
            "--unit",
            &name,
            "--description",
            "The start of a new version, and going back when it does not answer",
            "--quiet",
            "--collect",
            "--no-block",
            "/bin/bash",
            "-c",
            &script,
        ])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("systemd-run : {error}"))?;
    if started.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&started.stderr).trim().to_owned()) }
}

/// Reading archives of tar (ustar, with the long names of GNU tar and of pax) as they come : an entry at a time, its
/// content read where it goes, so that an archive is never whole in memory.
mod tar {
    use std::io::Read;

    /// What an entry is.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Kind {
        /// A file.
        File,
        /// A folder.
        Folder,
        /// A link, a device… : not unpacked.
        Other,
    }

    /// An entry of an archive : its content is read with [`Reader::content`], before the next entry is asked for.
    #[derive(Debug)]
    pub(super) struct Entry {
        /// Its path in the archive.
        pub(super) path: String,
        /// Its mode (`0o755`) : what a file unpacked keeps (Unix alone).
        #[cfg_attr(not(unix), allow(dead_code))]
        pub(super) mode: u32,
        /// What it is.
        pub(super) kind: Kind,
        /// How many bytes its content has.
        pub(super) size: u64,
    }

    const BLOCK: u64 = 512;
    /// The most bytes of the long name of an entry (GNU, pax) : a name, never a file.
    const MOST_NAME: u64 = 1024 * 1024;
    /// What an archive which ends too soon says.
    const CUT_SHORT: &str = "the archive is cut short";

    /// What a read of the archive which failed says : what the package is not (a gzip which is none, damaged).
    fn unreadable(error: &std::io::Error) -> String {
        format!("The package is no .tgz : {error}")
    }

    /// An archive, read once from its start to its end.
    pub(super) struct Reader<R> {
        source: R,
        /// What was not read yet of the content of the entry given last.
        unread: u64,
        /// The bytes after that content, up to the next block.
        padding: u64,
        ended: bool,
    }

    impl<R: Read> Reader<R> {
        pub(super) fn new(source: R) -> Self {
            Self { source, unread: 0, padding: 0, ended: false }
        }

        /// The next entry, `None` at the end of the archive. What was not read of the entry before is passed over.
        pub(super) fn next(&mut self) -> Result<Option<Entry>, String> {
            let mut long_name: Option<String> = None;
            while !self.ended {
                // The content of the entry before is there whole; the padding of the last one may be missing.
                let unread = std::mem::take(&mut self.unread);
                if self.pass(unread)? < unread {
                    return Err(CUT_SHORT.to_owned());
                }
                let padding = std::mem::take(&mut self.padding);
                if self.pass(padding)? < padding {
                    self.ended = true;
                    break;
                }
                let mut header = [0_u8; 512];
                let filled = self.fill(&mut header)?;
                if filled == 0 || (filled == header.len() && header.iter().all(|byte| *byte == 0)) {
                    self.ended = true;
                    break;
                }
                if filled < header.len() {
                    return Err(CUT_SHORT.to_owned());
                }
                let size = octal(&header[124..136])?;
                let mode = u32::try_from(octal(&header[100..108])?).unwrap_or(0o644);
                let type_flag = header[156];
                self.unread = size;
                self.padding = size
                    .checked_next_multiple_of(BLOCK)
                    .ok_or_else(|| format!("a size of the archive is too large : {size}"))?
                    - size;
                match type_flag {
                    // The long name of the next entry : GNU, then pax.
                    b'L' => long_name = Some(text(&self.name_content()?)),
                    b'x' => long_name = pax_path(&self.name_content()?).or(long_name),
                    b'g' => {}
                    _ => {
                        let name = text(&header[0..100]);
                        let prefix =
                            if &header[257..262] == b"ustar" { text(&header[345..500]) } else { String::new() };
                        let path = long_name
                            .take()
                            .unwrap_or_else(|| if prefix.is_empty() { name } else { format!("{prefix}/{name}") });
                        let kind = match type_flag {
                            b'0' | 0 | b'7' => Kind::File,
                            b'5' => Kind::Folder,
                            _ => Kind::Other,
                        };
                        return Ok(Some(Entry { path, mode, kind, size }));
                    }
                }
            }
            // A long name with no entry after it : the rest is missing.
            if long_name.is_some() {
                return Err(CUT_SHORT.to_owned());
            }
            Ok(None)
        }

        /// The content of the entry given last, as it is read : an error when the archive ends before it does.
        pub(super) fn content(&mut self) -> Content<'_, R> {
            Content { reader: self }
        }

        /// The content of the entry given last as bytes : a long name, which is never long.
        fn name_content(&mut self) -> Result<Vec<u8>, String> {
            if self.unread > MOST_NAME {
                return Err(format!("a name of the archive has more than {MOST_NAME} bytes"));
            }
            let mut bytes = Vec::new();
            self.content().read_to_end(&mut bytes).map_err(|error| error.to_string())?;
            Ok(bytes)
        }

        /// Passes `count` bytes over : how many there were.
        fn pass(&mut self, count: u64) -> Result<u64, String> {
            std::io::copy(&mut self.source.by_ref().take(count), &mut std::io::sink())
                .map_err(|error| unreadable(&error))
        }

        /// Fills `buffer` : how many bytes there were, fewer at the end of the archive.
        fn fill(&mut self, buffer: &mut [u8]) -> Result<usize, String> {
            let mut filled = 0;
            while filled < buffer.len() {
                match self.source.read(&mut buffer[filled..]) {
                    Ok(0) => break,
                    Ok(read) => filled += read,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(unreadable(&error)),
                }
            }
            Ok(filled)
        }
    }

    /// The content of an entry ([`Reader::content`]) : no more than it has.
    pub(super) struct Content<'a, R> {
        reader: &'a mut Reader<R>,
    }

    impl<R: Read> Read for Content<'_, R> {
        fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
            let unread = self.reader.unread;
            if unread == 0 || buffer.is_empty() {
                return Ok(0);
            }
            let most = buffer.len().min(usize::try_from(unread).unwrap_or(usize::MAX));
            let read = match self.reader.source.read(&mut buffer[..most]) {
                Ok(0) => return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, CUT_SHORT)),
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => return Err(error),
                Err(error) => return Err(std::io::Error::other(unreadable(&error))),
            };
            self.reader.unread -= read as u64;
            Ok(read)
        }
    }

    fn text(field: &[u8]) -> String {
        let end = field.iter().position(|byte| *byte == 0).unwrap_or(field.len());
        String::from_utf8_lossy(&field[..end]).into_owned()
    }

    fn octal(field: &[u8]) -> Result<u64, String> {
        // A number too large for octal is in binary, its first byte with the high bit (GNU).
        if field.first().is_some_and(|byte| byte & 0x80 != 0) {
            return Ok(field[1..].iter().fold(0_u64, |number, byte| (number << 8) | u64::from(*byte)));
        }
        let digits = text(field);
        let digits = digits.trim_matches(|character: char| character == ' ' || character == '\0');
        if digits.is_empty() {
            return Ok(0);
        }
        u64::from_str_radix(digits, 8).map_err(|_| format!("a size of the archive is no number : '{digits}'"))
    }

    /// The `path` of the records of a pax header (`<length> path=<value>\n`).
    fn pax_path(records: &[u8]) -> Option<String> {
        let mut rest = records;
        while !rest.is_empty() {
            let space = rest.iter().position(|byte| *byte == b' ')?;
            let length: usize = std::str::from_utf8(&rest[..space]).ok()?.parse().ok()?;
            if length == 0 || length > rest.len() {
                return None;
            }
            let record = &rest[space + 1..length];
            let record = record.strip_suffix(b"\n").unwrap_or(record);
            if let Some(value) = record.strip_prefix(b"path=") {
                return Some(String::from_utf8_lossy(value).into_owned());
            }
            rest = &rest[length..];
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_of_an_image_never_updates_itself() {
        // A server of the machine (or a program in a folder mounted into a container) : allowed.
        assert_eq!(refusal_of_container(None, false, InstalledBy::Docker), None);
        assert_eq!(refusal_of_container(None, false, InstalledBy::Launchpad), None);
        assert_eq!(refusal_of_container(None, false, InstalledBy::Cloud), None);
        // The image of Docker Hub : its version is the one of the image, a new image is a new version.
        let image = format!("{DOCKER_REPOSITORY}:4.6.0");
        let docker = refusal_of_container(Some(&image), true, InstalledBy::Docker).expect("refused");
        assert!(docker.contains(&format!("the image {image}")), "{docker}");
        assert!(docker.contains("docker compose pull && docker compose up -d"), "{docker}");
        assert!(docker.contains(&format!("docker pull {DOCKER_REPOSITORY}:<version>")), "{docker}");
        // Another repository (a mirror) is named as it is.
        let mirror = refusal_of_container(Some("registry.example.com/am/api-maker:4.6.0"), true, InstalledBy::Docker)
            .expect("refused");
        assert!(mirror.contains("docker pull registry.example.com/am/api-maker:<version>"), "{mirror}");
        // API Maker Launchpad runs the container : the version is chosen there.
        let launchpad = refusal_of_container(Some(&image), true, InstalledBy::Launchpad).expect("refused");
        assert!(launchpad.contains("API Maker Launchpad runs") && !launchpad.contains("docker compose"), "{launchpad}");
        // API Maker Cloud runs the container : it brings the versions, and nobody is sent to Launchpad.
        let cloud = refusal_of_container(Some(&image), true, InstalledBy::Cloud).expect("refused");
        assert!(cloud.contains("API Maker Cloud brings it new versions"), "{cloud}");
        assert!(!cloud.contains("Launchpad") && !cloud.contains("docker compose"), "{cloud}");
        // Any other container with its program inside it.
        let inside = refusal_of_container(None, true, InstalledBy::Docker).expect("refused");
        assert!(inside.contains("its program inside the container"), "{inside}");
        assert!(inside.contains(&format!("docker pull {DOCKER_REPOSITORY}:<version>")), "{inside}");
    }

    #[test]
    fn the_program_must_say_the_version_of_its_package() {
        assert_eq!(version_said("4.0.1", true, "api_maker_be 4.0.1\n", "", Some(0)), Ok(()));
        assert_eq!(
            version_said("4.0.3", true, "api_maker_be 4.0.1\n", "", Some(0)).unwrap_err(),
            "The package says it is 4.0.3 but its program is 4.0.1 : it was not installed."
        );
        // Not a part of a longer version.
        assert!(version_said("4.0.1", true, "api_maker_be 4.0.10\n", "", Some(0)).is_err());
        assert_eq!(
            version_said("4.0.2", false, "", "error while loading shared libraries: libssl.so.3\n", Some(127))
                .unwrap_err(),
            "api_maker_be 4.0.2 does not start here : error while loading shared libraries: libssl.so.3"
        );
        assert_eq!(
            version_said("4.0.2", false, "", "", Some(1)).unwrap_err(),
            "api_maker_be 4.0.2 does not start here : it ended with the code 1"
        );
        assert_eq!(
            version_said("4.0.2", false, "", "", None).unwrap_err(),
            "api_maker_be 4.0.2 does not start here : it was stopped by a signal"
        );
        assert!(version_said("4.0.2", true, "", "", Some(0)).unwrap_err().contains("it ended with the code 0"));
    }

    /// Pieces in Base64 put back together as [`taken`] does, checked against the SHA-256 a server of an older version
    /// handed out.
    fn joined(pieces: &[String], sha256: &str) -> Result<Vec<u8>, String> {
        let mut joined = Joined::keeping(pieces.len());
        for piece in pieces {
            joined.push(piece);
        }
        joined.checked(sha256)
    }

    #[test]
    fn pieces_of_an_older_server_come_back_whole() {
        let package: Vec<u8> =
            (0..PIECE_BYTES * 2 + 1234).map(|at| u8::try_from(at % 251).expect("below 251")).collect();
        let pieces: Vec<String> = package.chunks(PIECE_BYTES).map(am_value::base64::encode).collect();
        assert_eq!(pieces.len(), 3);
        assert!(pieces.iter().all(|piece| piece.len() <= PIECE_BYTES.div_ceil(3) * 4));
        let sha256 = sha256_of(&package);
        assert_eq!(joined(&pieces, &sha256).as_deref(), Ok(package.as_slice()));
        // A piece missing, out of order or changed : refused.
        assert!(joined(&pieces[..2], &sha256).unwrap_err().contains("SHA-256"));
        assert!(joined(&[pieces[1].clone(), pieces[0].clone(), pieces[2].clone()], &sha256).is_err());
        let mut changed = pieces;
        changed[2] = am_value::base64::encode(b"other bytes");
        assert!(joined(&changed, &sha256).is_err());
    }

    #[test]
    fn the_length_of_each_piece_comes_from_the_file() {
        assert_eq!(piece_length(0, 3, PIECE_BYTES * 2 + 5), PIECE_BYTES);
        assert_eq!(piece_length(1, 3, PIECE_BYTES * 2 + 5), PIECE_BYTES);
        assert_eq!(piece_length(2, 3, PIECE_BYTES * 2 + 5), 5);
        assert_eq!(piece_length(0, 1, 10), 10);
        // A file which says less than its pieces hold matches no piece.
        assert_eq!(piece_length(1, 2, 3), 0);
    }

    #[test]
    fn a_server_of_an_older_version_is_named_before_it_fails_on_the_pieces() {
        assert!(reads_only_base64("4.0.0") || this_version() == "4.0.0");
        assert!(reads_only_base64("3.4.0"));
        assert!(reads_only_base64("4.0.0-beta.11") || this_version() == "4.0.0-beta.11");
        assert!(!reads_only_base64("4.1.0"));
        assert!(!reads_only_base64("4.1.0-beta.1"));
        assert!(!reads_only_base64("5.0.0"));
        assert!(!reads_only_base64(this_version()), "a build of the sources has the number of the last release");
        assert!(!reads_only_base64(""), "a server which said no version yet");
        assert!(!reads_only_base64("not a version"));
        assert_eq!(numbers_of("4.0.0-beta.3"), Some((4, 0, 0)));
        assert_eq!(numbers_of("4.1"), None);
    }

    #[test]
    fn only_another_server_of_an_older_version_refuses_a_bundle() {
        let server = |id: &str, version: &str| crate::servers::Server {
            id: id.to_owned(),
            version: version.to_owned(),
            ..crate::servers::Server::default()
        };
        assert_eq!(older_server_among(vec![server("here", "3.4.0")], "here"), None, "this server reads what it wrote");
        assert_eq!(older_server_among(vec![server("here", this_version()), server("new", "4.1.0")], "here"), None);
        assert_eq!(older_server_among(vec![server("not yet", "")], "here"), None, "it said no version yet");
        let found = older_server_among(vec![server("new", "4.1.0"), server("old", "3.4.0")], "here");
        assert_eq!(found.map(|server| server.id).as_deref(), Some("old"));
    }

    /// Two pieces and a bit, of bytes which are no text.
    fn three_pieces() -> Vec<u8> {
        (0..PIECE_BYTES * 2 + 1234).map(|at| u8::try_from(at * 7 % 256).expect("below 256")).collect()
    }

    /// A key no other test uses.
    fn own_name(name: &str) -> String {
        format!("{name}-{}", uuid::Uuid::new_v4().simple())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_package_handed_out_comes_back_whole_and_every_piece_is_checked() {
        let Some((app, _root)) = crate::testing::installation("self_update_hand_out").await else { return };
        // The pieces stay in Redis while they are read back : no save of a secret of another test flushes them.
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        let package = three_pieces();
        let data = hand_out(&app, &package).await.expect("handed out");
        assert_eq!(data.get_i64("packagePieces").ok(), Some(3));
        let names = piece_keys(data.get_str("packageKey").expect("a key"), 3);
        // As they are : Redis holds no Base64, and what checks each piece goes with the request.
        assert_eq!(crate::kv::lengths(&app, &names).await, vec![PIECE_BYTES, PIECE_BYTES, 1234]);
        let digests: Vec<Bson> = package.chunks(PIECE_BYTES).map(|piece| Bson::String(sha256_of(piece))).collect();
        assert_eq!(data.get_array("packageDigests").expect("what checks them"), &digests);

        let (bytes, sha256) = taken(&app, &data).await.expect("read back");
        assert!(bytes == package, "the same bytes");
        assert_eq!(sha256, sha256_of(&package));

        // What checks the pieces does not say as many pieces.
        let mut fewer = data.clone();
        fewer.insert("packageDigests", vec![digests[0].clone()]);
        assert!(taken(&app, &fewer).await.unwrap_err().contains("SHA-256"));
        // A piece which changed on the way.
        assert!(crate::kv::set_bytes(&app, &names[1], b"other bytes", 60).await);
        assert!(taken(&app, &data).await.unwrap_err().contains("SHA-256"));
        // A piece which is gone.
        crate::kv::remove(&app, &[names[0].as_str()]).await;
        assert!(taken(&app, &data).await.unwrap_err().contains("not in Redis any more"));

        // Forgotten : nothing of it stays, what checks the pieces neither.
        assert!(
            crate::kv::set_field(&app, &digests_key(data.get_str("packageKey").expect("a key")), "0", "x", 60).await
        );
        forget(&app, &data).await;
        assert_eq!(crate::kv::lengths(&app, &names).await, vec![0, 0, 0]);
        let left = crate::kv::fields(&app, &digests_key(data.get_str("packageKey").expect("a key"))).await;
        assert!(left.is_empty(), "{left:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_package_an_older_server_handed_out_is_read_as_it_was_written() {
        let Some((app, _root)) = crate::testing::installation("self_update_older").await else { return };
        let _keys_stay = crate::testing::INTERNAL_KEYS.write().await;
        let package = three_pieces();
        let key = format!("{}:deploy-package:{}", crate::kv::TEMP_INTERNAL, own_name("older"));
        for (at, piece) in package.chunks(PIECE_BYTES).enumerate() {
            assert!(crate::kv::set(&app, &format!("{key}:{at}"), &am_value::base64::encode(piece), 60).await);
        }
        let sha256 = sha256_of(&package);
        let data = doc! { "packageKey": key.as_str(), "packagePieces": 3, "packageSha256": sha256.as_str() };
        let (bytes, found) = taken(&app, &data).await.expect("read back");
        assert!(bytes == package, "the same bytes");
        assert_eq!(found, sha256);
        let mut other = data.clone();
        other.insert("packageSha256", sha256_of(b"another package"));
        assert!(taken(&app, &other).await.unwrap_err().contains("SHA-256"));
        forget(&app, &data).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn what_the_page_sent_is_gathered_without_being_read_and_an_upload_knows_what_is_kept() {
        let Some((app, _root)) = crate::testing::installation("self_update_gathered").await else { return };
        let package = three_pieces();
        let bundle = own_name("bundle");
        let key = uploaded_key("user-of-the-test", &bundle).expect("a name");
        let digests: Vec<String> = package.chunks(PIECE_BYTES).map(sha256_of).collect();
        for (at, piece) in package.chunks(PIECE_BYTES).enumerate() {
            assert!(crate::kv::set_bytes(&app, &format!("{key}:{at}"), piece, 60).await);
            assert!(crate::kv::set_field(&app, &digests_key(&key), &at.to_string(), &digests[at], 60).await);
        }
        let found = gathered(&app, &key, 3, package.len()).await.expect("gathered");
        assert_eq!(found.get_str("packageKey").ok(), Some(key.as_str()));
        assert_eq!(found.get_i64("packagePieces").ok(), Some(3));
        let in_order: Vec<Bson> = digests.iter().cloned().map(Bson::String).collect();
        assert_eq!(found.get_array("packageDigests").expect("what checks them"), &in_order);
        // What Redis holds for it is what the servers read.
        assert!(taken(&app, &found).await.expect("read back").0 == package);

        assert!(gathered(&app, &key, 3, package.len() + 1).await.unwrap_err().contains("The bundle arrived with"));
        assert!(gathered(&app, &key, 4, package.len()).await.unwrap_err().contains("Piece 4 of 4"));

        let kept = |bytes: usize| {
            let (app, bundle) = (&app, &bundle);
            async move {
                let body = doc! { "uploadedPieces": 3, "uploadedBytes": crate::num::saturating_i64(bytes) };
                let answer = pieces_kept(app, "user-of-the-test", bundle, &body).await.expect("an answer");
                let list = answer.as_document().expect("a document").get_array("kept").expect("a list").clone();
                list.iter().map(am_value::js::value::to_number).collect::<Vec<f64>>()
            }
        };
        assert_eq!(kept(package.len()).await, vec![0.0, 1.0, 2.0]);
        // Another file of another length : its last piece is not this one.
        assert_eq!(kept(package.len() + 1).await, vec![0.0, 1.0]);
        // What is larger than a package may be : nothing is looked for.
        assert_eq!(kept(MOST_PACKAGE + 1).await, Vec::<f64>::new());
        let no_size = pieces_kept(&app, "user-of-the-test", &bundle, &doc! { "uploadedPieces": 3 }).await;
        assert!(no_size.is_err(), "a question which does not say which file");

        // A piece whose digest is gone is not kept, and can not be gathered : it is sent again.
        crate::kv::remove_fields(&app, &digests_key(&key), &["1".to_owned()]).await;
        assert_eq!(kept(package.len()).await, vec![0.0, 2.0]);
        assert!(gathered(&app, &key, 3, package.len()).await.unwrap_err().contains("Piece 2 of 3"));

        forget(&app, &found).await;
    }

    #[test]
    fn versions_come_one_before_the_other() {
        assert!(is_older("4.0.0", "4.1.0"));
        assert!(!is_older("4.1.0", "4.0.0"));
        assert!(!is_older("4.1.0", "4.1.0"));
        assert!(is_older("4.0.9", "4.0.10"), "as numbers");
        assert!(is_older("3.9.9", "4.0.0"));
        assert!(is_older("4.1.0-beta.2", "4.1.0"), "a beta comes before its release");
        assert!(!is_older("4.1.0", "4.1.0-beta.2"));
        assert!(is_older("4.1.0-beta.2", "4.1.0-beta.10"), "as numbers");
        assert!(!is_older("4.1.0-beta.10", "4.1.0-beta.2"));
        assert!(!is_older("not a version", "4.1.0"));
        assert!(!is_older("4.1.0", "not a version"));
    }

    #[test]
    fn a_package_sent_in_pieces_is_named_by_its_account_and_its_deployment() {
        let user = "64b7f0c2a1b2c3d4e5f60718";
        assert_eq!(
            uploaded_key(user, "9f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f").as_deref(),
            Ok("AM:temp:internal:deploy-upload:64b7f0c2a1b2c3d4e5f60718:9f1c2d3e-4b5a-4c6d-8e7f-0a1b2c3d4e5f")
        );
        // What a browser without randomUUID makes (`Date.now()-<base 36>`).
        assert!(uploaded_key(user, "1729580000000-k3j4h5g6f7").is_ok());
        // Nothing which would name another key, no deployment at all, no account.
        let too_long = "a".repeat(65);
        for refused in ["", "short", "a:b:c:d:e:f:g", "../../keys", "x*", "9f1c2d3e 4b5a", too_long.as_str()] {
            assert!(uploaded_key(user, refused).unwrap_err().contains("deployId"), "{refused}");
        }
        assert!(uploaded_key("", "9f1c2d3e-4b5a").is_err());
        // The places of the pieces, as JSON and as the fields of a form send them.
        assert_eq!(whole_number(Some(&Bson::String("3".to_owned()))), Some(3));
        assert_eq!(whole_number(Some(&Bson::Int32(0))), Some(0));
        assert_eq!(whole_number(Some(&Bson::Double(127.0))), Some(127));
        for refused in [Bson::Double(1.5), Bson::Int32(-1), Bson::String("x".to_owned()), Bson::Double(f64::NAN)] {
            assert_eq!(whole_number(Some(&refused)), None, "{refused:?}");
        }
        assert_eq!(whole_number(None), None);
        // A package of the most bytes is the most pieces.
        assert_eq!(MOST_PIECES, 128);
    }

    #[test]
    fn the_keys_of_the_pieces_come_from_the_request() {
        let data = doc! { "packageKey": "AM:temp:internal:deploy-package:ab", "packagePieces": 3_i64 };
        assert_eq!(
            piece_keys_of(&data),
            [
                "AM:temp:internal:deploy-package:ab:0",
                "AM:temp:internal:deploy-package:ab:1",
                "AM:temp:internal:deploy-package:ab:2"
            ]
        );
        // As JSON carries numbers between servers.
        assert_eq!(piece_keys_of(&doc! { "packageKey": "k", "packagePieces": 2.0 }).len(), 2);
        assert!(piece_keys_of(&doc! { "version": "4.0.1" }).is_empty());
        assert!(piece_keys_of(&doc! { "packageKey": "k", "packagePieces": -4 }).is_empty());
        assert_eq!(piece_keys_of(&doc! { "packageKey": "k", "packagePieces": 1e12 }).len(), 1024);
    }

    /// A header of tar as `tar` writes one (ustar).
    fn tar_header(name: &str, size: usize, mode: u32, flag: u8) -> Vec<u8> {
        let mut header = vec![0_u8; 512];
        header[..name.len().min(100)].copy_from_slice(&name.as_bytes()[..name.len().min(100)]);
        header[100..107].copy_from_slice(format!("{mode:07o}").as_bytes());
        header[124..135].copy_from_slice(format!("{size:011o}").as_bytes());
        header[156] = flag;
        header[257..263].copy_from_slice(b"ustar\0");
        header[148..156].copy_from_slice(b"        ");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        header
    }

    /// An entry of an archive : its header, then its content up to the next block.
    fn tar_entry(out: &mut Vec<u8>, name: &str, data: &[u8], mode: u32, flag: u8) {
        out.extend(tar_header(name, data.len(), mode, flag));
        out.extend_from_slice(data);
        out.resize(out.len().div_ceil(512) * 512, 0);
    }

    /// An archive of tar as `tar` writes one : ustar headers, the long name of a pax header when given.
    fn archive(files: &[(&str, &[u8], u32)], pax_name: Option<&str>) -> Vec<u8> {
        let mut out = Vec::new();
        if let Some(long) = pax_name {
            // The length counts its own digits.
            let record = format!(" path={long}\n");
            let mut length = record.len() + 1;
            while length.to_string().len() + record.len() != length {
                length = length.to_string().len() + record.len();
            }
            let records = format!("{length}{record}");
            tar_entry(&mut out, "PaxHeader", records.as_bytes(), 0o644, b'x');
        }
        for (name, data, mode) in files {
            tar_entry(&mut out, name, data, *mode, b'0');
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    fn gzipped(bytes: &[u8]) -> Vec<u8> {
        use std::io::Write as _;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(bytes).expect("written");
        encoder.finish().expect("finished")
    }

    /// Every entry of an archive with its content, read as [`unpack`] reads them.
    fn entries_of(archive: &[u8]) -> Result<Vec<(tar::Entry, Vec<u8>)>, String> {
        let mut reader = tar::Reader::new(archive);
        let mut entries = Vec::new();
        while let Some(entry) = reader.next()? {
            let mut content = Vec::new();
            reader.content().read_to_end(&mut content).map_err(|error| error.to_string())?;
            entries.push((entry, content));
        }
        Ok(entries)
    }

    /// The names in a folder, in order.
    fn names_in(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(folder)
            .expect("a folder")
            .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn archives_of_tar_are_read_with_their_long_names() {
        let bytes = archive(
            &[("package/VERSION", b"4.0.1\n", 0o644), ("package/api_maker_be", b"\x7fELF", 0o755)],
            Some("package/admin-panel/a/very/long/name.js"),
        );
        let entries = entries_of(&bytes).expect("read");
        let paths: Vec<&str> = entries.iter().map(|(entry, _)| entry.path.as_str()).collect();
        assert_eq!(
            paths,
            ["package/admin-panel/a/very/long/name.js", "package/api_maker_be"],
            "the pax name replaces the next one"
        );
        assert_eq!((entries[1].0.mode, entries[1].0.size), (0o755, 4));
        assert_eq!(entries[1].1, b"\x7fELF");
        // Cut short : in the records of the pax header, in a header, in a content. Cut at the end of a block, the
        // archive ends there, as `tar` reads one.
        assert!(entries_of(&bytes[..600]).is_err(), "cut short");
        assert!(entries_of(&bytes[..1100]).unwrap_err().contains("cut short"));
        assert!(entries_of(&bytes[..1538]).unwrap_err().contains("cut short"));
        assert_eq!(entries_of(&bytes[..2048]).expect("read").len(), 1);
        // The long name of GNU tar.
        let long = format!("package/{}/file.js", "d".repeat(150));
        let mut gnu = Vec::new();
        tar_entry(&mut gnu, "././@LongLink", long.as_bytes(), 0o644, b'L');
        tar_entry(&mut gnu, "package/short", b"x", 0o644, b'0');
        gnu.resize(gnu.len() + 1024, 0);
        assert_eq!(entries_of(&gnu).expect("read")[0].0.path, long);
        // What is not read of a content is passed over : the next entry is read whole.
        let mut reader = tar::Reader::new(bytes.as_slice());
        assert_eq!(reader.next().expect("read").expect("an entry").size, 6);
        let mut start = [0_u8; 2];
        reader.content().read_exact(&mut start).expect("two bytes");
        assert_eq!(&start, b"4.");
        assert_eq!(reader.next().expect("read").expect("an entry").path, "package/api_maker_be");
        let mut program = Vec::new();
        reader.content().read_to_end(&mut program).expect("read");
        assert_eq!(program, b"\x7fELF");
        assert!(reader.next().expect("the end").is_none());
        assert!(reader.next().expect("still the end").is_none());
    }

    #[test]
    fn a_package_is_unpacked_as_it_is_read() {
        let releases = tempfile::tempdir().expect("a folder");
        // A program larger than what is read at once, folders and a link among the files, VERSION last : as a
        // `.tar.gz` of a release.
        let program: Vec<u8> = (0..1024 * 1024 + 7).map(|at| u8::try_from(at % 253).expect("below 253")).collect();
        let mut bytes = Vec::new();
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/", b"", 0o755, b'5');
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/api_maker_be", &program, 0o755, b'0');
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/admin-panel/", b"", 0o755, b'5');
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/admin-panel/main.js", b"main()", 0o644, b'0');
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/link", b"", 0o777, b'2');
        tar_entry(&mut bytes, "api-maker-4.0.2-linux-x64/VERSION", b"4.0.2-beta.4\n", 0o644, b'0');
        bytes.resize(bytes.len() + 1024, 0);
        let package = gzipped(&bytes);
        let unpacked = unpack(package.as_slice(), releases.path()).expect("unpacked");
        assert_eq!(unpacked.version, "4.0.2-beta.4");
        assert_eq!(unpacked.folder, releases.path().join("4.0.2-beta.4.new"));
        assert_eq!(std::fs::read(unpacked.folder.join("api_maker_be")).expect("read"), program);
        assert_eq!(std::fs::read(unpacked.folder.join("admin-panel/main.js")).expect("read"), b"main()");
        assert!(!unpacked.folder.join("link").exists(), "a link is not unpacked");
        assert_eq!(names_in(releases.path()), ["4.0.2-beta.4.new"], "nothing else is left of the work");
        // Cut short half way : refused, and nothing of it stays.
        let error = unpack(&package[..package.len() / 2], releases.path()).unwrap_err();
        assert!(error.contains("cut short") || error.contains("no .tgz"), "{error}");
        assert_eq!(names_in(releases.path()), ["4.0.2-beta.4.new"]);
        // The same version again : it takes the place of the one before.
        std::fs::write(unpacked.folder.join("stale"), b"x").expect("written");
        let again = unpack(package.as_slice(), releases.path()).expect("unpacked again");
        assert_eq!(again.folder, unpacked.folder);
        assert!(!again.folder.join("stale").exists());
        assert_eq!(names_in(releases.path()), ["4.0.2-beta.4.new"]);
    }

    /// A package of a release unpacked as a server unpacks it : `AM_TEST_PACKAGE=<the .tgz of npm or the .tar.gz of
    /// a release of API Maker v4>` (`____publish_rust`). Every file of it is written, as large as the archive says,
    /// and its program is one of Linux.
    #[test]
    fn a_package_of_a_release_is_unpacked_whole() {
        let Ok(path) = std::env::var("AM_TEST_PACKAGE") else {
            eprintln!("AM_TEST_PACKAGE is not set : skipped");
            return;
        };
        let opened = || std::io::BufReader::new(std::fs::File::open(&path).expect("the package"));
        let releases = tempfile::tempdir().expect("a folder");
        let unpacked = unpack(opened(), releases.path()).expect("unpacked");
        let mut archive = tar::Reader::new(flate2::read::GzDecoder::new(opened()));
        let (mut files, mut bytes) = (0, 0);
        while let Some(entry) = archive.next().expect("an entry") {
            let Some((_, inner)) = entry.path.split_once('/') else { continue };
            if inner.is_empty() || entry.kind != tar::Kind::File {
                continue;
            }
            let written = std::fs::metadata(unpacked.folder.join(inner)).expect(inner).len();
            assert_eq!(written, entry.size, "{inner}");
            files += 1;
            bytes += written;
        }
        let version = std::fs::read_to_string(unpacked.folder.join("VERSION")).expect("VERSION");
        assert_eq!(unpacked.version, version.trim());
        let mut header = [0_u8; 20];
        std::fs::File::open(unpacked.folder.join("api_maker_be"))
            .and_then(|mut program| program.read_exact(&mut header))
            .expect("the program");
        let built_for = elf_arch(&header);
        assert!(matches!(built_for, Some("x64" | "arm64")), "a program of Linux : {built_for:?}");
        assert!(files > 100, "{files} files");
        eprintln!("{path} : {} for {built_for:?}, {files} files, {bytes} bytes", unpacked.version);
    }

    #[test]
    fn a_package_is_unpacked_next_to_the_running_version() {
        let releases = tempfile::tempdir().expect("a folder");
        let package = gzipped(&archive(
            &[
                ("package/VERSION", b"4.0.1\n", 0o644),
                ("package/api_maker_be", b"#!/bin/sh\necho api_maker_be 4.0.1\n", 0o755),
                ("package/admin-panel/index.html", b"<html>", 0o644),
            ],
            None,
        ));
        let unpacked = unpack(package.as_slice(), releases.path()).expect("unpacked");
        assert_eq!(unpacked.version, "4.0.1");
        assert_eq!(unpacked.folder, releases.path().join("4.0.1.new"));
        assert_eq!(std::fs::read_to_string(unpacked.folder.join("admin-panel/index.html")).expect("read"), "<html>");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(unpacked.folder.join("api_maker_be")).expect("there").permissions().mode() & 0o777,
                0o755
            );
        }
        let no_version = gzipped(&archive(&[("package/api_maker_be", b"x", 0o755)], None));
        assert!(unpack(no_version.as_slice(), releases.path()).unwrap_err().contains("no VERSION"));
        let outside = gzipped(&archive(
            &[
                ("package/VERSION", b"1", 0o644),
                ("package/../../etc/passwd", b"x", 0o644),
                ("package/api_maker_be", b"x", 0o755),
            ],
            None,
        ));
        assert!(unpack(outside.as_slice(), releases.path()).unwrap_err().contains("outside"));
        assert!(unpack(&b"not gzip"[..], releases.path()).unwrap_err().contains("no .tgz"));
        // A package which is refused leaves nothing behind.
        assert_eq!(names_in(releases.path()), ["4.0.1.new"]);
    }

    #[test]
    fn the_layout_of_the_installer_is_recognised() {
        let root = tempfile::tempdir().expect("a folder");
        let app_root = root.path().join("projects/api_maker");
        let running = app_root.join("releases/4.0.0");
        std::fs::create_dir_all(&running).expect("made");
        std::fs::write(running.join("api_maker_be"), b"x").expect("written");
        assert!(
            layout_of(&running.join("api_maker_be")).unwrap_err().contains("not a version installed"),
            "no current link"
        );
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&running, app_root.join("current")).expect("linked");
            let layout = layout_of(&running.join("api_maker_be")).expect("the layout");
            assert_eq!(layout.current, app_root.join("current"));
            assert_eq!(layout.releases, app_root.join("releases"));
            // `current` moves at once, and comes back.
            let next = app_root.join("releases/4.0.1");
            std::fs::create_dir_all(&next).expect("made");
            switch_current(&layout.current, &next).expect("switched");
            assert_eq!(
                std::fs::canonicalize(&layout.current).expect("there"),
                std::fs::canonicalize(&next).expect("there")
            );
            assert!(layout_of(&running.join("api_maker_be")).is_err(), "current points elsewhere now");
        }
        assert!(layout_of(Path::new("/usr/local/bin/api_maker_be")).is_err());
    }

    #[test]
    fn every_installation_is_told_apart() {
        let root = tempfile::tempdir().expect("a folder");
        let program_in = |folder: &str| {
            let folder = root.path().join(folder);
            std::fs::create_dir_all(&folder).expect("made");
            std::fs::write(folder.join(PROGRAM), b"x").expect("written");
            folder.join(PROGRAM)
        };
        // A folder of one's own, the one of API Maker Launchpad, the package of npm : the folder of the program.
        for folder in [
            "root/projects/sava_api_maker_dev",
            "root/projects/sava_api_maker",
            "usr/lib/node_modules/@sava-info-systems/api-maker/node_modules/@sava-info-systems/api-maker-linux-x64",
            // `releases/<version>` without a `current` link next to it is no layout of the installer.
            "opt/am/releases/4.0.0",
        ] {
            let program = program_in(folder);
            let real = std::fs::canonicalize(program.parent().expect("a folder")).expect("there");
            let installed = installed_of(&program).expect(folder);
            assert_eq!(installed, Installed::Folder(real.clone()), "{folder}");
            assert_eq!(installed.program(), real.join(PROGRAM));
            assert_eq!(installed.work(), real.join(".am-deploy"));
        }
        // The installer's layout, the program reached through `current` or not.
        #[cfg(unix)]
        {
            let program = program_in("root/projects/api_maker/releases/4.0.0");
            let app_root = std::fs::canonicalize(root.path().join("root/projects/api_maker")).expect("there");
            std::os::unix::fs::symlink(program.parent().expect("a folder"), app_root.join("current")).expect("linked");
            for started_as in [program.clone(), app_root.join("current").join(PROGRAM)] {
                let installed = installed_of(&started_as).expect("the installer's layout");
                let Installed::Releases(layout) = &installed else { panic!("{installed:?}") };
                assert_eq!(layout.running, app_root.join("releases/4.0.0"));
                assert_eq!(installed.program(), app_root.join("current").join(PROGRAM));
                assert_eq!(installed.work(), app_root.join(".am-deploy"));
            }
            // `current` points at another version : started again, the server runs that one.
            let next = program_in("root/projects/api_maker/releases/4.0.1");
            switch_current(&app_root.join("current"), next.parent().expect("a folder")).expect("switched");
            let refused = installed_of(&program).unwrap_err();
            assert!(refused.contains("points at") && refused.contains("start the server again"), "{refused}");
        }
        // A build of cargo, and a test of cargo : refused.
        let profile = root.path().join("api_maker_be/target/debug");
        std::fs::create_dir_all(profile.join(".fingerprint")).expect("made");
        std::fs::write(profile.join(PROGRAM), b"x").expect("written");
        assert!(installed_of(&profile.join(PROGRAM)).unwrap_err().contains("a build of cargo"));
        std::fs::create_dir_all(profile.join("deps")).expect("made");
        std::fs::write(profile.join("deps/deploy_in_pieces-0f1e2d3c"), b"x").expect("written");
        assert!(
            installed_of(&profile.join("deps/deploy_in_pieces-0f1e2d3c")).unwrap_err().contains("a build of cargo")
        );
        // The layout of the nightly cargo of November 2026 : no `.fingerprint` in the profile, its lock, the tests in
        // `build/<package>/<hash>/out`.
        let profile = root.path().join("api_maker_be/target/session/debug");
        let test = profile.join("build/am-server/86273a605451cab3/out/product_tour-86273a605451cab3");
        std::fs::create_dir_all(test.parent().expect("a folder")).expect("made");
        std::fs::write(profile.join(".cargo-lock"), b"").expect("written");
        std::fs::write(profile.join(PROGRAM), b"x").expect("written");
        std::fs::write(&test, b"x").expect("written");
        assert!(installed_of(&profile.join(PROGRAM)).unwrap_err().contains("a build of cargo"));
        assert!(installed_of(&test).unwrap_err().contains("a build of cargo"));
        // A program of another name : the package would not take its place.
        let renamed = root.path().join("opt/my_api/my_api_maker");
        std::fs::create_dir_all(renamed.parent().expect("a folder")).expect("made");
        std::fs::write(&renamed, b"x").expect("written");
        assert!(installed_of(&renamed).unwrap_err().contains("Run it as 'api_maker_be'"));
    }

    #[test]
    fn systemd_runs_this_process_itself_or_not() {
        assert!(is_main_process("1234\n", 1234));
        // PM2, or the `api-maker` command of npm, is the main process of the unit.
        assert!(!is_main_process("987\n", 1234));
        // The unit runs nothing (a session of a terminal), or systemctl said nothing.
        assert!(!is_main_process("0\n", 1234));
        assert!(!is_main_process("", 1234));
    }

    #[test]
    fn the_work_of_a_folder_is_made_without_what_a_deployment_left() {
        let root = tempfile::tempdir().expect("a folder");
        let work = root.path().join(".am-deploy");
        std::fs::create_dir_all(work.join(".unpacking-0a1b").join("admin-panel")).expect("made");
        std::fs::create_dir_all(work.join("4.0.1.new")).expect("made");
        std::fs::create_dir_all(work.join("previous")).expect("made");
        std::fs::write(work.join("switch.json"), b"{}").expect("written");
        prepare_work(&work).expect("ready");
        assert_eq!(names_in(&work), ["previous", "switch.json"], "the way back of the last switch stays");
        let folder = root.path().join("app");
        std::fs::create_dir_all(&folder).expect("made");
        assert_eq!(version_in(&folder), this_version(), "no VERSION : the one of this program");
        std::fs::write(folder.join("VERSION"), b"4.0.0-beta.10\n").expect("written");
        assert_eq!(version_in(&folder), "4.0.0-beta.10");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let locked = root.path().join("locked");
            std::fs::create_dir_all(&locked).expect("made");
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).expect("read only");
            let probe = locked.join("probe");
            if std::fs::write(&probe, b"x").is_err() {
                assert!(prepare_work(&locked.join(".am-deploy")).unwrap_err().contains("could not be made"));
            }
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).expect("writable again");
        }
    }

    #[test]
    fn the_oldest_versions_go() {
        let releases = tempfile::tempdir().expect("a folder");
        let mut made = Vec::new();
        for (at, version) in ["4.0.0", "4.0.1", "4.0.2", "4.0.3", "4.0.4"].iter().enumerate() {
            let folder = releases.path().join(version);
            std::fs::create_dir_all(&folder).expect("made");
            let time = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + at as u64 * 100);
            std::fs::File::open(&folder).and_then(|file| file.set_modified(time)).expect("dated");
            made.push(folder);
        }
        // The oldest is the one running : it stays.
        let removed = prune(releases.path(), &[made[4].clone(), made[0].clone()]);
        assert_eq!(removed, 1);
        let left: Vec<bool> = made.iter().map(|folder| folder.exists()).collect();
        assert_eq!(left, [true, false, true, true, true]);
    }

    #[test]
    fn packages_are_checked() {
        let bytes = b"API Maker v4";
        let integrity = format!("sha512-{}", am_value::base64::encode(&sha2::Sha512::digest(bytes)));
        assert!(integrity_matches(&integrity, bytes));
        assert!(!integrity_matches(&integrity, b"something else"));
        assert!(!integrity_matches("sha1-abc", bytes));
        let mut header = vec![0x7f, b'E', b'L', b'F'];
        header.resize(20, 0);
        header[18] = 62;
        assert_eq!(elf_arch(&header), Some("x64"));
        header[18] = 183;
        assert_eq!(elf_arch(&header), Some("arm64"));
        assert_eq!(elf_arch(b"#!/bin/sh"), None);
        assert_eq!(
            version_of_tar_path(
                "https://registry.npmjs.org/@sava-info-systems/api-maker-linux-x64/-/api-maker-linux-x64-4.0.1.tgz"
            )
            .as_deref(),
            Some("4.0.1")
        );
        assert_eq!(
            version_of_tar_path("https://registry.npmjs.org/@sava-info-systems/api-maker/-/api-maker-3.4.1.tgz"),
            None
        );
    }

    #[test]
    fn the_watchdog_goes_back_when_the_new_version_does_not_answer() {
        let script = watchdog_script(
            "api_maker_be.service",
            48246,
            Path::new("/root/projects/api_maker/current"),
            Path::new("/root/projects/api_maker/releases/4.0.0"),
        );
        assert!(script.starts_with("sleep 3\nsystemctl restart 'api_maker_be.service'\n"));
        assert!(script.contains("curl -fsS -o /dev/null --max-time 3 http://127.0.0.1:48246/"));
        // A server without curl : a connection to the port.
        assert!(
            script.contains("elif timeout 3 bash -c 'exec 3<>/dev/tcp/127.0.0.1/48246' 2>/dev/null; then exit 0; fi")
        );
        assert!(script.contains("ln -sfn '/root/projects/api_maker/releases/4.0.0' '/root/projects/api_maker/current.next' && mv -T '/root/projects/api_maker/current.next' '/root/projects/api_maker/current'"));
        assert_eq!(quoted("it's"), r"'it'\''s'");
    }
}
