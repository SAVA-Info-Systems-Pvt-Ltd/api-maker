//! How this server was installed, as the admin panel shows it (`installedBy` of the settings of the backend). A server
//! that API Maker Launchpad does not run gets a suggestion of Launchpad in the panel : the installer of the website, the
//! image of Docker Hub run by hand, the package of npm, a folder of one's own. A server of API Maker Cloud gets none :
//! API Maker Cloud runs it.
//!
//! What tells it, first match wins :
//! - API Maker Cloud : its record (`.amc-install.json`) is in the folder of API Maker. It lays a server out as Launchpad
//!   does and writes the record of Launchpad too, for the versions which do not know its own : so it is asked first ;
//! - Launchpad : it starts every server it runs with `AM_LOCAL_RUN_TOKEN` (Cloud mode, Local mode, Full Docker), or
//!   `AM_LOCAL_RUN=true` (Local mode), and its Cloud mode writes its record (`.amcr-install.json`) in the folder of
//!   API Maker ;
//! - a build of cargo : the sources of API Maker ;
//! - the image of Docker Hub : `AM_DOCKER_IMAGE` ;
//! - the installer (`https://apimaker.dev/v4/install.sh`) : its state file next to the `.env` file it wrote
//!   (`~/config/installer.state`), or its layout (`releases/<version>` next to a `current` link) ;
//! - npm : the program is inside a `node_modules` folder ;
//! - anything else is an installation by hand.

use std::path::{Component, Path};

use super::{Installed, launchpad};

/// The file the installer of the website writes next to the `.env` file : `installing`, then `installed`.
const INSTALLER_STATE: &str = "installer.state";

/// Who installed the server that runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstalledBy {
    /// API Maker Cloud, on a server it rents for its customer.
    Cloud,
    /// API Maker Launchpad : its Local mode on a computer, or its Cloud mode on a server.
    Launchpad,
    /// The installer of the website (`install.sh`), or its layout made by hand.
    Script,
    /// The image of Docker Hub ([`crate::product::DOCKER_REPOSITORY`]), run without Launchpad.
    Docker,
    /// The package of npm.
    Npm,
    /// A folder of one's own.
    Manual,
    /// A build of cargo : the sources of API Maker.
    Source,
}

impl InstalledBy {
    /// The word the admin panel reads.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::Launchpad => "launchpad",
            Self::Script => "script",
            Self::Docker => "docker",
            Self::Npm => "npm",
            Self::Manual => "manual",
            Self::Source => "source",
        }
    }
}

/// What a server shows of the way it was installed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Signs {
    /// The record of API Maker Cloud is in the folder of the server, or in the folder of its program.
    cloud_record: bool,
    /// Launchpad started the process : its token, or its Local mode, in the environment.
    launchpad_started: bool,
    /// The record of Launchpad is in the folder of the server, or in the folder of its program.
    launchpad_record: bool,
    /// The program is a build of cargo.
    cargo_build: bool,
    /// The process runs in a container of the image of Docker Hub.
    docker_image: bool,
    /// The state file of the installer is next to the `.env` file, or the program is in the installer's layout.
    installer: bool,
    /// The program is inside a `node_modules` folder.
    npm: bool,
}

/// Who installed the server, from what it shows.
fn installed_by_of(signs: Signs) -> InstalledBy {
    if signs.cloud_record {
        InstalledBy::Cloud
    } else if signs.launchpad_started || signs.launchpad_record {
        InstalledBy::Launchpad
    } else if signs.cargo_build {
        InstalledBy::Source
    } else if signs.docker_image {
        InstalledBy::Docker
    } else if signs.installer {
        InstalledBy::Script
    } else if signs.npm {
        InstalledBy::Npm
    } else {
        InstalledBy::Manual
    }
}

/// Who runs the container a server is in, from what it shows : who changes its version. [`InstalledBy::Docker`] is
/// whoever made the container. The record of Launchpad alone does not count : it stays in the folder when a person goes
/// on without Launchpad.
fn container_run_by_of(signs: Signs) -> InstalledBy {
    if signs.cloud_record {
        InstalledBy::Cloud
    } else if signs.launchpad_started {
        InstalledBy::Launchpad
    } else {
        InstalledBy::Docker
    }
}

/// What the files and the environment of a server show : its program, its folder (`--appRoot`), its `.env` file, and
/// the value of a variable of its environment.
fn signs_of(
    program: Option<&Path>,
    app_root: &Path,
    env_path: Option<&Path>,
    env: &dyn Fn(&str) -> Option<String>,
) -> Signs {
    let set = |name: &str| env(name).is_some_and(|value| !value.trim().is_empty());
    let local_mode = env("AM_LOCAL_RUN")
        .is_some_and(|value| matches!(value.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"));
    let folder = program.and_then(Path::parent);
    let has_record = |of: fn(&Path) -> bool| [Some(app_root), folder].into_iter().flatten().any(of);
    let (cloud_record, launchpad_record) =
        (has_record(launchpad::installed_by_cloud), has_record(launchpad::installed_by_launchpad));
    let installer_state = env_path.and_then(Path::parent).is_some_and(|config| config.join(INSTALLER_STATE).is_file());
    let installer_layout =
        program.is_some_and(|program| matches!(super::installed_of(program), Ok(Installed::Releases(_))));
    Signs {
        cloud_record,
        launchpad_started: set("AM_LOCAL_RUN_TOKEN") || local_mode,
        launchpad_record,
        cargo_build: folder.is_some_and(super::built_by_cargo),
        docker_image: set("AM_DOCKER_IMAGE"),
        installer: installer_state || installer_layout,
        npm: program
            .is_some_and(|program| program.components().any(|part| part == Component::Normal("node_modules".as_ref()))),
    }
}

/// What this server shows : its program, its folders and its environment (the `.env` file with the environment of the
/// process on top).
fn signs_here(settings: &am_settings::Settings) -> Signs {
    let program = std::env::current_exe().ok().map(|program| std::fs::canonicalize(&program).unwrap_or(program));
    let env = |name: &str| settings.env.get(name).cloned().or_else(|| std::env::var(name).ok());
    signs_of(program.as_deref(), &settings.app_root, settings.env_path.as_deref(), &env)
}

/// Who installed this server.
#[must_use]
pub fn installed_by(settings: &am_settings::Settings) -> InstalledBy {
    installed_by_of(signs_here(settings))
}

/// Who runs the container of this server, and so changes its version : API Maker Cloud (its record : it gives its
/// servers the token of Launchpad too), API Maker Launchpad, or whoever made the container ([`InstalledBy::Docker`]).
#[must_use]
pub fn container_run_by(settings: &am_settings::Settings) -> InstalledBy {
    container_run_by_of(signs_here(settings))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use super::*;

    /// A program of API Maker at `path` under `root`.
    fn program_at(root: &Path, path: &str) -> PathBuf {
        let program = root.join(path).join(super::super::PROGRAM);
        std::fs::create_dir_all(program.parent().expect("a folder")).expect("made");
        std::fs::write(&program, b"x").expect("written");
        program
    }

    fn installed(program: &Path, app_root: &Path, env_path: Option<&Path>, env: &[(&str, &str)]) -> InstalledBy {
        let env: BTreeMap<String, String> =
            env.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
        installed_by_of(signs_of(Some(program), app_root, env_path, &|name| env.get(name).cloned()))
    }

    #[test]
    fn the_first_sign_wins() {
        let all = Signs {
            cloud_record: true,
            launchpad_started: true,
            launchpad_record: true,
            cargo_build: true,
            docker_image: true,
            installer: true,
            npm: true,
        };
        assert_eq!(installed_by_of(all), InstalledBy::Cloud);
        let all = Signs { cloud_record: false, ..all };
        assert_eq!(installed_by_of(all), InstalledBy::Launchpad);
        assert_eq!(
            installed_by_of(Signs { launchpad_started: false, ..all }),
            InstalledBy::Launchpad,
            "its record alone"
        );
        let no_launchpad = Signs { launchpad_started: false, launchpad_record: false, ..all };
        assert_eq!(installed_by_of(no_launchpad), InstalledBy::Source);
        assert_eq!(installed_by_of(Signs { cargo_build: false, ..no_launchpad }), InstalledBy::Docker);
        let plain = Signs { cargo_build: false, docker_image: false, ..no_launchpad };
        assert_eq!(installed_by_of(plain), InstalledBy::Script);
        assert_eq!(installed_by_of(Signs { installer: false, ..plain }), InstalledBy::Npm);
        assert_eq!(installed_by_of(Signs::default()), InstalledBy::Manual);
        let words: Vec<_> = [
            InstalledBy::Cloud,
            InstalledBy::Launchpad,
            InstalledBy::Script,
            InstalledBy::Docker,
            InstalledBy::Npm,
            InstalledBy::Manual,
            InstalledBy::Source,
        ]
        .into_iter()
        .map(InstalledBy::as_str)
        .collect();
        assert_eq!(words, ["cloud", "launchpad", "script", "docker", "npm", "manual", "source"]);
    }

    #[test]
    fn api_maker_cloud_is_told_by_its_record_whatever_else_is_there() {
        let root = tempfile::tempdir().expect("a folder");
        let app = root.path().join("root/projects/sava_api_maker");
        let program = program_at(root.path(), "root/projects/sava_api_maker");
        std::fs::write(app.join(".amc-install.json"), b"{}").expect("written");
        assert_eq!(installed(&program, &app, None, &[]), InstalledBy::Cloud);
        // API Maker Cloud writes the record of Launchpad too, for the versions which do not know its own.
        std::fs::write(app.join(".amcr-install.json"), b"{}").expect("written");
        assert_eq!(installed(&program, &app, None, &[]), InstalledBy::Cloud);
        std::fs::remove_file(app.join(".amc-install.json")).expect("removed");
        assert_eq!(installed(&program, &app, None, &[]), InstalledBy::Launchpad);
    }

    #[test]
    fn launchpad_is_told_by_its_environment_or_its_record() {
        let root = tempfile::tempdir().expect("a folder");
        let app = root.path().join("root/projects/sava_api_maker");
        let program = program_at(root.path(), "root/projects/sava_api_maker");
        assert_eq!(installed(&program, &app, None, &[]), InstalledBy::Manual);
        // Cloud mode, Local mode and Full Docker : the token.
        assert_eq!(
            installed(&program, &app, None, &[("AM_LOCAL_RUN_TOKEN", "a-token-of-launchpad")]),
            InstalledBy::Launchpad
        );
        assert_eq!(
            installed(&program, &app, None, &[("AM_LOCAL_RUN_TOKEN", "  ")]),
            InstalledBy::Manual,
            "an empty token"
        );
        // Local mode.
        assert_eq!(installed(&program, &app, None, &[("AM_LOCAL_RUN", "true")]), InstalledBy::Launchpad);
        assert_eq!(installed(&program, &app, None, &[("AM_LOCAL_RUN", "false")]), InstalledBy::Manual);
        // The record of Cloud mode, in the folder of API Maker.
        std::fs::write(app.join(".amcr-install.json"), b"{}").expect("written");
        assert_eq!(installed(&program, &app, None, &[]), InstalledBy::Launchpad);
        // Full Docker : the program is in the image, the folder of API Maker (`--appRoot`) has the record.
        let in_image = program_at(root.path(), "opt/api-maker");
        assert_eq!(
            installed(
                &in_image,
                &app,
                None,
                &[("AM_DOCKER_IMAGE", &format!("{}:4.6.0", crate::product::DOCKER_REPOSITORY))]
            ),
            InstalledBy::Launchpad
        );
    }

    #[test]
    fn a_container_is_run_by_api_maker_cloud_by_launchpad_or_by_a_person() {
        let root = tempfile::tempdir().expect("a folder");
        let app = root.path().join("var/lib/api-maker");
        std::fs::create_dir_all(&app).expect("made");
        let program = program_at(root.path(), "opt/api-maker");
        let run_by = |variable: &str, value: &str| {
            let env = |name: &str| (name == variable).then(|| value.to_owned());
            container_run_by_of(signs_of(Some(&program), &app, None, &env)).as_str()
        };
        assert_eq!(run_by("AM_LOCAL_RUN_TOKEN", "a-token-of-launchpad"), "launchpad");
        assert_eq!(run_by("AM_LOCAL_RUN", "true"), "launchpad");
        assert_eq!(run_by("AM_LOCAL_RUN_TOKEN", " "), "docker", "an empty token");
        // The record of Launchpad stays in the folder of a person who goes on without it.
        std::fs::write(app.join(".amcr-install.json"), b"{}").expect("written");
        assert_eq!(run_by("AM_DOCKER_IMAGE", crate::product::DOCKER_REPOSITORY), "docker");
        // API Maker Cloud gives its servers the token of Launchpad too.
        std::fs::write(app.join(".amc-install.json"), b"{}").expect("written");
        assert_eq!(run_by("AM_LOCAL_RUN_TOKEN", "a-token-of-launchpad"), "cloud");
    }

    #[test]
    fn the_installer_is_told_by_its_state_file_or_its_layout() {
        let root = tempfile::tempdir().expect("a folder");
        let home = root.path().join("root");
        let app = home.join("projects/api_maker");
        let env_path = home.join("config/.env");
        std::fs::create_dir_all(env_path.parent().expect("a folder")).expect("made");
        std::fs::write(&env_path, b"").expect("written");
        let program = program_at(root.path(), "root/projects/api_maker/releases/4.5.0");
        // No `current` link and no state file : a folder of one's own.
        assert_eq!(installed(&program, &app, Some(&env_path), &[]), InstalledBy::Manual);
        std::fs::write(home.join("config/installer.state"), b"state=installed\n").expect("written");
        assert_eq!(installed(&program, &app, Some(&env_path), &[]), InstalledBy::Script);
        // The layout alone (the steps by hand of the documentation).
        std::fs::remove_file(home.join("config/installer.state")).expect("removed");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(program.parent().expect("a folder"), app.join("current")).expect("linked");
            let program = std::fs::canonicalize(&program).expect("there");
            assert_eq!(installed(&program, &app, Some(&env_path), &[]), InstalledBy::Script);
        }
    }

    #[test]
    fn docker_npm_cargo_and_a_folder_of_ones_own() {
        let root = tempfile::tempdir().expect("a folder");
        let app = root.path().join("var/lib/api-maker");
        let image = program_at(root.path(), "opt/api-maker");
        assert_eq!(
            installed(
                &image,
                &app,
                None,
                &[("AM_DOCKER_IMAGE", &format!("{}:4.6.0", crate::product::DOCKER_REPOSITORY))]
            ),
            InstalledBy::Docker
        );
        let npm = program_at(root.path(), "usr/lib/node_modules/@sava-info-systems/api-maker-linux-x64");
        assert_eq!(installed(&npm, &app, None, &[]), InstalledBy::Npm);
        let profile = root.path().join("api_maker_be/target/debug");
        std::fs::create_dir_all(profile.join(".fingerprint")).expect("made");
        let cargo = program_at(root.path(), "api_maker_be/target/debug");
        assert_eq!(installed(&cargo, &app, None, &[]), InstalledBy::Source);
        // The newer layout of cargo : the lock of the profile, no `.fingerprint`.
        let newer = program_at(root.path(), "api_maker_be/target/session/debug");
        std::fs::write(newer.parent().expect("a folder").join(".cargo-lock"), b"").expect("written");
        assert_eq!(installed(&newer, &app, None, &[]), InstalledBy::Source);
        let own = program_at(root.path(), "home/me/api_maker");
        assert_eq!(installed(&own, &app, None, &[]), InstalledBy::Manual);
    }
}
