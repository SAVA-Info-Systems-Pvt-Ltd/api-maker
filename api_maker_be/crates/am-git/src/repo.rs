//! A repository in memory : the objects a clone brought, the branch it checked out, and the objects written
//! since.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::object::{self, Commit, FILE_MODE, Kind, TREE_MODE, TreeEntry};
use crate::oid::Oid;
use crate::pack::Object;
use crate::{Error, Result};

/// The most folders a file may be inside. Trees are walked a call a folder, and what a remote sends may nest deeper
/// than a stack is tall; no path of a repository comes near (the longest path most systems open has 4096 bytes).
pub const MOST_FOLDERS: usize = 256;

fn too_deep() -> Error {
    Error::Corrupt(format!("The tree object is nested too deep : a file is inside more than {MOST_FOLDERS} folders."))
}

/// A file of a commit : its mode and the id of its blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileEntry<'a> {
    /// `100644`, `100755` or `120000`.
    pub mode: &'a str,
    /// The id of its blob.
    pub oid: Oid,
}

/// A repository : its objects, and where its branch is.
#[derive(Debug, Clone, Default)]
pub struct Repo {
    objects: HashMap<Oid, Object>,
    /// The branch the clone checked out (`refs/heads/<branch>` on the remote).
    pub branch: Option<String>,
    /// The commit of the branch, `None` for a repository without commits.
    pub head: Option<Oid>,
    /// The commits whose parents were not fetched.
    pub shallow: HashSet<Oid>,
    /// The refs of the remote when it was cloned, by their full names.
    pub remote_refs: BTreeMap<String, Oid>,
}

impl Repo {
    /// An empty repository.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds objects (what a fetch brought).
    pub fn add_objects(&mut self, objects: HashMap<Oid, Object>) {
        self.objects.extend(objects);
    }

    /// An object, by its id.
    #[must_use]
    pub fn object(&self, oid: &Oid) -> Option<&Object> {
        self.objects.get(oid)
    }

    /// Whether the repository has an object.
    #[must_use]
    pub fn has(&self, oid: &Oid) -> bool {
        self.objects.contains_key(oid)
    }

    /// Writes an object, and gives its id.
    pub fn write(&mut self, kind: Kind, data: Vec<u8>) -> Oid {
        let oid = Oid::of(kind.name(), &data);
        self.objects.entry(oid).or_insert(Object { kind, data });
        oid
    }

    fn of_kind(&self, oid: &Oid, kind: Kind) -> Result<&Object> {
        match self.objects.get(oid) {
            Some(object) if object.kind == kind => Ok(object),
            _ => Err(Error::NotFound(oid.to_hex())),
        }
    }

    /// The bytes of a blob (`readBlob`).
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] when the repository has no such blob.
    pub fn blob(&self, oid: &Oid) -> Result<&[u8]> {
        Ok(&self.of_kind(oid, Kind::Blob)?.data)
    }

    /// A commit.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] when the repository has no such commit, [`Error::Corrupt`] for one which is no commit.
    pub fn commit(&self, oid: &Oid) -> Result<Commit> {
        Commit::parse(&self.of_kind(oid, Kind::Commit)?.data)
    }

    /// The entries of a tree.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] when the repository has no such tree.
    pub fn tree(&self, oid: &Oid) -> Result<Vec<TreeEntry>> {
        object::parse_tree(&self.of_kind(oid, Kind::Tree)?.data)
    }

    /// The files of a tree by their paths (`a/b.txt`), folders walked into. Submodules are left out.
    ///
    /// # Errors
    ///
    /// When an object of the tree is not there.
    pub fn files_of_tree(&self, tree: &Oid) -> Result<BTreeMap<String, FileEntry<'_>>> {
        let mut files = BTreeMap::new();
        self.walk(tree, "", 0, &mut files)?;
        Ok(files)
    }

    fn walk<'a>(
        &'a self,
        tree: &Oid,
        prefix: &str,
        depth: usize,
        files: &mut BTreeMap<String, FileEntry<'a>>,
    ) -> Result<()> {
        let object = self.of_kind(tree, Kind::Tree)?;
        for entry in object::parse_tree(&object.data)? {
            let path = if prefix.is_empty() { entry.name.clone() } else { format!("{prefix}/{}", entry.name) };
            // The folders of the path are counted too : a name which is a path itself (git writes none) is as
            // deep as the folders it names.
            if (depth >= MOST_FOLDERS && entry.is_tree()) || path.matches('/').count() > MOST_FOLDERS {
                return Err(too_deep());
            }
            if entry.is_tree() {
                self.walk(&entry.oid, &path, depth + 1, files)?;
            } else if entry.mode != "160000" {
                // The mode as it is in the object, borrowed from the tree's bytes is not possible : the known ones.
                let mode = match entry.mode.as_str() {
                    "100755" => "100755",
                    "120000" => "120000",
                    _ => FILE_MODE,
                };
                files.insert(path, FileEntry { mode, oid: entry.oid });
            }
        }
        Ok(())
    }

    /// The files of the commit of the branch, empty for a repository without commits.
    ///
    /// # Errors
    ///
    /// When an object of the commit is not there.
    pub fn head_files(&self) -> Result<BTreeMap<String, FileEntry<'_>>> {
        match &self.head {
            Some(head) => self.files_of_tree(&self.commit(head)?.tree),
            None => Ok(BTreeMap::new()),
        }
    }

    /// Writes the trees of files given by their paths, and gives the id of the root tree. A file keeps the mode
    /// of `modes` (the mode it had), else it is a regular file.
    pub fn write_tree_of_files(
        &mut self,
        files: &BTreeMap<String, Oid>,
        modes: &dyn Fn(&str) -> Option<String>,
    ) -> Oid {
        // The entries of every folder, the deepest folders written first.
        let mut folders: BTreeMap<String, Vec<TreeEntry>> = BTreeMap::new();
        folders.entry(String::new()).or_default();
        for (path, oid) in files {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let mode = modes(path).unwrap_or_else(|| FILE_MODE.to_owned());
            folders.entry(folder.to_owned()).or_default().push(TreeEntry { mode, name: name.to_owned(), oid: *oid });
            // Every folder above it exists.
            let mut parent = folder;
            while !parent.is_empty() {
                folders.entry(parent.to_owned()).or_default();
                parent = parent.rsplit_once('/').map_or("", |(above, _)| above);
            }
        }
        let mut written: HashMap<String, Oid> = HashMap::new();
        let mut paths: Vec<String> = folders.keys().cloned().collect();
        // Deeper first : a folder's trees are written before the folder.
        paths.sort_by_key(|path| std::cmp::Reverse(if path.is_empty() { 0 } else { path.matches('/').count() + 1 }));

        for path in paths {
            let mut entries = folders.remove(&path).unwrap_or_default();
            for (child, oid) in &written {
                let (parent, name) = child.rsplit_once('/').unwrap_or(("", child));
                if parent == path && !child.is_empty() {
                    entries.push(TreeEntry { mode: TREE_MODE.to_owned(), name: name.to_owned(), oid: *oid });
                }
            }
            let oid = self.write(Kind::Tree, object::write_tree(&entries));
            written.insert(path, oid);
        }
        written.get("").copied().unwrap_or_else(|| self.write(Kind::Tree, Vec::new()))
    }

    /// The objects a commit needs which are not reachable from `known` commits (`listObjects` of what a push
    /// sends) : the commit, and the trees and blobs its tree has which the trees of `known` do not.
    ///
    /// # Errors
    ///
    /// When an object of the commit is not there.
    pub fn objects_to_send(&self, commit: &Oid, known: &[Oid]) -> Result<Vec<(Oid, &Object)>> {
        let mut have: HashSet<Oid> = HashSet::new();
        for known in known {
            if let Ok(parsed) = self.commit(known) {
                have.insert(*known);
                self.collect_tree(&parsed.tree, 0, &mut have, &mut Vec::new(), true)?;
            }
        }
        let mut out: Vec<Oid> = Vec::new();
        if !have.contains(commit) {
            out.push(*commit);
            let parsed = self.commit(commit)?;
            self.collect_tree(&parsed.tree, 0, &mut have, &mut out, false)?;
        }
        out.into_iter()
            .map(|oid| self.objects.get(&oid).map(|object| (oid, object)).ok_or_else(|| Error::NotFound(oid.to_hex())))
            .collect()
    }

    fn collect_tree(
        &self,
        tree: &Oid,
        depth: usize,
        have: &mut HashSet<Oid>,
        out: &mut Vec<Oid>,
        only_mark: bool,
    ) -> Result<()> {
        if depth > MOST_FOLDERS {
            // Deeper than files are read : what the remote knows stays known, and nothing of there is sent.
            return if only_mark { Ok(()) } else { Err(too_deep()) };
        }
        if !have.insert(*tree) {
            return Ok(());
        }
        if !only_mark {
            out.push(*tree);
        }
        // A tree of a commit known to the remote whose objects were not fetched is simply known.
        let Ok(entries) = self.tree(tree) else {
            if only_mark {
                return Ok(());
            }
            return Err(Error::NotFound(tree.to_hex()));
        };
        for entry in entries {
            if entry.is_tree() {
                self.collect_tree(&entry.oid, depth + 1, have, out, only_mark)?;
            } else if entry.mode != "160000" && have.insert(entry.oid) && !only_mark {
                out.push(entry.oid);
            }
        }
        Ok(())
    }

    /// The commits from the branch back, the newest first, as far as they were fetched (`log`).
    ///
    /// # Errors
    ///
    /// When a commit is not what git writes.
    pub fn log(&self) -> Result<Vec<(Oid, Commit)>> {
        let mut out = Vec::new();
        let mut next = self.head;
        let mut seen = HashSet::new();
        while let Some(oid) = next {
            if !seen.insert(oid) {
                break;
            }
            let Ok(commit) = self.commit(&oid) else { break };
            next = if self.shallow.contains(&oid) { None } else { commit.parents.first().copied() };
            out.push((oid, commit));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::object::Person;

    #[test]
    fn files_are_written_as_trees_and_read_back() {
        let mut repo = Repo::new();
        let a = repo.write(Kind::Blob, b"a".to_vec());
        let b = repo.write(Kind::Blob, b"b".to_vec());
        let mut files = BTreeMap::new();
        files.insert("src/x/a.ts".to_owned(), a);
        files.insert("src/b.yaml".to_owned(), b);
        files.insert("package.json".to_owned(), b);
        let tree = repo.write_tree_of_files(&files, &|path| (path == "package.json").then(|| "100755".to_owned()));
        let read = repo.files_of_tree(&tree).expect("files");
        assert_eq!(read.keys().cloned().collect::<Vec<_>>(), ["package.json", "src/b.yaml", "src/x/a.ts"]);
        assert_eq!(read["package.json"].mode, "100755");
        assert_eq!(read["src/x/a.ts"].oid, a);

        let person = Person { name: "a".to_owned(), email: "a@b".to_owned(), timestamp: 1, offset_minutes: 0 };
        let first = repo.write(
            Kind::Commit,
            Commit {
                tree,
                parents: vec![],
                author: person.clone(),
                committer: person.clone(),
                message: "1\n".to_owned(),
            }
            .write(),
        );
        // A second commit changes one file : only it, its folders and the commit are sent.
        let c = repo.write(Kind::Blob, b"c".to_vec());
        files.insert("src/x/a.ts".to_owned(), c);
        let tree2 = repo.write_tree_of_files(&files, &|_| None);
        let second = repo.write(
            Kind::Commit,
            Commit {
                tree: tree2,
                parents: vec![first],
                author: person.clone(),
                committer: person,
                message: "2\n".to_owned(),
            }
            .write(),
        );
        let sent: Vec<Oid> =
            repo.objects_to_send(&second, &[first]).expect("objects").into_iter().map(|(oid, _)| oid).collect();
        // The commit, the root tree, `src`, `src/x`, the new blob and package.json whose mode changed.
        assert!(sent.contains(&second) && sent.contains(&tree2) && sent.contains(&c));
        assert!(!sent.contains(&b));
        repo.head = Some(second);
        assert_eq!(repo.log().expect("log").len(), 2);
    }

    /// A tree with a folder `d` in it, in which is a folder `d`, `depth` times, and a file `f` in the innermost.
    fn nested(repo: &mut Repo, depth: usize) -> Oid {
        let blob = repo.write(Kind::Blob, b"x".to_vec());
        let mut tree = repo.write(
            Kind::Tree,
            object::write_tree(&[TreeEntry { mode: FILE_MODE.to_owned(), name: "f".to_owned(), oid: blob }]),
        );
        for _ in 0..depth {
            tree = repo.write(
                Kind::Tree,
                object::write_tree(&[TreeEntry { mode: TREE_MODE.to_owned(), name: "d".to_owned(), oid: tree }]),
            );
        }
        tree
    }

    #[test]
    fn trees_are_walked_as_deep_as_files_are_kept_and_no_deeper() {
        let refused = "The tree object is nested too deep : a file is inside more than 256 folders.";
        let mut repo = Repo::new();
        let deepest = nested(&mut repo, MOST_FOLDERS);
        let files = repo.files_of_tree(&deepest).expect("files");
        assert_eq!(files.keys().map(|path| path.matches('/').count()).collect::<Vec<_>>(), [MOST_FOLDERS]);
        let deeper = nested(&mut repo, MOST_FOLDERS + 1);
        assert_eq!(repo.files_of_tree(&deeper).expect_err("refused").to_string(), refused);

        // A name which is a path itself is as deep as the folders it names.
        let blob = repo.write(Kind::Blob, b"x".to_vec());
        let name = format!("{}f", "a/".repeat(MOST_FOLDERS + 1));
        let tree =
            repo.write(Kind::Tree, object::write_tree(&[TreeEntry { mode: FILE_MODE.to_owned(), name, oid: blob }]));
        assert_eq!(repo.files_of_tree(&tree).expect_err("refused").to_string(), refused);

        // A hundred thousand folders inside each other, as a remote may send them : a walk of them all needs more
        // stack than a thread has, and a stack which overflows ends the process. On the stack of a thread of its own.
        let endless = nested(&mut repo, 100_000);
        let person = Person { name: "a".to_owned(), email: "a@b".to_owned(), timestamp: 1, offset_minutes: 0 };
        let commit = Commit {
            tree: endless,
            parents: vec![],
            author: person.clone(),
            committer: person,
            message: "1\n".to_owned(),
        };
        let commit = repo.write(Kind::Commit, commit.write());
        repo.head = Some(commit);
        let walked = std::thread::Builder::new()
            .stack_size(2 * 1024 * 1024)
            .spawn(move || {
                let files = repo.head_files().map(|files| files.len()).map_err(|error| error.to_string());
                let sent =
                    repo.objects_to_send(&commit, &[]).map(|objects| objects.len()).map_err(|error| error.to_string());
                // What the remote knows already is not sent, however deep it is.
                let known = repo
                    .objects_to_send(&commit, &[commit])
                    .map(|objects| objects.len())
                    .map_err(|error| error.to_string());
                (files, sent, known)
            })
            .expect("a thread")
            .join()
            .expect("no panic");
        assert_eq!(walked, (Err(refused.to_owned()), Err(refused.to_owned()), Ok(0)));
    }
}
