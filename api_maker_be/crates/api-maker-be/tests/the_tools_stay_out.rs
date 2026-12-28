//! The compilers, the parser and the libraries the server starts as the program `am_tools` stay out of the server and
//! of the agents of its sandboxes : the crates they are made of are no dependency of either, whatever is built with
//! them. No crate of swc at all : those programs read no code, they are told what code is (crate `am-code`) and ask
//! `am_tools` for the rest.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::process::Command;

/// The crates of `am_tools` : its own, the readers of code, the encoders of images. And every crate of swc
/// ([`is_of_the_tools`]).
const OF_THE_TOOLS: [&str; 6] = ["am-tools", "am-tsc", "am-parse", "mozjpeg", "webp", "libwebp-sys"];

/// Whether a crate is one of `am_tools` : one of [`OF_THE_TOOLS`], or a crate of swc (`swc`, `swc_common`,
/// `swc_ecma_parser`…).
fn is_of_the_tools(name: &str) -> bool {
    OF_THE_TOOLS.contains(&name) || name == "swc" || name.starts_with("swc_")
}

/// The names of the crates one of the packages of the workspace is built with, as cargo builds it alone.
fn crates_of(packages: &[&str]) -> Vec<String> {
    let mut command = Command::new(env!("CARGO"));
    command.current_dir(env!("CARGO_MANIFEST_DIR"));
    command.args(["tree", "--offline", "--locked", "-e", "normal", "--prefix", "none", "--format", "{p}"]);
    for package in packages {
        command.args(["-p", package]);
    }
    let output = command.output().expect("cargo runs");
    assert!(output.status.success(), "cargo tree : {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
        .collect()
}

#[test]
fn the_server_has_no_crate_of_the_tools() {
    let crates = crates_of(&["api-maker-be"]);
    assert!(crates.iter().any(|name| name == "am-code"), "the server is told what code is : {crates:?}");
    let found: Vec<&String> = crates.iter().filter(|name| is_of_the_tools(name)).collect();
    assert!(found.is_empty(), "the server is built with {found:?} : they are the program am_tools'");
}

#[test]
fn the_program_of_the_tools_has_them() {
    let crates = crates_of(&["am-tools"]);
    for name in ["am-tsc", "am-parse", "swc", "swc_ecma_parser"] {
        assert!(crates.iter().any(|known| known == name), "am_tools is built with {name} : {crates:?}");
    }
}

#[test]
fn the_doors_of_the_agents_hold_no_core() {
    // A package holds the core once, in the library of functions of C : a door which came to link it again would be
    // 30 MB of the package, in each of three files.
    for door in ["am-napi"] {
        let crates = crates_of(&[door]);
        assert!(crates.iter().any(|name| name == "am-door"), "{door} reaches the core through am-door : {crates:?}");
        for core in ["am-core", "am-embed", "am-sandbox", "mimalloc"] {
            assert!(!crates.iter().any(|name| name == core), "{door} is built with {core}");
        }
    }
    assert!(crates_of(&["am-ffi"]).iter().any(|name| name == "am-embed"), "the core is the library of functions of C");
}

#[test]
fn only_one_library_of_cryptography_is_built_in() {
    for program in ["api-maker-be", "am-ffi"] {
        let crates = crates_of(&[program]);
        assert!(crates.iter().any(|name| name == "ring"), "{program} : {crates:?}");
        for other in ["aws-lc-rs", "aws-lc-sys", "openssl", "openssl-sys"] {
            assert!(!crates.iter().any(|name| name == other), "{program} is built with {other}");
        }
    }
}

#[test]
fn the_crates_of_the_delivered_profile_are_crates_of_the_workspace() {
    // A crate which left the workspace or changed its name would be built for its size in silence.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest");
    let lock = std::fs::read_to_string(root.join("Cargo.lock")).expect("the lock file");
    let listed: Vec<&str> = manifest
        .split("[profile.dist.package]")
        .nth(1)
        .expect("the crates of the profile dist")
        .lines()
        .take_while(|line| !line.starts_with('['))
        .filter(|line| line.contains("opt-level"))
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert!(listed.contains(&"tokio") && listed.len() > 50, "{listed:?}");
    for name in &listed {
        assert!(
            lock.contains(&format!("name = \"{name}\"\n")),
            "the profile dist names {name}, which is no crate here"
        );
    }
    // Cargo does not strip a crate which is named there of its symbols : what links a program stays out of the list.
    for linked in ["api-maker-be", "am-tools", "am-ffi", "am-napi", "am-agent"] {
        assert!(!listed.contains(&linked), "{linked} links a program : the profile dist would leave its symbols in");
    }
}

#[test]
fn the_profile_of_a_release_in_minutes_says_itself_in_how_many_units_a_crate_is_compiled() {
    // `quick` inherits the crates of `dist` : one which has a few units there would have as few in `quick`, where a changed
    // line would then compile a quarter of am-core instead of its module.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).expect("the manifest");
    let units_of = |profile: &str| -> Vec<String> {
        let crates =
            manifest.split(&format!("\n[profile.{profile}.package]\n")).nth(1).expect("the crates of the profile");
        crates
            .lines()
            .take_while(|line| !line.starts_with('['))
            .filter(|line| !line.starts_with('#') && line.contains("codegen-units"))
            .filter_map(|line| line.split_whitespace().next().map(str::to_owned))
            .collect()
    };
    let (dist, quick) = (units_of("dist"), units_of("quick"));
    assert!(dist.iter().any(|name| name == "am-core"), "{dist:?}");
    for name in &dist {
        assert!(quick.contains(name), "the profile quick takes the units {name} has in dist : {quick:?}");
    }
}

#[test]
fn the_agents_of_the_sandboxes_have_no_crate_of_the_tools() {
    for library in ["am-napi", "am-ffi"] {
        let crates = crates_of(&[library]);
        let found: Vec<&String> = crates.iter().filter(|name| is_of_the_tools(name)).collect();
        assert!(found.is_empty(), "{library} is built with {found:?} : they are the program am_tools'");
    }
}
