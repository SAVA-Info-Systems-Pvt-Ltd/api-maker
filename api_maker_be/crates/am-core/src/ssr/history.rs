//! The history of the files of a website in git : one file, a folder, or the whole website (`src/ssr/<name>/<path>`),
//! every commit of the branch of the account which changed it, newest first, with what the website has now ; and a
//! version put back.
//!
//! It answers what the history of an item answers (`crate::git::history`, `IGitFileHistory` of the panel) : the same
//! dialog shows both. The files are keyed by their paths in the website (`pages/index.tsx`) ; `website.yaml` is one
//! of them for the whole website. A file which is no text (an image, a font) reads as a few lines which say what it
//! is : its size, its hash and, for an image, its format and its pixels. The change a compression made reads in a
//! diff : `640 × 480` → `320 × 240`, `82.1 KB` → `19.4 KB`.
//!
//! What is written into the repository for the editors (`am-ssr.d.ts`, a `tsconfig.json` the website has not) is no
//! file of the website, here as in a pull.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_git::{Kind, Oid, Repo};
use am_value::js::value::{is_truthy, to_text, trim};

use super::git::{FOLDER, TS_CONFIG, TYPES, WEBSITE_YAML};
use super::store;
use crate::app::App;
use crate::error::Thrown;
use crate::git::history::{
    Contents, MAX_FILE_SIZE, MAX_TOTAL_CONTENT, SUBMODULE_MODE, commits_of_folder, contents_document, depth_of,
    object_at, same_contents, size_of,
};
use crate::git::kinds::SRC;

/// Where a file, a folder or a whole website is in the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    /// `src/ssr/<name>` : the paths of the files are read from there.
    folder: String,
    /// The path in the website (`pages/blog`), empty for the whole website.
    path: String,
}

impl Target {
    fn of(name: &str, path: &str) -> Self {
        Self { folder: format!("{SRC}/{FOLDER}/{name}"), path: path.trim_matches('/').to_owned() }
    }

    /// Its path in the repository.
    fn in_repository(&self) -> String {
        if self.path.is_empty() { self.folder.clone() } else { format!("{}/{}", self.folder, self.path) }
    }

    /// Whether a file of the website is the target or below it.
    fn holds(&self, path: &str) -> bool {
        self.path.is_empty() || path == self.path || path.starts_with(&format!("{}/", self.path))
    }

    fn is_website(&self) -> bool {
        self.path.is_empty()
    }
}

/// Whether a file of a folder of a website in the repository was written for the editors, not by the website.
fn generated(path: &str, bytes: &[u8]) -> bool {
    path == TYPES || (path == TS_CONFIG && String::from_utf8_lossy(bytes) == super::git::ts_config())
}

/// A size as people read it.
fn size_text(bytes: usize) -> String {
    #[expect(clippy::cast_precision_loss, reason = "the size of a file")]
    let size = bytes as f64;
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if size < 1024.0 * 1024.0 {
        return format!("{:.1} KB", size / 1024.0);
    }
    format!("{:.2} MB", size / 1024.0 / 1024.0)
}

/// What a file reads as in the history : its text, or what it is when it is no text.
fn shown(path: &str, bytes: &[u8]) -> String {
    if store::is_text(path)
        && let Ok(text) = std::str::from_utf8(bytes)
    {
        if bytes.len() > MAX_FILE_SIZE {
            return format!("// This file is {}, which is too large to show here.", size_text(bytes.len()));
        }
        return text.to_owned();
    }
    let what = match am_images::info(bytes) {
        Ok(image) => format!(
            "{} image, {} × {} pixels{}{}",
            image.format.name(),
            image.width,
            image.height,
            if image.has_alpha { ", with transparency" } else { "" },
            if image.animated { ", animated" } else { "" }
        ),
        Err(_) => match am_images::Format::of(bytes) {
            am_images::Format::Unknown => "A file which is no text".to_owned(),
            format => format!("{} image", format.name()),
        },
    };
    let hash = am_crypto::hash::sha256_hex(bytes);
    format!(
        "{what}\nSize    : {} ({} bytes)\nSHA-256 : {}\n\nIt is no text : what changed in it shows in the lines above.\n",
        size_text(bytes.len()),
        bytes.len(),
        hash.get(..16).unwrap_or(&hash)
    )
}

/// The files of a tree, by their paths in the website, the folders walked into as deep as files are kept.
fn files_of_tree(repo: &Repo, tree: &Oid, prefix: &str, depth: usize, out: &mut BTreeMap<String, Vec<u8>>) {
    let Ok(entries) = repo.tree(tree) else { return };
    for entry in entries {
        let path = if prefix.is_empty() { entry.name.clone() } else { format!("{prefix}/{}", entry.name) };
        if entry.is_tree() {
            if depth < am_git::MOST_FOLDERS {
                files_of_tree(repo, &entry.oid, &path, depth + 1, out);
            }
        } else if entry.mode != SUBMODULE_MODE
            && let Ok(blob) = repo.blob(&entry.oid)
        {
            out.insert(path, blob.to_vec());
        }
    }
}

/// The files of the target in a commit, by their paths in the website : `None` when the commit has no target.
/// `website.yaml` is one of them for the whole website ; what is written for the editors is none.
fn files_in_commit(repo: &Repo, oid: &str, target: &Target) -> Option<BTreeMap<String, Vec<u8>>> {
    let found = object_at(repo, oid, &target.in_repository())?;
    let object = repo.object(&found)?;
    let mut files = BTreeMap::new();
    match object.kind {
        Kind::Blob => {
            files.insert(target.path.clone(), object.data.clone());
        }
        Kind::Tree => files_of_tree(repo, &found, &target.path, 0, &mut files),
        Kind::Commit | Kind::Tag => return None,
    }
    files.retain(|path, bytes| !generated(path, bytes) && (target.is_website() || path != WEBSITE_YAML));
    Some(files)
}

/// The files of the target as the website has them now.
async fn files_now(app: &App, website: &Document, target: &Target) -> Result<BTreeMap<String, Vec<u8>>, Thrown> {
    let id = website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))?;
    let found = store::files_of(app, id, Some(doc! { "path": 1, "content": 1, "encoding": 1 })).await?;
    let mut files: BTreeMap<String, Vec<u8>> = found
        .iter()
        .filter_map(|file| {
            let path = file.get_str("path").ok()?;
            target.holds(path).then(|| (path.to_owned(), store::content_of(file)))
        })
        .collect();
    if target.is_website() {
        files.insert(WEBSITE_YAML.to_owned(), super::git::yaml_of(website).into_bytes());
    }
    Ok(files)
}

/// The files as the history shows them.
fn shown_all(files: &BTreeMap<String, Vec<u8>>) -> Contents {
    files.iter().map(|(path, bytes)| (path.clone(), shown(path, bytes))).collect()
}

/// The tabs of the dialog : `website.yaml` first, then the files by their paths, labelled by their paths below the
/// target.
fn tabs(target: &Target, paths: impl Iterator<Item = String>) -> Vec<Bson> {
    let mut all: Vec<String> = paths.collect();
    all.sort_by(|a, b| (a != WEBSITE_YAML).cmp(&(b != WEBSITE_YAML)).then_with(|| a.cmp(b)));
    all.dedup();
    all.into_iter()
        .map(|path| {
            let label = if target.path.is_empty() || path == target.path {
                path.rsplit('/').next().unwrap_or(&path).to_owned()
            } else {
                path.strip_prefix(&format!("{}/", target.path)).unwrap_or(&path).to_owned()
            };
            let label = if target.is_website() { path.clone() } else { label };
            Bson::Document(doc! {
                "path": path.as_str(),
                "label": label,
                "monacoLanguage": super::routes::language_of(&path),
                "isRow": false,
            })
        })
        .collect()
}

/// The account as the database has it now, with its repository and its branch.
async fn account_of(app: &App, website: &Document) -> Result<Document, Thrown> {
    let id = website.get_object_id("user").map_err(|_| Thrown::exception("A website without an account."))?;
    let users = app.meta.database().collection::<Document>(crate::app::collection::USERS);
    let found = users.find_one(doc! { "_id": id }).await.map_err(crate::engine::mongo::exception)?;
    found.ok_or_else(|| Thrown::bad_request("The account of the website is not there."))
}

/// Why a path can not have a history : none for a file or a folder of the website, or the website itself.
fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() { None } else { store::path_problem(path) }
}

/// Every version of a file, a folder or the whole website (`path` empty) in git, newest first, with what the website
/// has now.
///
/// # Errors
///
/// A path which is no path, what the clone or MongoDB throws.
pub async fn history(app: &Arc<App>, website: &Document, path: &str, depth: &Bson) -> Result<Document, Thrown> {
    let path = path.trim().trim_matches('/');
    if let Some(problem) = path_problem(path) {
        return Err(Thrown::bad_request(problem));
    }
    let account = account_of(app, website).await?;
    let name = website.get_str("name").unwrap_or_default();
    let target = Target::of(name, path);
    // A file removed since still has its history : the versions which had it can bring it back.
    let current = files_now(app, website, &target).await?;
    let configured = account.get("gitUrlWithCredentials").is_some_and(is_truthy);
    let shown_now = shown_all(&current);
    let mut history = doc! {
        "gitSyncType": crate::git::kinds::SyncType::SsrWebsites.name(),
        "itemId": website.get("_id").cloned().unwrap_or(Bson::Null),
        "isGitConfigured": configured,
        "branch": account.get("gitBranch").cloned().unwrap_or(Bson::Null),
        "name": if path.is_empty() { name.to_owned() } else { format!("{name}/{path}") },
        "folderPath": target.folder.as_str(),
        "path": path,
        "files": tabs(&target, current.keys().cloned()),
        "currentContents": contents_document(&shown_now),
        "depth": depth_of(depth),
        "commitsScanned": 0,
        "isHistoryComplete": true,
        "hasUncommittedChanges": true,
        "versions": [],
    };
    if configured {
        fill(app, &account, &target, &shown_now, &mut history).await?;
    }
    Ok(history)
}

/// The versions of the branch.
async fn fill(
    app: &Arc<App>,
    account: &Document,
    target: &Target,
    now: &Contents,
    history: &mut Document,
) -> Result<(), Thrown> {
    let depth = u32::try_from(depth_of(history.get("depth").unwrap_or(&Bson::Null))).unwrap_or(1);
    let url = crate::git::clone::url_of(account, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = account.get_str("gitBranch").ok().filter(|branch| !branch.is_empty());
    let started = Instant::now();
    // The objects of the commits are what is read : nothing is checked out.
    let cloned = crate::git::clone::clone(url.as_deref(), branch, true, depth).await?;
    let repo = &cloned.repo;
    history.insert("isHistoryComplete", repo.shallow.is_empty());
    let commits = commits_of_folder(repo, &target.in_repository());
    history.insert("commitsScanned", i64::try_from(commits.len()).unwrap_or(i64::MAX));
    let mut total = size_of(now);
    let mut paths: Vec<String> = now.iter().map(|(path, _)| path.clone()).collect();
    let mut versions = Vec::with_capacity(commits.len());
    let mut newest: Option<Option<Contents>> = None;
    for (oid, commit) in &commits {
        let hex = oid.to_hex();
        let mut version = doc! {
            "oid": hex.as_str(),
            "shortOid": hex.get(..7).unwrap_or(&hex),
            "message": trim(&commit.message),
            "authorName": commit.author.name.as_str(),
            "authorEmail": commit.author.email.as_str(),
            "timestamp": commit.author.timestamp,
            "timezoneOffset": -commit.author.offset_minutes,
            "parents": commit.parents.iter().map(|parent| Bson::String(parent.to_hex())).collect::<Vec<_>>(),
            "contents": {},
            "isDeleted": false,
        };
        if total >= MAX_TOTAL_CONTENT {
            version.insert("isContentOmitted", true);
            newest.get_or_insert(None);
            versions.push(version);
            continue;
        }
        let files = files_in_commit(repo, &hex, target).unwrap_or_default();
        let contents = shown_all(&files);
        total += size_of(&contents);
        for (path, _) in &contents {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        version.insert("isDeleted", contents.is_empty());
        version.insert("contents", contents_document(&contents));
        newest.get_or_insert(Some(contents));
        versions.push(version);
    }
    tracing::info!(
        "[SSR_HISTORY] : [{}ms] : {} version(s) of '{}'.",
        started.elapsed().as_millis(),
        versions.len(),
        target.in_repository()
    );
    let uncommitted = match &newest {
        Some(Some(contents)) => contents.is_empty() || !same_contents(contents, now),
        _ => true,
    };
    history.insert("files", tabs(target, paths.into_iter()));
    history.insert("versions", versions);
    history.insert("hasUncommittedChanges", uncommitted);
    Ok(())
}

/// Puts back a file, a folder or the whole website as a commit has it : a file of the commit is written (compiled),
/// a file the commit has not is removed (a folder, the website) ; for the whole website, `website.yaml` too (its
/// title, its description, whether it answers). Nothing is committed. Answers the history as it is then.
///
/// # Errors
///
/// No repository, a commit which has not the target, what MongoDB throws.
pub async fn revert(
    app: &Arc<App>,
    website: &Document,
    path: &str,
    oid: &Bson,
    depth: &Bson,
) -> Result<Document, Thrown> {
    let path = path.trim().trim_matches('/');
    if let Some(problem) = path_problem(path) {
        return Err(Thrown::bad_request(problem));
    }
    if !is_truthy(oid) {
        return Err(Thrown::bad_request("Please provide the commit to revert to."));
    }
    let account = account_of(app, website).await?;
    if !account.get("gitUrlWithCredentials").is_some_and(is_truthy) {
        return Err(Thrown::bad_request("No git repository is configured, so there is no version to revert to."));
    }
    let id = website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))?;
    let owner = website.get_object_id("user").map_err(|_| Thrown::exception("A website without an account."))?;
    let name = website.get_str("name").unwrap_or_default().to_owned();
    let target = Target::of(&name, path);
    let url = crate::git::clone::url_of(&account, &app.settings.am.pass_db_encrypt_decrypt);
    let branch = account.get_str("gitBranch").ok().filter(|branch| !branch.is_empty());
    let depth_asked = u32::try_from(depth_of(depth)).unwrap_or(1);
    let cloned = crate::git::clone::clone(url.as_deref(), branch, true, depth_asked).await?;
    let oid_text = to_text(oid);
    let short: String = oid_text.chars().take(7).collect();
    let Some(mut files) = files_in_commit(&cloned.repo, &oid_text, &target).filter(|files| !files.is_empty()) else {
        let what = if path.is_empty() { name.clone() } else { path.to_owned() };
        return Err(Thrown::bad_request(format!(
            "'{what}' is not there in the commit '{short}' : pick a version in which it still exists."
        )));
    };
    if target.is_website() {
        let said = files
            .remove(WEBSITE_YAML)
            .map(|yaml| match am_value::yaml_parse::parse_or_empty(&String::from_utf8_lossy(&yaml)) {
                Bson::Document(document) => document,
                _ => Document::new(),
            })
            .unwrap_or_default();
        // The website as the commit has it : the name stays the one of the folder, which is its name.
        super::git::apply(app, owner, &name, &said, &files, false).await?;
    } else {
        put_back(app, owner, id, &target, &files).await?;
    }
    store::written(app).await;
    app.ssr.forget(app, id);
    tracing::info!("[SSR_HISTORY] : '{}' is put back as the commit '{short}' has it.", target.in_repository());
    let refreshed = store::website_of(app, owner, id).await?.unwrap_or_else(|| website.clone());
    history(app, &refreshed, path, depth).await
}

/// Makes the files of a file or a folder what a commit has : the ones which differ written, the ones it has not
/// removed. `site.config.ts` is written, never removed.
async fn put_back(
    app: &App,
    owner: ObjectId,
    website: ObjectId,
    target: &Target,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Thrown> {
    let there = store::files_of(app, website, Some(doc! { "path": 1, "hash": 1 })).await?;
    for (path, bytes) in files {
        let same = there.iter().any(|file| {
            file.get_str("path").ok() == Some(path.as_str())
                && file.get_str("hash").ok() == Some(am_crypto::hash::sha256_hex(bytes).as_str())
        });
        if !same {
            store::put_file(app, owner, website, path, bytes).await?;
        }
    }
    for file in &there {
        let Ok(path) = file.get_str("path") else { continue };
        if target.holds(path) && !files.contains_key(path) && path != super::build::SITE_CONFIG {
            store::remove_files(app, website, path).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_a_file_a_folder_or_the_whole_website() {
        let website = Target::of("shop", "");
        assert_eq!(website.in_repository(), "src/ssr/shop");
        assert!(website.is_website() && website.holds("pages/index.tsx") && website.holds(WEBSITE_YAML));
        let folder = Target::of("shop", "/pages/blog/");
        assert_eq!(folder.path, "pages/blog");
        assert_eq!(folder.in_repository(), "src/ssr/shop/pages/blog");
        assert!(folder.holds("pages/blog/index.tsx") && folder.holds("pages/blog"));
        assert!(!folder.holds("pages/blog-old/index.tsx") && !folder.holds("pages/index.tsx"));
        let file = Target::of("shop", "public/logo.png");
        assert!(file.holds("public/logo.png") && !file.holds("public/logo.png.bak"));
        assert_eq!(path_problem(""), None);
        assert!(path_problem("../x").is_some());
    }

    #[test]
    fn a_file_which_is_no_text_reads_as_what_it_is() {
        assert_eq!(shown("pages/index.tsx", b"export default () => <p/>;"), "export default () => <p/>;");
        let big = vec![b'a'; MAX_FILE_SIZE + 1];
        assert!(shown("data/big.json", &big).contains("too large"));
        // A PNG of 3 × 2 pixels with transparency.
        let mut png = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut png, 3, 2);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder.write_header().expect("a header");
            writer.write_image_data(&[0; 24]).expect("the pixels");
        }
        let said = shown("public/dot.png", &png);
        assert!(said.starts_with("PNG image, 3 × 2 pixels, with transparency\n"), "{said}");
        assert!(said.contains(&format!("({} bytes)", png.len())), "{said}");
        assert!(said.contains(&am_crypto::hash::sha256_hex(&png)[..16]));
        let font = shown("public/font.woff2", b"wOF2\0\x01\0\0");
        assert!(font.starts_with("A file which is no text\nSize    : 8 B (8 bytes)"), "{font}");
        // An image which can not be read still says its format.
        assert!(shown("public/x.gif", b"GIF89a broken").starts_with("GIF image\n"));
        assert_eq!(size_text(1536), "1.5 KB");
        assert_eq!(size_text(5 * 1024 * 1024 + 1024 * 300), "5.29 MB");
    }

    #[test]
    fn the_tabs_put_the_settings_of_the_website_first_and_name_files_below_the_target() {
        let paths = || ["pages/index.tsx", WEBSITE_YAML, "lib/a.ts", "pages/index.tsx"].map(str::to_owned).into_iter();
        let all = tabs(&Target::of("shop", ""), paths());
        let label = |tab: &Bson, key: &str| {
            tab.as_document().and_then(|tab| tab.get_str(key).ok()).unwrap_or_default().to_owned()
        };
        assert_eq!(
            all.iter().map(|tab| label(tab, "path")).collect::<Vec<_>>(),
            [WEBSITE_YAML, "lib/a.ts", "pages/index.tsx"]
        );
        assert_eq!(label(&all[2], "label"), "pages/index.tsx");
        assert_eq!(label(&all[2], "monacoLanguage"), "typescript");
        let folder = tabs(&Target::of("shop", "pages"), ["pages/blog/[slug].tsx".to_owned()].into_iter());
        assert_eq!(label(&folder[0], "label"), "blog/[slug].tsx");
        let file = tabs(&Target::of("shop", "public/logo.png"), ["public/logo.png".to_owned()].into_iter());
        assert_eq!(label(&file[0], "label"), "logo.png");
        assert_eq!(label(&file[0], "monacoLanguage"), "plaintext");
    }

    #[test]
    fn what_is_written_for_the_editors_is_no_file_of_the_website() {
        assert!(generated(TYPES, b"declare module 'am-ssr' {}"));
        assert!(generated(TS_CONFIG, super::super::git::ts_config().as_bytes()));
        assert!(!generated(TS_CONFIG, b"{ \"compilerOptions\": {} }"), "a tsconfig.json of the website's own");
        assert!(!generated("pages/index.tsx", b""));
    }

    /// A repository of two commits : the second changes `pages/index.tsx` and removes `public/old.png`.
    fn repository() -> (Repo, Oid, Oid) {
        let mut repo = Repo::new();
        let blob = |repo: &mut Repo, bytes: &[u8]| repo.write(Kind::Blob, bytes.to_vec());
        let file = |name: &str, oid: Oid| am_git::TreeEntry {
            mode: am_git::object::FILE_MODE.to_owned(),
            name: name.to_owned(),
            oid,
        };
        let folder = |name: &str, oid: Oid| am_git::TreeEntry {
            mode: am_git::object::TREE_MODE.to_owned(),
            name: name.to_owned(),
            oid,
        };
        let commit = |repo: &mut Repo, index: &[u8], with_old: bool, parents: Vec<Oid>| {
            let page = blob(repo, index);
            let pages = repo.write(Kind::Tree, am_git::object::write_tree(&[file("index.tsx", page)]));
            let types = blob(repo, b"declare module 'am-ssr' {}");
            let yaml = blob(repo, b"name: shop\ntitle: Shop\n");
            let mut entries = vec![folder("pages", pages), file(TYPES, types), file(WEBSITE_YAML, yaml)];
            if with_old {
                let png = blob(repo, b"\x89PNG\r\n\x1a\nold");
                let public = repo.write(Kind::Tree, am_git::object::write_tree(&[file("old.png", png)]));
                entries.push(folder("public", public));
            }
            let shop = repo.write(Kind::Tree, am_git::object::write_tree(&entries));
            let ssr = repo.write(Kind::Tree, am_git::object::write_tree(&[folder("shop", shop)]));
            let src = repo.write(Kind::Tree, am_git::object::write_tree(&[folder("ssr", ssr)]));
            let root = repo.write(Kind::Tree, am_git::object::write_tree(&[folder("src", src)]));
            let person =
                am_git::Person { name: "a".to_owned(), email: "a@b".to_owned(), timestamp: 1, offset_minutes: 0 };
            let made = am_git::Commit {
                tree: root,
                parents,
                author: person.clone(),
                committer: person,
                message: "x\n".to_owned(),
            };
            repo.write(Kind::Commit, made.write())
        };
        let first = commit(&mut repo, b"export default () => <p>1</p>;", true, vec![]);
        let second = commit(&mut repo, b"export default () => <p>2</p>;", false, vec![first]);
        repo.head = Some(second);
        (repo, first, second)
    }

    #[test]
    fn the_files_of_a_commit_are_read_by_their_paths_in_the_website() {
        let (repo, first, second) = repository();
        let website = Target::of("shop", "");
        let all = files_in_commit(&repo, &first.to_hex(), &website).expect("the website");
        assert_eq!(all.keys().collect::<Vec<_>>(), ["pages/index.tsx", "public/old.png", WEBSITE_YAML]);
        let later = files_in_commit(&repo, &second.to_hex(), &website).expect("the website");
        assert_eq!(later.keys().collect::<Vec<_>>(), ["pages/index.tsx", WEBSITE_YAML]);
        let page = files_in_commit(&repo, &second.to_hex(), &Target::of("shop", "pages/index.tsx")).expect("a file");
        assert_eq!(page.get("pages/index.tsx").map(Vec::as_slice), Some(&b"export default () => <p>2</p>;"[..]));
        let folder = files_in_commit(&repo, &first.to_hex(), &Target::of("shop", "public")).expect("a folder");
        assert_eq!(folder.keys().collect::<Vec<_>>(), ["public/old.png"]);
        assert_eq!(files_in_commit(&repo, &second.to_hex(), &Target::of("shop", "public")), None, "gone");
        assert_eq!(files_in_commit(&repo, &second.to_hex(), &Target::of("blog", "")), None);
        // The commits which changed a file : both changed the page, only the first had the image.
        let commits = |path: &str| commits_of_folder(&repo, path).iter().map(|(oid, _)| *oid).collect::<Vec<_>>();
        assert_eq!(commits("src/ssr/shop/pages/index.tsx"), [second, first]);
        assert_eq!(commits("src/ssr/shop/public/old.png").first(), Some(&second), "the commit which removed it");
    }
}
