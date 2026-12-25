//! What the build script of a crate packs its files with.

use std::path::{Component, Path, PathBuf};

use crate::{AS_IT_IS, BROTLI};

/// Packs files of a crate for [`packed!`](crate::packed) : `paths`, from the folder of the crate, are files, or folders
/// with every file below them. They are left in `$OUT_DIR/packed`, below the same paths (`../` is left out of the path of
/// a file of another crate).
///
/// A build which is not optimized (`cargo test`, the profiles `dev` and `fast`) takes them as they are : packing them
/// takes some seconds, for each change of one of them.
///
/// # Panics
///
/// When a file can not be read or written : the build fails with it.
#[expect(clippy::print_stdout, reason = "how a build script speaks to cargo")]
pub fn pack(paths: &[&str]) {
    let of_the_build = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is set for a build script"));
    let from = PathBuf::from(of_the_build("CARGO_MANIFEST_DIR"));
    let to = PathBuf::from(of_the_build("OUT_DIR")).join("packed");
    let packs = of_the_build("OPT_LEVEL") != "0";
    for path in paths {
        println!("cargo::rerun-if-changed={path}");
        let mut files = Vec::new();
        files_at(&from.join(path), &mut files);
        assert!(!files.is_empty(), "{path} has no file to pack");
        for file in files {
            let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{} : {error}", file.display()));
            write(&to.join(named(file.strip_prefix(&from).unwrap_or(&file))), &left(&bytes, packs));
        }
    }
}

/// Every file at a path : itself, or the ones below a folder. What an editor, a system or the tools of a language leave
/// behind is none.
fn files_at(path: &Path, found: &mut Vec<PathBuf>) {
    if !path.is_dir() {
        found.push(path.to_path_buf());
        return;
    }
    let entries = std::fs::read_dir(path).unwrap_or_else(|error| panic!("{} : {error}", path.display()));
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with('.') && !["node_modules", "target", "__pycache__"].contains(&&*name) {
            files_at(&entry.path(), found);
        }
    }
}

/// The path a file is asked for by : without the way out of the folder of the crate.
fn named(path: &Path) -> PathBuf {
    path.components().filter(|part| matches!(part, Component::Normal(_))).collect()
}

/// What a program takes of a file : how it is in it, then the file, packed when that takes less place.
pub(crate) fn left(file: &[u8], packs: bool) -> Vec<u8> {
    let as_it_is = || [&[AS_IT_IS], file].concat();
    let Some(size) = u32::try_from(file.len()).ok().filter(|_| packs) else { return as_it_is() };
    let mut packed = vec![BROTLI];
    packed.extend_from_slice(&size.to_le_bytes());
    let best = brotli::enc::BrotliEncoderParams { quality: 11, lgwin: 24, size_hint: file.len(), ..Default::default() };
    match brotli::BrotliCompress(&mut &*file, &mut packed, &best) {
        Ok(_) if packed.len() < file.len() => packed,
        _ => as_it_is(),
    }
}

/// Written only when it is another one : what is built with it stays as it is.
fn write(to: &Path, bytes: &[u8]) {
    if std::fs::read(to).is_ok_and(|there| there == bytes) {
        return;
    }
    let done = std::fs::create_dir_all(to.parent().unwrap_or(to)).and_then(|()| std::fs::write(to, bytes));
    if let Err(error) = done {
        panic!("{} could not be written : {error}", to.display());
    }
}
