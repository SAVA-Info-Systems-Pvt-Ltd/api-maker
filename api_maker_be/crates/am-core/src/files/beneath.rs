//! What is in a folder other programs write to at any moment, for a server which reads it, sends it and removes it : the
//! folder of the uploads of an account, which the code in its sandboxes sees as its own.
//!
//! A path which was looked at is not the path which is opened a moment later : in between, a program puts a link in the
//! place of a folder or of a file, and the server opens, writes or removes what the link leads to, anywhere on its
//! machine. So nothing here is reached by its path. The folder is held open, every folder on the way is opened from
//! the one before it, and the system is never told to follow a link. A link which stays in the folder is followed here,
//! a step at a time, the same way ; one which leads out of it leads nowhere.
//!
//! Only files are read, and only folders are gone into. A pipe or a socket of the code is as good as not there : opening
//! a pipe waits for somebody to write to it.
//!
//! (Where the system has no such calls, on Windows, a path is checked and then used, as it was everywhere before.)

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How many links are followed on one way : more of them lead round in a circle.
const MOST_LINKS: usize = 40;
/// How many folders are gone down into. A program can make thousands of them in one another, which each take a part of
/// the stack and an open file here.
const MOST_FOLDERS: usize = 128;

/// Why something in a folder is not reached.
#[derive(Debug)]
pub(crate) enum Lost {
    /// The way leads out of the folder.
    Outside,
    /// What the system says : it is not there, it can not be read.
    Said(io::Error),
}

impl From<io::Error> for Lost {
    fn from(error: io::Error) -> Self {
        Self::Said(error)
    }
}

impl Lost {
    /// Nothing is there.
    pub(crate) fn is_nothing(&self) -> bool {
        matches!(self, Self::Said(error) if error.kind() == io::ErrorKind::NotFound)
    }
}

/// What a zip file says of a file, a folder or a link.
#[derive(Debug, Clone, Copy)]
pub(crate) struct About {
    pub(crate) modified: SystemTime,
    /// The rights of Unix (`0o644`).
    pub(crate) rights: u32,
    pub(crate) length: u64,
}

/// What is under a name of a folder.
#[derive(Debug)]
pub(crate) enum Thing {
    /// A file, open to be read.
    File(std::fs::File, About),
    Folder(Folder, About),
    /// A link, and where it leads as it was written. Nobody followed it.
    Link(PathBuf, About),
}

pub(crate) use system::Folder;

/// The parts of a path which leads from a folder to something in it. `None` for a path which starts at the root of the
/// machine : it names nothing in the folder.
fn parts_of(path: &Path) -> Option<Vec<OsString>> {
    let mut parts = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => parts.push(name.to_owned()),
            Component::ParentDir => parts.push(OsString::from("..")),
            Component::CurDir => {}
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts)
}

/// Something which is neither a file nor a folder is not there.
fn nothing() -> io::Error {
    io::Error::from(io::ErrorKind::NotFound)
}

#[cfg(unix)]
mod system {
    use std::collections::VecDeque;
    use std::os::fd::OwnedFd;
    use std::os::unix::ffi::{OsStrExt as _, OsStringExt as _};

    use rustix::fs::{self, AtFlags, Dir, FileType, Mode, OFlags};
    use rustix::io::Errno;

    use super::*;

    /// How a folder is opened : a folder and nothing else, no link.
    const FOLDER: OFlags = OFlags::RDONLY.union(OFlags::DIRECTORY).union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);

    /// A folder, held open.
    #[derive(Debug)]
    pub(crate) struct Folder(OwnedFd);

    impl About {
        fn of(found: &std::fs::Metadata) -> Self {
            use std::os::unix::fs::PermissionsExt as _;

            Self {
                modified: found.modified().unwrap_or_else(|_| SystemTime::now()),
                rights: found.permissions().mode() & 0o7777,
                length: found.len(),
            }
        }
    }

    impl Folder {
        /// The folder of a path of the server's own : links on the way to it are followed.
        pub(crate) fn of(path: &Path) -> io::Result<Self> {
            Ok(Self(fs::open(path, OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC, Mode::empty())?))
        }

        /// What a path leads to in the folder, the links on its way followed as far as they stay in it.
        ///
        /// # Errors
        ///
        /// See [`Lost`] : what is neither a file nor a folder is not there.
        pub(crate) fn at(&self, path: &Path) -> Result<Thing, Lost> {
            let (folder, name) = self.walk(path, false, true)?;
            Ok(folder.thing(&name)?.ok_or_else(nothing)?)
        }

        /// What is under a name of the folder itself, a link as the link it is. `None` : nothing, or what is neither a
        /// file, nor a folder, nor a link.
        pub(crate) fn thing(&self, name: &OsStr) -> io::Result<Option<Thing>> {
            let found = match fs::statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(found) => found,
                Err(Errno::NOENT) => return Ok(None),
                Err(error) => return Err(error.into()),
            };
            match FileType::from_raw_mode(found.st_mode) {
                FileType::RegularFile => {
                    // (A pipe which took the place of the file since then is opened without waiting, and is no file.)
                    let how = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
                    let file = std::fs::File::from(fs::openat(&self.0, name, how, Mode::empty())?);
                    let about = file.metadata()?;
                    Ok(about.is_file().then(|| Thing::File(file, About::of(&about))))
                }
                FileType::Directory => {
                    let folder = std::fs::File::from(fs::openat(&self.0, name, FOLDER, Mode::empty())?);
                    let about = About::of(&folder.metadata()?);
                    Ok(Some(Thing::Folder(Self(OwnedFd::from(folder)), about)))
                }
                FileType::Symlink => {
                    let to = fs::readlinkat(&self.0, name, Vec::new())?;
                    let about = About { modified: written_at(&found), rights: 0o777, length: 0 };
                    Ok(Some(Thing::Link(PathBuf::from(OsString::from_vec(to.into_bytes())), about)))
                }
                _ => Ok(None),
            }
        }

        /// The names in the folder, sorted.
        pub(crate) fn names(&self) -> io::Result<Vec<OsString>> {
            let mut names = Vec::new();
            for entry in Dir::read_from(&self.0)? {
                let entry = entry?;
                let name = entry.file_name().to_bytes();
                if name != b"." && name != b".." {
                    names.push(OsStr::from_bytes(name).to_owned());
                }
            }
            names.sort_unstable();
            Ok(names)
        }

        /// A new file in the folder, to be written and read. A name something is under already is an error : what is
        /// there is no file of the server.
        pub(crate) fn new_file(&self, name: &str) -> io::Result<std::fs::File> {
            let how = OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            Ok(std::fs::File::from(fs::openat(&self.0, name, how, Mode::from_raw_mode(0o666))?))
        }

        /// Puts a file of the folder itself in another place in it, in the place of the file which is there. The folders
        /// on the way are made.
        ///
        /// # Errors
        ///
        /// See [`Lost`]. Something which is no file is there ([`io::ErrorKind::AlreadyExists`]).
        pub(crate) fn place(&self, name: &str, path: &Path) -> Result<(), Lost> {
            let (folder, place) = self.walk(path, true, false)?;
            folder.is_free_for_a_file(&place)?;
            fs::renameat(&self.0, name, &folder.0, &*place).map_err(io::Error::from)?;
            Ok(())
        }

        /// Whether a file can be put in a place, as [`Self::place`] does it : the folders on the way are made.
        ///
        /// # Errors
        ///
        /// As of [`Self::place`].
        pub(crate) fn takes(&self, path: &Path) -> Result<(), Lost> {
            let (folder, place) = self.walk(path, true, false)?;
            folder.is_free_for_a_file(&place)
        }

        fn is_free_for_a_file(&self, name: &OsStr) -> Result<(), Lost> {
            match fs::statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(found) if FileType::from_raw_mode(found.st_mode) == FileType::RegularFile => Ok(()),
                Ok(_) => Err(io::Error::from(io::ErrorKind::AlreadyExists).into()),
                Err(Errno::NOENT) => Ok(()),
                Err(error) => Err(io::Error::from(error).into()),
            }
        }

        /// Gives a file of the folder itself a second name in another folder of the same disk, when nothing has that name
        /// there. What is no file gets none.
        pub(crate) fn link(&self, name: &OsStr, into: &Self) -> io::Result<()> {
            let found = fs::statat(&self.0, name, AtFlags::SYMLINK_NOFOLLOW)?;
            if FileType::from_raw_mode(found.st_mode) != FileType::RegularFile {
                return Err(nothing());
            }
            match fs::linkat(&self.0, name, &into.0, name, AtFlags::empty()) {
                Ok(()) | Err(Errno::EXIST) => Ok(()),
                Err(error) => Err(error.into()),
            }
        }

        /// Removes what is in a place of the folder : a file, a link and not what it leads to, a folder with what is in
        /// it. Never the folder itself. Nothing there is no error.
        ///
        /// # Errors
        ///
        /// See [`Lost`].
        pub(crate) fn remove(&self, path: &Path) -> Result<(), Lost> {
            let (folder, name) = match self.walk(path, false, false) {
                Err(lost) if lost.is_nothing() => return Ok(()),
                way => way?,
            };
            if name == "." {
                return Ok(());
            }
            // A folder which is too deep inside is moved here first, and removed after the rest.
            let mut waiting = vec![name];
            while let Some(name) = waiting.pop() {
                folder.remove_here(&name, &folder, 0, &mut waiting)?;
            }
            Ok(())
        }

        fn remove_here(&self, name: &OsStr, top: &Self, depth: usize, waiting: &mut Vec<OsString>) -> io::Result<()> {
            match fs::unlinkat(&self.0, name, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => return Ok(()),
                // A folder : Linux says that it is one, macOS that this is not allowed.
                Err(Errno::ISDIR | Errno::PERM) => {}
                Err(error) => return Err(error.into()),
            }
            if depth >= MOST_FOLDERS {
                waiting.push(self.lift(name, top)?);
                return Ok(());
            }
            let folder = Self(fs::openat(&self.0, name, FOLDER, Mode::empty())?);
            for inside in folder.names()? {
                folder.remove_here(&inside, top, depth + 1, waiting)?;
            }
            Ok(fs::unlinkat(&self.0, name, AtFlags::REMOVEDIR)?)
        }

        /// Moves a folder up into another one, under a name of its own : whoever goes through the folders meets it
        /// there, and not at the end of a way which is too long.
        fn lift(&self, name: &OsStr, top: &Self) -> io::Result<OsString> {
            let lifted = OsString::from(format!(".am-lifted-{}", uuid::Uuid::new_v4().simple()));
            fs::renameat(&self.0, name, &top.0, &*lifted)?;
            Ok(lifted)
        }

        /// Removes the files of the folder which nothing wrote to for `older_than`, and the folders in it which are empty
        /// then. A folder directly in it which is empty stays when `stays` says so of its name. What can not be removed is
        /// left : the rest goes all the same.
        pub(crate) fn sweep(&self, older_than: Duration, now: SystemTime, stays: &dyn Fn(&OsStr) -> bool) {
            self.sweep_in(self, older_than, now, 0, stays);
        }

        fn sweep_in(
            &self,
            top: &Self,
            older_than: Duration,
            now: SystemTime,
            depth: usize,
            stays: &dyn Fn(&OsStr) -> bool,
        ) {
            for name in self.names().unwrap_or_default() {
                let Ok(found) = fs::statat(&self.0, &*name, AtFlags::SYMLINK_NOFOLLOW) else { continue };
                if FileType::from_raw_mode(found.st_mode) == FileType::Directory {
                    if depth >= MOST_FOLDERS {
                        // Its turn comes with the next sweep.
                        let _ = self.lift(&name, top);
                        continue;
                    }
                    let Ok(folder) = fs::openat(&self.0, &*name, FOLDER, Mode::empty()).map(Self) else { continue };
                    folder.sweep_in(top, older_than, now, depth + 1, &|_| false);
                    if folder.names().is_ok_and(|names| names.is_empty()) && !stays(&name) {
                        let _ = fs::unlinkat(&self.0, &*name, AtFlags::REMOVEDIR);
                    }
                } else if written_at(&found) + older_than < now {
                    let _ = fs::unlinkat(&self.0, &*name, AtFlags::empty());
                }
            }
        }

        /// The folder which holds what a path leads to, and its name there. `make` : the folders on the way are made
        /// where there are none. `follow` : a link at the end of the way is followed too.
        fn walk(&self, path: &Path, make: bool, follow: bool) -> Result<(Self, OsString), Lost> {
            // The folders from this one to where the way is : `..` goes back along them, and never above this one.
            let mut way = vec![self.0.try_clone().map_err(Lost::Said)?];
            let mut rest: VecDeque<OsString> = parts_of(path).ok_or(Lost::Outside)?.into();
            let mut links = 0;
            while let Some(part) = rest.pop_front() {
                if part == ".." {
                    way.pop();
                    if way.is_empty() {
                        return Err(Lost::Outside);
                    }
                    continue;
                }
                let Some(here) = way.last() else { return Err(Lost::Outside) };
                let is_last = rest.is_empty();
                let found = match fs::statat(here, &*part, AtFlags::SYMLINK_NOFOLLOW) {
                    Ok(found) => Some(FileType::from_raw_mode(found.st_mode)),
                    Err(Errno::NOENT) => None,
                    Err(error) => return Err(io::Error::from(error).into()),
                };
                if found == Some(FileType::Symlink) && (follow || !is_last) {
                    links += 1;
                    if links > MOST_LINKS {
                        return Err(io::Error::from(Errno::LOOP).into());
                    }
                    let to = fs::readlinkat(here, &*part, Vec::new()).map_err(io::Error::from)?;
                    let to = parts_of(Path::new(OsStr::from_bytes(to.as_bytes()))).ok_or(Lost::Outside)?;
                    for part in to.into_iter().rev() {
                        rest.push_front(part);
                    }
                    continue;
                }
                if is_last {
                    let here = way.pop().ok_or(Lost::Outside)?;
                    return Ok((Self(here), part));
                }
                if found.is_none() {
                    if !make {
                        return Err(nothing().into());
                    }
                    match fs::mkdirat(here, &*part, Mode::from_raw_mode(0o777)) {
                        Ok(()) | Err(Errno::EXIST) => {}
                        Err(error) => return Err(io::Error::from(error).into()),
                    }
                }
                let next = fs::openat(here, &*part, FOLDER, Mode::empty()).map_err(io::Error::from)?;
                way.push(next);
            }
            // The way ended at a folder which is on it already.
            let here = way.pop().ok_or(Lost::Outside)?;
            Ok((Self(here), OsString::from(".")))
        }
    }

    /// When something was written to last.
    fn written_at(found: &fs::Stat) -> SystemTime {
        // (The kinds of these numbers differ from one system to the next.)
        #[allow(clippy::unnecessary_cast, clippy::cast_lossless, reason = "i64 on the systems this was written on")]
        let seconds = found.st_mtime as i64;
        match u64::try_from(seconds) {
            Ok(seconds) => SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
            Err(_) => SystemTime::UNIX_EPOCH,
        }
    }
}

#[cfg(not(unix))]
mod system {
    use super::*;

    /// A folder, by its path without links.
    #[derive(Debug)]
    pub(crate) struct Folder(PathBuf);

    impl About {
        fn of(found: &std::fs::Metadata) -> Self {
            Self {
                modified: found.modified().unwrap_or_else(|_| SystemTime::now()),
                rights: if found.is_dir() { 0o755 } else { 0o644 },
                length: found.len(),
            }
        }
    }

    impl Folder {
        pub(crate) fn of(path: &Path) -> io::Result<Self> {
            Ok(Self(std::fs::canonicalize(path)?))
        }

        pub(crate) fn at(&self, path: &Path) -> Result<Thing, Lost> {
            let real = std::fs::canonicalize(self.inside(path)?)?;
            if !real.starts_with(&self.0) {
                return Err(Lost::Outside);
            }
            Ok(Self::found(&real)?.ok_or_else(nothing)?)
        }

        pub(crate) fn thing(&self, name: &OsStr) -> io::Result<Option<Thing>> {
            Self::found(&self.0.join(name))
        }

        fn found(path: &Path) -> io::Result<Option<Thing>> {
            let found = match std::fs::symlink_metadata(path) {
                Ok(found) => found,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error),
            };
            let about = About::of(&found);
            Ok(if found.is_dir() {
                Some(Thing::Folder(Self(path.to_path_buf()), about))
            } else if found.is_file() {
                Some(Thing::File(std::fs::File::open(path)?, about))
            } else if found.file_type().is_symlink() {
                Some(Thing::Link(std::fs::read_link(path)?, about))
            } else {
                None
            })
        }

        pub(crate) fn names(&self) -> io::Result<Vec<OsString>> {
            let mut names: Vec<OsString> = std::fs::read_dir(&self.0)?
                .map(|entry| entry.map(|entry| entry.file_name()))
                .collect::<Result<_, _>>()?;
            names.sort_unstable();
            Ok(names)
        }

        pub(crate) fn new_file(&self, name: &str) -> io::Result<std::fs::File> {
            std::fs::File::options().read(true).write(true).create_new(true).open(self.0.join(name))
        }

        pub(crate) fn place(&self, name: &str, path: &Path) -> Result<(), Lost> {
            let place = self.free_for_a_file(path)?;
            Ok(std::fs::rename(self.0.join(name), place)?)
        }

        pub(crate) fn takes(&self, path: &Path) -> Result<(), Lost> {
            self.free_for_a_file(path).map(|_| ())
        }

        fn free_for_a_file(&self, path: &Path) -> Result<PathBuf, Lost> {
            let place = self.inside(path)?;
            if let Some(folder) = place.parent() {
                std::fs::create_dir_all(folder)?;
                if !std::fs::canonicalize(folder)?.starts_with(&self.0) {
                    return Err(Lost::Outside);
                }
            }
            match std::fs::symlink_metadata(&place) {
                Ok(found) if !found.is_file() => Err(io::Error::from(io::ErrorKind::AlreadyExists).into()),
                _ => Ok(place),
            }
        }

        pub(crate) fn link(&self, name: &OsStr, into: &Self) -> io::Result<()> {
            let from = self.0.join(name);
            if !std::fs::symlink_metadata(&from)?.is_file() {
                return Err(nothing());
            }
            match std::fs::hard_link(&from, into.0.join(name)) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                linked => linked,
            }
        }

        pub(crate) fn remove(&self, path: &Path) -> Result<(), Lost> {
            let place = self.inside(path)?;
            let (Some(folder), Some(name)) = (place.parent(), place.file_name()) else { return Ok(()) };
            if place == self.0 {
                return Ok(());
            }
            let folder = match std::fs::canonicalize(folder) {
                Ok(folder) => folder,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error.into()),
            };
            if !folder.starts_with(&self.0) {
                return Err(Lost::Outside);
            }
            let place = folder.join(name);
            match std::fs::symlink_metadata(&place) {
                Ok(found) if found.is_dir() => Ok(std::fs::remove_dir_all(&place)?),
                Ok(_) => Ok(std::fs::remove_file(&place)?),
                Err(_) => Ok(()),
            }
        }

        pub(crate) fn sweep(&self, older_than: Duration, now: SystemTime, stays: &dyn Fn(&OsStr) -> bool) {
            self.sweep_in(older_than, now, 0, stays);
        }

        fn sweep_in(&self, older_than: Duration, now: SystemTime, depth: usize, stays: &dyn Fn(&OsStr) -> bool) {
            for name in self.names().unwrap_or_default() {
                let place = self.0.join(&name);
                let Ok(found) = std::fs::symlink_metadata(&place) else { continue };
                if found.is_dir() {
                    let folder = Self(place.clone());
                    if depth < MOST_FOLDERS {
                        folder.sweep_in(older_than, now, depth + 1, &|_| false);
                    }
                    if folder.names().is_ok_and(|names| names.is_empty()) && !stays(&name) {
                        let _ = std::fs::remove_dir(&place);
                    }
                } else if found.modified().is_ok_and(|modified| modified + older_than < now) {
                    let _ = std::fs::remove_file(&place);
                }
            }
        }

        /// Where a path from the folder leads, before any link of it is followed.
        fn inside(&self, path: &Path) -> Result<PathBuf, Lost> {
            let mut place = self.0.clone();
            for part in parts_of(path).ok_or(Lost::Outside)? {
                if part == ".." {
                    place.pop();
                    if !place.starts_with(&self.0) {
                        return Err(Lost::Outside);
                    }
                } else {
                    place.push(part);
                }
            }
            Ok(place)
        }
    }

    /// (What only the ways of the other systems need.)
    const _: usize = MOST_LINKS;
}

#[cfg(test)]
#[path = "beneath_tests.rs"]
mod tests;
