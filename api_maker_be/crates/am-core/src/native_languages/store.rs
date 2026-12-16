//! The builds of the languages installed on this server : `<root>/<language>/<version>-<platform>`, each with the record
//! of what it is (`.am-language.json`), below the folder of the native languages ([`super::FOLDER`]).
//!
//! A build is downloaded from its publisher, checked against the checksum its publisher gives, unpacked into a folder
//! of its own which only becomes the folder of the build once it is whole and its program said its version : a
//! folder without its record was never finished, and is no build. Nothing is installed anywhere else : neither the
//! system, nor its PATH, nor another build changes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::Digest as _;

use super::catalog::{self, Platform};
use super::sources::{Asset, Format, Release};
use super::{unpack, version};

/// The file a build keeps in its folder : what it is, where it comes from.
pub const RECORD: &str = ".am-language.json";
/// The folder of what is being downloaded, in the root.
const DOWNLOADS: &str = ".downloads";
/// How long a file of a build may take to download.
const DOWNLOAD_PATIENCE: Duration = Duration::from_secs(60 * 60);
/// The largest file of a build : the SDK of .NET is the largest one, a few hundred megabytes.
const LARGEST: u64 = 8 << 30;
/// How long the program of a build may take to say its version.
const CHECK_PATIENCE: Duration = Duration::from_secs(120);

/// A build of a language installed on this server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    /// The language.
    pub id: String,
    /// Its version.
    pub version: String,
    /// The platform it is built for (`linux-x64`).
    pub platform: String,
    /// Who published it.
    pub from: String,
    /// What was downloaded.
    #[serde(default)]
    pub urls: Vec<String>,
    /// Whether every file was checked against a checksum of its publisher.
    #[serde(default)]
    pub checked: bool,
    /// The build for processors of x86-64 without AVX2 (Bun).
    #[serde(default)]
    pub baseline: bool,
    /// What it takes on the disk.
    #[serde(default)]
    pub bytes: u64,
    /// When it was installed, in milliseconds since 1970.
    #[serde(default)]
    pub installed_at: i64,
    /// What its program said of its version.
    #[serde(default)]
    pub said: String,
    /// Its folder (not kept in the record : the folder of the root moves with it).
    #[serde(skip)]
    pub home: PathBuf,
}

impl Installed {
    /// What a person calls it : `Node.js 24.11.1`.
    #[must_use]
    pub fn label(&self) -> String {
        super::sources::label(&self.id, &self.version)
    }
}

/// Where an install stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// `download`, `unpack`, `check`.
    pub stage: String,
    /// The bytes downloaded.
    pub done: u64,
    /// The bytes there are to download : 0 when not known.
    pub total: u64,
}

/// What an install reports, as it goes.
pub type Report = Arc<dyn Fn(Progress) + Send + Sync>;

/// The builds of the languages installed on this server.
#[derive(Debug)]
pub struct Store {
    root: PathBuf,
    /// One install or removal of a build at a time.
    locks: parking_lot::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
}

impl Store {
    /// The builds below `root`.
    #[must_use]
    pub fn new(root: PathBuf) -> Self {
        Self { root, locks: parking_lot::Mutex::default() }
    }

    /// The folder of every build.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of a build.
    #[must_use]
    pub fn folder_of(&self, id: &str, version: &str, platform: Platform) -> PathBuf {
        self.root.join(id).join(format!("{version}-{platform}"))
    }

    fn lock_of(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        Arc::clone(self.locks.lock().entry(key.to_owned()).or_default())
    }

    /// A build, when it is installed whole : its record, and its program.
    #[must_use]
    pub fn get(&self, id: &str, version: &str, platform: Platform) -> Option<Installed> {
        read_build(&self.folder_of(id, version, platform), platform)
            .filter(|build| build.id == id && build.version == version)
    }

    /// Every build installed for a platform, in the order of the catalog, the newest first.
    #[must_use]
    pub fn list(&self, platform: Platform) -> Vec<Installed> {
        let mut found = Vec::new();
        for language in catalog::LANGUAGES {
            let Ok(entries) = std::fs::read_dir(self.root.join(language.id)) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') || !name.ends_with(&format!("-{platform}")) {
                    continue;
                }
                if let Some(build) = read_build(&entry.path(), platform).filter(|build| build.id == language.id) {
                    found.push(build);
                }
            }
        }
        let place = |id: &str| catalog::LANGUAGES.iter().position(|language| language.id == id).unwrap_or(usize::MAX);
        found.sort_by(|a, b| place(&a.id).cmp(&place(&b.id)).then_with(|| version::compare(&b.version, &a.version)));
        found
    }

    /// Removes what an install or a removal left half done (a process which stopped in the middle) : folders named
    /// `.…unpacking-…` and `.…removing-…`, and what was being downloaded a day ago.
    pub fn tidy(&self) {
        let Ok(languages) = std::fs::read_dir(&self.root) else { return };
        for language in languages.flatten() {
            let name = language.file_name().to_string_lossy().into_owned();
            if name == DOWNLOADS {
                let old = language
                    .metadata()
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|at| at.elapsed().unwrap_or_default() > Duration::from_secs(24 * 60 * 60));
                if old {
                    let _ = std::fs::remove_dir_all(language.path());
                }
                continue;
            }
            let Ok(entries) = std::fs::read_dir(language.path()) else { continue };
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.') && (name.contains(".unpacking-") || name.contains(".removing-")) {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
    }

    /// Installs a release for a platform, unless it is installed already : downloaded, checked, unpacked, its program
    /// run once to say its version (on this machine's platform), then moved to its folder.
    ///
    /// # Errors
    ///
    /// What failed, in the words of a person : a download, a checksum, an archive, a program which does not run.
    pub async fn install(&self, release: &Release, platform: Platform, report: Report) -> Result<Installed, String> {
        let key = format!("{}@{}", release.id, release.version);
        let lock = self.lock_of(&key);
        let _turn = lock.lock().await;
        if let Some(build) = self.get(&release.id, &release.version, platform) {
            return Ok(build);
        }
        let label = release.label();
        let mut assets = release.assets.clone();
        let mut baseline = false;
        if let Some(other) = release.baseline.clone().filter(|_| !super::sources::runs_avx2()) {
            assets[0] = other;
            baseline = true;
        }
        if assets.is_empty() {
            return Err(format!("{label} has nothing to download for {platform}"));
        }
        // The downloads, one after the other : the progress is over all of them.
        let downloads = self.root.join(DOWNLOADS).join(format!("{}-{}-{platform}", release.id, release.version));
        tokio::fs::create_dir_all(&downloads)
            .await
            .map_err(|error| format!("{} could not be made : {error}", downloads.display()))?;
        let known: u64 = assets.iter().filter_map(|asset| asset.size).sum();
        let all_known = assets.iter().all(|asset| asset.size.is_some());
        let mut before = 0_u64;
        let mut files = Vec::with_capacity(assets.len());
        for asset in &assets {
            let file = downloads.join(safe_name(&asset.name));
            let report = Arc::clone(&report);
            let base = before;
            let on = move |done: u64, total: u64| {
                let total = if all_known { known } else { base + total };
                report(Progress { stage: "download".to_owned(), done: base + done, total });
            };
            let bytes = download(asset, &file, &on)
                .await
                .map_err(|error| format!("{label} could not be downloaded : {error}"))?;
            before += bytes;
            files.push(file);
        }
        report(Progress { stage: "unpack".to_owned(), done: before, total: before });
        let folder = self.folder_of(&release.id, &release.version, platform);
        let parent = folder.parent().map_or_else(|| self.root.clone(), Path::to_path_buf);
        let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let unpacking = parent.join(format!(".{name}.unpacking-{}", uuid::Uuid::new_v4().simple()));
        let unpacked = {
            let (assets, files, unpacking) = (assets.clone(), files.clone(), unpacking.clone());
            tokio::task::spawn_blocking(move || unpack_all(&assets, &files, &unpacking))
                .await
                .map_err(|error| error.to_string())
                .and_then(|done| done)
        };
        let ready = match unpacked {
            Ok(()) => self.finish(release, platform, &unpacking, &assets, baseline, &report).await,
            Err(error) => Err(format!("{label} could not be unpacked : {error}")),
        };
        let build = match ready {
            Ok(build) => build,
            Err(error) => {
                let _ = tokio::fs::remove_dir_all(&unpacking).await;
                return Err(error);
            }
        };
        // The folder of the build is whole at once : a folder of the same name left by a build which went is set aside.
        if tokio::fs::symlink_metadata(&folder).await.is_ok() {
            let aside = parent.join(format!(".{name}.removing-{}", uuid::Uuid::new_v4().simple()));
            let _ = tokio::fs::rename(&folder, &aside).await;
            let _ = tokio::fs::remove_dir_all(&aside).await;
        }
        if let Err(error) = tokio::fs::rename(&unpacking, &folder).await {
            let _ = tokio::fs::remove_dir_all(&unpacking).await;
            return Err(format!("{} could not be made : {error}", folder.display()));
        }
        let _ = tokio::fs::remove_dir_all(&downloads).await;
        Ok(Installed { home: folder, ..build })
    }

    /// What follows the unpacking of a release in `unpacking` : what the build needs besides its archives, its
    /// program run once, its record written.
    async fn finish(
        &self,
        release: &Release,
        platform: Platform,
        unpacking: &Path,
        assets: &[Asset],
        baseline: bool,
        report: &Report,
    ) -> Result<Installed, String> {
        let label = release.label();
        let layout = catalog::layout(&release.id, platform);
        if !unpacking.join(&layout.exe).is_file() {
            return Err(format!(
                "the archive of {label} has no {} : it is not a build of {}",
                layout.exe,
                catalog::get(&release.id).map_or(release.id.as_str(), |language| language.name)
            ));
        }
        let mut said = String::new();
        if Platform::this() == Some(platform) {
            report(Progress { stage: "check".to_owned(), done: 0, total: 0 });
            said = check(&release.id, &release.version, platform, unpacking)
                .await
                .map_err(|error| format!("{label} : {error}"))?;
        }
        let bytes = {
            let unpacking = unpacking.to_path_buf();
            tokio::task::spawn_blocking(move || size_of(&unpacking)).await.unwrap_or(0)
        };
        let build = Installed {
            id: release.id.clone(),
            version: release.version.clone(),
            platform: platform.to_string(),
            from: release.from.clone(),
            urls: assets.iter().map(|asset| asset.url.clone()).collect(),
            checked: assets.iter().all(Asset::is_checked),
            baseline,
            bytes,
            installed_at: crate::instance::now_millis(),
            said,
            home: PathBuf::new(),
        };
        let record = serde_json::to_vec_pretty(&build).map_err(|error| error.to_string())?;
        tokio::fs::write(unpacking.join(RECORD), record)
            .await
            .map_err(|error| format!("{} could not be written : {error}", unpacking.join(RECORD).display()))?;
        Ok(build)
    }

    /// Removes a build : its folder is set aside at once (it is no build any more), then removed. Gives whether
    /// there was one.
    ///
    /// # Errors
    ///
    /// The folder could not be set aside.
    pub async fn remove(&self, id: &str, version: &str, platform: Platform) -> Result<bool, String> {
        let lock = self.lock_of(&format!("{id}@{version}"));
        let _turn = lock.lock().await;
        let folder = self.folder_of(id, version, platform);
        if tokio::fs::symlink_metadata(&folder).await.is_err() {
            return Ok(false);
        }
        let name = folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let aside = folder.with_file_name(format!(".{name}.removing-{}", uuid::Uuid::new_v4().simple()));
        tokio::fs::rename(&folder, &aside)
            .await
            .map_err(|error| format!("{} could not be removed : {error}", folder.display()))?;
        let removed = tokio::fs::remove_dir_all(&aside).await;
        if let Err(error) = removed {
            tracing::warn!(folder = %aside.display(), %error, "what is left of a removed language is removed later");
        }
        // The folder of the language goes too once it has no build left.
        if let Some(parent) = folder.parent() {
            let _ = tokio::fs::remove_dir(parent).await;
        }
        Ok(true)
    }
}

/// A build in a folder : its record, when its program is there.
fn read_build(folder: &Path, platform: Platform) -> Option<Installed> {
    let text = std::fs::read(folder.join(RECORD)).ok()?;
    let mut build: Installed = serde_json::from_slice(&text).ok()?;
    if build.platform != platform.to_string() {
        return None;
    }
    let layout = catalog::layout(&build.id, platform);
    if !folder.join(&layout.exe).is_file() {
        return None;
    }
    build.home = folder.to_path_buf();
    Some(build)
}

/// A name of a file which is a name and nothing else.
fn safe_name(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = name
        .chars()
        .map(|letter| if letter.is_ascii_alphanumeric() || "._+-".contains(letter) { letter } else { '_' })
        .collect();
    if cleaned.is_empty() || cleaned.starts_with('.') { format!("file{cleaned}") } else { cleaned }
}

/// The size of what a folder holds, its links not followed.
fn size_of(folder: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(folder) else { return 0 };
    entries
        .flatten()
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => size_of(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|meta| meta.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

/// Unpacks the files of a release into a folder.
fn unpack_all(assets: &[Asset], files: &[PathBuf], into: &Path) -> Result<(), String> {
    std::fs::create_dir_all(into).map_err(|error| format!("{} could not be made : {error}", into.display()))?;
    for (asset, file) in assets.iter().zip(files) {
        match asset.format {
            Format::Zip => unpack::zip(file, into, asset.strip)?,
            Format::TarGz => unpack::tar_gz(file, into, asset.strip)?,
        }
    }
    Ok(())
}

/// Runs the program of a build unpacked in `folder`, which has to say the numbers of its version. Gives the first line
/// it said.
async fn check(id: &str, version: &str, platform: Platform, folder: &Path) -> Result<String, String> {
    let layout = catalog::layout(id, platform);
    let program = folder.join(&layout.exe);
    let mut command = tokio::process::Command::new(&program);
    command.arg("--version").stdin(std::process::Stdio::null()).kill_on_drop(true);
    let mut paths: Vec<PathBuf> =
        layout.bins.iter().map(|bin| if bin.is_empty() { folder.to_path_buf() } else { folder.join(bin) }).collect();
    if let Some(before) = std::env::var_os("PATH") {
        paths.extend(std::env::split_paths(&before));
    }
    if let Ok(joined) = std::env::join_paths(paths) {
        command.env("PATH", joined);
    }
    let output = match tokio::time::timeout(CHECK_PATIENCE, command.output()).await {
        Err(_) => return Err(format!("its program did not say its version within {} s", CHECK_PATIENCE.as_secs())),
        Ok(Err(error)) => return Err(format!("its program does not run on this server : {error}")),
        Ok(Ok(output)) => output,
    };
    let mut said = String::from_utf8_lossy(&output.stdout).into_owned();
    said.push('\n');
    said.push_str(&String::from_utf8_lossy(&output.stderr));
    let first = said.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned();
    if !output.status.success() {
        return Err(format!("its program does not run on this server : {}", said.trim()));
    }
    if !said.contains(&version::said(version)) {
        return Err(format!("its program says '{first}' : it is not the version which was downloaded"));
    }
    Ok(first)
}

// ───────────────────────────── downloads ─────────────────────────────

/// Downloads a file of a release, unless it was downloaded and checked already, following the redirections of its
/// publisher (nodejs.org, GitHub), and checks it against the checksum its publisher gives. `report` is told the bytes
/// downloaded so far and the bytes there are (0 when not known). Gives the size of the file.
///
/// # Errors
///
/// The publisher could not be reached, did not answer the file, or the file is not the one it published.
pub async fn download(asset: &Asset, file: &Path, report: &(dyn Fn(u64, u64) + Send + Sync)) -> Result<u64, String> {
    if asset.is_checked() && verify(asset, file).await.is_ok() {
        let bytes = tokio::fs::metadata(file).await.map(|meta| meta.len()).unwrap_or(0);
        report(bytes, bytes);
        return Ok(bytes);
    }
    let total = match asset.size {
        Some(size) => size,
        None => length_of(&asset.url).await.unwrap_or(0),
    };
    report(0, total);
    let mut url = asset.url.clone();
    let mut saved = None;
    for _ in 0..10 {
        let asked = crate::fetch::Asked {
            method: "GET".to_owned(),
            url: url.clone(),
            headers: vec![("user-agent".to_owned(), "API-Maker".to_owned())],
            body: Vec::new(),
        };
        // How far the download is : the file grows as the answer arrives.
        let mut fetched = std::pin::pin!(crate::fetch::once_into(asked, DOWNLOAD_PATIENCE, 1 << 20, file, LARGEST));
        let fetched = loop {
            tokio::select! {
                done = &mut fetched => break done,
                () = tokio::time::sleep(Duration::from_millis(400)) => {
                    if let Ok(meta) = tokio::fs::metadata(file).await {
                        report(meta.len(), total);
                    }
                }
            }
        };
        let (answered, bytes) = fetched.map_err(|error| format!("{url} : {error}"))?;
        if let Some(bytes) = bytes {
            saved = Some(bytes);
            break;
        }
        let location = answered.headers.iter().find(|(name, _)| name == "location").map(|(_, value)| value.clone());
        match location {
            Some(location) if (300..400).contains(&answered.status) => url = resolved(&url, &location),
            _ => return Err(format!("{url} answered {} {}", answered.status, answered.status_text).trim().to_owned()),
        }
    }
    let Some(bytes) = saved else { return Err(format!("{} : too many redirections", asset.url)) };
    report(bytes, total.max(bytes));
    if let Err(error) = verify(asset, file).await {
        let _ = tokio::fs::remove_file(file).await;
        return Err(error);
    }
    Ok(bytes)
}

/// How long the file at an address is, as its answer to `HEAD` says (`content-length`).
async fn length_of(url: &str) -> Option<u64> {
    let asked = crate::fetch::Asked {
        method: "HEAD".to_owned(),
        url: url.to_owned(),
        headers: vec![("user-agent".to_owned(), "API-Maker".to_owned())],
        body: Vec::new(),
    };
    let answered = crate::fetch::request(asked, Duration::from_secs(20), 1 << 20).await.ok()?;
    if answered.status != 200 {
        return None;
    }
    answered.headers.iter().find(|(name, _)| name == "content-length").and_then(|(_, value)| value.trim().parse().ok())
}

/// Where a `location` leads from an address : itself when it is absolute, on the same server else.
fn resolved(from: &str, location: &str) -> String {
    if location.starts_with("http://") || location.starts_with("https://") {
        return location.to_owned();
    }
    let Some((scheme, rest)) = from.split_once("://") else { return location.to_owned() };
    let authority = rest.split('/').next().unwrap_or(rest);
    if location.starts_with('/') {
        return format!("{scheme}://{authority}{location}");
    }
    let folder = from.rsplit_once('/').map_or(from, |(folder, _)| folder);
    format!("{folder}/{location}")
}

/// Checks a file against the checksum its publisher gives : nothing to check when it gives none.
///
/// # Errors
///
/// The file is not the one its publisher published : its checksum is another one.
pub async fn verify(asset: &Asset, file: &Path) -> Result<(), String> {
    let Some(expected) = asset.sha256.as_ref().map(|sum| sum.to_ascii_lowercase()) else { return Ok(()) };
    let path = file.to_path_buf();
    let actual = tokio::task::spawn_blocking(move || sha256_of(&path))
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| format!("{} could not be read : {error}", file.display()))?;
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "{} is not the file its publisher published : its SHA-256 is {actual}, the publisher says {expected}",
            asset.name
        ))
    }
}

/// The SHA-256 of a file, in hex.
fn sha256_of(file: &Path) -> std::io::Result<String> {
    use std::io::Read as _;
    let mut reader = std::io::BufReader::with_capacity(1 << 20, std::fs::File::open(file)?);
    let mut buffer = vec![0_u8; 1 << 20];
    let mut hasher = sha2::Sha256::new();
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}
