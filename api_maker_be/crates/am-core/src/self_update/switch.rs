//! A new version which takes the place of the running one in this very process : what every server does, whatever runs
//! it, but the one the installer laid out and systemd runs (that one is started again by systemd, see
//! [`super::restart_with_watchdog`]).
//!
//! - The package is unpacked and checked next to the running version while it serves : `.am-deploy/<version>.new` in
//!   the folder of the program, `releases/<version>` in the installer's layout ([`stage`]).
//! - When the server starts again (`App::restart`, a few seconds after it answered), once its last requests are
//!   answered, its sandboxes stopped and the cluster left, the files are switched ([`program_to_start`]). In a folder,
//!   each entry of the package takes the place of the entry of the same name, which goes to `.am-deploy/previous` with
//!   the entries of the running version the new one does not have ; everything else of the folder (`.env`,
//!   `uploads/`, `node_modules/`…) stays as it is. In the installer's layout the `current` link moves.
//! - The process then becomes the new program (`exec`, with its arguments and its environment) : it stays the same
//!   process, so whatever runs it (systemd, PM2, Docker, the `api-maker` command of npm, a terminal) keeps it.
//! - The new version watches its own start ([`at_start`]) through the note the switch left (`.am-deploy/switch.json`) :
//!   when it fails to start (an error, [`MOST_STARTS`] starts which never served, [`WATCH`] without serving), the switch
//!   is undone and the version which ran before takes its place again, in the same process. Once it serves
//!   ([`serving`]), the note says so.
//! - In a folder API Maker Launchpad installed, the copy of the admin panel its reverse proxy serves and its record
//!   switch with the files, and come back with them ([`super::launchpad`]).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use parking_lot::Mutex;

use super::{Installed, PROGRAM, launchpad, this_version};

/// The folder of the work of the deployments, in the folder of the program (or of the installer's layout).
pub(super) const WORK: &str = ".am-deploy";
/// Where the entries of the version which was replaced wait, in [`WORK`] : the way back.
pub(super) const PREVIOUS: &str = "previous";
/// The note of the last switch, in [`WORK`].
const NOTE: &str = "switch.json";
/// How many starts a new version has to serve. A start which ends with an error goes back at once.
pub(super) const MOST_STARTS: u32 = 3;
/// How long a new version has to serve once it started : the migrations of API Maker's own data are part of a start,
/// and those of a large installation take minutes.
pub(super) const WATCH: Duration = Duration::from_secs(5 * 60);
/// The entries of a folder which are never a package's, whatever a package holds : what a server keeps there.
pub(super) const KEPT: [&str; 9] = [
    WORK,
    ".env",
    "uploads",
    "logs",
    "node_modules",
    "config",
    ".amcr-install.json",
    ".amc-install.json",
    "languages.env",
];
/// The entries a package of API Maker v4 is made of, besides its `package.json` : those of the running version which
/// the new version does not have go with the running version. The agent libraries of the runners of the machine
/// itself (Linux, macOS, Windows) and the engine as a library of an app (`libam_engine` with its addon of Node-API),
/// which the release puts next to the server (`scripts/release/compile_linux.sh`, `build_macos.sh`).
const OF_A_PACKAGE: [&str; 20] = [
    PROGRAM,
    "api_maker_be.exe",
    "am_tools",
    "am_tools.exe",
    "am_agent",
    "am_agent.node",
    "libam_agent.so",
    "libam_napi.dylib",
    "libam_ffi.dylib",
    "am_napi.dll",
    "am_ffi.dll",
    "libam_engine.so",
    "libam_engine.dylib",
    "am_engine.dll",
    "am_engine.node",
    "admin-panel",
    "VERSION",
    "README.md",
    "AM-BUILD-NAME",
    "sandbox",
];
/// The manifest of npm of a package.
const MANIFEST: &str = "package.json";

/// Where a switch is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum State {
    /// The entries are being moved : a start which finds this undoes what was moved.
    Switching,
    /// The new version is in place and has not served yet.
    Switched,
    /// The new version served.
    Serving,
    /// The switch was undone : the version which ran before runs again.
    Undone,
}

/// What a switch did, as its note keeps it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Note {
    /// The version switched to.
    pub(super) version: String,
    /// The version it took the place of.
    pub(super) from: String,
    pub(super) state: State,
    /// In a folder : the entries of the new version which took the place of entries of the running one.
    #[serde(default)]
    pub(super) replaced: Vec<String>,
    /// In a folder : the entries of the new version the running one did not have.
    #[serde(default)]
    pub(super) added: Vec<String>,
    /// In a folder : the entries of the running version the new one does not have.
    #[serde(default)]
    pub(super) retired: Vec<String>,
    /// In the installer's layout : the folder of the version it took the place of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) previous: Option<PathBuf>,
    /// How many times the new version started without serving.
    #[serde(default)]
    pub(super) starts: u32,
    /// When the switch was made (milliseconds).
    pub(super) at: i64,
    /// Why the switch was undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) reason: Option<String>,
    /// Whether a start of the version which runs again said why.
    #[serde(default)]
    pub(super) said: bool,
    /// In a folder API Maker Launchpad installed : its record before the switch, which an undo writes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) record: Option<serde_json::Value>,
    /// The same for the record of API Maker Cloud, on a server it installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) cloud_record: Option<serde_json::Value>,
    /// In a folder API Maker Launchpad installed : the copies of the admin panel its reverse proxies serve which the
    /// switch replaced, for an undo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) panels: Vec<launchpad::Panel>,
}

impl Note {
    pub(super) fn new(version: &str, from: &str, state: State) -> Self {
        Self {
            version: version.to_owned(),
            from: from.to_owned(),
            state,
            replaced: Vec::new(),
            added: Vec::new(),
            retired: Vec::new(),
            previous: None,
            starts: 0,
            at: crate::instance::now_millis(),
            reason: None,
            said: false,
            record: None,
            cloud_record: None,
            panels: Vec::new(),
        }
    }

    /// The entries of a folder this switch put in place.
    fn put_in_place(&self) -> impl Iterator<Item = &String> {
        self.replaced.iter().chain(&self.added)
    }
}

/// A version unpacked and checked next to the running one, which takes its place when this process starts again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Staged {
    pub(super) installed: Installed,
    /// Its files : `.am-deploy/<version>.new` of a folder, `releases/<version>` of the installer's layout.
    pub(super) files: PathBuf,
    pub(super) version: String,
    /// The version it takes the place of.
    pub(super) from: String,
    /// In a folder API Maker Launchpad installed : what its record says of the package, and the copies of the admin
    /// panel made for its reverse proxies.
    pub(super) launchpad: launchpad::Staged,
}

/// The version this process becomes when it starts again.
static STAGED: Mutex<Option<Staged>> = Mutex::new(None);
/// The switch this process made as it started again : undone when the new program does not start.
static SWITCHED: Mutex<Option<(Installed, Note)>> = Mutex::new(None);
/// The switch whose start this process watches : the one which made it the version it is.
static WATCHED: Mutex<Option<(Installed, Note)>> = Mutex::new(None);
/// The program this process was started as, before any switch moved it.
static STARTED_AS: OnceLock<PathBuf> = OnceLock::new();

/// The version which waits to take the place of the running one, and the running one : none when none waits.
pub(super) fn waiting() -> Option<(String, String)> {
    STAGED.lock().as_ref().map(|staged| (staged.version.clone(), staged.from.clone()))
}

/// Keeps a version for the next start of this process.
///
/// # Errors
///
/// When another one waits already.
pub(super) fn stage(staged: Staged) -> Result<(), String> {
    let mut slot = STAGED.lock();
    if let Some(waiting) = slot.as_ref() {
        return Err(format!(
            "Version {} waits already to take the place of {} on this server : it does when the server starts again.",
            waiting.version, waiting.from
        ));
    }
    *slot = Some(staged);
    Ok(())
}

/// The program this process becomes when it starts again : the version a deployment staged, once its files are
/// switched ; else this program, as its installation starts it (`current/api_maker_be` of the installer's layout,
/// which a deployment run by systemd moved, the program of the folder). `None` when it can not be told.
#[must_use]
pub fn program_to_start() -> Option<PathBuf> {
    let staged = STAGED.lock().take();
    if let Some(staged) = staged {
        match switch(&staged) {
            Ok((program, note)) => {
                tracing::info!(
                    "[DEPLOY] 👉 Version {} takes the place of {} : {}",
                    note.version,
                    note.from,
                    program.display()
                );
                *SWITCHED.lock() = Some((staged.installed, note));
                return Some(program);
            }
            Err(error) => {
                tracing::error!(
                    "[DEPLOY] Version {} could not take the place of {} : {error}. {} starts again.",
                    staged.version,
                    staged.from,
                    staged.from
                );
            }
        }
    }
    let program = STARTED_AS.get().cloned().or_else(|| std::env::current_exe().ok())?;
    Some(super::installed_of(&program).map_or(program, |installed| installed.program()))
}

/// The program to start when the one [`program_to_start`] gave could not be started (`error`) : the version which
/// ran, its switch undone. `None` when no switch was made.
#[must_use]
pub fn exec_failed(error: &str) -> Option<PathBuf> {
    let (installed, note) = SWITCHED.lock().take()?;
    undone(&installed, note, &format!("its program could not be started : {error}"))
}

/// What a start does with the note of the last switch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum OnStart {
    /// Nothing : no switch waits on this start.
    Nothing,
    /// The note changed (written again), nothing else to do.
    Noted,
    /// The start is the one of the new version : it is watched.
    Watch,
    /// The switch is undone at once, for this reason.
    Undo(String),
}

/// What a start of `this_version` does with a note : the note as it is written again (when it changes) and what to do.
pub(super) fn on_start(mut note: Note, this_version: &str) -> (Note, OnStart) {
    match note.state {
        State::Serving => (note, OnStart::Nothing),
        State::Undone if note.said => (note, OnStart::Nothing),
        State::Undone => {
            tracing::warn!(
                "[DEPLOY] ⚠️ The deployment of version {} was undone : {}. Version {} runs again.",
                note.version,
                note.reason.as_deref().unwrap_or("it did not serve"),
                note.from
            );
            note.said = true;
            (note, OnStart::Noted)
        }
        State::Switching => {
            let reason = format!("the switch to {} was cut short", note.version);
            (note, OnStart::Undo(reason))
        }
        // Another version than the one switched to starts : the switch did not take (its files were put back by hand,
        // or the process ended before the link moved). Nothing is moved again.
        State::Switched if note.version != this_version => {
            let reason = format!("Version {this_version} started, not {}", note.version);
            tracing::warn!("[DEPLOY] ⚠️ The deployment of version {} did not take : {reason}.", note.version);
            note.state = State::Undone;
            note.reason = Some(reason);
            note.said = true;
            (note, OnStart::Noted)
        }
        State::Switched => {
            note.starts += 1;
            if note.starts > MOST_STARTS {
                let reason = format!("it started {MOST_STARTS} times without serving");
                return (note, OnStart::Undo(reason));
            }
            (note, OnStart::Watch)
        }
    }
}

/// Called first as the server starts. The start of a version a deployment just put in place is watched ([`serving`]
/// ends the watch) ; a switch which did not end, or a version which started too often without serving, is undone at
/// once : the program to start in the place of this process then, the version which ran before.
#[must_use]
pub fn at_start() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let _ = STARTED_AS.set(program.clone());
    let installed = super::installed_of(&program).ok()?;
    let note = read_note(&installed.work())?;
    let (note, then) = on_start(note, this_version());
    match then {
        OnStart::Nothing => None,
        OnStart::Noted => {
            log_unwritten(write_note(&installed.work(), &note));
            None
        }
        OnStart::Undo(reason) => undone(&installed, note, &reason),
        OnStart::Watch => {
            log_unwritten(write_note(&installed.work(), &note));
            tracing::info!(
                "[DEPLOY] Version {} starts in the place of {} (start {} of {MOST_STARTS}) : it goes back to {} unless it serves within {} minutes.",
                note.version,
                note.from,
                note.starts,
                note.from,
                WATCH.as_secs() / 60
            );
            *WATCHED.lock() = Some((installed, note));
            watch(WATCH);
            None
        }
    }
}

/// The program to start in the place of this process when its start failed (`error`) and it is a version a deployment
/// just put in place : the version which ran before, its switch undone.
#[must_use]
pub fn start_failed(error: &str) -> Option<PathBuf> {
    let (installed, note) = WATCHED.lock().take()?;
    undone(&installed, note, &format!("it did not start : {error}"))
}

/// Called once the server serves : the version a deployment put in place stays.
pub fn serving() {
    let Some((installed, mut note)) = WATCHED.lock().take() else { return };
    note.state = State::Serving;
    log_unwritten(write_note(&installed.work(), &note));
    tracing::info!("[DEPLOY] ✅ Version {} serves : it took the place of {}.", note.version, note.from);
}

/// Becomes `program`, with the arguments and the environment of this process : the error when it could not.
#[must_use]
pub fn become_program(program: &Path) -> std::io::Error {
    become_program_with(program, &[])
}

/// Becomes `program`, with the arguments and the environment of this process, and `more` in its environment (the
/// listening sockets it is given, `AM_LISTEN_FDS`) : the environment of this process itself is never changed. The error
/// when it could not.
#[cfg(unix)]
#[must_use]
pub fn become_program_with(program: &Path, more: &[(&str, &str)]) -> std::io::Error {
    use std::os::unix::process::CommandExt as _;
    let mut command = std::process::Command::new(program);
    command.args(std::env::args_os().skip(1));
    for (name, value) in more {
        command.env(name, value);
    }
    command.exec()
}

/// Becomes `program` : a process takes the place of another only on Unix.
#[cfg(not(unix))]
#[must_use]
pub fn become_program_with(program: &Path, _more: &[(&str, &str)]) -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        format!("{} can not take the place of this process here", program.display()),
    )
}

/// Undoes the switch when the new version did not serve in time : this process becomes the version which ran before.
fn watch(patience: Duration) {
    let watching = std::thread::Builder::new().name("am-deploy-watch".to_owned()).spawn(move || {
        std::thread::sleep(patience);
        let Some((installed, note)) = WATCHED.lock().take() else { return };
        let reason = format!("it did not serve within {} minutes", patience.as_secs() / 60);
        if let Some(program) = undone(&installed, note, &reason) {
            let error = become_program(&program);
            tracing::error!(%error, program = %program.display(), "the program could not be started again");
        }
        std::process::exit(1);
    });
    if let Err(error) = watching {
        tracing::warn!(%error, "[DEPLOY] the start of the new version can not be watched");
    }
}

/// Undoes a switch and writes its note : the program to start then, `None` when it could not be undone (the note then
/// says the switch is to be undone at the next start).
fn undone(installed: &Installed, mut note: Note, reason: &str) -> Option<PathBuf> {
    tracing::error!("[DEPLOY] Version {} goes back to {} : {reason}.", note.version, note.from);
    match undo(installed, &note) {
        Ok(()) => {
            note.state = State::Undone;
            note.reason = Some(reason.to_owned());
            note.said = false;
            log_unwritten(write_note(&installed.work(), &note));
            Some(installed.program())
        }
        Err(error) => {
            tracing::error!("[DEPLOY] The switch to {} could not be undone : {error}.", note.version);
            note.state = State::Switching;
            note.reason = Some(format!("{reason} ; it could not be undone : {error}"));
            log_unwritten(write_note(&installed.work(), &note));
            None
        }
    }
}

fn log_unwritten(written: Result<(), String>) {
    if let Err(error) = written {
        tracing::warn!("[DEPLOY] {error}");
    }
}

// ────────────────────────────── the files ──────────────────────────────

/// Switches the files of a staged version : the program to start, and the note of the switch.
///
/// # Errors
///
/// What could not be moved, everything moved put back.
pub(super) fn switch(staged: &Staged) -> Result<(PathBuf, Note), String> {
    match &staged.installed {
        Installed::Releases(layout) => {
            let work = staged.installed.work();
            let mut note = Note::new(&staged.version, &staged.from, State::Switched);
            note.previous = Some(layout.running.clone());
            write_note(&work, &note)?;
            if let Err(error) = super::switch_current(&layout.current, &staged.files) {
                note.state = State::Undone;
                note.reason = Some(error.clone());
                note.said = true;
                log_unwritten(write_note(&work, &note));
                return Err(error);
            }
            Ok((staged.installed.program(), note))
        }
        Installed::Folder(folder) => {
            switch_folder(folder, &staged.files, &staged.version, &staged.from, &staged.launchpad)
        }
    }
}

/// Puts the entries of `files` (the new version) in the place of those of `folder`, the replaced ones and those of the
/// running version the new one does not have into `.am-deploy/previous`. In a folder API Maker Launchpad installed, the
/// copies of the admin panel made for the new version then take the place of the ones its reverse proxies serve, and its
/// record says the new version.
fn switch_folder(
    folder: &Path,
    files: &Path,
    version: &str,
    from: &str,
    launchpad: &launchpad::Staged,
) -> Result<(PathBuf, Note), String> {
    let work = folder.join(WORK);
    let previous = work.join(PREVIOUS);
    // The way back of the switch before goes : this one takes its place.
    remove_entry(&previous)?;
    std::fs::create_dir_all(&previous)
        .map_err(|error| format!("{} could not be made : {error}", previous.display()))?;
    let before = read_note(&work);
    let mut names = names_in(files)?;
    let kept = kept_names(folder);
    names.retain(|name| !kept.contains(name));
    // The program last : until it moves, a start runs the version which ran.
    names.sort_by_key(|name| (name == PROGRAM, name.clone()));
    let mut note = Note::new(version, from, State::Switching);
    for name in &names {
        if is_there(&folder.join(name)) { note.replaced.push(name.clone()) } else { note.added.push(name.clone()) }
    }
    // What the running version has which the new one does not : the entries of a package, and those the switch before
    // put in place.
    let mut theirs: Vec<String> = OF_A_PACKAGE.iter().map(|name| (*name).to_owned()).collect();
    theirs.push(MANIFEST.to_owned());
    if let Some(before) = &before {
        theirs.extend(before.put_in_place().cloned());
    }
    theirs.sort();
    theirs.dedup();
    note.retired = theirs
        .into_iter()
        .filter(|name| !names.contains(name) && !kept.contains(name) && is_there(&folder.join(name)))
        .collect();
    write_note(&work, &note)?;
    let moved = (|| -> Result<(), String> {
        for name in &note.retired {
            moved(&folder.join(name), &previous.join(name))?;
        }
        for name in &names {
            if note.replaced.contains(name) {
                moved(&folder.join(name), &previous.join(name))?;
            }
            moved(&files.join(name), &folder.join(name))?;
        }
        Ok(())
    })();
    if let Err(error) = moved {
        // What was moved goes back.
        let back = undo_folder(folder, &note);
        note.state = if back.is_ok() { State::Undone } else { State::Switching };
        note.reason = Some(match back {
            Ok(()) => error.clone(),
            Err(not_back) => format!("{error} ; it could not be undone : {not_back}"),
        });
        note.said = true;
        log_unwritten(write_note(&work, &note));
        return Err(error);
    }
    // What Launchpad reads : the new version runs whatever could not be done of it.
    for said in launchpad::switched(folder, launchpad, version, from, &mut note) {
        tracing::warn!("[DEPLOY] {said}");
    }
    // The staging folder : empty, or the entries of the package which are never a package's.
    let _ = remove_entry(files);
    note.state = State::Switched;
    if let Err(error) = write_note(&work, &note) {
        let _ = undo_folder(folder, &note);
        return Err(error);
    }
    Ok((folder.join(PROGRAM), note))
}

/// Undoes a switch whose note says what it moved.
///
/// # Errors
///
/// What could not be moved back.
pub(super) fn undo(installed: &Installed, note: &Note) -> Result<(), String> {
    match installed {
        Installed::Releases(layout) => {
            let previous =
                note.previous.as_ref().ok_or("the note of the switch does not say which version ran before")?;
            super::switch_current(&layout.current, previous)
        }
        Installed::Folder(folder) => undo_folder(folder, note),
    }
}

fn undo_folder(folder: &Path, note: &Note) -> Result<(), String> {
    let previous = folder.join(WORK).join(PREVIOUS);
    let mut failed = Vec::new();
    // What the new version brought which the running one did not have (when the switch got to it).
    for name in &note.added {
        if let Err(error) = remove_entry(&folder.join(name)) {
            failed.push(error);
        }
    }
    // What the new version replaced, and what went with the running version : back from `previous` (when the switch
    // got to it).
    for name in note.replaced.iter().chain(&note.retired) {
        let kept = previous.join(name);
        if !is_there(&kept) {
            continue;
        }
        if let Err(error) = remove_entry(&folder.join(name)).and_then(|()| moved(&kept, &folder.join(name))) {
            failed.push(error);
        }
    }
    // What Launchpad reads : the admin panel its reverse proxies served, and its record (when the switch got to them).
    failed.extend(launchpad::undone(folder, note));
    if failed.is_empty() { Ok(()) } else { Err(failed.join(" ; ")) }
}

/// The names of the entries of a folder of the running version which no package replaces : [`KEPT`], and a
/// `package.json` which is not the manifest of a package (a file of settings of the person).
fn kept_names(folder: &Path) -> Vec<String> {
    let mut kept: Vec<String> = KEPT.iter().map(|name| (*name).to_owned()).collect();
    let manifest = folder.join(MANIFEST);
    if is_there(&manifest) && !is_manifest_of_a_package(&manifest) {
        kept.push(MANIFEST.to_owned());
    }
    kept
}

/// Whether a `package.json` is the one of a package of API Maker (its files have the program), not settings of the
/// person (an `am` block of settings).
pub(super) fn is_manifest_of_a_package(manifest: &Path) -> bool {
    let Ok(text) = std::fs::read(manifest) else { return false };
    let Ok(serde_json::Value::Object(manifest)) = serde_json::from_slice::<serde_json::Value>(&text) else {
        return false;
    };
    let lists_the_program = manifest
        .get("files")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|files| files.iter().any(|file| file.as_str() == Some(PROGRAM)));
    lists_the_program && !manifest.contains_key("am")
}

/// The names in a folder, in order.
fn names_in(folder: &Path) -> Result<Vec<String>, String> {
    let entries =
        std::fs::read_dir(folder).map_err(|error| format!("{} could not be read : {error}", folder.display()))?;
    let mut names: Vec<String> =
        entries.flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    Ok(names)
}

/// Whether there is an entry at a path : a file, a folder or a link (which may point at nothing).
fn is_there(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// An entry moved (renamed : on one file system, at once).
fn moved(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to)
        .map_err(|error| format!("{} could not be moved to {} : {error}", from.display(), to.display()))
}

/// Removes an entry, whatever it is : nothing when there is none.
fn remove_entry(path: &Path) -> Result<(), String> {
    let removed = match path.symlink_metadata() {
        Err(_) => return Ok(()),
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    };
    removed.map_err(|error| format!("{} could not be removed : {error}", path.display()))
}

/// The note of the last switch in a folder of the work of the deployments.
pub(super) fn read_note(work: &Path) -> Option<Note> {
    serde_json::from_slice(&std::fs::read(work.join(NOTE)).ok()?).ok()
}

/// Writes the note of a switch : whole or not at all (a new file renamed over the old one).
pub(super) fn write_note(work: &Path, note: &Note) -> Result<(), String> {
    let unwritten = |error: &dyn std::fmt::Display| format!("the note of the switch to {} : {error}", note.version);
    std::fs::create_dir_all(work).map_err(|error| unwritten(&error))?;
    let text = serde_json::to_vec_pretty(note).map_err(|error| unwritten(&error))?;
    let next = work.join(format!("{NOTE}.next"));
    std::fs::write(&next, text).map_err(|error| unwritten(&error))?;
    std::fs::rename(&next, work.join(NOTE)).map_err(|error| unwritten(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a file, its folders made.
    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    }

    fn text_of(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{} : {error}", path.display()))
    }

    /// A folder laid out by hand with a version of API Maker in it, the files of the person next to it.
    fn running_folder(root: &Path) -> PathBuf {
        let folder = root.join("projects/sava_api_maker_dev");
        put(&folder.join(PROGRAM), "program 4.0.0");
        put(&folder.join("VERSION"), "4.0.0\n");
        put(&folder.join("admin-panel/index.html"), "panel 4.0.0");
        put(&folder.join("admin-panel/old-only.js"), "old");
        put(&folder.join("libam_agent.so"), "a library 4.0.0 has, not 4.0.1");
        put(
            &folder.join(MANIFEST),
            r#"{"name":"@sava-info-systems/api-maker-linux-x64","version":"4.0.0","files":["api_maker_be"]}"#,
        );
        put(&folder.join(".env"), "am__port=38246");
        put(&folder.join("notes.txt"), "the notes of the person");
        put(&folder.join("uploads/a.png"), "an upload");
        put(&folder.join("node_modules/left-pad/index.js"), "a package of the code of the accounts");
        put(&folder.join("start.sh"), "a script of the person");
        folder
    }

    /// A new version unpacked where a deployment unpacks it : `.am-deploy/<version>.new`.
    fn staged_files(folder: &Path) -> PathBuf {
        let files = folder.join(WORK).join("4.0.1.new");
        put(&files.join(PROGRAM), "program 4.0.1");
        put(&files.join("VERSION"), "4.0.1\n");
        put(&files.join("admin-panel/index.html"), "panel 4.0.1");
        put(&files.join("am_tools"), "tools 4.0.1");
        put(
            &files.join(MANIFEST),
            r#"{"name":"@sava-info-systems/api-maker-linux-x64","version":"4.0.1","files":["api_maker_be"]}"#,
        );
        // What a package never replaces, whatever it holds.
        put(&files.join(".env"), "the settings of a package");
        files
    }

    /// What the person keeps in the folder : as it was.
    fn the_person_s_files_are_there(folder: &Path) {
        assert_eq!(text_of(&folder.join(".env")), "am__port=38246");
        assert_eq!(text_of(&folder.join("notes.txt")), "the notes of the person");
        assert_eq!(text_of(&folder.join("uploads/a.png")), "an upload");
        assert_eq!(text_of(&folder.join("node_modules/left-pad/index.js")), "a package of the code of the accounts");
        assert_eq!(text_of(&folder.join("start.sh")), "a script of the person");
    }

    #[test]
    fn a_folder_takes_the_new_version_and_keeps_the_files_of_the_person() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        let files = staged_files(&folder);
        let (program, note) =
            switch_folder(&folder, &files, "4.0.1", "4.0.0", &launchpad::Staged::default()).expect("switched");
        assert_eq!(program, folder.join(PROGRAM));
        assert_eq!(text_of(&folder.join(PROGRAM)), "program 4.0.1");
        assert_eq!(text_of(&folder.join("VERSION")), "4.0.1\n");
        assert_eq!(text_of(&folder.join("admin-panel/index.html")), "panel 4.0.1");
        assert!(!folder.join("admin-panel/old-only.js").exists(), "a folder of the package is replaced whole");
        assert_eq!(text_of(&folder.join("am_tools")), "tools 4.0.1");
        assert!(text_of(&folder.join(MANIFEST)).contains("4.0.1"));
        assert!(!folder.join("libam_agent.so").exists(), "what the new version does not have goes");
        the_person_s_files_are_there(&folder);
        // The way back : the running version whole.
        let previous = folder.join(WORK).join(PREVIOUS);
        assert_eq!(text_of(&previous.join(PROGRAM)), "program 4.0.0");
        assert_eq!(text_of(&previous.join("admin-panel/old-only.js")), "old");
        assert_eq!(text_of(&previous.join("libam_agent.so")), "a library 4.0.0 has, not 4.0.1");
        assert!(!files.exists(), "the staging folder goes");
        assert_eq!(note.state, State::Switched);
        assert_eq!(note.replaced, ["VERSION", "admin-panel", MANIFEST, PROGRAM]);
        assert_eq!(note.added, ["am_tools"]);
        assert_eq!(note.retired, ["libam_agent.so"]);
        assert_eq!(read_note(&folder.join(WORK)).as_ref(), Some(&note));

        // The new version does not start : everything goes back as it was.
        undo(&Installed::Folder(folder.clone()), &note).expect("undone");
        assert_eq!(text_of(&folder.join(PROGRAM)), "program 4.0.0");
        assert_eq!(text_of(&folder.join("VERSION")), "4.0.0\n");
        assert_eq!(text_of(&folder.join("admin-panel/old-only.js")), "old");
        assert_eq!(text_of(&folder.join("libam_agent.so")), "a library 4.0.0 has, not 4.0.1");
        assert!(text_of(&folder.join(MANIFEST)).contains("4.0.0"));
        assert!(!folder.join("am_tools").exists(), "what the new version brought goes");
        the_person_s_files_are_there(&folder);
    }

    #[test]
    fn the_next_switch_takes_away_what_the_one_before_put_in_place() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        let (_, note) = switch_folder(&folder, &staged_files(&folder), "4.0.1", "4.0.0", &launchpad::Staged::default())
            .expect("switched");
        assert_eq!(note.added, ["am_tools"]);
        // 4.0.2 has no am_tools : the entry 4.0.1 brought goes with 4.0.1, and the way back is 4.0.1.
        let files = folder.join(WORK).join("4.0.2.new");
        put(&files.join(PROGRAM), "program 4.0.2");
        put(&files.join("VERSION"), "4.0.2\n");
        let (_, note) =
            switch_folder(&folder, &files, "4.0.2", "4.0.1", &launchpad::Staged::default()).expect("switched again");
        assert_eq!(note.retired, ["admin-panel", "am_tools", MANIFEST]);
        assert!(!folder.join("am_tools").exists());
        let previous = folder.join(WORK).join(PREVIOUS);
        assert_eq!(text_of(&previous.join(PROGRAM)), "program 4.0.1");
        assert!(!previous.join("libam_agent.so").exists(), "the way back is the version before only");
        the_person_s_files_are_there(&folder);
    }

    #[test]
    fn a_switch_cut_short_is_undone() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        let files = staged_files(&folder);
        // As a switch leaves it when the process ends half way : the note first, then some of the entries moved.
        let mut note = Note::new("4.0.1", "4.0.0", State::Switching);
        note.replaced = vec!["VERSION".to_owned(), PROGRAM.to_owned()];
        note.added = vec!["am_tools".to_owned()];
        note.retired = vec!["libam_agent.so".to_owned()];
        write_note(&folder.join(WORK), &note).expect("noted");
        let previous = folder.join(WORK).join(PREVIOUS);
        std::fs::create_dir_all(&previous).expect("made");
        moved(&folder.join("libam_agent.so"), &previous.join("libam_agent.so")).expect("moved");
        moved(&folder.join("VERSION"), &previous.join("VERSION")).expect("moved");
        moved(&files.join("VERSION"), &folder.join("VERSION")).expect("moved");
        moved(&files.join("am_tools"), &folder.join("am_tools")).expect("moved");
        let (note, then) = on_start(read_note(&folder.join(WORK)).expect("a note"), "4.0.0");
        assert_eq!(then, OnStart::Undo("the switch to 4.0.1 was cut short".to_owned()));
        undo(&Installed::Folder(folder.clone()), &note).expect("undone");
        assert_eq!(text_of(&folder.join("VERSION")), "4.0.0\n");
        assert_eq!(text_of(&folder.join(PROGRAM)), "program 4.0.0", "never moved, never touched");
        assert_eq!(text_of(&folder.join("libam_agent.so")), "a library 4.0.0 has, not 4.0.1");
        assert!(!folder.join("am_tools").exists());
        the_person_s_files_are_there(&folder);
    }

    #[test]
    fn a_settings_file_of_the_person_is_never_a_package_s() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        // The settings of the person in `package.json` (an `am` block, as the Node.js edition had them).
        put(&folder.join(MANIFEST), r#"{"name":"my-api","version":"1.2.3","am":{"port":5000}}"#);
        assert!(!is_manifest_of_a_package(&folder.join(MANIFEST)));
        let files = staged_files(&folder);
        let (_, note) =
            switch_folder(&folder, &files, "4.0.1", "4.0.0", &launchpad::Staged::default()).expect("switched");
        assert_eq!(text_of(&folder.join(MANIFEST)), r#"{"name":"my-api","version":"1.2.3","am":{"port":5000}}"#);
        assert!(!note.replaced.contains(&MANIFEST.to_owned()) && !note.retired.contains(&MANIFEST.to_owned()));
        // Its own one stays out : the folder of the new version is gone with it.
        assert!(!files.exists());
        assert!(!is_manifest_of_a_package(&root.path().join("missing")));
        put(&root.path().join("npm.json"), r#"{"name":"x","files":["api_maker_be","VERSION"]}"#);
        assert!(is_manifest_of_a_package(&root.path().join("npm.json")));
    }

    #[cfg(unix)]
    #[test]
    fn a_switch_which_can_not_move_an_entry_puts_everything_back() {
        use std::os::unix::fs::PermissionsExt as _;

        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        let files = staged_files(&folder);
        // The entries of the new version can be read, not moved : the switch moves the entries of the running version
        // first (to `previous`), then fails on the first one of the new version.
        std::fs::set_permissions(&files, std::fs::Permissions::from_mode(0o555)).expect("read only");
        if std::fs::write(files.join("probe"), b"x").is_ok() {
            // The user root writes whatever the modes say : nothing can be refused this way.
            eprintln!("the modes of files are not enforced for this user : skipped");
            return;
        }
        let error =
            switch_folder(&folder, &files, "4.0.1", "4.0.0", &launchpad::Staged::default()).expect_err("refused");
        std::fs::set_permissions(&files, std::fs::Permissions::from_mode(0o755)).expect("writable again");
        assert!(error.contains("could not be moved"), "{error}");
        assert_eq!(text_of(&folder.join(PROGRAM)), "program 4.0.0");
        assert_eq!(text_of(&folder.join("VERSION")), "4.0.0\n");
        assert_eq!(text_of(&folder.join("libam_agent.so")), "a library 4.0.0 has, not 4.0.1");
        assert!(!folder.join("am_tools").exists());
        the_person_s_files_are_there(&folder);
        let note = read_note(&folder.join(WORK)).expect("a note");
        assert_eq!((note.state, note.said), (State::Undone, true));
        assert_eq!(note.reason.as_deref(), Some(error.as_str()));
    }

    #[test]
    fn the_start_of_a_new_version_is_watched() {
        let switched = Note::new("4.0.1", "4.0.0", State::Switched);
        // Its first start : watched.
        let (note, then) = on_start(switched.clone(), "4.0.1");
        assert_eq!((note.starts, then), (1, OnStart::Watch));
        // Starts which never served (the process was killed, a supervisor started it again) : back at the fourth.
        let (note, _) = on_start(note, "4.0.1");
        let (note, then) = on_start(note, "4.0.1");
        assert_eq!((note.starts, then), (3, OnStart::Watch));
        let (_, then) = on_start(note, "4.0.1");
        assert_eq!(then, OnStart::Undo("it started 3 times without serving".to_owned()));
        // Another version starts : the switch did not take, nothing moves.
        let (note, then) = on_start(switched.clone(), "4.0.0");
        assert_eq!(then, OnStart::Noted);
        assert_eq!((note.state, note.reason.as_deref()), (State::Undone, Some("Version 4.0.0 started, not 4.0.1")));
        // Served : nothing more to do.
        let mut serving = switched.clone();
        serving.state = State::Serving;
        assert_eq!(on_start(serving, "4.0.1").1, OnStart::Nothing);
        // Undone : the version which runs again says why, once.
        let mut undone = switched;
        undone.state = State::Undone;
        undone.reason = Some("it did not start : unable to serve the admin panel".to_owned());
        let (note, then) = on_start(undone, "4.0.0");
        assert_eq!((then, note.said), (OnStart::Noted, true));
        assert_eq!(on_start(note, "4.0.0").1, OnStart::Nothing);
    }

    #[cfg(unix)]
    #[test]
    fn the_layout_of_the_installer_moves_current_and_back() {
        let root = tempfile::tempdir().expect("a folder");
        // As the system names it (the temporary folders of macOS are behind a link).
        let app_root = std::fs::canonicalize(root.path()).expect("there").join("projects/api_maker");
        let running = app_root.join("releases/4.0.0");
        let next = app_root.join("releases/4.0.1");
        put(&running.join(PROGRAM), "program 4.0.0");
        put(&next.join(PROGRAM), "program 4.0.1");
        std::os::unix::fs::symlink(&running, app_root.join("current")).expect("linked");
        let installed = crate::self_update::installed_of(&running.join(PROGRAM)).expect("the installer's");
        let Installed::Releases(layout) = &installed else { panic!("the installer's layout : {installed:?}") };
        let staged = Staged {
            installed: installed.clone(),
            files: next,
            version: "4.0.1".to_owned(),
            from: "4.0.0".to_owned(),
            launchpad: launchpad::Staged::default(),
        };
        let (program, note) = switch(&staged).expect("switched");
        assert_eq!(program, app_root.join("current").join(PROGRAM));
        assert_eq!(text_of(&program), "program 4.0.1");
        assert_eq!(note.previous.as_deref(), Some(layout.running.as_path()));
        assert_eq!(read_note(&app_root.join(WORK)).expect("a note").state, State::Switched);
        undo(&installed, &note).expect("undone");
        assert_eq!(text_of(&program), "program 4.0.0");
    }

    /// A server API Maker Launchpad installed : its record and the copy of the admin panel its reverse proxy serves
    /// switch with the files of the version, and come back with them, the note read again as a start reads it.
    #[test]
    fn a_server_launchpad_installed_switches_its_admin_panel_and_its_record_with_its_files() {
        let root = tempfile::tempdir().expect("a folder");
        let folder = running_folder(root.path());
        put(
            &folder.join(".amcr-install.json"),
            r#"{"package":"@sava-info-systems/api-maker","version":"4.0.0","edition":"framework","runtime":"native","integrity":"sha512-old"}"#,
        );
        let copies = root.path().join("projects/sava_api_maker_dev_admin_panel");
        put(&copies.join("4.0.0_0123456789/index.html"), "<html>4.0.0</html>");
        put(
            &copies.join("4.0.0_0123456789/.amcr-admin-panel.json"),
            r#"{"version":"4.0.0","api":"https://api.shop.io"}"#,
        );
        put(&copies.join(".serving"), "4.0.0_0123456789\n");
        let files = staged_files(&folder);
        put(&files.join("admin-panel/main.js"), "BE:'____BE_HOST_PORT____',V:'____VERSION____'");
        let served = launchpad::served_panels(&folder);
        assert_eq!(served.len(), 1, "{served:?}");
        let prepared = launchpad::prepare_panel(&served[0], &files.join("admin-panel"), "4.0.1").expect("made");
        let staged = launchpad::Staged { integrity: Some("sha512-new".to_owned()), panels: vec![prepared] };

        let (_, note) = switch_folder(&folder, &files, "4.0.1", "4.0.0", &staged).expect("switched");
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "panel 4.0.1");
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/main.js")), "BE:'https://api.shop.io',V:'4.0.1'");
        assert!(text_of(&folder.join(".amcr-install.json")).contains(r#""version": "4.0.1""#));
        assert!(!note.replaced.contains(&".amcr-install.json".to_owned()), "the record is never a package's");
        // A start reads the note : what it says undoes the switch.
        let read = read_note(&folder.join(WORK)).expect("a note");
        assert_eq!(read, note);
        assert_eq!(read.panels.len(), 1);
        undo(&Installed::Folder(folder.clone()), &read).expect("undone");
        assert_eq!(text_of(&folder.join(PROGRAM)), "program 4.0.0");
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>4.0.0</html>");
        let record: serde_json::Value =
            serde_json::from_str(&text_of(&folder.join(".amcr-install.json"))).expect("a record");
        assert_eq!(
            (&record["version"], &record["integrity"]),
            (&serde_json::json!("4.0.0"), &serde_json::json!("sha512-old"))
        );
        assert!(record.get("installedBy").is_none());
        the_person_s_files_are_there(&folder);
    }

    #[test]
    fn a_note_is_written_whole() {
        let root = tempfile::tempdir().expect("a folder");
        let work = root.path().join(WORK);
        assert_eq!(read_note(&work), None);
        let mut note = Note::new("4.0.1", "4.0.0", State::Switched);
        note.reason = Some("why".to_owned());
        write_note(&work, &note).expect("written");
        assert_eq!(read_note(&work), Some(note));
        assert_eq!(names_in(&work).expect("read"), [NOTE], "no file of the writing is left");
        std::fs::write(work.join(NOTE), b"{ not a note").expect("written");
        assert_eq!(read_note(&work), None, "a note which can not be read is no note");
    }
}
