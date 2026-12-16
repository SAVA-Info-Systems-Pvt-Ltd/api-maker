//! Names the sources of the workspace : see `src/lib.rs`.

use std::path::{Path, PathBuf};

/// FNV-1a, 64 bit.
struct Hash(u64);

impl Hash {
    fn add(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        // Two pieces are not the same as one of both.
        self.0 ^= 0xff;
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }
}

/// Every file below a folder, by its path from the root of the workspace, sorted.
fn files_below(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        // What an editor or a system leaves behind is no source.
        if name.starts_with('.') || name == "node_modules" || name == "target" {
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
    let Some(root) = manifest.parent().and_then(Path::parent) else {
        println!("cargo:rustc-env=AM_BUILD=0000000000000000");
        return;
    };
    let mut files = Vec::new();
    for manifest in ["Cargo.toml", "Cargo.lock"] {
        files.push(root.join(manifest));
        println!("cargo:rerun-if-changed={}", root.join(manifest).display());
    }
    // The sources of every crate, and of the drivers which are changed copies : not their tests, which are no part
    // of a program.
    for group in ["crates", "vendor"] {
        let Ok(members) = std::fs::read_dir(root.join(group)) else { continue };
        for member in members.flatten().map(|member| member.path()).filter(|member| member.is_dir()) {
            for part in ["src", "assets", "Cargo.toml", "build.rs"] {
                let path = member.join(part);
                if path.is_dir() {
                    files_below(&path, &mut files);
                } else if path.is_file() {
                    files.push(path.clone());
                }
                if path.exists() {
                    println!("cargo:rerun-if-changed={}", path.display());
                }
            }
        }
    }
    files.sort();
    let mut hash = Hash(0xcbf2_9ce4_8422_2325);
    for file in &files {
        let Ok(content) = std::fs::read(file) else { continue };
        let named = file.strip_prefix(root).unwrap_or(file);
        // The same name on every machine : the parts of the path, whatever separates them.
        let named: Vec<String> =
            named.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect();
        hash.add(named.join("/").as_bytes());
        hash.add(&content);
    }
    println!("cargo:rustc-env=AM_BUILD={:016x}", hash.0);
}
