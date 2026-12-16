//! The objects of git as bytes : blobs, trees and commits, read and written as git (and isomorphic-git) has them.

use crate::oid::Oid;
use crate::{Error, Result};

/// The kind of an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A commit.
    Commit,
    /// A folder.
    Tree,
    /// The bytes of a file.
    Blob,
    /// An annotated tag.
    Tag,
}

impl Kind {
    /// The name of the kind in the header of an object.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Commit => "commit",
            Self::Tree => "tree",
            Self::Blob => "blob",
            Self::Tag => "tag",
        }
    }

    /// The kind of a type of a pack (1 to 4).
    #[must_use]
    pub fn of_pack_type(kind: u8) -> Option<Self> {
        Some(match kind {
            1 => Self::Commit,
            2 => Self::Tree,
            3 => Self::Blob,
            4 => Self::Tag,
            _ => return None,
        })
    }

    /// The type of the kind in a pack.
    #[must_use]
    pub fn pack_type(self) -> u8 {
        match self {
            Self::Commit => 1,
            Self::Tree => 2,
            Self::Blob => 3,
            Self::Tag => 4,
        }
    }
}

/// The mode of a tree in a tree.
pub const TREE_MODE: &str = "40000";
/// The mode of a file.
pub const FILE_MODE: &str = "100644";

/// An entry of a tree : a file, a folder, a link or a submodule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// `100644`, `100755`, `120000`, `160000` or `40000`.
    pub mode: String,
    /// The name of the entry, not its path.
    pub name: String,
    /// The id of the blob, tree or commit of the entry.
    pub oid: Oid,
}

impl TreeEntry {
    /// Whether the entry is a folder.
    #[must_use]
    pub fn is_tree(&self) -> bool {
        self.mode == TREE_MODE || self.mode == "040000"
    }

    /// Whether the entry is the content of a file (a regular or an executable file).
    #[must_use]
    pub fn is_file(&self) -> bool {
        self.mode == "100644" || self.mode == "100755" || self.mode == "100664"
    }
}

/// The entries of the bytes of a tree.
///
/// # Errors
///
/// [`Error::Corrupt`] for bytes which are no tree.
pub fn parse_tree(bytes: &[u8]) -> Result<Vec<TreeEntry>> {
    let corrupt = || Error::Corrupt("The tree object is malformed.".to_owned());
    let mut entries = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let space = bytes[at..].iter().position(|byte| *byte == b' ').ok_or_else(corrupt)? + at;
        let nul = bytes[space..].iter().position(|byte| *byte == 0).ok_or_else(corrupt)? + space;
        let oid = Oid::from_bytes(bytes.get(nul + 1..nul + 21).ok_or_else(corrupt)?).ok_or_else(corrupt)?;
        let mode = String::from_utf8_lossy(&bytes[at..space]).into_owned();
        // `040000` is how some writers of trees have it : git reads it as `40000`.
        let mode = if mode == "040000" { TREE_MODE.to_owned() } else { mode };
        entries.push(TreeEntry { mode, name: String::from_utf8_lossy(&bytes[space + 1..nul]).into_owned(), oid });
        at = nul + 21;
    }
    Ok(entries)
}

/// The bytes of a tree of entries, in the order of git : by name, a folder as if its name ended with `/`.
#[must_use]
pub fn write_tree(entries: &[TreeEntry]) -> Vec<u8> {
    let mut sorted: Vec<&TreeEntry> = entries.iter().collect();
    sorted.sort_by_key(|entry| sort_key(entry));
    let mut bytes = Vec::new();
    for entry in sorted {
        bytes.extend_from_slice(entry.mode.as_bytes());
        bytes.push(b' ');
        bytes.extend_from_slice(entry.name.as_bytes());
        bytes.push(0);
        bytes.extend_from_slice(&entry.oid.0);
    }
    bytes
}

fn sort_key(entry: &TreeEntry) -> Vec<u8> {
    let mut key = entry.name.as_bytes().to_vec();
    if entry.is_tree() {
        key.push(b'/');
    }
    key
}

/// Who wrote or committed a commit, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// The name.
    pub name: String,
    /// The address of mail.
    pub email: String,
    /// Seconds since 1970.
    pub timestamp: i64,
    /// Minutes east of UTC (`+0530` is 330).
    pub offset_minutes: i32,
}

impl Person {
    /// `Name <email> 1700000000 +0530`
    #[must_use]
    pub fn line(&self) -> String {
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let minutes = self.offset_minutes.unsigned_abs();
        format!("{} <{}> {} {sign}{:02}{:02}", self.name, self.email, self.timestamp, minutes / 60, minutes % 60)
    }

    fn parse(line: &str) -> Option<Self> {
        let open = line.rfind(" <")?;
        let close = line.rfind("> ")?;
        let name = line[..open].to_owned();
        // A `>` before the `<` : no address is between them.
        let email = line.get(open + 2..close)?.to_owned();
        let mut rest = line[close + 2..].split(' ');
        let timestamp = rest.next()?.parse().ok()?;
        let zone = rest.next().unwrap_or("+0000");
        // A sign, then two digits of hours and two of minutes : what is no such zone is no person.
        let (sign, digits) = zone.split_at_checked(1)?;
        let hours: i32 = digits.get(..2)?.parse().ok()?;
        let minutes: i32 = digits.get(2..4)?.parse().ok()?;
        let offset = hours * 60 + minutes;
        Some(Self { name, email, timestamp, offset_minutes: if sign == "-" { -offset } else { offset } })
    }
}

/// A commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    /// The root tree.
    pub tree: Oid,
    /// The commits it follows.
    pub parents: Vec<Oid>,
    /// Who wrote it.
    pub author: Person,
    /// Who committed it.
    pub committer: Person,
    /// Its message, its last line feed included.
    pub message: String,
}

impl Commit {
    /// The commit read from its bytes.
    ///
    /// # Errors
    ///
    /// [`Error::Corrupt`] for bytes which are no commit.
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        let corrupt = || Error::Corrupt("The commit object is malformed.".to_owned());
        let text = String::from_utf8_lossy(bytes);
        let (headers, message) = text.split_once("\n\n").unwrap_or((&text, ""));
        let (mut tree, mut parents, mut author, mut committer) = (None, Vec::new(), None, None);
        for line in headers.lines() {
            // A line which goes on from the one before (a signature) is no header of its own.
            if line.starts_with(' ') {
                continue;
            }
            let (name, value) = line.split_once(' ').unwrap_or((line, ""));
            match name {
                "tree" => tree = Oid::parse(value),
                "parent" => parents.push(Oid::parse(value).ok_or_else(corrupt)?),
                "author" => author = Person::parse(value),
                "committer" => committer = Person::parse(value),
                _ => {}
            }
        }
        Ok(Self {
            tree: tree.ok_or_else(corrupt)?,
            parents,
            author: author.ok_or_else(corrupt)?,
            committer: committer.ok_or_else(corrupt)?,
            message: message.to_owned(),
        })
    }

    /// The bytes of the commit.
    #[must_use]
    pub fn write(&self) -> Vec<u8> {
        let mut text = format!("tree {}\n", self.tree);
        for parent in &self.parents {
            text.push_str(&format!("parent {parent}\n"));
        }
        text.push_str(&format!("author {}\n", self.author.line()));
        text.push_str(&format!("committer {}\n", self.committer.line()));
        text.push('\n');
        text.push_str(&self.message);
        text.into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_are_written_in_the_order_of_git() {
        let blob = Oid::of("blob", b"x");
        let entries = vec![
            TreeEntry { mode: FILE_MODE.to_owned(), name: "a.b".to_owned(), oid: blob },
            TreeEntry { mode: TREE_MODE.to_owned(), name: "a".to_owned(), oid: Oid::of("tree", b"") },
            TreeEntry { mode: FILE_MODE.to_owned(), name: "a-c".to_owned(), oid: blob },
        ];
        let bytes = write_tree(&entries);
        let read = parse_tree(&bytes).expect("a tree");
        // `a-` < `a.` < `a/` : the folder comes last.
        assert_eq!(read.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["a-c", "a.b", "a"]);
        assert!(read[2].is_tree());
    }

    #[test]
    fn a_commit_is_read_back_as_it_was_written() {
        let person = Person {
            name: "Dev".to_owned(),
            email: "dev@example.com".to_owned(),
            timestamp: 1_700_000_000,
            offset_minutes: 330,
        };
        let commit = Commit {
            tree: Oid::of("tree", b""),
            parents: vec![Oid::of("blob", b"p")],
            author: person.clone(),
            committer: Person { offset_minutes: -420, ..person },
            message: "Changes\n".to_owned(),
        };
        let bytes = commit.write();
        assert!(String::from_utf8_lossy(&bytes).contains("author Dev <dev@example.com> 1700000000 +0530\n"));
        assert!(String::from_utf8_lossy(&bytes).contains("committer Dev <dev@example.com> 1700000000 -0700\n"));
        assert_eq!(Commit::parse(&bytes).expect("a commit"), commit);
    }

    #[test]
    fn a_line_which_names_no_person_is_no_person() {
        // A `>` before the `<`, no zone, a zone which starts with a letter of two bytes, too few digits, no number.
        for line in [
            "> x <",
            "a <b> 1 ",
            "a <b> 1 \u{e9}0530",
            "a <b> 1 +5",
            "a <b> 1 +05\u{e9}0",
            "a <b> x +0530",
            "<b> 1 +0530",
            " <> ",
            "",
        ] {
            assert_eq!(Person::parse(line), None, "{line:?}");
        }
        assert_eq!(
            Person::parse("a b <c@d> -5 -0130").map(|person| (person.name, person.timestamp, person.offset_minutes)),
            Some(("a b".to_owned(), -5, -90))
        );
        // The commit which has such a line is no commit.
        let tree = Oid::of("tree", b"");
        for author in ["> x <", "a <b> 1 "] {
            let bytes = format!("tree {tree}\nauthor {author}\ncommitter a <b> 1 +0000\n\nm\n");
            assert_eq!(
                Commit::parse(bytes.as_bytes()).expect_err("refused").to_string(),
                "The commit object is malformed."
            );
        }
    }
}
