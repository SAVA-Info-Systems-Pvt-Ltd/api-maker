//! `api_maker_be project supabase import` (also named `supabase migrate`) and `project supabase restore` : a Supabase
//! project of this computer moved to API Maker in one go, and brought back to what it was.
//!
//! `import` checks the folder, Docker, git and the ports ; keeps a restore point (the commit of the code, and an archive
//! of Supabase's database) ; stops the project's Supabase containers when they hold its database or its ports (as
//! `supabase stop` does : their data stays in their volumes) ; writes `api_maker/` with the importer (what
//! `supabase import --convert-only` runs alone) ; gives API Maker its own copy of the database (or a fresh one, or the
//! URL of one) ; copies the files of Storage ; commits `api_maker/` on a branch of its own when asked ; starts the engine
//! when asked. Supabase's own data is never written : its database volume is read (archived, copied), nothing else.
//!
//! `restore` stops the engine and API Maker's containers, brings the code back to the commit of the restore point
//! (whatever was committed since stays on a branch), moves the `api_maker/` folder the migration made out of the way
//! (into the restore point), and puts the archive back into Supabase's database volume when asked.
//!
//! API Maker Launchpad runs these verbs (page « Supabase To API Maker », as `supabase migrate`) with `--progress=json` :
//! one JSON object a line (`step`, `log`, `error`, `result`). The page and `npx api-maker supabase import` do the same
//! thing.
//!
//! Restore points are kept outside the project, in the data folder of the user (`AM_RESTORE_POINTS` names another) :
//! `<data>/api-maker/restore-points/<folder name>-<hash of its path>/<time>/` holds `restore-point.json`, the archive
//! of the database and what was moved away.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use am_core::supabase::{environment_of, importer, read_settings};
use am_supabase::config::{DockerDatabase, Project, SUPABASE_POSTGRES_15_IMAGE, SUPABASE_POSTGRES_IMAGE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::Digest as _;

use super::{Failure, Options, bytes_text, context_of, is_alive, out, runtime};

/// The label the Supabase CLI puts on the containers and the volumes of a project.
const SUPABASE_LABEL: &str = "com.supabase.cli.project";
/// The label API Maker puts on what it makes for a project.
const OWN_LABEL: &str = "api-maker.project";
/// The branch `api_maker/` is committed on when the person asks for one and names none (Launchpad's default).
pub(super) const DEFAULT_BRANCH: &str = "api-maker";
/// The variable which names the folder of the restore points (tests, a person who wants them elsewhere).
const RESTORE_POINTS_VARIABLE: &str = "AM_RESTORE_POINTS";
/// The description of a restore point, in its folder.
const RESTORE_POINT_FILE: &str = "restore-point.json";
/// The archive of Supabase's database, in the folder of a restore point.
const ARCHIVE_FILE: &str = "supabase_db.tar.gz";
/// The message of the commit `--git-init` and `--commit` make when none is given.
const BEFORE_MESSAGE: &str = "Before moving to API Maker";
/// The Redis image of the engine's own Redis.
const REDIS_IMAGE: &str = "redis:7-alpine";
/// How long Supabase's containers get to stop (PostgreSQL writes its last checkpoint).
const STOP_SECONDS: &str = "30";

// ───────────────────────────────────────────── what is said

/// Where a verb says what it does : lines for a person, or one JSON object a line (`--progress=json`).
struct Say {
    json: bool,
}

impl Say {
    fn of(options: &Options) -> Self {
        Self { json: options.get("progress") == Some("json") }
    }

    fn emit(value: &Value) {
        out(&format!("{value}\n"));
    }

    fn title(&self, text: &str) {
        if !self.json {
            out(&format!("{text}\n\n"));
        }
    }

    fn plan(&self, steps: &[Step]) {
        if self.json {
            Self::emit(&json!({ "type": "steps", "steps": steps }));
        }
    }

    fn step(&self, number: usize, total: usize, step: &Step) {
        if self.json {
            Self::emit(&json!({ "type": "step", "id": step.id, "state": "running", "label": step.label }));
        } else {
            out(&format!("[{number}/{total}] {}\n", step.label));
        }
    }

    fn done(&self, id: &str, detail: &str) {
        if self.json {
            Self::emit(&json!({ "type": "step", "id": id, "state": "done", "detail": detail }));
        } else if !detail.is_empty() {
            out(&format!("      {detail}\n"));
        }
    }

    fn skipped(&self, id: &str, why: &str) {
        if self.json {
            Self::emit(&json!({ "type": "step", "id": id, "state": "skipped", "detail": why }));
        } else {
            out(&format!("      skipped : {why}\n"));
        }
    }

    fn log(&self, id: &str, line: &str) {
        if self.json {
            Self::emit(&json!({ "type": "log", "step": id, "line": line }));
        } else {
            out(&format!("      {line}\n"));
        }
    }

    fn failed(&self, id: &str, problem: &Problem) {
        if self.json {
            Self::emit(&json!({ "type": "error", "step": id, "message": problem.message, "fix": problem.fix }));
        } else {
            super::err(&format!("      failed : {}\n", problem.message));
            if !problem.fix.is_empty() {
                super::err(&format!("      fix : {}\n", problem.fix));
            }
        }
    }

    fn blockers(&self, blockers: &[Blocker]) {
        if self.json {
            Self::emit(&json!({ "type": "blocked", "blockers": blockers }));
        } else {
            super::err("Nothing was changed. First :\n");
            for blocker in blockers {
                super::err(&format!("  - {}\n", blocker.message));
                if !blocker.fix.is_empty() {
                    super::err(&format!("    {}\n", blocker.fix));
                }
            }
        }
    }

    fn result(&self, value: &Value) {
        if self.json {
            Self::emit(&json!({ "type": "result", "result": value }));
        }
    }
}

/// What went wrong in a step, and what fixes it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Problem {
    message: String,
    fix: String,
}

impl Problem {
    fn new(message: impl Into<String>, fix: impl Into<String>) -> Self {
        Self { message: message.into(), fix: fix.into() }
    }
}

impl From<String> for Problem {
    fn from(message: String) -> Self {
        Self { message, fix: String::new() }
    }
}

/// What keeps a verb from starting : nothing is changed until each is answered (an option, or a fix of the machine).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Blocker {
    /// A code the page answers to : `docker`, `git-missing`, `no-repo`, `no-commit`, `dirty`, `branch-exists`,
    /// `supabase-running`, `port-busy`, `same-port`, `no-volume`, `db-image`, `no-restore-point`, `no-archive`.
    code: &'static str,
    message: String,
    fix: String,
}

/// A step of a verb, as the plan lists it : skipped with a reason, or done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct Step {
    id: &'static str,
    label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    skip: Option<String>,
}

impl Step {
    fn new(id: &'static str, label: impl Into<String>, skip: Option<String>) -> Self {
        Self { id, label: label.into(), skip }
    }
}

// ───────────────────────────────────────────── programs of the machine

/// Runs a program : its standard output (trimmed), or what it said on its standard error.
fn run(program: &str, dir: Option<&Path>, args: &[&str]) -> Result<String, String> {
    run_untrimmed(program, dir, args).map(|said| said.trim().to_owned())
}

/// [`run`], its standard output as it came : `git status --porcelain` starts its first line with a space (` M file`).
fn run_untrimmed(program: &str, dir: Option<&Path>, args: &[&str]) -> Result<String, String> {
    let mut command = Command::new(program);
    command.args(args).stdin(Stdio::null());
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let output = command.output().map_err(|error| format!("{program} : {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let said = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        let said = if said.is_empty() { String::from_utf8_lossy(&output.stdout).trim().to_owned() } else { said };
        Err(if said.is_empty() { format!("{program} {} failed", args.join(" ")) } else { last_lines(&said, 6) })
    }
}

fn docker(args: &[&str]) -> Result<String, String> {
    run("docker", None, args)
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    run("git", Some(dir), args)
}

/// The last lines of a text.
fn last_lines(text: &str, lines: usize) -> String {
    let all: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}

/// Runs a program and says each line it writes (both streams) ; `input` is given on its standard input. Its last lines
/// make the error.
fn run_said(
    say: &Say,
    step: &str,
    program: &str,
    dir: Option<&Path>,
    args: &[&str],
    input: Option<std::fs::File>,
) -> Result<(), String> {
    let mut command = Command::new(program);
    command.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.stdin(input.map_or_else(Stdio::null, Stdio::from));
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
    let mut child = command.spawn().map_err(|error| format!("{program} : {error}"))?;
    let (sender, lines) = std::sync::mpsc::channel::<String>();
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        }));
    }
    if let Some(stderr) = child.stderr.take() {
        let sender = sender.clone();
        readers.push(std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let _ = sender.send(line);
            }
        }));
    }
    drop(sender);
    let mut tail: Vec<String> = Vec::new();
    for line in lines {
        // docker pull redraws its progress with carriage returns : the last state of a line is said.
        let line = line.rsplit('\r').next().unwrap_or_default().trim_end().to_owned();
        if line.is_empty() {
            continue;
        }
        say.log(step, &line);
        tail.push(line);
        if tail.len() > 8 {
            tail.remove(0);
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    let status = child.wait().map_err(|error| format!("{program} : {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(if tail.is_empty() { format!("{program} {} failed", args.join(" ")) } else { tail.join("\n") })
    }
}

/// Whether nothing listens on a port of this machine. A port which looks taken is asked again : a program which is being
/// started holds the sockets of the one which starts it for some milliseconds, so a port just closed looks taken for a
/// moment.
fn port_free(port: u16) -> bool {
    let free = || {
        let address = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_err() && TcpListener::bind(address).is_ok()
    };
    free()
        || (0..3).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            free()
        })
}

/// A name Docker takes for a container or a volume : letters, digits, `_`, `.`, `-`, a letter or a digit first.
fn docker_name(name: &str) -> String {
    let mut cleaned: String = name
        .chars()
        .map(|letter| if letter.is_ascii_alphanumeric() || matches!(letter, '_' | '.' | '-') { letter } else { '-' })
        .collect();
    while cleaned.starts_with(['_', '.', '-']) {
        cleaned.remove(0);
    }
    if cleaned.is_empty() { "project".to_owned() } else { cleaned }
}

// ───────────────────────────────────────────── what the machine and the folder hold

/// The git of the folder of the app.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct GitFacts {
    /// git answers.
    available: bool,
    /// The app is in a repository.
    repo: bool,
    /// The folder of the repository.
    root: Option<String>,
    /// The branch checked out (none when the HEAD is detached).
    branch: Option<String>,
    /// The commit checked out (none before the first commit).
    head: Option<String>,
    /// What is not committed, as `git status --porcelain` says it.
    dirty: Vec<String>,
}

fn git_facts(app: &Path) -> GitFacts {
    let mut facts = GitFacts { available: git(app, &["--version"]).is_ok(), ..GitFacts::default() };
    if !facts.available {
        return facts;
    }
    let Ok(root) = git(app, &["rev-parse", "--show-toplevel"]) else { return facts };
    facts.repo = true;
    facts.root = Some(root);
    facts.branch = git(app, &["symbolic-ref", "--short", "-q", "HEAD"]).ok().filter(|branch| !branch.is_empty());
    facts.head = git(app, &["rev-parse", "-q", "--verify", "HEAD"]).ok().filter(|head| !head.is_empty());
    // Not trimmed : the status of a line is its first two letters, ` M` included.
    facts.dirty = run_untrimmed("git", Some(app), &["status", "--porcelain", "--untracked-files=all"])
        .map(|text| text.lines().filter(|line| !line.trim().is_empty()).map(str::to_owned).collect())
        .unwrap_or_default();
    facts
}

/// Whether a branch of the repository exists.
fn branch_exists(app: &Path, name: &str) -> bool {
    git(app, &["rev-parse", "-q", "--verify", &format!("refs/heads/{name}")]).is_ok()
}

/// A branch name git takes.
fn valid_branch(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '/', '.'])
        && !name.ends_with(['/', '.'])
        && !name.ends_with(".lock")
        && !name.contains("..")
        && !name.contains("//")
        && !name.contains("@{")
        && !name.chars().any(|letter| letter.is_whitespace() || letter.is_control() || "~^:?*[\\".contains(letter))
}

/// A container, as `docker ps` lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Container {
    name: String,
    running: bool,
    image: String,
    ports: String,
}

fn containers(filter: &str) -> Vec<Container> {
    docker(&["ps", "-a", "--filter", filter, "--format", "{{.Names}}\t{{.State}}\t{{.Image}}\t{{.Ports}}"])
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    let mut parts = line.split('\t');
                    let name = parts.next()?.to_owned();
                    let state = parts.next().unwrap_or_default();
                    Some(Container {
                        name,
                        running: state == "running" || state == "restarting",
                        image: parts.next().unwrap_or_default().to_owned(),
                        ports: parts.next().unwrap_or_default().to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether a container publishes a port of this machine.
fn publishes(container: &Container, port: u16) -> bool {
    container.ports.split(',').any(|published| {
        published.trim().split_once("->").is_some_and(|(host, _)| host.rsplit(':').next() == Some(&port.to_string()))
    })
}

fn volume_exists(name: &str) -> bool {
    docker(&["volume", "inspect", "--format", "{{.Name}}", name]).is_ok()
}

fn image_local(image: &str) -> bool {
    docker(&["image", "inspect", "--format", "{{.Id}}", image]).is_ok()
}

/// The images of Supabase's PostgreSQL this machine has, newest version first.
fn local_postgres_images() -> Vec<String> {
    let mut found: Vec<String> = docker(&["images", "--format", "{{.Repository}}:{{.Tag}}"])
        .map(|text| {
            text.lines()
                .filter(|image| {
                    image.split_once(':').is_some_and(|(repository, tag)| {
                        (repository == "supabase/postgres" || repository.ends_with("/supabase/postgres"))
                            && tag.chars().next().is_some_and(|first| first.is_ascii_digit())
                    })
                })
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    found.sort_by(|a, b| version_of(b).cmp(&version_of(a)).then_with(|| a.cmp(b)));
    found.dedup();
    found
}

/// The numbers of the tag of an image (`…:17.12.0.006` : 17, 12, 0, 6), to sort them.
fn version_of(image: &str) -> Vec<u64> {
    image.rsplit(':').next().unwrap_or_default().split(['.', '-']).map_while(|part| part.parse().ok()).collect()
}

/// The major version of PostgreSQL an image of Supabase runs.
fn major_of(image: &str) -> Option<u64> {
    version_of(image).first().copied()
}

/// The image of Supabase's PostgreSQL for a database volume : the one a container of the volume ran, else the newest
/// local one of the major version of the project, else the one Supabase's CLI runs for that version (15 and 17 : it knows no other).
fn image_for_volume(volume: Option<&str>, major: u64, local: &[String]) -> Option<String> {
    if let Some(volume) = volume {
        let used = containers(&format!("volume={volume}"));
        if let Some(container) = used.iter().find(|container| container.image.contains("supabase/postgres")) {
            return Some(container.image.clone());
        }
    }
    local.iter().find(|image| major_of(image) == Some(major)).cloned().or_else(|| {
        [SUPABASE_POSTGRES_IMAGE, SUPABASE_POSTGRES_15_IMAGE]
            .into_iter()
            .find(|image| major_of(image) == Some(major))
            .map(str::to_owned)
    })
}

/// Everything the verbs look at, read once.
struct Facts {
    /// The folder of the app (`supabase/` and `api_maker/` are in it).
    app: PathBuf,
    /// Its `api_maker/` folder (there or not).
    folder: PathBuf,
    /// The settings : `api_maker/config.toml` over those of `supabase/`.
    project: Project,
    /// The id of the Supabase project (`project_id` of its settings) : the name of its containers and volumes.
    supabase_id: String,
    /// The name API Maker gives what it makes for the project (`am-db-<name>`…).
    own_id: String,
    /// `api_maker/config.toml` is there.
    imported: bool,
    git: GitFacts,
    /// The version of Docker's server, or why it does not answer.
    docker: Result<String, String>,
    /// The containers of the Supabase project.
    supabase: Vec<Container>,
    /// Its database volume, when there is one.
    db_volume: Option<String>,
    /// Its Storage volume, when there is one.
    storage_volume: Option<String>,
    /// The key the secrets of Vault of its database are written with.
    vault_key: String,
    /// API Maker's containers of the project (`am-db-<name>`, `am-redis-<name>`).
    own: Vec<Container>,
    /// The engine of the folder, when it runs (`.run/engine.json`).
    engine: Option<Value>,
    /// The local images of Supabase's PostgreSQL.
    images: Vec<String>,
    /// The restore point of a move under way : `api_maker/` is there and the newest restore point of the app was not
    /// restored. The move run again keeps it (no new one) : `restore` still goes back to before the move.
    moved: Option<RestorePoint>,
}

impl Facts {
    fn read(folder: &Path) -> Result<Self, String> {
        let folder = if folder.is_absolute() {
            folder.to_path_buf()
        } else {
            std::env::current_dir().unwrap_or_default().join(folder)
        };
        let parent = folder.parent().ok_or_else(|| format!("{} has no parent folder", folder.display()))?;
        let app = am_core::files::canonical(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
        let folder = app.join(folder.file_name().unwrap_or_else(|| "api_maker".as_ref()));
        let environment = environment_of(&folder);
        let env = |name: &str| environment.get(name).cloned();
        let (own, settings) = read_settings(&folder)?;
        if settings.is_none() {
            return Err(format!(
                "{} has no supabase/config.jsonc and no supabase/config.toml : choose the folder of a Supabase project \
                 (`supabase init` makes one)",
                app.display()
            ));
        }
        let project = Project::read(own.as_deref(), settings.as_ref(), &env)?;
        let supabase_id = Project::read(None, settings.as_ref(), &env)?.name;
        let own_id = docker_name(&project.name);
        let docker_version = docker(&["version", "--format", "{{.Server.Version}}"]);
        let answers = docker_version.is_ok();
        let label = format!("label={SUPABASE_LABEL}={supabase_id}");
        let db_volume = format!("supabase_db_{supabase_id}");
        let storage_volume = format!("supabase_storage_{supabase_id}");
        // Read before the containers of Supabase are removed.
        let vault_key = super::vault_key::of_supabase(&project, &db_volume);
        let imported = folder.join("config.toml").is_file();
        let moved = if imported {
            restore_points(&app).into_iter().next().filter(|point| point.state != "restored")
        } else {
            None
        };
        let mut own_containers = Vec::new();
        if answers {
            for name in [format!("am-db-{}", project.name), format!("am-redis-{}", project.name)] {
                own_containers.extend(containers(&format!("name=^{name}$")));
            }
        }
        Ok(Self {
            imported,
            moved,
            git: git_facts(&app),
            supabase: if answers { containers(&label) } else { Vec::new() },
            db_volume: (answers && volume_exists(&db_volume)).then_some(db_volume),
            storage_volume: (answers && volume_exists(&storage_volume)).then_some(storage_volume),
            vault_key,
            own: own_containers,
            engine: super::running(&folder),
            images: if answers { local_postgres_images() } else { Vec::new() },
            docker: docker_version,
            app,
            folder,
            project,
            supabase_id,
            own_id,
        })
    }

    fn supabase_running(&self) -> bool {
        self.supabase.iter().any(|container| container.running)
    }

    /// The major version of PostgreSQL of the Supabase project (`[db] major_version`, 17 by default).
    fn major(&self) -> u64 {
        self.project.number("db.major_version").and_then(|major| u64::try_from(major).ok()).unwrap_or(17)
    }

    /// A port of this folder's engine, when it runs.
    fn engine_port(&self, port: u16) -> bool {
        let Some(engine) = &self.engine else { return false };
        ["api", "panel", "mail"].iter().any(|name| {
            engine
                .get(*name)
                .and_then(Value::as_str)
                .and_then(|address| address.rsplit(':').next())
                .and_then(|port| port.trim_end_matches('/').parse::<u16>().ok())
                == Some(port)
        })
    }
}

// ───────────────────────────────────────────── restore points

/// The commit of the code a restore point goes back to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct GitPoint {
    /// The folder of the repository.
    pub(super) root: String,
    /// The branch checked out (none : a detached HEAD).
    pub(super) branch: Option<String>,
    /// The commit.
    pub(super) commit: String,
}

/// The archive of Supabase's database volume.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct Archive {
    /// The file, in the folder of the restore point.
    pub(super) file: String,
    pub(super) bytes: u64,
    pub(super) sha256: String,
}

/// The database of a restore point : Supabase's volume, and what API Maker was given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct DatabasePoint {
    /// `copy`, `fresh` or `url`.
    pub(super) mode: String,
    /// Supabase's volume.
    pub(super) volume: Option<String>,
    /// API Maker's volume.
    pub(super) copy: Option<String>,
    /// API Maker's volume was made by this migration (the copy, or the fresh database's) : a restore may delete it.
    pub(super) made_copy: bool,
    /// The image of PostgreSQL.
    pub(super) image: Option<String>,
    pub(super) archive: Option<Archive>,
}

/// What a project was before a migration : enough to go back to it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct RestorePoint {
    /// Its time, as its folder is named : `20261215-142233`.
    pub(super) id: String,
    /// The same time, RFC 3339.
    pub(super) created: String,
    /// The folder of the app.
    pub(super) app: String,
    pub(super) project: String,
    /// The version of the engine which made it.
    pub(super) engine: String,
    /// `migrating`, `migrated`, `failed` or `restored`.
    pub(super) state: String,
    /// Why the migration failed.
    pub(super) error: Option<String>,
    /// The code : none when the folder is not a repository (`--no-git`).
    pub(super) git: Option<GitPoint>,
    /// `api_maker/` was there before the migration.
    pub(super) api_maker_existed: bool,
    /// The branch `api_maker/` was committed on, and the commit.
    pub(super) branch: Option<String>,
    pub(super) branch_commit: Option<String>,
    /// The containers of Supabase the migration stopped.
    pub(super) stopped_containers: Vec<String>,
    pub(super) database: DatabasePoint,
    /// When the project was brought back to it.
    pub(super) restored: Option<String>,
    /// The branches a restore made to keep what was committed after the restore point.
    pub(super) saved_branches: Vec<String>,
    /// Where a restore moved the `api_maker/` folder the migration had made.
    pub(super) leftovers: Option<String>,
    /// Its folder (not written : known when it is read).
    #[serde(skip_deserializing)]
    pub(super) path: String,
}

/// The data folder of the user : where restore points are kept.
fn data_folder() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library").join("Application Support"))
    }
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|folder| !folder.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local").join("share")))
    }
}

/// The folder of every restore point.
fn restore_points_root() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os(RESTORE_POINTS_VARIABLE).filter(|folder| !folder.is_empty()) {
        return Ok(PathBuf::from(folder));
    }
    data_folder()
        .map(|folder| folder.join("api-maker").join("restore-points"))
        .ok_or_else(|| format!("no data folder for the restore points : set {RESTORE_POINTS_VARIABLE}"))
}

/// The folder of the restore points of an app : its folder name and the start of the SHA-256 of its path.
pub(super) fn points_folder_name(app: &Path) -> String {
    let path = app.to_string_lossy();
    let digest = hex::encode(sha2::Sha256::digest(path.as_bytes()));
    let name = docker_name(&app.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default());
    format!("{name}-{}", &digest[..12])
}

fn points_folder(app: &Path) -> Result<PathBuf, String> {
    Ok(restore_points_root()?.join(points_folder_name(app)))
}

/// The restore points of an app, newest first.
fn restore_points(app: &Path) -> Vec<RestorePoint> {
    points_folder(app).map(|folder| restore_points_in(&folder)).unwrap_or_default()
}

/// The restore points of a folder of restore points, newest first.
pub(super) fn restore_points_in(folder: &Path) -> Vec<RestorePoint> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    let mut found: Vec<RestorePoint> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let text = std::fs::read_to_string(entry.path().join(RESTORE_POINT_FILE)).ok()?;
            let mut point: RestorePoint = serde_json::from_str(&text).ok()?;
            point.path = entry.path().to_string_lossy().into_owned();
            Some(point)
        })
        .collect();
    found.sort_by(|a, b| b.id.cmp(&a.id));
    found
}

fn save_point(point: &RestorePoint) -> Result<(), String> {
    let folder = PathBuf::from(&point.path);
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    let file = folder.join(RESTORE_POINT_FILE);
    let text = format!("{}\n", serde_json::to_string_pretty(point).map_err(|error| error.to_string())?);
    std::fs::write(&file, text).map_err(|error| format!("{} : {error}", file.display()))
}

fn now_id() -> String {
    chrono::Local::now().format("%Y%m%d-%H%M%S").to_string()
}

fn now_text() -> String {
    chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
}

/// A new restore point of an app, in a folder of its own (a second one of the same second gets `-2`…).
fn new_point(facts: &Facts) -> Result<RestorePoint, String> {
    new_point_in(&points_folder(&facts.app)?, facts)
}

fn new_point_in(root: &Path, facts: &Facts) -> Result<RestorePoint, String> {
    let id = now_id();
    let mut name = id.clone();
    let mut tries = 2;
    while root.join(&name).exists() {
        name = format!("{id}-{tries}");
        tries += 1;
    }
    Ok(RestorePoint {
        id: name.clone(),
        created: now_text(),
        app: facts.app.to_string_lossy().into_owned(),
        project: facts.project.name.clone(),
        engine: am_version::version().to_owned(),
        state: "migrating".to_owned(),
        api_maker_existed: facts.folder.exists(),
        path: root.join(name).to_string_lossy().into_owned(),
        ..RestorePoint::default()
    })
}

// ───────────────────────────────────────────── config.toml

/// The table header of a line (`[db]` : `db`), when it is one.
fn header_of(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    let trimmed = trimmed.split_once('#').map_or(trimmed, |(before, _)| before.trim());
    trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
        .filter(|name| !name.starts_with('['))
        .map(str::trim)
}

/// A TOML text with the body of a table replaced (the table added at the end when it is not there).
pub(super) fn set_table(text: &str, table: &str, body: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let body = body.trim_end_matches('\n');
    let Some(start) = lines.iter().position(|line| header_of(line) == Some(table)) else {
        let mut written = text.trim_end_matches('\n').to_owned();
        if !written.is_empty() {
            written.push_str("\n\n");
        }
        written.push_str(&format!("[{table}]\n{body}\n"));
        return written;
    };
    let end =
        lines[start + 1..].iter().position(|line| header_of(line).is_some()).map_or(lines.len(), |at| start + 1 + at);
    let mut written: Vec<String> = lines[..=start].iter().map(|line| (*line).to_owned()).collect();
    written.extend(body.lines().map(str::to_owned));
    if end < lines.len() {
        written.push(String::new());
        written.extend(lines[end..].iter().map(|line| (*line).to_owned()));
    }
    format!("{}\n", written.join("\n"))
}

/// A TOML text with a key of a table set : its line replaced, else added under the header (the table added when it is
/// not there).
pub(super) fn set_key(text: &str, table: &str, key: &str, value: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let Some(start) = lines.iter().position(|line| header_of(line) == Some(table)) else {
        return set_table(text, table, &format!("{key} = {value}"));
    };
    let end =
        lines[start + 1..].iter().position(|line| header_of(line).is_some()).map_or(lines.len(), |at| start + 1 + at);
    let mut written: Vec<String> = lines.iter().map(|line| (*line).to_owned()).collect();
    let is_key =
        |line: &str| line.trim_start().strip_prefix(key).is_some_and(|rest| rest.trim_start().starts_with('='));
    match (start + 1..end).find(|at| is_key(lines[*at])) {
        Some(at) => written[at] = format!("{key} = {value}"),
        None => written.insert(start + 1, format!("{key} = {value}")),
    }
    format!("{}\n", written.join("\n"))
}

/// A value of TOML : a string, quoted.
fn quoted(text: &str) -> String {
    Value::String(text.to_owned()).to_string()
}

/// Sets `NAME=value` in a `.env` file only its owner reads (the other lines kept).
fn set_env_value(file: &Path, name: &str, value: &str) -> Result<(), String> {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines: Vec<String> = text
        .lines()
        .filter(|line| line.split_once('=').is_none_or(|(key, _)| key.trim() != name))
        .map(str::to_owned)
        .collect();
    lines.push(format!("{name}={value}"));
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut handle = options.open(file).map_err(|error| format!("{} : {error}", file.display()))?;
    handle
        .write_all(format!("{}\n", lines.join("\n")).as_bytes())
        .map_err(|error| format!("{} : {error}", file.display()))
}

// ───────────────────────────────────────────── the choices of a migration

/// Where API Maker's database is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DbMode {
    /// A copy of Supabase's database volume, in Docker.
    Copy,
    /// A new database in Docker : the Supabase baseline, the migrations and the seed.
    Fresh,
    /// A PostgreSQL of its URL (`SUPABASE_DB_URL`).
    Url,
}

impl DbMode {
    fn name(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Fresh => "fresh",
            Self::Url => "url",
        }
    }
}

/// What a migration does, from its options and what is there.
#[derive(Debug, Clone)]
struct Choices {
    db: DbMode,
    image: Option<String>,
    db_port: u16,
    volume: String,
    db_url: Option<String>,
    redis_docker: bool,
    redis_port: u16,
    redis_url: Option<String>,
    api_port: u16,
    panel_port: u16,
    mail_port: u16,
    archive: bool,
    commit: Option<String>,
    commit_branch: Option<String>,
    git_init: bool,
    no_git: bool,
    stop_supabase: bool,
    branch: Option<String>,
    copy_again: bool,
    storage: bool,
    start: bool,
}

fn port_option(options: &Options, name: &str) -> Result<Option<u16>, String> {
    match options.get(name) {
        None | Some("") => Ok(None),
        Some(text) => text
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)
            .map(Some)
            .ok_or_else(|| format!("--{name}={text} : a port is a number from 1 to 65535")),
    }
}

/// A free port for Redis : the first of 6379…6399, then of 54329…54399, which nothing holds and no other choice takes.
fn free_redis_port(taken: &[u16]) -> u16 {
    (6379..=6399).chain(54_329..=54_399).find(|port| !taken.contains(port) && port_free(*port)).unwrap_or(6379)
}

impl Choices {
    fn of(options: &Options, facts: &Facts) -> Result<Self, String> {
        let project = &facts.project;
        let db = match options.get("db") {
            Some("copy") => DbMode::Copy,
            Some("fresh") => DbMode::Fresh,
            Some("url") => DbMode::Url,
            Some(other) => return Err(format!("--db={other} : copy, fresh or url")),
            None if project.db_url.is_some() && project.db_docker.is_none() && facts.imported => DbMode::Url,
            None if facts.db_volume.is_some() => DbMode::Copy,
            None => DbMode::Fresh,
        };
        let docker = project.db_docker.as_ref();
        let image = options.get("db-image").filter(|image| !image.is_empty()).map(str::to_owned).or_else(|| {
            docker.map(|docker| docker.image.clone()).filter(|_| facts.imported).or_else(|| match db {
                DbMode::Copy => image_for_volume(facts.db_volume.as_deref(), facts.major(), &facts.images),
                DbMode::Fresh | DbMode::Url => image_for_volume(None, facts.major(), &facts.images)
                    .or_else(|| Some(SUPABASE_POSTGRES_IMAGE.to_owned())),
            })
        });
        let db_port = port_option(options, "db-port")?
            .or_else(|| docker.map(|docker| docker.port))
            .or_else(|| project.number("db.port").and_then(|port| u16::try_from(port).ok()))
            .unwrap_or(am_supabase::config::SUPABASE_DB_PORT);
        let volume = docker
            .filter(|_| facts.imported)
            .map_or_else(|| format!("am-db-{}", facts.own_id), |docker| docker.volume.clone());
        let api_port = port_option(options, "api-port")?.unwrap_or(project.port);
        let panel_port = port_option(options, "panel-port")?.unwrap_or(project.panel_port);
        let mail_port = project.mail_port;
        let redis_docker = match options.get("redis") {
            Some("docker") => true,
            Some("url") => false,
            Some(other) => return Err(format!("--redis={other} : docker or url")),
            None => !(project.redis_url.is_some() && project.redis_docker.is_none() && facts.imported),
        };
        let mut taken = vec![api_port, panel_port, mail_port];
        if db != DbMode::Url {
            taken.push(db_port);
        }
        let redis_port = match port_option(options, "redis-port")? {
            Some(port) => port,
            None => match project.redis_docker.as_ref().filter(|_| facts.imported) {
                Some(docker) => docker.port,
                None => free_redis_port(&taken),
            },
        };
        let text = |name: &str| options.get(name).map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned);
        // `--commit` alone : the default message ; `--branch` alone : the default branch.
        let commit = text("commit").map(|message| if message == "true" { BEFORE_MESSAGE.to_owned() } else { message });
        let branch = text("branch").map(|branch| if branch == "true" { DEFAULT_BRANCH.to_owned() } else { branch });
        Ok(Self {
            db,
            image,
            db_port,
            volume,
            db_url: text("db-url"),
            redis_docker,
            redis_port,
            redis_url: text("redis-url"),
            api_port,
            panel_port,
            mail_port,
            archive: !options.flag("no-archive") && facts.db_volume.is_some(),
            commit,
            commit_branch: text("commit-branch"),
            git_init: options.flag("git-init"),
            no_git: options.flag("no-git"),
            stop_supabase: options.flag("stop-supabase"),
            branch,
            copy_again: options.flag("copy-again"),
            storage: !options.flag("no-storage"),
            start: options.flag("start"),
        })
    }

    /// The ports the engine and its containers take, with what each is.
    fn ports(&self) -> Vec<(&'static str, u16)> {
        let mut ports = vec![("api", self.api_port), ("panel", self.panel_port), ("mail", self.mail_port)];
        if self.db != DbMode::Url {
            ports.push(("db", self.db_port));
        }
        if self.redis_docker {
            ports.push(("redis", self.redis_port));
        }
        ports
    }

    fn uses_docker(&self) -> bool {
        self.db != DbMode::Url || self.redis_docker || self.archive
    }
}

/// What holds a port : `free`, `supabase` (a container of the project, stopped by the migration), `api-maker` (this
/// folder's engine or containers : they stop or are used again), or `other`.
fn holder(facts: &Facts, name: &str, port: u16) -> &'static str {
    let ours = match name {
        "db" => facts.own.iter().any(|container| container.name.starts_with("am-db-") && publishes(container, port)),
        "redis" => {
            facts.own.iter().any(|container| container.name.starts_with("am-redis-") && publishes(container, port))
        }
        _ => facts.engine_port(port),
    };
    if ours {
        return "api-maker";
    }
    if facts.supabase.iter().any(|container| container.running && publishes(container, port)) {
        return "supabase";
    }
    if port_free(port) { "free" } else { "other" }
}

/// The option that names a port of the engine, for the fix of a busy one.
fn port_flag(name: &str) -> &'static str {
    match name {
        "api" => "--api-port",
        "panel" => "--panel-port",
        "db" => "--db-port",
        "redis" => "--redis-port",
        _ => "[mail] port of api_maker/config.toml",
    }
}

/// The whole plan of a migration : what is there, what each step does, and what keeps it from starting.
struct Plan {
    steps: Vec<Step>,
    blockers: Vec<Blocker>,
    ports: Vec<Value>,
    stop_needed: bool,
}

fn plan(facts: &Facts, choices: &Choices) -> Plan {
    let mut blockers: Vec<Blocker> = Vec::new();
    let mut block = |code: &'static str, message: String, fix: &str| {
        blockers.push(Blocker { code, message, fix: fix.to_owned() });
    };
    if choices.uses_docker()
        && let Err(why) = &facts.docker
    {
        block("docker", format!("Docker does not answer : {why}"), "Start Docker (Docker Desktop, OrbStack, Colima…).");
    }
    let git = &facts.git;
    let again = facts.moved.as_ref();
    // The move run again : the code has its restore point already, only `--branch` (to another branch) touches git.
    let switch = choices.branch.as_ref().filter(|branch| again.is_none() || git.branch.as_ref() != Some(*branch));
    if !choices.no_git {
        if again.is_some() {
            if switch.is_some() && !git.repo {
                block(
                    "no-repo",
                    format!("{} is not a git repository : --branch needs one.", facts.app.display()),
                    "No --branch.",
                );
            }
        } else if !git.available {
            block(
                "git-missing",
                "git is not installed : the code would have no restore point.".to_owned(),
                "Install git, or --no-git.",
            );
        } else if !git.repo && !choices.git_init {
            block(
                "no-repo",
                format!("{} is not a git repository : the code would have no restore point.", facts.app.display()),
                "--git-init (a repository, everything committed), or --no-git.",
            );
        } else if git.repo && git.head.is_none() && choices.commit.is_none() {
            block(
                "no-commit",
                "The repository has no commit yet.".to_owned(),
                "--commit=<message> commits everything first.",
            );
        } else if !git.dirty.is_empty() && choices.commit.is_none() {
            block(
                "dirty",
                format!("{} change(s) are not committed.", git.dirty.len()),
                "--commit=<message> commits them first (--commit-branch=<name> on a new branch).",
            );
        }
        let commit_branch = choices.commit_branch.as_ref().filter(|_| again.is_none());
        for (option, name) in [("--commit-branch", commit_branch), ("--branch", switch)] {
            if let Some(name) = name {
                if !valid_branch(name) {
                    block(
                        "branch-name",
                        format!("{option}={name} : not a name git takes for a branch."),
                        "Another name.",
                    );
                } else if git.repo && branch_exists(&facts.app, name) {
                    block("branch-exists", format!("The branch {name} exists already."), &format!("Another {option}."));
                }
            }
        }
        if choices.commit_branch.is_some() && choices.commit_branch == choices.branch {
            block("branch-exists", "--commit-branch and --branch name the same branch.".to_owned(), "Two names.");
        }
    }
    // Supabase's containers stop when the database is read (its volume must rest) or when they hold a port.
    let mut ports = Vec::new();
    let mut busy_supabase = false;
    let mut seen: Vec<u16> = Vec::new();
    for (name, port) in choices.ports() {
        let held =
            if facts.docker.is_ok() || (name != "db" && name != "redis") { holder(facts, name, port) } else { "free" };
        if seen.contains(&port) {
            block("same-port", format!("Port {port} is given twice."), "One port for each.");
        }
        seen.push(port);
        if held == "supabase" {
            busy_supabase = true;
        }
        if held == "other" {
            block(
                "port-busy",
                format!("Port {port} ({name}) is used by another program."),
                &format!("{}=<a free port>", port_flag(name)),
            );
        }
        ports.push(json!({ "name": name, "port": port, "heldBy": held }));
    }
    let reads_volume = choices.db == DbMode::Copy || choices.archive;
    let stop_needed = facts.supabase_running() && (reads_volume || busy_supabase);
    if stop_needed && !choices.stop_supabase {
        block(
            "supabase-running",
            format!(
                "Supabase runs for {} : it holds its database{}.",
                facts.supabase_id,
                if busy_supabase { " and ports API Maker takes" } else { "" }
            ),
            "--stop-supabase stops its containers, as `supabase stop` does : its data stays in its volumes.",
        );
    }
    if choices.db == DbMode::Copy && facts.db_volume.is_none() && facts.docker.is_ok() {
        block(
            "no-volume",
            format!(
                "No database volume supabase_db_{} : `supabase start` never ran here, there is nothing to copy.",
                facts.supabase_id
            ),
            "--db=fresh (the migrations and the seed), or --db=url.",
        );
    }
    if choices.db != DbMode::Url && choices.image.is_none() {
        block(
            "db-image",
            format!("No image of Supabase's PostgreSQL {} is on this computer.", facts.major()),
            "--db-image=<image> (the one `supabase start` used : public.ecr.aws/supabase/postgres:<version>).",
        );
    }
    let containers = facts.supabase.iter().filter(|container| container.running).count();
    let steps = vec![
        Step::new("check", "Checking the project", None),
        Step::new(
            "git",
            match (again, switch) {
                (Some(_), Some(branch)) => format!("Switching to the branch {branch}"),
                _ => "Keeping a restore point of the code".to_owned(),
            },
            if choices.no_git {
                Some("--no-git : the code has no restore point (api_maker/ is moved away on restore)".to_owned())
            } else {
                again.filter(|_| switch.is_none()).map(|point| {
                    format!(
                        "the move's restore point {} stays : `npx api-maker supabase restore` goes back to before the move",
                        point.id
                    )
                })
            },
        ),
        Step::new(
            "supabase",
            format!("Stopping Supabase's containers ({containers})"),
            (!stop_needed).then(|| {
                if facts.supabase_running() {
                    "Supabase keeps running : it holds nothing API Maker needs".to_owned()
                } else {
                    "Supabase is not running".to_owned()
                }
            }),
        ),
        Step::new(
            "archive",
            "Archiving Supabase's database",
            if let Some(point) = again {
                Some(format!("the move's restore point {} keeps what Supabase's database was", point.id))
            } else {
                (!choices.archive).then(|| {
                    if facts.db_volume.is_none() {
                        "Supabase has no database volume here".to_owned()
                    } else {
                        "--no-archive".to_owned()
                    }
                })
            },
        ),
        Step::new("convert", "Writing api_maker/ from supabase/", None),
        Step::new(
            "database",
            match choices.db {
                DbMode::Copy => format!("Copying Supabase's database into API Maker's ({})", choices.volume),
                DbMode::Fresh => format!("Making API Maker's database ({}) : migrations and seed", choices.volume),
                DbMode::Url => "Checking the database of the URL".to_owned(),
            },
            None,
        ),
        Step::new("types", "Writing the types of the database", None),
        Step::new(
            "storage",
            "Copying the files of Storage",
            if !choices.storage {
                Some("--no-storage".to_owned())
            } else if facts.storage_volume.is_none() {
                Some("no Storage volume : no file was uploaded".to_owned())
            } else if facts.project.text("storage.backend").is_some_and(|backend| backend.eq_ignore_ascii_case("s3")) {
                Some("[storage] backend is s3 : `npx api-maker supabase storage pull` copies the files".to_owned())
            } else {
                None
            },
        ),
        Step::new(
            "commit",
            choices.branch.as_ref().map_or_else(
                || "Committing api_maker/".to_owned(),
                |branch| format!("Committing api_maker/ on the branch {branch}"),
            ),
            choices.branch.is_none().then(|| "api_maker/ stays uncommitted (--branch=<name> commits it)".to_owned()),
        ),
        Step::new(
            "start",
            format!("Starting API Maker on port {}", choices.api_port),
            (!choices.start).then(|| "--start starts it ; `npx api-maker dev` later".to_owned()),
        ),
    ];
    Plan { steps, blockers, ports, stop_needed }
}

/// The plan as JSON : what `--plan` prints and Launchpad shows before anything is done.
fn plan_json(facts: &Facts, choices: &Choices, plan: &Plan) -> Value {
    let points: Vec<Value> = restore_points(&facts.app).iter().map(point_json).collect();
    json!({
        "version": am_version::version(),
        "app": facts.app,
        "folder": facts.folder,
        "project": facts.project.name,
        "supabaseId": facts.supabase_id,
        "imported": facts.imported,
        "git": facts.git,
        "docker": match &facts.docker { Ok(version) => json!({ "available": true, "version": version }), Err(why) => json!({ "available": false, "error": why }) },
        "supabase": {
            "containers": facts.supabase,
            "running": facts.supabase_running(),
            "dbVolume": facts.db_volume,
            "storageVolume": facts.storage_volume,
            "cli": supabase_cli(&facts.app).map(|path| path.to_string_lossy().into_owned()),
            "majorVersion": facts.major(),
        },
        "database": {
            "mode": choices.db.name(),
            "image": choices.image,
            "imageLocal": choices.image.as_deref().is_some_and(|image| facts.docker.is_ok() && image_local(image)),
            "images": facts.images,
            "port": choices.db_port,
            "volume": choices.volume,
            "volumeExists": facts.docker.is_ok() && volume_exists(&choices.volume),
            "container": format!("am-db-{}", facts.project.name),
            "url": choices.db_url.is_some(),
        },
        "redis": {
            "mode": if choices.redis_docker { "docker" } else { "url" },
            "port": choices.redis_port,
            "image": REDIS_IMAGE,
            "container": format!("am-redis-{}", facts.project.name),
        },
        "ports": plan.ports,
        "api": format!("http://127.0.0.1:{}", choices.api_port),
        "panel": format!("http://127.0.0.1:{}", choices.panel_port),
        "branch": choices.branch,
        "engine": facts.engine,
        "stopSupabase": plan.stop_needed,
        "moveUnderWay": facts.moved.as_ref().map(|point| point.id.clone()),
        "restorePoints": points,
        "steps": plan.steps,
        "blockers": plan.blockers,
    })
}

fn point_json(point: &RestorePoint) -> Value {
    serde_json::to_value(point).unwrap_or(Value::Null)
}

/// The Supabase CLI of an app : its own (`node_modules/.bin/supabase`), else the one of the PATH.
fn supabase_cli(app: &Path) -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["supabase.cmd", "supabase.exe"] } else { &["supabase"] };
    let own = app.join("node_modules").join(".bin");
    if let Some(found) = names.iter().map(|name| own.join(name)).find(|path| path.is_file()) {
        return Some(found);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|folder| names.iter().map(move |name| folder.join(name)))
        .find(|path| path.is_file())
}

// ───────────────────────────────────────────── migrate

/// `supabase import` (or `supabase migrate`) : the plan (`--plan`), or the migration.
pub(super) fn migrate(options: &Options) -> Result<(), Failure> {
    let say = Say::of(options);
    let facts = Facts::read(&options.folder())?;
    let choices = Choices::of(options, &facts).map_err(Failure::Usage)?;
    let plan = plan(&facts, &choices);
    if options.flag("plan") {
        let value = plan_json(&facts, &choices, &plan);
        if options.get("output") == Some("json") || options.flag("json") {
            out(&format!("{}\n", serde_json::to_string_pretty(&value).unwrap_or_default()));
        } else {
            out(&plan_text(&facts, &choices, &plan));
        }
        return Ok(());
    }
    if !plan.blockers.is_empty() {
        say.blockers(&plan.blockers);
        return Err(Failure::Check(format!("{} thing(s) to answer first : nothing was changed.", plan.blockers.len())));
    }
    say.title(&format!("Moving the Supabase project {} to API Maker", facts.project.name));
    say.plan(&plan.steps);
    let point = facts.moved.clone();
    let mut work = Migration { say, facts, choices, point, report: None, written: 0, theirs: 0, notes: Vec::new() };
    let total = plan.steps.len();
    for (index, step) in plan.steps.iter().enumerate() {
        work.say.step(index + 1, total, step);
        if let Some(why) = &step.skip {
            work.say.skipped(step.id, why);
            continue;
        }
        match work.run(step.id) {
            Ok(detail) => work.say.done(step.id, &detail),
            Err(problem) => {
                work.say.failed(step.id, &problem);
                if let Some(point) = work.point.as_mut() {
                    point.state = "failed".to_owned();
                    point.error = Some(format!("{} : {}", step.label, problem.message));
                    let _ = save_point(point);
                }
                let restore = if work.point.is_some() {
                    " `npx api-maker supabase restore` brings the project back to its restore point."
                } else {
                    ""
                };
                return Err(Failure::Usage(format!("{} failed : {}.{restore}", step.label, problem.message)));
            }
        }
    }
    let result = work.result();
    if let Some(point) = work.point.as_mut() {
        point.state = "migrated".to_owned();
        let _ = save_point(point);
    }
    work.say.result(&result);
    if !work.say.json {
        out(&summary_text(&result));
    }
    Ok(())
}

/// A migration under way : what is known, and what the steps found.
struct Migration {
    say: Say,
    facts: Facts,
    choices: Choices,
    point: Option<RestorePoint>,
    report: Option<am_supabase::import::Report>,
    written: usize,
    theirs: usize,
    notes: Vec<String>,
}

impl Migration {
    fn run(&mut self, step: &str) -> Result<String, Problem> {
        match step {
            "check" => self.check(),
            "git" => self.git(),
            "supabase" => self.stop_supabase(),
            "archive" => self.archive(),
            "convert" => self.convert(),
            "database" => self.database(),
            "types" => self.types(),
            "storage" => self.storage(),
            "commit" => self.commit(),
            "start" => self.start(),
            _ => Ok(String::new()),
        }
    }

    fn log(&self, step: &str, line: &str) {
        self.say.log(step, line);
    }

    fn point_mut(&mut self) -> Result<&mut RestorePoint, Problem> {
        if self.point.is_none() {
            self.point = Some(new_point(&self.facts)?);
        }
        self.point.as_mut().ok_or_else(|| Problem::from("no restore point".to_owned()))
    }

    fn save(&self) -> Result<(), Problem> {
        match &self.point {
            Some(point) => save_point(point).map_err(Problem::from),
            None => Ok(()),
        }
    }

    fn check(&mut self) -> Result<String, Problem> {
        let facts = &self.facts;
        self.log("check", &format!("Supabase project {} ({})", facts.supabase_id, facts.app.display()));
        if let Ok(version) = &facts.docker {
            self.log("check", &format!("Docker {version}"));
        }
        if facts.git.repo {
            let head = facts.git.head.as_deref().map_or("no commit".to_owned(), |head| head.chars().take(7).collect());
            self.log(
                "check",
                &format!(
                    "git : {} at {head}, {}",
                    facts.git.branch.as_deref().unwrap_or("detached HEAD"),
                    if facts.git.dirty.is_empty() {
                        "nothing to commit".to_owned()
                    } else {
                        format!("{} change(s)", facts.git.dirty.len())
                    }
                ),
            );
        }
        let running = facts.supabase.iter().filter(|container| container.running).count();
        if !facts.supabase.is_empty() {
            self.log("check", &format!("Supabase's containers : {running} running of {}", facts.supabase.len()));
        }
        if let Some(volume) = &facts.db_volume {
            self.log("check", &format!("Supabase's database volume : {volume}"));
        }
        if facts.imported {
            self.log("check", "api_maker/ is there already : it is brought up to date, the files you changed are kept");
        }
        let choices = &self.choices;
        let ports: Vec<String> = choices.ports().iter().map(|(name, port)| format!("{name} {port}")).collect();
        self.log("check", &format!("Ports : {}", ports.join(", ")));
        if let Some(point) = &self.facts.moved {
            self.log(
                "check",
                &format!(
                    "The move was made already : its restore point {} stays, `restore` goes back to before it",
                    point.id
                ),
            );
            return Ok("Everything API Maker needs is there.".to_owned());
        }
        // The restore point is made now : what follows can be undone from here.
        let database = DatabasePoint {
            mode: self.choices.db.name().to_owned(),
            volume: self.facts.db_volume.clone(),
            copy: (self.choices.db != DbMode::Url).then(|| self.choices.volume.clone()),
            made_copy: false,
            image: self.choices.image.clone(),
            archive: None,
        };
        self.point_mut()?.database = database;
        self.save()?;
        Ok("Everything API Maker needs is there.".to_owned())
    }

    fn git(&mut self) -> Result<String, Problem> {
        let app = self.facts.app.clone();
        if self.facts.moved.is_some() {
            // The move run again : the code has its restore point ; only api_maker/'s branch is new.
            let Some(branch) = self.choices.branch.clone() else { return Ok(String::new()) };
            git(&app, &["switch", "-c", &branch])
                .map_err(|why| Problem::new(format!("git switch -c {branch} : {why}"), "Another --branch."))?;
            self.point_mut()?.branch = Some(branch.clone());
            self.save()?;
            self.facts.git = git_facts(&app);
            return Ok(format!("api_maker/ goes to the new branch {branch}"));
        }
        let mut said: Vec<String> = Vec::new();
        if !self.facts.git.repo {
            let made = git(&app, &["init"]).map_err(|why| Problem::new(format!("git init : {why}"), ""))?;
            self.log("git", &made);
            said.push("a git repository was made".to_owned());
        }
        let facts = git_facts(&app);
        if !facts.dirty.is_empty() || facts.head.is_none() {
            let message = self.choices.commit.clone().unwrap_or_else(|| BEFORE_MESSAGE.to_owned());
            if let Some(branch) = self.choices.commit_branch.clone() {
                git(&app, &["switch", "-c", &branch])
                    .map_err(|why| Problem::new(format!("git switch -c {branch} : {why}"), ""))?;
                said.push(format!("the branch {branch} was made"));
            }
            git(&app, &["add", "-A"]).map_err(|why| Problem::new(format!("git add : {why}"), ""))?;
            let committed = git(&app, &["commit", "-q", "-m", &message]).map_err(|why| {
                Problem::new(
                    format!("git commit : {why}"),
                    "git config --global user.name \"Your Name\" ; git config --global user.email you@example.com",
                )
            })?;
            if !committed.is_empty() {
                self.log("git", &committed);
            }
            said.push(format!("your changes were committed (\"{message}\")"));
        }
        let facts = git_facts(&app);
        let Some(commit) = facts.head.clone() else {
            return Err(Problem::new("the repository has no commit", "--commit=<message>"));
        };
        let point = self.point_mut()?;
        point.git = Some(GitPoint {
            root: facts.root.clone().unwrap_or_default(),
            branch: facts.branch.clone(),
            commit: commit.clone(),
        });
        let id = point.id.clone();
        self.save()?;
        if let Some(branch) = self.choices.branch.clone() {
            git(&app, &["switch", "-c", &branch])
                .map_err(|why| Problem::new(format!("git switch -c {branch} : {why}"), "Another --branch."))?;
            said.push(format!("api_maker/ goes to the new branch {branch}"));
            let point = self.point_mut()?;
            point.branch = Some(branch);
            self.save()?;
        }
        self.facts.git = git_facts(&app);
        let short: String = commit.chars().take(7).collect();
        let at = facts.branch.as_deref().map_or_else(|| short.clone(), |branch| format!("{branch} at {short}"));
        said.insert(0, format!("Restore point {id} : {at}"));
        Ok(said.join(" ; "))
    }

    fn stop_supabase(&mut self) -> Result<String, Problem> {
        let names: Vec<String> = self
            .facts
            .supabase
            .iter()
            .filter(|container| container.running)
            .map(|container| container.name.clone())
            .collect();
        let point = self.point_mut()?;
        for name in &names {
            if !point.stopped_containers.contains(name) {
                point.stopped_containers.push(name.clone());
            }
        }
        self.save()?;
        for name in &names {
            self.log("supabase", &format!("Stopping {name}…"));
        }
        stop_containers(&self.facts.supabase).map_err(|why| Problem::new(why, ""))?;
        Ok(format!(
            "{} container(s) stopped : Supabase's data stays in its volumes, `npx supabase start` starts it again.",
            names.len()
        ))
    }

    fn image(&self, step: &str) -> Result<String, Problem> {
        let image =
            self.choices.image.clone().ok_or_else(|| Problem::new("no image of PostgreSQL", "--db-image=<image>"))?;
        if !image_local(&image) {
            self.log(step, &format!("Pulling {image}…"));
            run_said(&self.say, step, "docker", None, &["pull", &image], None).map_err(|why| {
                Problem::new(
                    format!("docker pull {image} : {why}"),
                    "Check the network, or --db-image=<a local image>.",
                )
            })?;
        }
        Ok(image)
    }

    fn archive(&mut self) -> Result<String, Problem> {
        let volume = self.facts.db_volume.clone().ok_or_else(|| Problem::from("no database volume".to_owned()))?;
        let image = self.image("archive")?;
        resting(&volume)?;
        let folder = PathBuf::from(&self.point_mut()?.path);
        std::fs::create_dir_all(&folder).map_err(|error| Problem::from(format!("{} : {error}", folder.display())))?;
        let file = folder.join(ARCHIVE_FILE);
        let (bytes, sha256) = archive_volume(&self.say, "archive", &volume, &image, &file)?;
        let point = self.point_mut()?;
        point.database.archive = Some(Archive { file: ARCHIVE_FILE.to_owned(), bytes, sha256: sha256.clone() });
        self.save()?;
        Ok(format!("{} ({}, sha256 {})", file.display(), bytes_text(bytes), &sha256[..12]))
    }

    fn convert(&mut self) -> Result<String, Problem> {
        let folder = self.facts.folder.clone();
        if let Some(pid) = stop_engine(&folder)? {
            self.log("convert", &format!("The engine of this folder (pid {pid}) was stopped."));
        }
        let report = runtime()
            .map_err(Problem::from)?
            .block_on(importer::import(&folder, importer::Options { dry_run: false }))
            .map_err(Problem::from)?;
        self.written += report.written.iter().filter(|written| written.done == "written").count();
        self.theirs += report.written.iter().filter(|written| written.done == "theirs").count();
        for written in report.written.iter().filter(|written| written.done != "same") {
            self.log("convert", &format!("{} {}", written.done, written.path));
        }
        // The settings of API Maker's database, Redis and ports.
        let config = folder.join("config.toml");
        let mut text = std::fs::read_to_string(&config)
            .map_err(|error| Problem::from(format!("{} : {error}", config.display())))?;
        let choices = &self.choices;
        text = set_key(&text, "api", "port", &choices.api_port.to_string());
        text = set_key(&text, "api", "panel_port", &choices.panel_port.to_string());
        let image = choices.image.clone().unwrap_or_else(|| SUPABASE_POSTGRES_IMAGE.to_owned());
        let db = match choices.db {
            DbMode::Copy => format!(
                "# API Maker's own PostgreSQL, in Docker : a copy of Supabase's database (supabase_db_{}), which stays as it was.\n\
                 docker = {{ image = {}, port = {}, volume = {} }}",
                self.facts.supabase_id,
                quoted(&image),
                choices.db_port,
                quoted(&choices.volume)
            ),
            DbMode::Fresh => format!(
                "# API Maker's own PostgreSQL, in Docker : made at its first start (Supabase's schemas, the migrations, the seed).\n\
                 docker = {{ image = {}, port = {}, volume = {} }}",
                quoted(&image),
                choices.db_port,
                quoted(&choices.volume)
            ),
            DbMode::Url => "# An existing PostgreSQL : SUPABASE_DB_URL of the environment, of .env or of api_maker/.env.secrets.\nurl = \"env(SUPABASE_DB_URL)\"".to_owned(),
        };
        text = set_table(&text, "db", &db);
        let redis = if choices.redis_docker {
            format!(
                "# API Maker's own Redis, in Docker.\ndocker = {{ image = {}, port = {} }}",
                quoted(REDIS_IMAGE),
                choices.redis_port
            )
        } else {
            "# A Redis of this machine : REDIS_URL of the environment, of .env or of api_maker/.env.secrets.\nurl = \"env(REDIS_URL)\"".to_owned()
        };
        text = set_table(&text, "redis", &redis);
        std::fs::write(&config, &text).map_err(|error| Problem::from(format!("{} : {error}", config.display())))?;
        let secrets = folder.join(".env.secrets");
        if let Some(url) = &choices.db_url {
            set_env_value(&secrets, "SUPABASE_DB_URL", url)?;
        }
        if let Some(url) = &choices.redis_url {
            set_env_value(&secrets, "REDIS_URL", url)?;
        }
        let (works, total) = report.score();
        let percent = report.percent();
        self.report = Some(report);
        Ok(format!(
            "{percent} % compatible ({works} of {total} work as on Supabase) ; {} file(s) written",
            self.written
        ))
    }

    fn database(&mut self) -> Result<String, Problem> {
        let folder = self.facts.folder.clone();
        match self.choices.db {
            DbMode::Url => {
                let context = context_of(&folder).map_err(Problem::from)?;
                let rt = runtime().map_err(Problem::from)?;
                let version =
                    rt.block_on(context.sql("SELECT current_setting('server_version')", &[])).map_err(|error| {
                        Problem::new(
                            format!("the database does not answer : {error}"),
                            "--db-url=<postgresql://…>, or SUPABASE_DB_URL",
                        )
                    })?;
                let version = version.rows.first().and_then(|row| row.first().cloned().flatten()).unwrap_or_default();
                self.pending_migrations(&rt, &context);
                Ok(format!("The database answers (PostgreSQL {version})."))
            }
            DbMode::Copy | DbMode::Fresh => {
                let image = self.image("database")?;
                let container = format!("am-db-{}", self.facts.project.name);
                let volume = self.choices.volume.clone();
                let mut said = Vec::new();
                if self.choices.db == DbMode::Copy {
                    let source = self
                        .facts
                        .db_volume
                        .clone()
                        .ok_or_else(|| Problem::from("no database volume of Supabase".to_owned()))?;
                    let exists = volume_exists(&volume);
                    if exists && self.choices.copy_again {
                        self.log("database", &format!("Removing API Maker's copy {volume} (--copy-again)…"));
                        let _ = docker(&["rm", "-f", &container]);
                        docker(&["volume", "rm", &volume])
                            .map_err(|why| Problem::new(format!("docker volume rm {volume} : {why}"), ""))?;
                    }
                    if !exists || self.choices.copy_again {
                        resting(&source)?;
                        copy_volume(&self.say, &source, &volume, &image, &self.facts.project.name)?;
                        // The secrets of Vault are written with the key of Supabase's database : the copy goes on with it.
                        super::vault_key::keep(&folder, &self.facts.vault_key).map_err(Problem::from)?;
                        let point = self.point_mut()?;
                        point.database.made_copy = true;
                        self.save()?;
                        said.push(format!("{source} copied into {volume}"));
                    } else {
                        said.push(format!(
                            "API Maker's copy {volume} is there already : kept as it is (--copy-again copies again)"
                        ));
                    }
                }
                // A fresh database's volume Docker makes now is the migration's too : a restore may delete it.
                if self.choices.db == DbMode::Fresh && !volume_exists(&volume) {
                    let point = self.point_mut()?;
                    point.database.made_copy = true;
                    self.save()?;
                }
                let docker_settings = DockerDatabase { image, port: self.choices.db_port, volume };
                let mut lines: Vec<String> = Vec::new();
                let fresh = {
                    let mut tell = |line: &str| lines.push(line.to_owned());
                    super::ensure_database_container_said(&folder, &self.facts.project, &docker_settings, &mut tell)
                        .map_err(Problem::from)?
                };
                for line in &lines {
                    self.log("database", line);
                }
                if fresh {
                    let mut applied: Vec<String> = Vec::new();
                    {
                        let mut tell = |line: &str| applied.push(line.to_owned());
                        super::prepare_fresh_database_said(&folder, &super::machine::Fresh::default(), &mut tell)
                            .map_err(Problem::from)?;
                    }
                    for line in &applied {
                        self.log("database", line);
                    }
                    said.push(format!(
                        "a fresh database : Supabase's schemas, {} step(s) of migrations and seed",
                        applied.len()
                    ));
                } else {
                    let context = context_of(&folder).map_err(Problem::from)?;
                    let rt = runtime().map_err(Problem::from)?;
                    self.pending_migrations(&rt, &context);
                    if let Some(Err(why)) = super::vault_secrets(&rt, &context) {
                        let note = format!(
                            "The secrets of Vault can not be read ({why}) : set each one again with vault.update_secret, or name \
                             the key of the database as `[db] root_key` and run the move again with --copy-again."
                        );
                        self.log("database", &note);
                        self.notes.push(note);
                    }
                }
                Ok(format!("{} ; {container} answers on 127.0.0.1:{}.", said.join(" ; "), self.choices.db_port))
            }
        }
    }

    /// Says which migrations of the project the database has not run : `migration up` applies them.
    fn pending_migrations(&mut self, rt: &tokio::runtime::Runtime, context: &am_core::supabase::Context) {
        let applied: Vec<String> = rt
            .block_on(context.sql(
                "SELECT coalesce(json_agg(version ORDER BY version), '[]')::text FROM supabase_migrations.schema_migrations",
                &[],
            ))
            .ok()
            .and_then(|rows| rows.rows.first().and_then(|row| row.first().cloned().flatten()))
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        let pending: Vec<String> = importer::migration_files(&self.facts.folder)
            .iter()
            .filter_map(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned()))
            .filter(|stem| !applied.iter().any(|version| stem.split('_').next() == Some(version.as_str())))
            .collect();
        if !pending.is_empty() {
            let note = format!(
                "{} migration(s) are not in the database yet ({}) : `npx api-maker supabase migration up` applies them.",
                pending.len(),
                pending.join(", ")
            );
            self.log("database", &note);
            self.notes.push(note);
        }
    }

    fn types(&mut self) -> Result<String, Problem> {
        let report = runtime()
            .map_err(Problem::from)?
            .block_on(importer::import(&self.facts.folder, importer::Options { dry_run: false }))
            .map_err(Problem::from)?;
        let written = report.written.iter().filter(|written| written.done == "written").count();
        self.written += written;
        let types = report.written.iter().find(|written| written.path == "types/database.types.ts");
        let detail = match types {
            Some(found) if found.done == "written" => "types/database.types.ts written.".to_owned(),
            Some(found) if found.done == "same" => "types/database.types.ts is up to date.".to_owned(),
            Some(_) => "types/database.types.ts : you changed it, the new one is beside it (.import).".to_owned(),
            None => {
                let why = report.notes.iter().find(|note| note.starts_with("types/")).cloned().unwrap_or_default();
                self.notes.push(why.clone());
                format!("not written : {why}")
            }
        };
        self.report = Some(report);
        Ok(detail)
    }

    fn storage(&mut self) -> Result<String, Problem> {
        let volume = self.facts.storage_volume.clone().ok_or_else(|| Problem::from("no Storage volume".to_owned()))?;
        let image = self.image("storage")?;
        let target = am_core::supabase::storage::root_of_settings(&self.facts.project, &self.facts.folder);
        let target = if target.is_absolute() { target } else { self.facts.folder.join(target) };
        let copied = copy_storage(&self.say, &volume, &image, &target, &self.facts.project.name)?;
        Ok(if copied == 0 {
            "No file in Storage.".to_owned()
        } else {
            format!("{copied} file(s) copied into {}.", target.display())
        })
    }

    fn commit(&mut self) -> Result<String, Problem> {
        let app = self.facts.app.clone();
        let branch = self.choices.branch.clone().unwrap_or_else(|| DEFAULT_BRANCH.to_owned());
        let changed = git(&app, &["status", "--porcelain", "--untracked-files=all", "--", "api_maker"])
            .map_err(|why| Problem::new(format!("git status : {why}"), ""))?;
        if changed.is_empty() {
            return Ok(format!("api_maker/ has nothing new to commit on {branch}."));
        }
        git(&app, &["add", "-A", "--", "api_maker"]).map_err(|why| Problem::new(format!("git add : {why}"), ""))?;
        let name = &self.facts.project.name;
        let message = if self.facts.moved.is_some() {
            format!("Bring api_maker/ of {name} up to date with supabase/ (npx api-maker supabase import)")
        } else {
            format!("Move {name} to API Maker (npx api-maker supabase import)")
        };
        git(&app, &["commit", "-q", "-m", &message, "--", "api_maker"])
            .map_err(|why| Problem::new(format!("git commit : {why}"), ""))?;
        let head = git(&app, &["rev-parse", "HEAD"]).map_err(Problem::from)?;
        let point = self.point_mut()?;
        point.branch_commit = Some(head.clone());
        self.save()?;
        Ok(format!("api_maker/ committed on {branch} ({}).", head.chars().take(7).collect::<String>()))
    }

    fn start(&mut self) -> Result<String, Problem> {
        let options = Options {
            verbs: Vec::new(),
            named: vec![("dir".to_owned(), self.facts.folder.to_string_lossy().into_owned())],
        };
        let described = super::start(&options)
            .map_err(|failure| Problem::new(failure.said(), "`npx api-maker logs` : the end of the engine's log"))?;
        self.facts.engine = Some(described.clone());
        let field = |name: &str| described.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        Ok(format!("API Maker answers at {} ; its admin panel at {}.", field("api"), field("panel")))
    }

    fn result(&self) -> Value {
        let report = self.report.as_ref();
        let (works, total) = report.map(am_supabase::import::Report::score).unwrap_or_default();
        let mut notes: Vec<String> = report.map(|report| report.notes.clone()).unwrap_or_default();
        notes.extend(self.notes.iter().cloned());
        notes.dedup();
        let choices = &self.choices;
        json!({
            "project": self.facts.project.name,
            "app": self.facts.app,
            "folder": self.facts.folder,
            "restorePoint": self.point.as_ref().map(|point| point.id.clone()),
            "report": {
                "percent": report.map_or(100, am_supabase::import::Report::percent),
                "works": works,
                "total": total,
                "written": self.written,
                "theirs": self.theirs,
                "notes": notes,
                "file": self.facts.folder.join("reports").join("import.md"),
            },
            "api": format!("http://127.0.0.1:{}", choices.api_port),
            "panel": format!("http://127.0.0.1:{}", choices.panel_port),
            "mail": format!("http://127.0.0.1:{}", choices.mail_port),
            "database": {
                "mode": choices.db.name(),
                "container": (choices.db != DbMode::Url).then(|| format!("am-db-{}", self.facts.project.name)),
                "volume": (choices.db != DbMode::Url).then(|| choices.volume.clone()),
                "image": choices.image,
                "port": (choices.db != DbMode::Url).then_some(choices.db_port),
            },
            "redis": {
                "mode": if choices.redis_docker { "docker" } else { "url" },
                "port": choices.redis_docker.then_some(choices.redis_port),
            },
            "branch": choices.branch,
            "started": self.facts.engine.is_some() && choices.start,
            "engine": self.facts.engine,
        })
    }
}

/// Stops containers of Supabase and removes them, as `supabase stop` does : their volumes stay, `supabase start` makes
/// them again. PostgreSQL gets the time to write its last checkpoint.
fn stop_containers(containers: &[Container]) -> Result<(), String> {
    let running: Vec<&str> =
        containers.iter().filter(|container| container.running).map(|container| container.name.as_str()).collect();
    if !running.is_empty() {
        let mut args = vec!["stop", "-t", STOP_SECONDS];
        args.extend(running);
        docker(&args).map_err(|why| format!("docker stop : {why}"))?;
    }
    let all: Vec<&str> = containers.iter().map(|container| container.name.as_str()).collect();
    if !all.is_empty() {
        let mut args = vec!["rm"];
        args.extend(all);
        docker(&args).map_err(|why| format!("docker rm : {why}"))?;
    }
    Ok(())
}

/// Fails when a running container uses a volume : its files would not rest while they are read.
fn resting(volume: &str) -> Result<(), Problem> {
    let using = docker(&["ps", "--filter", &format!("volume={volume}"), "--format", "{{.Names}}"]).unwrap_or_default();
    if using.trim().is_empty() {
        Ok(())
    } else {
        Err(Problem::new(
            format!("{volume} is used by the running container(s) {}", using.lines().collect::<Vec<_>>().join(", ")),
            "Stop them first (--stop-supabase stops Supabase's).",
        ))
    }
}

/// Writes a volume as a gzipped tar file, read by a container of `image` : its size and its SHA-256.
fn archive_volume(say: &Say, step: &str, volume: &str, image: &str, file: &Path) -> Result<(u64, String), Problem> {
    let mut child = Command::new("docker")
        .args([
            "run",
            "--rm",
            "-v",
            &format!("{volume}:/v:ro"),
            "--entrypoint",
            "tar",
            image,
            "czf",
            "-",
            "-C",
            "/v",
            ".",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| Problem::from(format!("docker run : {error}")))?;
    let mut stdout = child.stdout.take().ok_or_else(|| Problem::from("no output of docker".to_owned()))?;
    let mut stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(stderr) = stderr.as_mut() {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    let partial = file.with_extension("partial");
    let mut target =
        std::fs::File::create(&partial).map_err(|error| Problem::from(format!("{} : {error}", partial.display())))?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    let mut bytes: u64 = 0;
    let mut said = Instant::now();
    loop {
        let read = stdout.read(&mut buffer).map_err(|error| Problem::from(error.to_string()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        target.write_all(&buffer[..read]).map_err(|error| Problem::from(format!("{} : {error}", partial.display())))?;
        bytes += read as u64;
        if said.elapsed() > Duration::from_secs(2) {
            say.log(step, &format!("{} archived…", bytes_text(bytes)));
            said = Instant::now();
        }
    }
    target.sync_all().map_err(|error| Problem::from(error.to_string()))?;
    let status = child.wait().map_err(|error| Problem::from(error.to_string()))?;
    let errors = errors.join().unwrap_or_default();
    if !status.success() || bytes == 0 {
        let _ = std::fs::remove_file(&partial);
        return Err(Problem::from(format!("the archive of {volume} failed : {}", last_lines(&errors, 4))));
    }
    std::fs::rename(&partial, file).map_err(|error| Problem::from(format!("{} : {error}", file.display())))?;
    Ok((bytes, hex::encode(hasher.finalize())))
}

/// Puts an archive of [`archive_volume`] back into a volume (made with `label` when it is gone) : what the volume held
/// is replaced, file for file.
fn put_back(say: &Say, step: &str, volume: &str, image: &str, file: &Path, label: &str) -> Result<(), Problem> {
    resting(volume)?;
    if !volume_exists(volume) {
        docker(&["volume", "create", "--label", label, volume])
            .map_err(|why| Problem::from(format!("docker volume create {volume} : {why}")))?;
    }
    let input = std::fs::File::open(file).map_err(|error| Problem::from(format!("{} : {error}", file.display())))?;
    run_said(
        say,
        step,
        "docker",
        None,
        &[
            "run",
            "--rm",
            "-i",
            "-v",
            &format!("{volume}:/v"),
            "--entrypoint",
            "sh",
            image,
            "-c",
            "find /v -mindepth 1 -delete && tar xzf - -C /v",
        ],
        Some(input),
    )
    .map_err(|why| Problem::from(format!("the archive could not be put back : {why}")))
}

/// The SHA-256 of a file.
fn file_sha256(file: &Path) -> Result<String, String> {
    let mut handle = std::fs::File::open(file).map_err(|error| format!("{} : {error}", file.display()))?;
    let mut hasher = sha2::Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    loop {
        let read = handle.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Copies a volume into a new one, file for file (owners and modes kept), with a container of `image`.
fn copy_volume(say: &Say, source: &str, target: &str, image: &str, project: &str) -> Result<(), Problem> {
    docker(&[
        "volume",
        "create",
        "--label",
        &format!("{OWN_LABEL}={project}"),
        "--label",
        &format!("api-maker.copy-of={source}"),
        target,
    ])
    .map_err(|why| Problem::from(format!("docker volume create {target} : {why}")))?;
    say.log("database", &format!("Copying {source} into {target}…"));
    let copied = run_said(
        say,
        "database",
        "docker",
        None,
        &[
            "run",
            "--rm",
            "-v",
            &format!("{source}:/from:ro"),
            "-v",
            &format!("{target}:/to"),
            "--entrypoint",
            "sh",
            image,
            "-c",
            "cp -a /from/. /to/",
        ],
        None,
    );
    if let Err(why) = copied {
        let _ = docker(&["volume", "rm", target]);
        return Err(Problem::from(format!("the copy of {source} failed : {why}")));
    }
    Ok(())
}

/// The folder of Storage's volume the buckets are in : `stub/stub` for the Supabase CLI (its tenant and its global
/// bucket), else the deepest folder alone at its level, else the volume itself. `found` : the folders of the volume
/// (`/from/…`, three levels).
pub(super) fn storage_root(found: &[String]) -> String {
    let dirs: Vec<&str> = found.iter().map(String::as_str).filter(|dir| !dir.contains("/multiparts")).collect();
    if dirs.contains(&"/from/stub/stub") {
        return "/from/stub/stub".to_owned();
    }
    let mut root = "/from".to_owned();
    for _ in 0..2 {
        let children: Vec<&str> = dirs
            .iter()
            .copied()
            .filter(|dir| {
                dir.strip_prefix(&format!("{root}/")).is_some_and(|rest| !rest.is_empty() && !rest.contains('/'))
            })
            .collect();
        match children.as_slice() {
            [only] => root = (*only).to_owned(),
            _ => break,
        }
    }
    root
}

/// Copies the files of Storage's volume into the folder of API Maker's Storage : the number of files.
fn copy_storage(say: &Say, volume: &str, image: &str, target: &Path, project: &str) -> Result<usize, Problem> {
    let listed = docker(&[
        "run",
        "--rm",
        "-v",
        &format!("{volume}:/from:ro"),
        "--entrypoint",
        "find",
        image,
        "/from",
        "-maxdepth",
        "3",
        "-type",
        "d",
    ])
    .map_err(|why| Problem::from(format!("the folders of {volume} : {why}")))?;
    let dirs: Vec<String> = listed.lines().map(|line| line.trim().to_owned()).collect();
    let root = storage_root(&dirs);
    let files = docker(&[
        "run",
        "--rm",
        "-v",
        &format!("{volume}:/from:ro"),
        "--entrypoint",
        "find",
        image,
        &root,
        "-type",
        "f",
    ])
    .map_err(|why| Problem::from(format!("the files of {volume} : {why}")))?;
    let count = files.lines().filter(|line| !line.contains("/multiparts/") && !line.trim().is_empty()).count();
    if count == 0 {
        return Ok(0);
    }
    std::fs::create_dir_all(target).map_err(|error| Problem::from(format!("{} : {error}", target.display())))?;
    let name = format!("am-storage-copy-{}-{}", docker_name(project), std::process::id());
    let _ = docker(&["rm", "-f", &name]);
    docker(&["create", "--name", &name, "-v", &format!("{volume}:/from:ro"), "--entrypoint", "true", image])
        .map_err(|why| Problem::from(format!("docker create : {why}")))?;
    say.log("storage", &format!("{count} file(s) of {volume} ({root})…"));
    let copied =
        run_said(say, "storage", "docker", None, &["cp", &format!("{name}:{root}/."), &target.to_string_lossy()], None);
    let _ = docker(&["rm", "-f", &name]);
    copied.map_err(|why| Problem::from(format!("docker cp : {why}")))?;
    let _ = std::fs::remove_dir_all(target.join("multiparts"));
    Ok(count)
}

/// Stops the engine of a folder when it runs : its process id.
fn stop_engine(folder: &Path) -> Result<Option<u32>, Problem> {
    let Some(described) = am_core::supabase::cli::read_engine_json(folder) else { return Ok(None) };
    let Some(pid) = described.get("pid").and_then(Value::as_u64).and_then(|pid| u32::try_from(pid).ok()) else {
        return Ok(None);
    };
    if !is_alive(pid) {
        let _ = std::fs::remove_file(am_core::supabase::cli::engine_json_path(folder));
        return Ok(None);
    }
    let options = Options { verbs: Vec::new(), named: vec![("dir".to_owned(), folder.to_string_lossy().into_owned())] };
    super::stop_quietly(&options).map_err(|failure| Problem::from(failure.said()))?;
    Ok(Some(pid))
}

fn plan_text(facts: &Facts, choices: &Choices, plan: &Plan) -> String {
    let mut text =
        format!("Moving the Supabase project {} ({}) to API Maker\n\n", facts.project.name, facts.app.display());
    for (index, step) in plan.steps.iter().enumerate() {
        match &step.skip {
            Some(why) => text.push_str(&format!("  {}. {} (skipped : {why})\n", index + 1, step.label)),
            None => text.push_str(&format!("  {}. {}\n", index + 1, step.label)),
        }
    }
    text.push_str(&format!(
        "\nAPI http://127.0.0.1:{}, admin panel http://127.0.0.1:{}, database {}{}, Redis {}\n",
        choices.api_port,
        choices.panel_port,
        choices.db.name(),
        if choices.db == DbMode::Url {
            String::new()
        } else {
            format!(" on {} ({})", choices.db_port, choices.image.as_deref().unwrap_or("no image"))
        },
        if choices.redis_docker { format!("in Docker on {}", choices.redis_port) } else { "of REDIS_URL".to_owned() }
    ));
    if plan.blockers.is_empty() {
        text.push_str("\nNothing keeps it from starting : run it without --plan.\n");
    } else {
        text.push_str("\nFirst :\n");
        for blocker in &plan.blockers {
            text.push_str(&format!("  - {}\n    {}\n", blocker.message, blocker.fix));
        }
    }
    text
}

fn summary_text(result: &Value) -> String {
    let field = |path: &[&str]| {
        path.iter().try_fold(result, |value, key| value.get(*key)).map(|value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        })
    };
    let mut text = format!(
        "\nDone : {} is an API Maker project ({} % compatible).\n  API          {}\n  Admin panel  {}\n",
        field(&["project"]).unwrap_or_default(),
        field(&["report", "percent"]).unwrap_or_default(),
        field(&["api"]).unwrap_or_default(),
        field(&["panel"]).unwrap_or_default(),
    );
    if let Some(Value::Array(notes)) = result.get("report").and_then(|report| report.get("notes")) {
        for note in notes.iter().filter_map(Value::as_str) {
            text.push_str(&format!("  Note : {note}\n"));
        }
    }
    if result.get("started").and_then(Value::as_bool) != Some(true) {
        text.push_str("\nStart it : npx api-maker dev (or npx api-maker project start).\n");
    }
    if let Some(point) = field(&["restorePoint"]).filter(|point| point != "null") {
        text.push_str(&format!("Back to Supabase : npx api-maker supabase restore (restore point {point}).\n"));
    }
    text
}

// ───────────────────────────────────────────── restore

/// `supabase restore` : the list of the restore points (`--list`), one deleted (`--delete=<id>`), or the project
/// brought back to one (the newest by default, `--id=<id>`).
pub(super) fn restore(options: &Options) -> Result<(), Failure> {
    let say = Say::of(options);
    let facts = Facts::read(&options.folder())?;
    let points = restore_points(&facts.app);
    if options.flag("list") {
        if options.get("output") == Some("json") || options.flag("json") {
            let listed: Vec<Value> = points.iter().map(point_json).collect();
            out(&format!("{}\n", serde_json::to_string_pretty(&listed).unwrap_or_default()));
        } else if points.is_empty() {
            out(&format!("No restore point for {}.\n", facts.app.display()));
        } else {
            for point in &points {
                let code = point.git.as_ref().map_or("no git".to_owned(), |git| {
                    format!(
                        "{} at {}",
                        git.branch.as_deref().unwrap_or("detached"),
                        git.commit.chars().take(7).collect::<String>()
                    )
                });
                let archive = point
                    .database
                    .archive
                    .as_ref()
                    .map_or(String::new(), |archive| format!(", database archive {}", bytes_text(archive.bytes)));
                out(&format!("{}  {:<9} {code}{archive}\n", point.id, point.state));
            }
        }
        return Ok(());
    }
    if let Some(id) = options.get("delete") {
        let point = points
            .iter()
            .find(|point| point.id == id)
            .ok_or_else(|| Failure::Usage(format!("No restore point {id}.")))?;
        std::fs::remove_dir_all(&point.path).map_err(|error| Failure::Usage(format!("{} : {error}", point.path)))?;
        out(&format!("Deleted the restore point {id}.\n"));
        return Ok(());
    }
    let point = match options.get("id") {
        Some(id) => points.iter().find(|point| point.id == id).cloned(),
        None => points.iter().find(|point| point.state != "restored").cloned().or_else(|| points.first().cloned()),
    };
    let Some(point) = point else {
        let blockers = vec![Blocker {
            code: "no-restore-point",
            message: format!("No restore point for {}.", facts.app.display()),
            fix: "`npx api-maker supabase import` makes one.".to_owned(),
        }];
        say.blockers(&blockers);
        return Err(Failure::Check("No restore point : nothing was changed.".to_owned()));
    };
    let restore = Restore {
        database: options.flag("database"),
        delete_copy: options.flag("delete-copy"),
        start_supabase: options.flag("start-supabase"),
        stop_supabase: options.flag("stop-supabase"),
        commit: options
            .get("commit")
            .map(str::trim)
            .filter(|text| !text.is_empty() && *text != "true")
            .map(str::to_owned)
            .or_else(|| options.flag("commit").then(|| "Work in progress, before going back to Supabase".to_owned())),
        commit_branch: options.get("commit-branch").map(str::trim).filter(|text| !text.is_empty()).map(str::to_owned),
    };
    let blockers = restore_blockers(&facts, &point, &restore);
    if !blockers.is_empty() {
        say.blockers(&blockers);
        return Err(Failure::Check(format!("{} thing(s) to answer first : nothing was changed.", blockers.len())));
    }
    say.title(&format!("Bringing {} back to the restore point {}", facts.project.name, point.id));
    let steps = restore_steps(&facts, &point, &restore);
    say.plan(&steps);
    let mut work = Restoring { say, facts, point, choices: restore, saved: Vec::new() };
    let total = steps.len();
    for (index, step) in steps.iter().enumerate() {
        work.say.step(index + 1, total, step);
        if let Some(why) = &step.skip {
            work.say.skipped(step.id, why);
            continue;
        }
        match work.run(step.id) {
            Ok(detail) => work.say.done(step.id, &detail),
            Err(problem) => {
                work.say.failed(step.id, &problem);
                return Err(Failure::Usage(format!("{} failed : {}", step.label, problem.message)));
            }
        }
    }
    work.point.state = "restored".to_owned();
    work.point.restored = Some(now_text());
    work.point.saved_branches.extend(work.saved.iter().cloned());
    let _ = save_point(&work.point);
    let result = json!({
        "restorePoint": work.point.id,
        "savedBranches": work.saved,
        "leftovers": work.point.leftovers,
        "git": work.point.git,
        "databaseRestored": work.choices.database,
        "supabaseCli": supabase_cli(&work.facts.app).map(|path| path.to_string_lossy().into_owned()),
    });
    work.say.result(&result);
    if !work.say.json {
        out(&format!("\nDone : {} is as it was at {}.\n", work.facts.project.name, work.point.created));
        for branch in &work.saved {
            out(&format!("  What was committed since is on the branch {branch}.\n"));
        }
        if let Some(leftovers) = &work.point.leftovers {
            out(&format!("  API Maker's folder was moved to {leftovers}.\n"));
        }
        if !work.choices.start_supabase {
            out("  Start Supabase : npx supabase start\n");
        }
    }
    Ok(())
}

/// What a restore does besides the code.
#[derive(Debug, Clone)]
struct Restore {
    /// The archive goes back into Supabase's database volume.
    database: bool,
    /// API Maker's copy of the database is deleted (only a copy the migration made).
    delete_copy: bool,
    /// `supabase start` at the end.
    start_supabase: bool,
    /// Supabase's containers stop first (needed for `database`).
    stop_supabase: bool,
    /// The changes of the folder are committed first, with this message.
    commit: Option<String>,
    commit_branch: Option<String>,
}

/// The path of `api_maker/` from the folder of the repository (`api_maker`, or `apps/web/api_maker` in a monorepo).
fn api_maker_path(root: &Path, folder: &Path) -> String {
    let root = am_core::files::canonical(root).unwrap_or_else(|_| root.to_path_buf());
    folder.strip_prefix(&root).map_or_else(|_| "api_maker".to_owned(), |path| path.to_string_lossy().replace('\\', "/"))
}

/// The changes of a repository a restore must see committed first : the `api_maker/` folder the migration made is not
/// one of them (the restore moves it away, whole).
pub(super) fn changes_to_keep(dirty: &[String], api_maker: Option<&str>) -> Vec<String> {
    dirty
        .iter()
        .filter(|line| {
            let path = line.get(3..).unwrap_or_default().trim_matches('"');
            api_maker.is_none_or(|folder| path != folder && !path.starts_with(&format!("{folder}/")))
        })
        .cloned()
        .collect()
}

fn restore_blockers(facts: &Facts, point: &RestorePoint, restore: &Restore) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    if let Some(git_point) = &point.git {
        let root = Path::new(&git_point.root);
        let now = git_facts(root);
        let made = (!point.api_maker_existed).then(|| api_maker_path(root, &facts.folder));
        let dirty = changes_to_keep(&now.dirty, made.as_deref());
        if !now.available {
            blockers.push(Blocker {
                code: "git-missing",
                message: "git is not installed.".to_owned(),
                fix: "Install git.".to_owned(),
            });
        } else if !now.repo {
            blockers.push(Blocker {
                code: "no-repo",
                message: format!("{} is not a git repository any more.", git_point.root),
                fix: String::new(),
            });
        } else if git(root, &["cat-file", "-e", &format!("{}^{{commit}}", git_point.commit)]).is_err() {
            blockers.push(Blocker {
                code: "no-commit",
                message: format!("The commit {} of the restore point is not in the repository.", git_point.commit),
                fix: String::new(),
            });
        } else if !dirty.is_empty() && restore.commit.is_none() {
            blockers.push(Blocker {
                code: "dirty",
                message: format!("{} change(s) are not committed.", dirty.len()),
                fix:
                    "--commit=<message> commits them first (--commit-branch=<name> on a new branch) : they stay there."
                        .to_owned(),
            });
        }
        if let Some(name) = &restore.commit_branch
            && (!valid_branch(name) || branch_exists(root, name))
        {
            blockers.push(Blocker {
                code: "branch-exists",
                message: format!("--commit-branch={name} : that branch exists, or git takes no such name."),
                fix: "Another name.".to_owned(),
            });
        }
    }
    let docker_needed = restore.database || restore.delete_copy || !facts.own.is_empty();
    if docker_needed && facts.docker.is_err() {
        blockers.push(Blocker {
            code: "docker",
            message: format!("Docker does not answer : {}", facts.docker.as_ref().err().cloned().unwrap_or_default()),
            fix: "Start Docker.".to_owned(),
        });
    }
    if restore.database {
        match &point.database.archive {
            None => blockers.push(Blocker {
                code: "no-archive",
                message: "The restore point has no archive of the database.".to_owned(),
                fix: "Restore without --database : Supabase's database was not changed by the migration.".to_owned(),
            }),
            Some(archive) if !Path::new(&point.path).join(&archive.file).is_file() => {
                blockers.push(Blocker {
                    code: "no-archive",
                    message: format!("The archive {} is gone.", Path::new(&point.path).join(&archive.file).display()),
                    fix: String::new(),
                });
            }
            Some(_) => {}
        }
        if facts.supabase_running() && !restore.stop_supabase {
            blockers.push(Blocker {
                code: "supabase-running",
                message: format!(
                    "Supabase runs for {} : its database can not be put back while it runs.",
                    facts.supabase_id
                ),
                fix: "--stop-supabase".to_owned(),
            });
        }
    }
    blockers
}

fn restore_steps(facts: &Facts, point: &RestorePoint, restore: &Restore) -> Vec<Step> {
    let leftovers = !point.api_maker_existed && facts.folder.exists();
    vec![
        Step::new(
            "engine",
            "Stopping API Maker",
            facts.engine.is_none().then(|| "API Maker is not running".to_owned()),
        ),
        Step::new(
            "containers",
            if restore.delete_copy {
                "Deleting API Maker's database and Redis containers"
            } else {
                "Stopping API Maker's database and Redis"
            },
            (facts.own.is_empty()).then(|| "API Maker has no container for this project".to_owned()),
        ),
        Step::new(
            "git",
            point.git.as_ref().map_or_else(
                || "Bringing the code back".to_owned(),
                |git| {
                    format!(
                        "Bringing the code back to {} at {}",
                        git.branch.as_deref().unwrap_or("the commit"),
                        git.commit.chars().take(7).collect::<String>()
                    )
                },
            ),
            point.git.is_none().then(|| "the restore point has no commit (--no-git)".to_owned()),
        ),
        Step::new(
            "files",
            "Moving api_maker/ out of the way",
            (!leftovers).then(|| {
                if point.api_maker_existed {
                    "api_maker/ was there before the migration".to_owned()
                } else {
                    "api_maker/ is not there".to_owned()
                }
            }),
        ),
        Step::new(
            "database",
            "Putting Supabase's database back as it was",
            (!restore.database).then(|| {
                "Supabase's database was never written by the migration (--database puts the archive back)".to_owned()
            }),
        ),
        Step::new(
            "supabase",
            "Starting Supabase",
            (!restore.start_supabase).then(|| "`npx supabase start` starts it".to_owned()),
        ),
    ]
}

/// A restore under way.
struct Restoring {
    say: Say,
    facts: Facts,
    point: RestorePoint,
    choices: Restore,
    saved: Vec<String>,
}

impl Restoring {
    fn run(&mut self, step: &str) -> Result<String, Problem> {
        match step {
            "engine" => self.engine(),
            "containers" => self.containers(),
            "git" => self.git(),
            "files" => self.files(),
            "database" => self.database(),
            "supabase" => self.supabase(),
            _ => Ok(String::new()),
        }
    }

    fn engine(&mut self) -> Result<String, Problem> {
        match stop_engine(&self.facts.folder)? {
            Some(pid) => Ok(format!("The engine (pid {pid}) stopped.")),
            None => Ok("The engine was not running.".to_owned()),
        }
    }

    fn containers(&mut self) -> Result<String, Problem> {
        let names: Vec<String> = self.facts.own.iter().map(|container| container.name.clone()).collect();
        if self.choices.delete_copy {
            let mut args = vec!["rm", "-f"];
            args.extend(names.iter().map(String::as_str));
            docker(&args).map_err(|why| Problem::from(format!("docker rm : {why}")))?;
            let mut said = format!("{} removed", names.join(", "));
            if self.point.database.made_copy
                && let Some(copy) = &self.point.database.copy
                && volume_exists(copy)
            {
                docker(&["volume", "rm", copy])
                    .map_err(|why| Problem::from(format!("docker volume rm {copy} : {why}")))?;
                said.push_str(&format!(" ; the volume {copy} deleted"));
            }
            return Ok(format!("{said}."));
        }
        let running: Vec<String> = self
            .facts
            .own
            .iter()
            .filter(|container| container.running)
            .map(|container| container.name.clone())
            .collect();
        if !running.is_empty() {
            let mut args = vec!["stop"];
            args.extend(running.iter().map(String::as_str));
            docker(&args).map_err(|why| Problem::from(format!("docker stop : {why}")))?;
        }
        Ok(format!("{} stopped ; API Maker's data stays (a migration again uses it).", names.join(", ")))
    }

    fn git(&mut self) -> Result<String, Problem> {
        let git_point = self.point.git.clone().ok_or_else(|| Problem::from("no commit".to_owned()))?;
        let root = PathBuf::from(&git_point.root);
        let now = git_facts(&root);
        // The api_maker/ the migration made is moved away whole by the next step : it is never committed here.
        let made = (!self.point.api_maker_existed).then(|| api_maker_path(&root, &self.facts.folder));
        if !changes_to_keep(&now.dirty, made.as_deref()).is_empty() {
            let message = self.choices.commit.clone().unwrap_or_else(|| "Work in progress".to_owned());
            if let Some(branch) = &self.choices.commit_branch {
                git(&root, &["switch", "-c", branch])
                    .map_err(|why| Problem::from(format!("git switch -c {branch} : {why}")))?;
                self.saved.push(branch.clone());
            }
            let mut add = vec!["add".to_owned(), "-A".to_owned(), "--".to_owned(), ".".to_owned()];
            if let Some(made) = &made {
                add.push(format!(":(exclude){made}"));
            }
            let add: Vec<&str> = add.iter().map(String::as_str).collect();
            git(&root, &add).map_err(|why| Problem::from(format!("git add : {why}")))?;
            git(&root, &["commit", "-q", "-m", &message])
                .map_err(|why| Problem::from(format!("git commit : {why}")))?;
            self.say.log("git", &format!("Your changes were committed (\"{message}\")."));
        }
        // The files of the api_maker/ the migration made and committed, changed since (the move run again, an edit) :
        // committed where they are, so the branch keeps them as it keeps the rest of what came after the restore point.
        if let Some(made) = &made {
            let changed = git(&root, &["diff", "--name-only", "HEAD", "--", made]).unwrap_or_default();
            if !changed.is_empty() {
                let message = "api_maker/ as it was before going back to Supabase";
                git(&root, &["commit", "-q", "-m", message, "--", made])
                    .map_err(|why| Problem::from(format!("git commit : {why}")))?;
                self.say.log("git", &format!("The changes of api_maker/ were committed (\"{message}\")."));
            }
        }
        let saved = back_to(&root, &git_point, &now_id()).map_err(Problem::from)?;
        for branch in &saved {
            self.say.log("git", &format!("What was committed after the restore point is kept on the branch {branch}."));
        }
        self.saved.extend(saved);
        let short: String = git_point.commit.chars().take(7).collect();
        Ok(match &git_point.branch {
            Some(branch) => format!("{branch} is at {short}, as before the migration."),
            None => format!("The code is at {short}, as before the migration."),
        })
    }

    fn files(&mut self) -> Result<String, Problem> {
        let folder = self.facts.folder.clone();
        if !folder.exists() {
            return Ok("Nothing of api_maker/ is left.".to_owned());
        }
        let leftovers = Path::new(&self.point.path).join("leftovers");
        std::fs::create_dir_all(&leftovers)
            .map_err(|error| Problem::from(format!("{} : {error}", leftovers.display())))?;
        let mut target = leftovers.join("api_maker");
        let mut tries = 2;
        while target.exists() {
            target = leftovers.join(format!("api_maker-{tries}"));
            tries += 1;
        }
        move_folder(&folder, &target).map_err(Problem::from)?;
        self.point.leftovers = Some(target.to_string_lossy().into_owned());
        let _ = save_point(&self.point);
        Ok(format!("api_maker/ moved to {} (API Maker's local data kept there).", target.display()))
    }

    fn database(&mut self) -> Result<String, Problem> {
        let archive = self.point.database.archive.clone().ok_or_else(|| Problem::from("no archive".to_owned()))?;
        let volume =
            self.point.database.volume.clone().unwrap_or_else(|| format!("supabase_db_{}", self.facts.supabase_id));
        let file = Path::new(&self.point.path).join(&archive.file);
        let sha256 = file_sha256(&file).map_err(Problem::from)?;
        if sha256 != archive.sha256 {
            return Err(Problem::new(
                format!("{} changed since it was written (SHA-256 {sha256})", file.display()),
                "Nothing was put back.",
            ));
        }
        if self.facts.supabase_running() {
            stop_containers(&self.facts.supabase).map_err(Problem::from)?;
        }
        let image = self
            .point
            .database
            .image
            .clone()
            .or_else(|| self.facts.images.first().cloned())
            .ok_or_else(|| Problem::new("no image of PostgreSQL to put the archive back with", ""))?;
        put_back(
            &self.say,
            "database",
            &volume,
            &image,
            &file,
            &format!("{SUPABASE_LABEL}={}", self.facts.supabase_id),
        )?;
        Ok(format!("{volume} holds again what it held at {} ({}).", self.point.created, bytes_text(archive.bytes)))
    }

    fn supabase(&mut self) -> Result<String, Problem> {
        let Some(cli) = supabase_cli(&self.facts.app) else {
            return Ok("The Supabase CLI is not installed in this project : `npx supabase start` starts it.".to_owned());
        };
        run_said(&self.say, "supabase", &cli.to_string_lossy(), Some(&self.facts.app), &["start"], None).map_err(
            |why| Problem::new(format!("supabase start : {why}"), "`npx supabase start` in the folder of the project"),
        )?;
        Ok("Supabase runs again.".to_owned())
    }
}

/// Brings a repository back to a restore point : the branch of the restore point at its commit, checked out. Whatever
/// was committed after it on that branch (or on a detached HEAD) is kept on a new branch first : the names of those
/// branches. The folder must have no uncommitted change.
pub(super) fn back_to(root: &Path, point: &GitPoint, stamp: &str) -> Result<Vec<String>, String> {
    let mut saved = Vec::new();
    let head = git(root, &["rev-parse", "HEAD"])?;
    let current = git(root, &["symbolic-ref", "--short", "-q", "HEAD"]).ok().filter(|branch| !branch.is_empty());
    let keep = |at: &str, saved: &mut Vec<String>| -> Result<(), String> {
        let mut name = format!("api-maker-saved-{stamp}");
        let mut tries = 2;
        while branch_exists(root, &name) {
            name = format!("api-maker-saved-{stamp}-{tries}");
            tries += 1;
        }
        git(root, &["branch", &name, at])?;
        saved.push(name);
        Ok(())
    };
    // A detached HEAD which moved on : its commits get a branch, or they would be lost from sight.
    if current.is_none()
        && head != point.commit
        && git(root, &["for-each-ref", "--contains", &head, "--format=%(refname:short)", "refs/heads"])?.is_empty()
    {
        keep(&head, &mut saved)?;
    }
    match &point.branch {
        Some(branch) => {
            let tip = git(root, &["rev-parse", "-q", "--verify", &format!("refs/heads/{branch}")]).ok();
            match &tip {
                Some(tip) if tip != &point.commit => keep(tip, &mut saved)?,
                _ => {}
            }
            if tip.is_none() {
                git(root, &["switch", "-c", branch, &point.commit])?;
            } else if current.as_deref() != Some(branch.as_str()) {
                git(root, &["switch", branch])?;
            }
            if tip.as_deref().is_some_and(|tip| tip != point.commit) {
                git(root, &["reset", "--keep", &point.commit])?;
            }
        }
        None => {
            git(root, &["switch", "--detach", &point.commit])?;
        }
    }
    let now = git(root, &["rev-parse", "HEAD"])?;
    if now != point.commit {
        return Err(format!("the code is at {now}, not at {}", point.commit));
    }
    Ok(saved)
}

/// Moves a folder : a rename, else (another disk) a copy and the removal of the folder. Sockets and pipes are not
/// copied (an engine's socket is made again at its start).
pub(super) fn move_folder(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{} : {error}", parent.display()))?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_tree(from, to)?;
    std::fs::remove_dir_all(from).map_err(|error| format!("{} : {error}", from.display()))
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| format!("{} : {error}", to.display()))?;
    for entry in std::fs::read_dir(from).map_err(|error| format!("{} : {error}", from.display()))? {
        let entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let target = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target).map_err(|error| format!("{} : {error}", entry.path().display()))?;
        } else if kind.is_symlink() {
            #[cfg(unix)]
            {
                let link = std::fs::read_link(entry.path()).map_err(|error| error.to_string())?;
                std::os::unix::fs::symlink(link, &target).map_err(|error| format!("{} : {error}", target.display()))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "supabase_migrate_tests.rs"]
mod tests;
