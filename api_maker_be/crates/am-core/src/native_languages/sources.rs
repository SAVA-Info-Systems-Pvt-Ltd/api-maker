//! The releases of the languages, read from their publishers as they are released : nothing names a version here.
//!
//! | Language | Where its releases are listed | Its checksums |
//! |---|---|---|
//! | Node.js | `nodejs.org/dist/index.json` | `SHASUMS256.txt` of each release |
//! | Bun | the releases of `oven-sh/bun` on GitHub | SHA-256 of each file, given by GitHub |
//! | Deno | the releases of `denoland/deno` on GitHub | SHA-256 of each file, given by GitHub |

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::catalog::{self, Arch, Os, Platform};
use super::version;

/// Where the publishers of the languages are reached : their official sites, which the tests replace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoints {
    /// `nodejs.org/dist` : `index.json`, and `SHASUMS256.txt` of each release.
    pub node_dist: String,
    /// The API of GitHub : the releases of Bun.
    pub github_api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self { node_dist: "https://nodejs.org/dist".to_owned(), github_api: "https://api.github.com".to_owned() }
    }
}

impl Endpoints {
    /// Every publisher below one address (`<base>/node`, `<base>/github`) : what the tests of a whole server serve.
    #[must_use]
    pub fn below(base: &str) -> Self {
        let base = base.trim_end_matches('/');
        Self { node_dist: format!("{base}/node"), github_api: format!("{base}/github") }
    }
}

/// How a file of a release is unpacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Format {
    /// A tar archive compressed with gzip.
    TarGz,
    /// A zip archive.
    Zip,
}

/// A file a release is made of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    /// Its name.
    pub name: String,
    /// Where it is downloaded from.
    pub url: String,
    /// How it is unpacked.
    pub format: Format,
    /// The SHA-256 its publisher gives, in hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// Its size in bytes, when its publisher says it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// The leading folders of its entries left out when it is unpacked.
    #[serde(default)]
    pub strip: usize,
}

impl Asset {
    /// Whether its publisher gives its checksum.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        self.sha256.is_some()
    }
}

/// A version of a language for a platform, as its publisher offers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    /// The language.
    pub id: String,
    /// Its version.
    pub version: String,
    /// Its line ([`version::line`]).
    pub line: String,
    /// When it was published (`2026-10-14`), when known.
    #[serde(default)]
    pub date: String,
    /// `LTS`, `current`, `maintenance`, `STS`…
    #[serde(default)]
    pub tags: Vec<String>,
    /// Its files.
    pub assets: Vec<Asset>,
    /// The build for the processors of x86-64 without AVX2 (Bun), downloaded in the place of the first file on such a
    /// machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<Asset>,
    /// Who publishes it.
    pub from: String,
    /// What to know of this build.
    #[serde(default)]
    pub note: String,
    /// The newest release of the line the sandboxes of API Maker run.
    #[serde(default)]
    pub recommended: bool,
    /// What is downloaded, in bytes.
    #[serde(default)]
    pub download_bytes: u64,
    /// What it takes on the disk once unpacked, in bytes.
    #[serde(default)]
    pub disk_bytes: u64,
    /// Whether the sizes are estimated : the files do not say their size.
    #[serde(default)]
    pub estimated: bool,
    /// What the files are checked with when the release is installed : `SHA-256`, empty for none. Node.js gives it in
    /// a file of its own, read at the install ([`resolve`]).
    #[serde(default)]
    pub checksum: String,
}

impl Release {
    /// What a person calls it : `Node.js 24.11.1`.
    #[must_use]
    pub fn label(&self) -> String {
        label(&self.id, &self.version)
    }

    /// Whether every file of it has a checksum of its publisher.
    #[must_use]
    pub fn is_checked(&self) -> bool {
        !self.assets.is_empty() && self.assets.iter().all(Asset::is_checked)
    }
}

/// What a person calls a version of a language : `Node.js 24.11.1`.
#[must_use]
pub fn label(id: &str, version: &str) -> String {
    let name = catalog::get(id).map_or(id, |language| language.name);
    if version.is_empty() { name.to_owned() } else { format!("{name} {version}") }
}

/// What a build takes on the disk for a byte downloaded, measured on the builds of October 2026.
fn unpack_ratio(id: &str) -> f64 {
    match id {
        "bun" => 2.3,
        "deno" => 2.4,
        _ => 3.6,
    }
}

/// What a build of a language takes to download (October 2026), until its files say their own size.
fn typical_download(id: &str) -> u64 {
    let mib: u64 = match id {
        "bun" => 31,
        "deno" => 40,
        _ => 52,
    };
    mib << 20
}

/// Fills the sizes of a release from the sizes of its files.
fn estimate(release: &mut Release) {
    let known = !release.assets.is_empty() && release.assets.iter().all(|asset| asset.size.is_some());
    let total: u64 = release.assets.iter().filter_map(|asset| asset.size).sum();
    release.estimated = !known;
    release.download_bytes = if known { total } else { typical_download(&release.id) };
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "sizes")]
    let disk = (release.download_bytes as f64 * unpack_ratio(&release.id)).round() as u64;
    release.disk_bytes = disk;
}

/// The newest first, and of each line its newest `per_line` releases (all of them for 0).
fn newest(id: &str, mut list: Vec<Release>, per_line: usize) -> Vec<Release> {
    for release in &mut list {
        if release.line.is_empty() {
            release.line = version::line(id, &release.version);
        }
    }
    list.sort_by(|a, b| version::compare(&b.version, &a.version));
    list.dedup_by(|a, b| a.version == b.version);
    if per_line == 0 {
        return list;
    }
    let mut counted: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    list.retain(|release| {
        let count = counted.entry(release.line.clone()).or_default();
        *count += 1;
        *count <= per_line
    });
    list
}

/// Marks the newest release of the line the sandboxes run (or the newest release) as the one recommended.
fn recommend(id: &str, list: &mut [Release]) {
    let line = catalog::get(id).map_or("", |language| language.recommended);
    let at =
        list.iter().position(|release| version::in_line(&release.version, line)).or((!list.is_empty()).then_some(0));
    if let Some(at) = at {
        list[at].recommended = true;
    }
}

/// The releases of a language for a platform, the newest first, with what they take.
///
/// # Errors
///
/// A publisher which could not be reached, or whose answer could not be read : said in words.
pub async fn releases(endpoints: &Endpoints, id: &str, platform: Platform) -> Result<Vec<Release>, String> {
    let Some(language) = catalog::get(id) else { return Err(format!("'{id}' is no language of the native code.")) };
    let mut list = match id {
        "bun" => bun(endpoints, platform).await?,
        "deno" => deno(endpoints, platform).await?,
        _ => node(endpoints, platform).await?,
    };
    list.retain(|release| {
        version::is_valid(&release.version)
            && !version::is_prerelease(&release.version)
            && version::at_least(&release.version, language.oldest)
    });
    for release in &mut list {
        release.id = id.to_owned();
        estimate(release);
        release.checksum = checksum_of(release).to_owned();
    }
    recommend(id, &mut list);
    Ok(list)
}

/// What the files of a release are checked with at its install : the checksums of the list, or the ones Node.js gives
/// in a file of their own ([`resolve`] : `SHASUMS256.txt`).
fn checksum_of(release: &Release) -> &'static str {
    if release.id == "node" || (!release.assets.is_empty() && release.assets.iter().all(Asset::is_checked)) {
        "SHA-256"
    } else {
        ""
    }
}

/// Completes a release of a list for its install : the checksums Node.js gives in another file than the list.
///
/// # Errors
///
/// That file could not be read, or does not name the files of the release.
pub async fn resolve(endpoints: &Endpoints, mut release: Release) -> Result<Release, String> {
    if release.id == "node" {
        let sums = text(&format!("{}/v{}/SHASUMS256.txt", endpoints.node_dist, release.version)).await?;
        let label = release.label();
        for asset in &mut release.assets {
            let Some(sum) = sha_of_sums(&sums, &asset.name) else {
                return Err(format!("{} is not in the checksums of {label}", asset.name));
            };
            asset.sha256 = Some(sum);
        }
    }
    Ok(release)
}

// ───────────────────────────── reading the publishers ─────────────────────────────

/// How long a publisher is waited for.
const PATIENCE: Duration = Duration::from_secs(45);
/// The longest list read.
const MOST: usize = 64 << 20;

/// The headers of a request to a publisher : who asks, and the token of GitHub when the server has one
/// (`GITHUB_TOKEN` : without it GitHub answers 60 requests an hour from one address, which the lists kept for hours
/// keep far from).
fn headers_for(url: &str) -> Vec<(String, String)> {
    let mut headers = vec![("user-agent".to_owned(), "API-Maker".to_owned())];
    if url.contains("api.github.com") || url.contains("/github/") {
        headers.push(("accept".to_owned(), "application/vnd.github+json".to_owned()));
        if let Ok(token) = std::env::var("GITHUB_TOKEN")
            && !token.trim().is_empty()
        {
            headers.push(("authorization".to_owned(), format!("Bearer {}", token.trim())));
        }
    }
    headers
}

/// The text a publisher answers at an address.
///
/// # Errors
///
/// It could not be reached, or did not answer 200 : said in words.
pub async fn text(url: &str) -> Result<String, String> {
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: headers_for(url),
        body: Vec::new(),
    };
    let answered = crate::fetch::request(asked, PATIENCE, MOST)
        .await
        .map_err(|error| format!("{url} could not be read : {error}"))?;
    if answered.status != 200 {
        return Err(format!("{url} answered {} {}", answered.status, answered.status_text).trim().to_owned());
    }
    String::from_utf8(answered.body).map_err(|_| format!("{url} answered what is no text"))
}

/// The JSON a publisher answers at an address.
async fn json(url: &str) -> Result<Value, String> {
    let text = text(url).await?;
    serde_json::from_str(&text).map_err(|error| format!("{url} answered what is no JSON : {error}"))
}

fn string_at<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The day of a time as GitHub and the others write it : `2026-10-14` of `2026-10-14T09:12:00Z`.
fn day_of(time: &str) -> String {
    time.get(..10).unwrap_or_default().to_owned()
}

/// The SHA-256 of a file in lines of `<sha256>  <file>`.
fn sha_of_sums(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let (sum, name) = (words.next()?, words.next()?);
        (name.trim_start_matches('*') == file && is_hex(sum, 64)).then(|| sum.to_ascii_lowercase())
    })
}

// ───────────────────────────── Node.js ─────────────────────────────

/// The key of the build of a platform in `index.json`, the name of its archive and its format.
fn node_build(platform: Platform, version: &str) -> (String, String, Format) {
    let arch = platform.arch_name();
    match platform.os {
        Os::Mac => (format!("osx-{arch}-tar"), format!("node-v{version}-darwin-{arch}.tar.gz"), Format::TarGz),
        Os::Windows => (format!("win-{arch}-zip"), format!("node-v{version}-win-{arch}.zip"), Format::Zip),
        Os::Linux => (format!("linux-{arch}"), format!("node-v{version}-linux-{arch}.tar.gz"), Format::TarGz),
    }
}

async fn node(endpoints: &Endpoints, platform: Platform) -> Result<Vec<Release>, String> {
    let index = json(&format!("{}/index.json", endpoints.node_dist)).await?;
    let mut list = Vec::new();
    for entry in index.as_array().into_iter().flatten() {
        let version = string_at(entry, "version").trim_start_matches('v').to_owned();
        let (key, file, format) = node_build(platform, &version);
        let has = entry
            .get("files")
            .and_then(Value::as_array)
            .is_some_and(|files| files.iter().any(|f| f.as_str() == Some(&key)));
        if !has {
            continue;
        }
        let lts = entry.get("lts").and_then(Value::as_str).filter(|name| !name.is_empty());
        list.push(Release {
            id: "node".to_owned(),
            line: String::new(),
            date: string_at(entry, "date").to_owned(),
            tags: vec![if lts.is_some() { "LTS" } else { "current" }.to_owned()],
            assets: vec![Asset {
                url: format!("{}/v{version}/{file}", endpoints.node_dist),
                name: file,
                format,
                sha256: None,
                size: None,
                strip: 1,
            }],
            baseline: None,
            from: "nodejs.org".to_owned(),
            note: lts.map(|name| format!("Long term support ({name})")).unwrap_or_default(),
            recommended: false,
            download_bytes: 0,
            disk_bytes: 0,
            estimated: false,
            checksum: String::new(),
            version,
        });
    }
    Ok(newest("node", list, 4))
}

// ───────────────────────────── Bun ─────────────────────────────

/// The newest releases of a repository of GitHub, which are neither drafts nor pre-releases.
async fn github_releases(endpoints: &Endpoints, repository: &str, count: usize) -> Result<Vec<Value>, String> {
    let list = json(&format!("{}/repos/{repository}/releases?per_page={count}", endpoints.github_api)).await?;
    Ok(list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|release| {
            !release.get("draft").and_then(Value::as_bool).unwrap_or(false)
                && !release.get("prerelease").and_then(Value::as_bool).unwrap_or(false)
        })
        .cloned()
        .collect())
}

/// A file of a release of GitHub as an asset : its SHA-256 is the digest GitHub gives (`sha256:<hex>`).
fn github_asset(asset: &Value, format: Format, strip: usize) -> Asset {
    let digest = string_at(asset, "digest");
    let sha256 = digest.strip_prefix("sha256:").filter(|hex| is_hex(hex, 64)).map(str::to_ascii_lowercase);
    Asset {
        name: string_at(asset, "name").to_owned(),
        url: string_at(asset, "browser_download_url").to_owned(),
        format,
        sha256,
        size: asset.get("size").and_then(Value::as_u64),
        strip,
    }
}

/// Whether this processor of x86-64 runs the instructions the build of Bun is made with (AVX2) : else its baseline
/// build is the one.
#[must_use]
pub fn runs_avx2() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("avx2")
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        true
    }
}

async fn bun(endpoints: &Endpoints, platform: Platform) -> Result<Vec<Release>, String> {
    let arch = if platform.arch == Arch::Arm64 { "aarch64" } else { "x64" };
    let name = format!("bun-{}-{arch}", platform.os_name());
    let (wanted, baseline) = (format!("{name}.zip"), format!("{name}-baseline.zip"));
    let mut list = Vec::new();
    for release in github_releases(endpoints, "oven-sh/bun", 30).await? {
        let version = string_at(&release, "tag_name").trim_start_matches("bun-v").to_owned();
        let assets = release.get("assets").and_then(Value::as_array).cloned().unwrap_or_default();
        let found = |named: &str| assets.iter().find(|asset| string_at(asset, "name") == named);
        let Some(asset) = found(&wanted).map(|asset| github_asset(asset, Format::Zip, 1)) else { continue };
        list.push(Release {
            id: "bun".to_owned(),
            version,
            line: String::new(),
            date: day_of(string_at(&release, "published_at")),
            tags: Vec::new(),
            assets: vec![asset],
            baseline: (platform.arch == Arch::X64)
                .then(|| found(&baseline).map(|asset| github_asset(asset, Format::Zip, 1)))
                .flatten(),
            from: "github.com/oven-sh/bun".to_owned(),
            note: String::new(),
            recommended: false,
            download_bytes: 0,
            disk_bytes: 0,
            estimated: false,
            checksum: String::new(),
        });
    }
    list.retain(Release::is_checked);
    Ok(newest("bun", list, 3))
}

async fn deno(endpoints: &Endpoints, platform: Platform) -> Result<Vec<Release>, String> {
    let arch = if platform.arch == Arch::Arm64 { "aarch64" } else { "x86_64" };
    let system = match platform.os {
        Os::Mac => "apple-darwin",
        Os::Linux => "unknown-linux-gnu",
        Os::Windows => "pc-windows-msvc",
    };
    let wanted = format!("deno-{arch}-{system}.zip");
    let mut list = Vec::new();
    for release in github_releases(endpoints, "denoland/deno", 40).await? {
        let version = string_at(&release, "tag_name").trim_start_matches('v').to_owned();
        let assets = release.get("assets").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(asset) = assets.iter().find(|asset| string_at(asset, "name") == wanted) else { continue };
        list.push(Release {
            id: "deno".to_owned(),
            version,
            line: String::new(),
            date: day_of(string_at(&release, "published_at")),
            tags: Vec::new(),
            // The archive holds the program alone, in no folder.
            assets: vec![github_asset(asset, Format::Zip, 0)],
            baseline: None,
            from: "github.com/denoland/deno".to_owned(),
            note: String::new(),
            recommended: false,
            download_bytes: 0,
            disk_bytes: 0,
            estimated: false,
            checksum: String::new(),
        });
    }
    list.retain(Release::is_checked);
    Ok(newest("deno", list, 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checksum_is_found_in_the_list_of_its_release() {
        let sums = format!(
            "{}  node-v24.11.1-darwin-arm64.tar.gz\n{} *node-v24.11.1-win-x64.zip\nbad line\n",
            "a".repeat(64),
            "B".repeat(64)
        );
        assert_eq!(sha_of_sums(&sums, "node-v24.11.1-darwin-arm64.tar.gz"), Some("a".repeat(64)));
        assert_eq!(sha_of_sums(&sums, "node-v24.11.1-win-x64.zip"), Some("b".repeat(64)));
        assert_eq!(sha_of_sums(&sums, "node-v24.11.1-linux-x64.tar.gz"), None);
    }

    #[test]
    fn the_newest_releases_of_each_line_are_kept_and_one_is_recommended() {
        let release = |version: &str| Release {
            id: "node".to_owned(),
            version: version.to_owned(),
            line: String::new(),
            date: String::new(),
            tags: Vec::new(),
            assets: Vec::new(),
            baseline: None,
            from: String::new(),
            note: String::new(),
            recommended: false,
            download_bytes: 0,
            disk_bytes: 0,
            estimated: false,
            checksum: String::new(),
        };
        let list = ["22.1.0", "24.1.0", "24.11.1", "22.21.0", "24.10.0", "26.0.1", "24.9.0"].map(release).to_vec();
        let mut kept = newest("node", list, 2);
        let versions: Vec<&str> = kept.iter().map(|release| release.version.as_str()).collect();
        assert_eq!(versions, ["26.0.1", "24.11.1", "24.10.0", "22.21.0", "22.1.0"]);
        recommend("node", &mut kept);
        let recommended: Vec<&str> =
            kept.iter().filter(|release| release.recommended).map(|release| release.version.as_str()).collect();
        assert_eq!(recommended, ["24.11.1"], "the newest of the line the sandboxes run");
        let mut bun = vec![
            Release { id: "bun".to_owned(), ..release("1.3.1") },
            Release { id: "bun".to_owned(), ..release("1.2.9") },
        ];
        recommend("bun", &mut bun);
        assert!(bun[0].recommended && !bun[1].recommended, "the newest one, when no line is the sandboxes'");
    }

    #[test]
    fn the_sizes_of_a_release_are_its_files_or_an_estimate() {
        let asset = |size: Option<u64>| Asset {
            name: String::new(),
            url: String::new(),
            format: Format::TarGz,
            sha256: None,
            size,
            strip: 1,
        };
        let mut known = Release {
            id: "node".to_owned(),
            version: "24.11.1".to_owned(),
            line: String::new(),
            date: String::new(),
            tags: Vec::new(),
            assets: vec![asset(Some(70 << 20))],
            baseline: None,
            from: String::new(),
            note: String::new(),
            recommended: false,
            download_bytes: 0,
            disk_bytes: 0,
            estimated: false,
            checksum: String::new(),
        };
        estimate(&mut known);
        assert_eq!((known.download_bytes, known.estimated), (70 << 20, false));
        assert_eq!(known.disk_bytes, 252 << 20);
        let mut unknown = Release { assets: vec![asset(None)], ..known };
        estimate(&mut unknown);
        assert!(unknown.estimated);
        assert_eq!(unknown.download_bytes, 52 << 20);
    }
}
