//! The archives of the builds of the languages, unpacked into a folder : nothing of an archive lands outside of it.
//!
//! An entry is written below the folder only : one whose path climbs out of it (`..`, a root, a drive), or goes
//! through a link the archive made, is refused, and so is a link which points outside of the folder. What runs keeps
//! the right to run (the mode of an entry). The leading folders of the entries are left out (`strip`) : `node-v24…/bin/
//! node` is `bin/node` of the folder.

use std::collections::HashSet;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

/// The path below the folder of an entry named `name`, without its first `strip` folders. `None` for an entry which
/// is one of those folders, and for a name which climbs out of the folder.
fn below(name: &Path, strip: usize) -> Result<Option<PathBuf>, String> {
    let mut parts = Vec::new();
    for component in name.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("the archive holds '{}', which is outside of its folder", name.display()));
            }
        }
    }
    if parts.len() <= strip {
        return Ok(None);
    }
    Ok(Some(parts[strip..].iter().collect()))
}

/// Whether a path below the folder goes through one of the links the archive made.
fn through_a_link(relative: &Path, links: &HashSet<PathBuf>) -> bool {
    let mut at = PathBuf::new();
    for component in relative.components() {
        at.push(component);
        if links.contains(&at) {
            return true;
        }
    }
    false
}

/// Whether a link at `relative` (below the folder) which points at `target` stays in the folder.
fn link_stays_inside(relative: &Path, target: &Path) -> bool {
    if target.is_absolute() || target.components().any(|component| matches!(component, Component::Prefix(_))) {
        return false;
    }
    // Where the link is, then each part of where it points.
    let mut depth: i64 = i64::try_from(relative.components().count()).unwrap_or(i64::MAX) - 1;
    for component in target.components() {
        match component {
            Component::ParentDir => depth -= 1,
            Component::Normal(_) => depth += 1,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    true
}

/// Makes the folder of a file.
fn parent_of(file: &Path) -> Result<(), String> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{} could not be made : {error}", parent.display()))?;
    }
    Ok(())
}

/// Gives a file the mode the archive says : whether it runs.
#[cfg(unix)]
fn set_mode(file: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt as _;
    let mode = if mode & 0o111 != 0 { 0o755 } else { 0o644 };
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode))
        .map_err(|error| format!("{} : {error}", file.display()))
}

#[cfg(not(unix))]
fn set_mode(_file: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}

/// Makes a link of the archive.
#[cfg(unix)]
fn make_link(target: &Path, at: &Path) -> Result<(), String> {
    let _ = std::fs::remove_file(at);
    std::os::unix::fs::symlink(target, at).map_err(|error| format!("{} could not be linked : {error}", at.display()))
}

/// Windows : a link of the archive becomes a copy of what it points at, once the archive is unpacked
/// ([`copy_links`]) ; nothing is made now.
#[cfg(not(unix))]
fn make_link(_target: &Path, _at: &Path) -> Result<(), String> {
    Ok(())
}

/// Writes what a reader holds into a new file.
fn write_file(reader: &mut dyn Read, file: &Path) -> Result<(), String> {
    parent_of(file)?;
    let _ = std::fs::remove_file(file);
    let mut out = File::create(file).map_err(|error| format!("{} could not be written : {error}", file.display()))?;
    std::io::copy(reader, &mut out).map_err(|error| format!("{} could not be written : {error}", file.display()))?;
    Ok(())
}

/// What is left to do once every entry of an archive is written : the hard links, which name files the archive may
/// hold further on, and the links of Windows, made as copies.
#[derive(Default)]
struct Later {
    /// A file which is another one of the folder : the path of the copy, and the one of the file.
    copies: Vec<(PathBuf, PathBuf)>,
}

impl Later {
    fn finish(self, folder: &Path) -> Result<(), String> {
        for (copy, of) in self.copies {
            let (copy, of) = (folder.join(copy), folder.join(of));
            parent_of(&copy)?;
            std::fs::copy(&of, &copy).map_err(|error| format!("{} could not be copied : {error}", of.display()))?;
        }
        Ok(())
    }
}

/// Unpacks a tar archive compressed with gzip into `folder`, without the first `strip` folders of its entries.
///
/// # Errors
///
/// An archive which can not be read, an entry outside of the folder, a file which can not be written.
pub fn tar_gz(archive: &Path, folder: &Path, strip: usize) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| format!("{} could not be read : {error}", archive.display()))?;
    let reader = flate2::read::GzDecoder::new(BufReader::with_capacity(1 << 20, file));
    let mut tar = tar::Archive::new(reader);
    let mut links: HashSet<PathBuf> = HashSet::new();
    let mut later = Later::default();
    let entries = tar.entries().map_err(|error| format!("{} is no archive : {error}", archive.display()))?;
    for entry in entries {
        let mut entry = entry.map_err(|error| format!("{} could not be read : {error}", archive.display()))?;
        let name = entry.path().map_err(|error| format!("a name of {} : {error}", archive.display()))?.into_owned();
        let Some(relative) = below(&name, strip)? else { continue };
        if through_a_link(&relative, &links) {
            return Err(format!("the archive holds '{}', below a link it made", name.display()));
        }
        let at = folder.join(&relative);
        let kind = entry.header().entry_type();
        if kind.is_dir() {
            std::fs::create_dir_all(&at).map_err(|error| format!("{} could not be made : {error}", at.display()))?;
        } else if kind.is_symlink() {
            let target = entry
                .link_name()
                .map_err(|error| format!("a link of {} : {error}", archive.display()))?
                .ok_or_else(|| format!("the link '{}' points at nothing", name.display()))?
                .into_owned();
            if !link_stays_inside(&relative, &target) {
                return Err(format!("the link '{}' points outside of the folder", name.display()));
            }
            parent_of(&at)?;
            make_link(&target, &at)?;
            links.insert(relative.clone());
            if !cfg!(unix) {
                let of = relative.parent().map_or_else(|| target.clone(), |parent| parent.join(&target));
                later.copies.push((relative, of));
            }
        } else if kind.is_hard_link() {
            let target = entry
                .link_name()
                .map_err(|error| format!("a link of {} : {error}", archive.display()))?
                .ok_or_else(|| format!("the link '{}' points at nothing", name.display()))?
                .into_owned();
            let Some(of) = below(&target, strip)? else { continue };
            later.copies.push((relative, of));
        } else if kind.is_file() || kind == tar::EntryType::Continuous {
            let mode = entry.header().mode().unwrap_or(0o644);
            write_file(&mut entry, &at)?;
            set_mode(&at, mode)?;
        }
        // What else an archive holds (devices, pipes) is no part of a build.
    }
    later.finish(folder)
}

/// The type of a file of Unix in the mode of an entry of a zip archive (`S_IFLNK`).
const LINK_TYPE: u32 = 0o120_000;
const TYPE_MASK: u32 = 0o170_000;

/// Unpacks a zip archive into `folder`, without the first `strip` folders of its entries.
///
/// # Errors
///
/// An archive which can not be read, an entry outside of the folder, a file which can not be written.
pub fn zip(archive: &Path, folder: &Path, strip: usize) -> Result<(), String> {
    let file = File::open(archive).map_err(|error| format!("{} could not be read : {error}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(BufReader::with_capacity(1 << 20, file))
        .map_err(|error| format!("{} is no archive : {error}", archive.display()))?;
    let mut links: HashSet<PathBuf> = HashSet::new();
    let mut later = Later::default();
    for index in 0..zip.len() {
        let mut entry =
            zip.by_index(index).map_err(|error| format!("{} could not be read : {error}", archive.display()))?;
        let name = entry.name().map_err(|error| format!("a name of {} : {error}", archive.display()))?;
        let name = PathBuf::from(name.replace('\\', "/"));
        let Some(relative) = below(&name, strip)? else { continue };
        if through_a_link(&relative, &links) {
            return Err(format!("the archive holds '{}', below a link it made", name.display()));
        }
        let at = folder.join(&relative);
        let mode = entry.unix_mode();
        if entry.is_dir() {
            std::fs::create_dir_all(&at).map_err(|error| format!("{} could not be made : {error}", at.display()))?;
        } else if mode.is_some_and(|mode| mode & TYPE_MASK == LINK_TYPE) {
            let mut target = String::new();
            entry.read_to_string(&mut target).map_err(|error| format!("a link of {} : {error}", archive.display()))?;
            let target = PathBuf::from(target);
            if !link_stays_inside(&relative, &target) {
                return Err(format!("the link '{}' points outside of the folder", name.display()));
            }
            parent_of(&at)?;
            make_link(&target, &at)?;
            links.insert(relative.clone());
            if !cfg!(unix) {
                let of = relative.parent().map_or_else(|| target.clone(), |parent| parent.join(&target));
                later.copies.push((relative, of));
            }
        } else {
            write_file(&mut entry, &at)?;
            set_mode(&at, mode.unwrap_or(0o644))?;
        }
    }
    later.finish(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of the test.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("am-core-unpack-{name}-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&folder).expect("a folder");
        folder
    }

    /// A tar archive compressed with gzip of these entries : a file (`Some(text)`, `mode`), a folder (`None`), or a
    /// link (`Some(target)` with `link`).
    fn tar_of(file: &Path, entries: &[(&str, Option<&str>, u32, bool)]) {
        let out = File::create(file).expect("an archive");
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(out, flate2::Compression::fast()));
        for (name, content, mode, link) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_mode(*mode);
            match (content, link) {
                (Some(target), true) => {
                    header.set_entry_type(tar::EntryType::Symlink);
                    header.set_size(0);
                    builder.append_link(&mut header, name, target).expect("a link");
                }
                (Some(text), false) => {
                    header.set_size(u64::try_from(text.len()).expect("small"));
                    header.set_entry_type(tar::EntryType::Regular);
                    builder.append_data(&mut header, name, text.as_bytes()).expect("a file");
                }
                (None, _) => {
                    header.set_entry_type(tar::EntryType::Directory);
                    header.set_size(0);
                    builder.append_data(&mut header, name, std::io::empty()).expect("a folder");
                }
            }
        }
        builder.into_inner().expect("written").finish().expect("compressed");
    }

    /// A tar archive with one entry of a raw name : what `tar::Builder` refuses to write (`../`).
    fn tar_with_raw_name(file: &Path, name: &str) {
        let out = File::create(file).expect("an archive");
        let mut builder = tar::Builder::new(flate2::write::GzEncoder::new(out, flate2::Compression::fast()));
        let mut header = tar::Header::new_old();
        header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
        header.set_size(2);
        header.set_mode(0o644);
        header.set_entry_type(tar::EntryType::Regular);
        header.set_cksum();
        builder.append(&header, &b"no"[..]).expect("an entry");
        builder.into_inner().expect("written").finish().expect("compressed");
    }

    #[test]
    fn an_archive_is_unpacked_without_its_first_folders_and_what_runs_still_runs() {
        let work = folder("tar");
        let archive = work.join("node.tar.gz");
        tar_of(
            &archive,
            &[
                ("node-v24/", None, 0o755, false),
                ("node-v24/bin/node", Some("#!/bin/sh\necho v24\n"), 0o755, false),
                ("node-v24/lib/node_modules/npm/bin/npm-cli.js", Some("npm"), 0o644, false),
                ("node-v24/bin/npm", Some("../lib/node_modules/npm/bin/npm-cli.js"), 0o777, true),
                ("./node-v24/README.md", Some("read me"), 0o644, false),
            ],
        );
        let into = work.join("out");
        tar_gz(&archive, &into, 1).expect("unpacked");
        assert_eq!(std::fs::read_to_string(into.join("bin/node")).expect("node"), "#!/bin/sh\necho v24\n");
        assert_eq!(std::fs::read_to_string(into.join("README.md")).expect("the read me"), "read me");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |file: &str| std::fs::metadata(into.join(file)).expect("there").permissions().mode() & 0o777;
            assert_eq!(mode("bin/node"), 0o755);
            assert_eq!(mode("lib/node_modules/npm/bin/npm-cli.js"), 0o644);
            // The link stays a link, and reaches what it points at.
            assert!(std::fs::symlink_metadata(into.join("bin/npm")).expect("there").file_type().is_symlink());
            assert_eq!(std::fs::read_to_string(into.join("bin/npm")).expect("through the link"), "npm");
        }
        let _ = std::fs::remove_dir_all(work);
    }

    #[test]
    fn nothing_of_an_archive_lands_outside_of_its_folder() {
        let work = folder("escape");
        let into = work.join("out");
        // A name which climbs out.
        let climbing = work.join("climbing.tar.gz");
        tar_with_raw_name(&climbing, "../escaped.txt");
        let said = tar_gz(&climbing, &into, 0).expect_err("refused");
        assert!(said.contains("outside of its folder"), "{said}");
        assert!(!work.join("escaped.txt").exists());
        // A link which points outside, and a file written through a link the archive made.
        let outside = work.join("outside.tar.gz");
        tar_of(&outside, &[("a/passwd", Some("/etc/passwd"), 0o777, true)]);
        assert!(tar_gz(&outside, &into, 0).expect_err("refused").contains("points outside"));
        let up = work.join("up.tar.gz");
        tar_of(&up, &[("a/b/up", Some("../../.."), 0o777, true)]);
        assert!(tar_gz(&up, &into, 0).expect_err("refused").contains("points outside"));
        let through = work.join("through.tar.gz");
        tar_of(&through, &[("x/dir", Some("."), 0o777, true), ("x/dir/file.txt", Some("text"), 0o644, false)]);
        assert!(tar_gz(&through, &into, 0).expect_err("refused").contains("below a link"));
        let _ = std::fs::remove_dir_all(work);
    }

    #[test]
    fn a_zip_archive_is_unpacked_the_same_way() {
        use std::io::Write as _;
        let work = folder("zip");
        let archive = work.join("bun.zip");
        {
            let mut zip = zip::ZipWriter::new(File::create(&archive).expect("an archive"));
            let options = zip::write::SimpleFileOptions::default().unix_permissions(0o755);
            zip.add_directory("bun-darwin-aarch64/", options).expect("a folder");
            zip.start_file("bun-darwin-aarch64/bun", options).expect("a file");
            zip.write_all(b"bun").expect("written");
            zip.start_file("bun-darwin-aarch64/notes.txt", options.unix_permissions(0o644)).expect("a file");
            zip.write_all(b"notes").expect("written");
            zip.finish().expect("finished");
        }
        let into = work.join("out");
        zip(&archive, &into, 1).expect("unpacked");
        assert_eq!(std::fs::read_to_string(into.join("bun")).expect("bun"), "bun");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(into.join("bun")).expect("there").permissions().mode() & 0o777;
            assert_eq!(mode, 0o755);
        }
        // An entry which climbs out.
        let climbing = work.join("climbing.zip");
        {
            let mut zip = zip::ZipWriter::new(File::create(&climbing).expect("an archive"));
            zip.start_file("../escaped.txt", zip::write::SimpleFileOptions::default()).expect("a file");
            zip.write_all(b"no").expect("written");
            zip.finish().expect("finished");
        }
        assert!(zip(&climbing, &into, 0).expect_err("refused").contains("outside of its folder"));
        assert!(!work.join("escaped.txt").exists());
        let _ = std::fs::remove_dir_all(work);
    }

    #[test]
    fn a_link_stays_inside_when_what_it_points_at_does() {
        assert!(link_stays_inside(Path::new("bin/npm"), Path::new("../lib/npm-cli.js")));
        assert!(link_stays_inside(Path::new("bin/bunx"), Path::new("bun")));
        assert!(!link_stays_inside(Path::new("bin/npm"), Path::new("../../etc")));
        assert!(!link_stays_inside(Path::new("npm"), Path::new("/usr/bin/env")));
        assert!(!link_stays_inside(Path::new("a"), Path::new("..")));
    }
}
