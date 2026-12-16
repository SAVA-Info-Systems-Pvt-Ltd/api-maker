//! The files of the sandboxes as a release delivers them : `AM_TEST_SANDBOX_PACKAGE` names the folder of an unpacked
//! sandbox package (`@sava-info-systems/api-maker-sandbox-linux-<arch>`, what the `sandbox` folder of an
//! installation on a Mac or Windows holds) or of a Linux package. The launcher `am_agent` is taken as the program of
//! the containers of its machine ; the agent libraries are cores of that machine and never that program ; the server
//! (`api_maker_be`, in a Linux package only) is never that program either. A sandbox package holds the launcher and
//! the four libraries, and nothing of the server or of the admin panel. Nothing is done without the variable.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use std::path::{Path, PathBuf};

use am_sandbox::agent::{Core, CoreKind, Machine, refusal};

/// The folder of the files, when the test is given one.
fn package() -> Option<PathBuf> {
    std::env::var_os("AM_TEST_SANDBOX_PACKAGE").filter(|folder| !folder.is_empty()).map(PathBuf::from)
}

/// The machine a program of Linux is for.
fn machine_of(program: &[u8]) -> Machine {
    [Machine::Arm64, Machine::Amd64]
        .into_iter()
        .find(|machine| machine.runs(program))
        .expect("the launcher is a program of Linux for 64 bit ARM or Intel")
}

/// The names of the files of a folder, sorted.
fn names_in(folder: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the folder can be read")
        .map(|entry| entry.expect("an entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn the_launcher_of_a_release_is_the_program_of_the_containers_and_nothing_else_is() {
    let Some(folder) = package() else { return };
    let launcher = std::fs::read(folder.join("am_agent")).expect("the package holds am_agent");
    let machine = machine_of(&launcher);
    assert_eq!(refusal(&launcher, machine), None, "the launcher is taken for {machine:?}");
    let other = if machine == Machine::Arm64 { Machine::Amd64 } else { Machine::Arm64 };
    assert!(refusal(&launcher, other).is_some(), "and not for the other machine");

    for kind in CoreKind::ALL {
        let file = folder.join(kind.delivered());
        let bytes = std::fs::read(&file).unwrap_or_else(|error| panic!("{} : {error}", file.display()));
        assert!(Core::of(bytes.clone(), machine).is_some(), "{} is a core for {machine:?}", file.display());
        let refused = refusal(&bytes, machine).unwrap_or_default();
        assert!(
            refused.contains("agent library"),
            "{} is never the program of a container : {refused}",
            file.display()
        );
    }

    let server = folder.join("api_maker_be");
    let names = names_in(&folder);
    if server.exists() {
        // A Linux package : the server of a Linux machine is in it, and is refused as the program of a container.
        let bytes = std::fs::read(&server).expect("the server can be read");
        assert_eq!(machine_of(&bytes), machine, "the server is built for the machine of its launcher");
        let refused = refusal(&bytes, machine).unwrap_or_default();
        assert!(refused.contains("linked dynamically"), "the server is never the program of a container : {refused}");
    } else {
        // A sandbox package : the launcher and the four libraries, with what npm needs of a package.
        let mut wanted: Vec<String> =
            ["am_agent", "VERSION", "README.md"].iter().map(|name| (*name).to_owned()).collect();
        wanted.extend(CoreKind::ALL.iter().map(|kind| kind.delivered().to_owned()));
        if names.iter().any(|name| name == "package.json") {
            wanted.push("package.json".to_owned());
        }
        wanted.sort_unstable();
        assert_eq!(names, wanted, "a sandbox package holds these files alone");
    }
    // The launcher is executable, as the image takes it.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(folder.join("am_agent")).expect("its mode").permissions().mode();
        assert_eq!(mode & 0o111, 0o111, "am_agent is executable : {mode:o}");
    }
}
