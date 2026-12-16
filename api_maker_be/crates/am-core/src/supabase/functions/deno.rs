//! The Deno the Edge Functions run in, and where it comes from : the one `AM_DENO_PATH` names, the `deno` of the machine
//! when it is as new as the one the engine is tested with, else that one, downloaded once for this machine from Deno's
//! own releases and checked against the SHA-256 written here. A project without Edge Functions needs none.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;

use futures_util::FutureExt as _;
use futures_util::future::{BoxFuture, Shared};
use serde_json::{Value, json};

use crate::native_languages::catalog::{Arch, Os, Platform};
use crate::native_languages::sources::{Asset, Format};
use crate::native_languages::{store, unpack, version};

/// The version the engine is tested with, and the one it downloads.
pub const VERSION: &str = "2.9.9";
/// The variable which names a Deno of one's own (a server without Internet, a version of one's choice) : of the process,
/// or of a `.env` file of the project.
pub const VARIABLE: &str = "AM_DENO_PATH";
/// How long Deno may take to say its version.
const SAID_WITHIN: Duration = Duration::from_secs(20);
/// How the folder a download is made in begins.
const MAKING: &str = ".making-";
/// When such a folder belongs to nobody any more : the engine which made it ended on the way.
const LEFT: Duration = Duration::from_secs(2 * 60 * 60);

/// The file of a release for a platform : its name, its size, its SHA-256. `None` : Deno publishes none.
fn release(platform: Platform) -> Option<Asset> {
    let (target, size, sha256) = match (platform.os, platform.arch) {
        (Os::Mac, Arch::Arm64) => (
            "aarch64-apple-darwin",
            Some(39_730_351),
            "09a92f9c78ae8f6215631156dd5585f038aa81f9e20d185d6f8a7dcfe925e17f",
        ),
        (Os::Mac, Arch::X64) => {
            ("x86_64-apple-darwin", None, "a9b39ef1fb1839eb3a5c37573f3967ce43be4ea0cc0592cacec7a924b2f9e6cb")
        }
        (Os::Linux, Arch::Arm64) => {
            ("aarch64-unknown-linux-gnu", None, "038787cef2029b4c8260abfea17bbfd7b7af2d62e023d4d629d0006848c36df1")
        }
        (Os::Linux, Arch::X64) => {
            ("x86_64-unknown-linux-gnu", None, "96d071a7efe3104f3aab665ea4cfd7be8268a9b0e1ecdb4648b0108da91dd909")
        }
        (Os::Windows, Arch::Arm64) => {
            ("aarch64-pc-windows-msvc", None, "ff26a561821d20dde72a982a69d5db2dfc70cec75abdfdf620666f4f076d9d41")
        }
        (Os::Windows, Arch::X64) => {
            ("x86_64-pc-windows-msvc", None, "efdeb5d780faba02b4af2dddaaae6b360c188f97f0e43774df56e0240b7aeade")
        }
    };
    Some(Asset {
        name: format!("deno-{target}.zip"),
        url: format!("https://github.com/denoland/deno/releases/download/v{VERSION}/deno-{target}.zip"),
        format: Format::Zip,
        sha256: Some(sha256.to_owned()),
        size,
        strip: 0,
    })
}

/// Where a Deno was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The one `AM_DENO_PATH` names.
    Named(PathBuf),
    /// The one of the machine.
    OfMachine(PathBuf),
    /// The engine's own.
    Own(PathBuf),
    /// None yet : the engine's own is downloaded when a function needs it, to this folder.
    Missing(PathBuf),
}

impl Found {
    /// Its program, when there is one.
    #[must_use]
    pub fn program(&self) -> Option<&Path> {
        match self {
            Self::Named(program) | Self::OfMachine(program) | Self::Own(program) => Some(program),
            Self::Missing(_) => None,
        }
    }

    /// What the panel and `doctor` say of it.
    #[must_use]
    pub fn describe(&self) -> Value {
        let from = match self {
            Self::Named(_) => VARIABLE,
            Self::OfMachine(_) => "this machine",
            Self::Own(_) => "API Maker",
            Self::Missing(_) => "",
        };
        json!({
            "version": VERSION,
            "program": self.program().map(|program| program.display().to_string()),
            "from": from,
            "missing": self.program().is_none(),
        })
    }
}

/// The folder of the caches of this person, for every project ; the project's own `.run` where the process has no home
/// (a service).
fn caches(project: &Path) -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let found = if cfg!(target_os = "macos") {
        var("HOME").map(|home| home.join("Library").join("Caches"))
    } else if cfg!(windows) {
        var("LOCALAPPDATA")
    } else {
        var("XDG_CACHE_HOME").or_else(|| var("HOME").map(|home| home.join(".cache")))
    };
    found.map_or_else(|| project.join(".run"), |caches| caches.join("api_maker"))
}

/// The folder of the engine's own Deno.
fn own_folder(project: &Path) -> PathBuf {
    caches(project).join("deno").join(VERSION)
}

/// The name of its program here.
const fn exe() -> &'static str {
    if cfg!(windows) { "deno.exe" } else { "deno" }
}

/// The version a Deno says (`deno 2.9.9 (stable, …)`).
async fn version_of(program: &Path) -> Result<String, String> {
    let mut command = tokio::process::Command::new(program);
    command.arg("--version").stdin(std::process::Stdio::null()).env("DENO_NO_UPDATE_CHECK", "1").kill_on_drop(true);
    let output = tokio::time::timeout(SAID_WITHIN, command.output())
        .await
        .map_err(|_| "it does not say its version".to_owned())?
        .map_err(|error| error.to_string())?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    said.lines()
        .next()
        .and_then(|line| line.strip_prefix("deno "))
        .and_then(|rest| rest.split_whitespace().next())
        .map(str::to_owned)
        .ok_or_else(|| format!("it is no Deno : {}{}", said.trim(), String::from_utf8_lossy(&output.stderr).trim()))
}

/// Whether the engine runs the functions in a Deno of this version which is not its own : one of the same line, not older
/// than the one it is tested with.
fn is_taken(found: &str) -> bool {
    version::at_least(found, VERSION) && found.split('.').next() == VERSION.split('.').next()
}

/// The `deno` of the machine, when the engine takes it.
async fn of_machine() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let program = std::env::split_paths(&path).map(|folder| folder.join(exe())).find(|file| file.is_file())?;
    is_taken(&version_of(&program).await.ok()?).then_some(program)
}

/// The Deno a person names for a project ([`VARIABLE`]).
fn named(project: &Path) -> Option<PathBuf> {
    let mut environment = crate::supabase::environment_of(project);
    environment.remove(VARIABLE).filter(|named| !named.is_empty()).map(PathBuf::from)
}

/// Where the Deno of a project is now ; nothing is downloaded.
///
/// # Errors
///
/// `AM_DENO_PATH` names what is no Deno.
pub async fn find(project: &Path) -> Result<Found, String> {
    if let Some(named) = named(project) {
        return match version_of(&named).await {
            Ok(_) => Ok(Found::Named(named)),
            Err(why) => Err(format!("{VARIABLE} names {} : {why}", named.display())),
        };
    }
    let folder = own_folder(project);
    let own = folder.join(exe());
    if own.is_file() {
        return Ok(Found::Own(own));
    }
    Ok(of_machine().await.map_or(Found::Missing(folder), Found::OfMachine))
}

/// The program of the Deno of a project, downloaded when there is none.
///
/// # Errors
///
/// Why there is none, and what to do about it.
pub async fn program(project: &Path) -> Result<PathBuf, String> {
    match find(project).await? {
        Found::Named(program) | Found::OfMachine(program) | Found::Own(program) => Ok(program),
        Found::Missing(folder) => once(folder, |folder| async move { install(&folder).await }).await.map_err(|why| {
            format!(
                "Deno runs the Edge Functions, and could not be downloaded : {why}. Download Deno {VERSION} from \
                 https://github.com/denoland/deno/releases and set {VARIABLE} to its program."
            )
        }),
    }
}

/// A download which is on its way, for everybody who waits for it.
type Coming = Shared<BoxFuture<'static, Result<PathBuf, String>>>;
/// The downloads of this process, by the folder they go to.
static COMING: LazyLock<parking_lot::Mutex<HashMap<PathBuf, Coming>>> = LazyLock::new(parking_lot::Mutex::default);

/// Takes a download off the list when it ends, however it ends.
struct Ends(PathBuf);

impl Drop for Ends {
    fn drop(&mut self) {
        COMING.lock().remove(&self.0);
    }
}

/// Makes what belongs into a folder once at a time : the engine as it starts and every function which is called
/// meanwhile wait for the same download. It goes on when the one who asked first does not wait any more (the caller
/// of a function went away). One which failed is tried again by the next who asks.
async fn once<F>(folder: PathBuf, make: impl FnOnce(PathBuf) -> F) -> Result<PathBuf, String>
where
    F: Future<Output = Result<PathBuf, String>> + Send + 'static,
{
    let coming = {
        let mut all = COMING.lock();
        match all.get(&folder) {
            Some(coming) => coming.clone(),
            None => {
                let (making, ends) = (make(folder.clone()), Ends(folder.clone()));
                let task = tokio::spawn(async move {
                    let _ends = ends;
                    making.await
                });
                let coming = async move { task.await.unwrap_or_else(|error| Err(error.to_string())) }.boxed().shared();
                all.insert(folder, coming.clone());
                coming
            }
        }
    };
    coming.await
}

/// Removes what engines left which ended while they downloaded : the folders older than `age`.
fn clear_left(parent: &Path, age: Duration) {
    let Ok(entries) = std::fs::read_dir(parent) else { return };
    for entry in entries.filter_map(Result::ok) {
        let modified = entry.metadata().and_then(|metadata| metadata.modified()).ok();
        let is_old = modified.and_then(|at| at.elapsed().ok()).is_some_and(|since| since >= age);
        if is_old && entry.file_name().to_string_lossy().starts_with(MAKING) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Downloads the engine's own Deno into a folder. Two engines which do it at once do not disturb each other : each makes
/// a folder of its own, and the first one to be done puts it in its place.
async fn install(folder: &Path) -> Result<PathBuf, String> {
    let program = folder.join(exe());
    let asset = Platform::this().and_then(release).ok_or("Deno has no build for this machine")?;
    let parent = folder.parent().ok_or("it has no folder")?;
    clear_left(parent, LEFT);
    let making = parent.join(format!("{MAKING}{}", uuid::Uuid::new_v4().simple()));
    let said = |error: std::io::Error| format!("{} : {error}", making.display());
    std::fs::create_dir_all(&making).map_err(said)?;
    tracing::info!("functions : Deno {VERSION} is downloaded, once for this machine, to {}", folder.display());
    let made = async {
        let archive = making.join(&asset.name);
        store::download(&asset, &archive, &|_, _| {}).await?;
        let (from, to) = (archive.clone(), making.clone());
        tokio::task::spawn_blocking(move || unpack::zip(&from, &to, 0)).await.map_err(|error| error.to_string())??;
        std::fs::remove_file(&archive).map_err(said)?;
        let version = version_of(&making.join(exe())).await?;
        if version != VERSION {
            return Err(format!("it says that it is {version}"));
        }
        if !program.is_file() && !moved_in_place(&making, folder, MOVE_TRIES).await {
            return Err(format!("{} could not be written", folder.display()));
        }
        Ok(program)
    }
    .await;
    let _ = std::fs::remove_dir_all(&making);
    made
}

/// How many times a finished download is moved in place, 200 ms apart.
const MOVE_TRIES: u32 = 50;

/// Puts a finished download in its place, or finds it there (another engine was first). On Windows the program which just
/// said its version, and the scanner of viruses which looks at a new program, hold its folder a moment : the move is tried
/// again, `tries` times at most.
async fn moved_in_place(making: &Path, folder: &Path, tries: u32) -> bool {
    for tried in 1..=tries {
        if std::fs::rename(making, folder).is_ok() || folder.join(exe()).is_file() {
            return true;
        }
        if tried < tries {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_finished_download_is_moved_in_place_or_found_there() {
        let parent = tempfile::tempdir().unwrap();
        let (making, folder) = (parent.path().join(".making-1"), parent.path().join("2.9.9"));
        std::fs::create_dir_all(&making).unwrap();
        std::fs::write(making.join(exe()), "deno").unwrap();
        assert!(moved_in_place(&making, &folder, 2).await);
        assert!(folder.join(exe()).is_file() && !making.exists());
        // Another engine put it there first : nothing to move, it is there.
        assert!(moved_in_place(&parent.path().join(".making-2"), &folder, 2).await);
        // Nothing to move and nothing there : refused once the tries are spent.
        assert!(!moved_in_place(&parent.path().join(".making-3"), &parent.path().join("other"), 2).await);
    }

    #[test]
    fn every_platform_of_the_engine_has_a_deno() {
        for name in ["darwin-arm64", "darwin-x64", "linux-arm64", "linux-x64", "windows-arm64", "windows-x64"] {
            let asset = Platform::parse(name).and_then(release).unwrap_or_else(|| panic!("{name}"));
            assert!(asset.url.starts_with("https://github.com/denoland/deno/releases/download/v2."), "{}", asset.url);
            assert!(asset.url.ends_with(&asset.name));
            assert_eq!(asset.sha256.map(|sum| sum.len()), Some(64), "{name}");
        }
    }

    #[test]
    fn a_deno_of_the_machine_is_taken_when_it_is_new_enough() {
        assert!(is_taken(VERSION));
        assert!(is_taken("2.10.0"));
        assert!(!is_taken("2.9.8"), "not tested with");
        assert!(!is_taken("2.1.4"));
        assert!(!is_taken("3.0.0"), "another line");
        assert!(!is_taken("1.46.3"));
    }

    #[test]
    fn a_deno_is_named_in_a_file_of_the_project_too() {
        let app = tempfile::tempdir().unwrap();
        let project = app.path().join("api_maker");
        std::fs::create_dir_all(&project).unwrap();
        let of_process = std::env::var_os(VARIABLE).filter(|named| !named.is_empty()).map(PathBuf::from);
        assert_eq!(named(&project), of_process);
        std::fs::write(app.path().join(".env"), format!("{VARIABLE}=/opt/deno/deno\n")).unwrap();
        assert_eq!(named(&project), of_process.or_else(|| Some(PathBuf::from("/opt/deno/deno"))), "the process wins");
    }

    #[tokio::test]
    async fn everybody_who_waits_for_a_deno_waits_for_one_download() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        let folder = tempfile::tempdir().unwrap().path().join("deno");
        let made = Arc::new(AtomicUsize::new(0));
        let asked = || {
            let made = Arc::clone(&made);
            once(folder.clone(), |folder| async move {
                tokio::time::sleep(Duration::from_millis(80)).await;
                made.fetch_add(1, Ordering::SeqCst);
                Ok(folder.join("program"))
            })
        };
        // The first one who asks goes away : the download goes on, and the others get it.
        assert!(tokio::time::timeout(Duration::from_millis(10), asked()).await.is_err(), "it takes longer");
        let found = futures_util::future::join_all((0..5).map(|_| asked())).await;
        assert!(found.iter().all(|found| found.as_deref() == Ok(folder.join("program").as_path())), "{found:?}");
        assert_eq!(made.load(Ordering::SeqCst), 1, "one download for all");
        assert!(!COMING.lock().contains_key(&folder), "nothing is kept of it");
        // One which failed is tried again.
        let failed = once(folder.clone(), |_| async { Err("no Internet".to_owned()) }).await;
        assert_eq!(failed, Err("no Internet".to_owned()));
        assert!(asked().await.is_ok());
        assert_eq!(made.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn what_an_engine_left_on_the_way_is_removed_once_it_is_old() {
        let folder = tempfile::tempdir().unwrap();
        for name in [".making-1", "2.9.9"] {
            std::fs::create_dir_all(folder.path().join(name)).unwrap();
            std::fs::write(folder.path().join(name).join("file"), "x").unwrap();
        }
        clear_left(folder.path(), LEFT);
        assert!(folder.path().join(".making-1").is_dir(), "another engine may be at it");
        clear_left(folder.path(), Duration::ZERO);
        assert!(!folder.path().join(".making-1").exists());
        assert!(folder.path().join("2.9.9").join("file").is_file(), "a Deno which is there stays");
        clear_left(&folder.path().join("missing"), Duration::ZERO);
    }

    #[tokio::test]
    async fn what_is_no_deno_is_said() {
        let folder = tempfile::tempdir().unwrap();
        let missing = version_of(&folder.path().join("deno")).await;
        assert!(missing.is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let other = folder.path().join("other");
            std::fs::write(&other, "#!/bin/sh\necho node v22\n").unwrap();
            std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(version_of(&other).await, Err("it is no Deno : node v22".to_owned()));
        }
    }
}
