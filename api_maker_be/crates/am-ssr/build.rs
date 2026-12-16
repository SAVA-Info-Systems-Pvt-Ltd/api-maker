//! Puts the templates (`templates/`) into the binary : `$OUT_DIR/templates.rs` lists every file below the folder,
//! by its path, with its bytes (`include_bytes!`). See `src/templates.rs`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// Every file below a folder, sorted : what an editor or a system leaves behind is left out.
fn files_below(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || name == "node_modules" {
            continue;
        }
        if path.is_dir() {
            files_below(&path, found);
        } else {
            found.push(path);
        }
    }
}

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let root = manifest.join("templates");
    println!("cargo:rerun-if-changed=templates");
    let mut files = Vec::new();
    files_below(&root, &mut files);
    files.sort();
    let mut out = String::from(
        "/// Every file of `templates/`, by its path below it, with its bytes.\nstatic FILES: &[(&str, &[u8])] = &[\n",
    );
    for file in &files {
        let Ok(relative) = file.strip_prefix(&root) else { continue };
        let relative =
            relative.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        let _ = writeln!(out, "    ({relative:?}, include_bytes!({:?})),", file.to_string_lossy());
    }
    out.push_str("];\n");
    let target = PathBuf::from(std::env::var_os("OUT_DIR").unwrap_or_default()).join("templates.rs");
    if std::fs::read_to_string(&target).ok().as_deref() != Some(out.as_str())
        && let Err(error) = std::fs::write(&target, out)
    {
        panic!("{} could not be written : {error}", target.display());
    }
}
