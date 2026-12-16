//! A tree of files in memory (`memfs` of the Node.js backend) : the folder the repository of an account is checked
//! out to and its items are written into, and the folders the local client sends.
//!
//! Paths are absolute POSIX paths (`/repo/src/Custom APIs/x/x.yaml`). A folder exists once it was made, or once a
//! file was written in it.

use std::collections::{BTreeMap, BTreeSet};

/// A tree of files.
#[derive(Debug, Clone, Default)]
pub struct MemFs {
    files: BTreeMap<String, Vec<u8>>,
    folders: BTreeSet<String>,
}

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// Its name.
    pub name: String,
    /// Whether it is a folder.
    pub is_folder: bool,
}

impl MemFs {
    /// An empty tree, with its root.
    #[must_use]
    pub fn new() -> Self {
        let mut fs = Self::default();
        fs.folders.insert("/".to_owned());
        fs
    }

    /// `mkdirSync(path, { recursive: true })`. A path of more folders than [`MOST_FOLDERS`] is not made.
    pub fn mkdir_all(&mut self, path: &str) {
        let path = normalize(path);
        if too_deep(&path) {
            return;
        }
        let mut at = path.as_str();
        loop {
            if !self.folders.insert(at.to_owned()) {
                break;
            }
            if at == "/" {
                break;
            }
            at = parent(at);
        }
    }

    /// `writeFileSync(path, content)`, the folder made first (every writer of the Node.js backend makes it). A
    /// file inside more folders than [`MOST_FOLDERS`] is not written.
    pub fn write(&mut self, path: &str, content: impl Into<Vec<u8>>) {
        let path = normalize(path);
        if too_deep(&path) {
            return;
        }
        self.mkdir_all(parent(&path));
        self.files.insert(path, content.into());
    }

    /// The bytes of a file.
    #[must_use]
    pub fn read(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&normalize(path)).map(Vec::as_slice)
    }

    /// The text of a file (`readFileSync(path, 'utf8')`, bytes which are no UTF-8 replaced).
    #[must_use]
    pub fn read_text(&self, path: &str) -> Option<String> {
        self.read(path).map(|bytes| String::from_utf8_lossy(bytes).into_owned())
    }

    /// `existsSync` : a file or a folder.
    #[must_use]
    pub fn exists(&self, path: &str) -> bool {
        let path = normalize(path);
        self.files.contains_key(&path) || self.folders.contains(&path)
    }

    /// Whether a path is a folder.
    #[must_use]
    pub fn is_folder(&self, path: &str) -> bool {
        self.folders.contains(&normalize(path))
    }

    /// `rmSync(path, { recursive: true, force: true })`.
    pub fn remove_all(&mut self, path: &str) {
        let path = normalize(path);
        let inside = if path == "/" { "/".to_owned() } else { format!("{path}/") };
        self.files.retain(|file, _| file != &path && !file.starts_with(&inside));
        self.folders.retain(|folder| folder != &path && !folder.starts_with(&inside));
        if path == "/" {
            self.folders.insert("/".to_owned());
        }
    }

    /// `readdirSync(path, { withFileTypes: true })` : the entries of a folder, by their names (memfs sorts them).
    #[must_use]
    pub fn read_dir(&self, path: &str) -> Vec<Entry> {
        let path = normalize(path);
        let prefix = if path == "/" { "/".to_owned() } else { format!("{path}/") };
        let mut entries: BTreeMap<String, bool> = BTreeMap::new();
        for folder in self.folders.range(prefix.clone()..) {
            let Some(rest) = folder.strip_prefix(&prefix) else { break };
            if !rest.is_empty() && !rest.contains('/') {
                entries.insert(rest.to_owned(), true);
            }
        }
        for file in self.files.keys().filter(|file| file.starts_with(&prefix)) {
            let rest = &file[prefix.len()..];
            if !rest.contains('/') {
                entries.insert(rest.to_owned(), false);
            }
        }
        entries.into_iter().map(|(name, is_folder)| Entry { name, is_folder }).collect()
    }

    /// Every file under a folder, by its path, in the order of the paths.
    pub fn files_under<'a>(&'a self, folder: &str) -> impl Iterator<Item = (&'a String, &'a Vec<u8>)> + 'a {
        let folder = normalize(folder);
        let prefix = if folder == "/" { "/".to_owned() } else { format!("{folder}/") };
        self.files.iter().filter(move |(path, _)| path.starts_with(&prefix))
    }

    /// Every file, by its path.
    #[must_use]
    pub fn files(&self) -> &BTreeMap<String, Vec<u8>> {
        &self.files
    }

    /// The files as the Node.js backend sends them (`serializeFolderWithBinary(fs, '/')`) : the walk of the tree,
    /// every folder's entries by their names, files and folders mixed.
    #[must_use]
    pub fn walked(&self) -> Vec<(&String, &Vec<u8>)> {
        let mut out = Vec::with_capacity(self.files.len());
        self.walk("/", &mut out);
        out
    }

    fn walk<'a>(&'a self, folder: &str, out: &mut Vec<(&'a String, &'a Vec<u8>)>) {
        for entry in self.read_dir(folder) {
            let path = join(&[folder, &entry.name]);
            if entry.is_folder {
                self.walk(&path, out);
            } else if let Some((path, content)) = self.files.get_key_value(&path) {
                out.push((path, content));
            }
        }
    }
}

/// The most folders a path of a tree may have. Every folder of a path is kept by its whole path and the tree is
/// walked a call a folder, so a path of a hundred thousand folders (a few hundred kilobytes, which the local
/// client or a repository may send) took gigabytes and more stack than a thread has. No item is anywhere near :
/// the deepest is a handful of folders under the folder of the repository.
pub const MOST_FOLDERS: usize = am_git::MOST_FOLDERS + 8;

/// Whether a normalized path has more folders than a tree keeps.
fn too_deep(path: &str) -> bool {
    path.len() > MOST_FOLDERS && path.bytes().filter(|byte| *byte == b'/').count() > MOST_FOLDERS
}

/// `path.posix.join(...)` : the parts joined by `/`, then normalized.
#[must_use]
pub fn join(parts: &[&str]) -> String {
    let joined = parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join("/");
    if joined.is_empty() {
        return ".".to_owned();
    }
    normalize(&joined)
}

/// `path.posix.normalize` : `.` and empty parts dropped, `..` resolved, a trailing `/` dropped (but for the root).
#[must_use]
pub fn normalize(path: &str) -> String {
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != "..") {
                    parts.pop();
                } else if !absolute {
                    parts.push("..");
                }
            }
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    match (absolute, joined.is_empty()) {
        (true, _) => format!("/{joined}"),
        (false, true) => ".".to_owned(),
        (false, false) => joined,
    }
}

/// `path.posix.dirname` of a normalized absolute path.
#[must_use]
pub fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(at) => &path[..at],
    }
}

/// `path.posix.basename`.
#[must_use]
pub fn basename(path: &str) -> &str {
    let path = path.trim_end_matches('/');
    path.rsplit('/').next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_joined_as_node_joins_them() {
        assert_eq!(join(&["/repo", "src/Custom APIs", "x", "x.yaml"]), "/repo/src/Custom APIs/x/x.yaml");
        assert_eq!(join(&["src", "Admin user", ""]), "src/Admin user");
        assert_eq!(join(&["/repo", "a/../b", "./c/"]), "/repo/b/c");
        assert_eq!(normalize("/"), "/");
        assert_eq!(parent("/repo"), "/");
        assert_eq!(basename("/repo/src/x/"), "x");
    }

    #[test]
    fn files_and_folders_are_listed_and_removed() {
        let mut fs = MemFs::new();
        fs.mkdir_all("/repo/src/empty");
        fs.write("/repo/src/b/b.yaml", "b");
        fs.write("/repo/src/a.txt", "a");
        fs.write("/repo/.gitignore", "x");
        let names: Vec<(String, bool)> =
            fs.read_dir("/repo/src").into_iter().map(|entry| (entry.name, entry.is_folder)).collect();
        assert_eq!(names, [("a.txt".to_owned(), false), ("b".to_owned(), true), ("empty".to_owned(), true)]);
        let walked: Vec<&String> = fs.walked().into_iter().map(|(path, _)| path).collect();
        assert_eq!(walked, ["/repo/.gitignore", "/repo/src/a.txt", "/repo/src/b/b.yaml"]);
        fs.remove_all("/repo/src");
        assert!(!fs.exists("/repo/src/b/b.yaml") && !fs.exists("/repo/src") && fs.exists("/repo"));
        assert_eq!(fs.read_text("/repo/.gitignore").as_deref(), Some("x"));
    }

    #[test]
    fn a_path_of_too_many_folders_is_not_kept() {
        let mut fs = MemFs::new();
        // As deep as a repository is read.
        let deepest = format!("/repo/{}f.ts", "d/".repeat(am_git::MOST_FOLDERS));
        fs.write(&deepest, "x");
        assert_eq!(fs.read_text(&deepest).as_deref(), Some("x"));
        assert_eq!(fs.walked().len(), 1);
        let folders = fs.folders.len();
        // A path of a hundred thousand folders is 200 kB of text : its folders, each kept by its whole path, were
        // 10 GB, and the walk of them a call inside a call a hundred thousand times.
        let endless = format!("/{}f.ts", "e/".repeat(100_000));
        fs.write(&endless, "x");
        fs.mkdir_all(&endless);
        fs.mkdir_all(parent(&endless));
        assert!(!fs.exists(&endless) && !fs.exists(parent(&endless)) && !fs.exists("/e"));
        assert_eq!((fs.files().len(), fs.folders.len(), fs.walked().len()), (1, folders, 1));
    }
}
