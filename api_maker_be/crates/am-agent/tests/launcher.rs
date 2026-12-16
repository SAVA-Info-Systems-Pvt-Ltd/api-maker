//! The launcher is the whole program of a container, and the server tells it from its other programs by what it does
//! not carry (`am_sandbox::agent::refusal`) : the name of the sources of API Maker's core, which the server and the
//! agent libraries carry (crate `am-build`). It depends on the standard library alone.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

/// What the name of the sources stands behind in a program which carries it (`am_build::MARK`).
const BUILD_MARK: &[u8] = b"AM-BUILD-NAME:";

#[test]
fn the_launcher_carries_no_name_of_the_sources_of_the_core() {
    let program = std::fs::read(env!("CARGO_BIN_EXE_am_agent")).expect("the launcher cargo built");
    assert!(program.len() > 1000, "a program");
    assert!(
        !program.windows(BUILD_MARK.len()).any(|window| window == BUILD_MARK),
        "am_agent carries the mark of a build of the core : the server would refuse it as the program of a container"
    );
}

#[test]
fn the_launcher_depends_on_the_standard_library_alone() {
    let manifest = include_str!("../Cargo.toml");
    let dependencies =
        manifest.split("\n[").find(|table| table.starts_with("dependencies]")).expect("a table of dependencies, empty");
    let named: Vec<&str> =
        dependencies.lines().skip(1).map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect();
    assert!(named.is_empty(), "the launcher is compiled by rustc alone inside a container : {named:?}");
}
