//! The key of Vault of a database API Maker runs in Docker. Supabase's image keeps the key in the container, not in the
//! volume : a container which is made again (removed, another image, another server) gets a new one, and nothing reads the
//! secrets of the volume any more. So the project keeps it beside its other keys (`api_maker/data/vault_root.key`, for its
//! owner alone), and it is put into the container before PostgreSQL starts there the first time.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use am_core::supabase::keys::write_private;
use am_supabase::config::Project;

/// The folder the image reads the key from, and the name of the file.
const IN_CONTAINER: (&str, &str) = ("/etc/postgresql-custom", "pgsodium_root.key");
/// The key the Supabase CLI gives the database of a project which names none (`[db] root_key`) : the same on every
/// computer.
const OF_THE_CLI: &str = "d4dc5b6d4a1d6a10b2c1e76112c994d65db7cec380572cc1839624d4be3fa275";

/// Whether the PostgreSQL of an image keeps the key of Vault this way.
pub(super) fn is_for(image: &str) -> bool {
    image.contains("supabase/postgres")
}

/// The file the project keeps the key in.
fn file_of(folder: &Path) -> PathBuf {
    folder.join("data").join("vault_root.key")
}

/// 32 bytes in hexadecimal.
fn is_key(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|letter| letter.is_ascii_hexdigit())
}

fn kept(folder: &Path) -> Option<String> {
    let text = std::fs::read_to_string(file_of(folder)).ok()?;
    let key = text.trim();
    is_key(key).then(|| key.to_owned())
}

/// Keeps a key in the project.
pub(super) fn keep(folder: &Path, key: &str) -> Result<(), String> {
    let file = file_of(folder);
    let said = |error: std::io::Error| format!("{} : {error}", file.display());
    std::fs::create_dir_all(folder.join("data")).map_err(said)?;
    write_private(&file, &format!("{key}\n")).map_err(said)
}

/// The key the settings name (`[db] root_key`, as for Supabase).
fn named(project: &Project) -> Option<String> {
    project.text("db.root_key").map(str::trim).filter(|key| is_key(key)).map(str::to_owned)
}

/// The key of the database of a Supabase project : the one of its container, when that is there, else the one its settings
/// name, else the one the CLI gives.
pub(super) fn of_supabase(project: &Project, container: &str) -> String {
    of_container(container).or_else(|| named(project)).unwrap_or_else(|| OF_THE_CLI.to_owned())
}

/// The key of the database of a project, kept in the project from now on : the one which is there, the one of the
/// container which ran it so far, the one the settings name, the one of Supabase when the volume is a copy of its database,
/// else a new one.
pub(super) fn of_project(folder: &Path, project: &Project, container: &str, volume: &str) -> Result<String, String> {
    if let Some(key) = kept(folder) {
        return Ok(key);
    }
    let found =
        of_container(container).or_else(|| named(project)).or_else(|| is_copy(volume).then(|| OF_THE_CLI.to_owned()));
    let key = match found {
        Some(key) => key,
        None => {
            let mut random = [0_u8; 32];
            getrandom::fill(&mut random).map_err(|error| format!("no random bytes : {error}"))?;
            hex::encode(random)
        }
    };
    keep(folder, &key)?;
    Ok(key)
}

/// Whether a volume is the copy of a database of Supabase (`super::supabase_migrate` labels it so).
fn is_copy(volume: &str) -> bool {
    let format = "{{index .Labels \"api-maker.copy-of\"}}";
    let asked = Command::new("docker").args(["volume", "inspect", "--format", format, volume]).output();
    asked.is_ok_and(|output| output.status.success() && !String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

/// The key of a container, also of one which does not run.
fn of_container(name: &str) -> Option<String> {
    let path = format!("{name}:{}/{}", IN_CONTAINER.0, IN_CONTAINER.1);
    let copied = Command::new("docker").args(["cp", &path, "-"]).stderr(Stdio::null()).output().ok()?;
    if copied.status.success() { from_archive(&copied.stdout) } else { None }
}

/// Puts a key into a container before its first start.
pub(super) fn put(container: &str, key: &str) -> Result<(), String> {
    let said = |error: std::io::Error| format!("the key of Vault could not be put into {container} : {error}");
    let archive = archive_of(key).map_err(said)?;
    let mut copying = Command::new("docker")
        .args(["cp", "-", &format!("{container}:{}", IN_CONTAINER.0)])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(said)?;
    if let Some(mut input) = copying.stdin.take() {
        input.write_all(&archive).map_err(said)?;
    }
    let done = copying.wait_with_output().map_err(said)?;
    if done.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(format!("the key of Vault could not be put into {container} : {why}"))
}

/// The key as `docker cp` takes it : an archive with one file, which PostgreSQL's user may read in there.
fn archive_of(key: &str) -> std::io::Result<Vec<u8>> {
    let mut header = tar::Header::new_gnu();
    header.set_size(key.len() as u64);
    header.set_mode(0o644);
    let mut archive = tar::Builder::new(Vec::new());
    archive.append_data(&mut header, IN_CONTAINER.1, key.as_bytes())?;
    archive.into_inner()
}

/// The key in what `docker cp` gives.
fn from_archive(archive: &[u8]) -> Option<String> {
    let mut archive = tar::Archive::new(archive);
    let mut text = String::new();
    archive.entries().ok()?.next()?.ok()?.read_to_string(&mut text).ok()?;
    let key = text.trim();
    is_key(key).then(|| key.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "00112233445566778899aabbccddeeff00112233445566778899AABBCCDDEEFF";

    fn project(settings: &str) -> Project {
        let file = am_supabase::config::SupabaseFile { name: "config.toml", text: settings.to_owned() };
        Project::read(None, Some(&file), &|_| None).expect("settings")
    }

    /// No container and no volume has this name.
    fn nothing() -> String {
        format!("am-test-no-vault-{}", std::process::id())
    }

    #[test]
    fn the_key_goes_into_an_archive_and_comes_out_of_one() {
        assert_eq!(from_archive(&archive_of(KEY).expect("an archive")).as_deref(), Some(KEY));
        assert_eq!(from_archive(&archive_of("no key").expect("an archive")), None);
        assert_eq!(from_archive(b"nothing"), None);
        assert!(is_key(OF_THE_CLI) && !is_key(&KEY[1..]) && !is_key(&KEY.replace('0', "x")));
    }

    #[test]
    fn a_project_keeps_the_key_it_was_given_first() {
        let folder = tempfile::tempdir().expect("a folder");
        let (folder, nothing) = (folder.path(), nothing());
        let made = of_project(folder, &project("project_id = \"a\"\n"), &nothing, &nothing).expect("a key");
        assert!(is_key(&made) && made != OF_THE_CLI, "a new one : {made}");
        // The same one from then on, whatever the settings say later.
        let later = project(&format!("project_id = \"a\"\n\n[db]\nroot_key = \"{KEY}\"\n"));
        assert_eq!(of_project(folder, &later, &nothing, &nothing).as_deref(), Ok(made.as_str()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(file_of(folder)).expect("the file").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "for its owner alone");
        }
        // Another database takes its place : its key too.
        keep(folder, KEY).expect("kept");
        assert_eq!(of_project(folder, &later, &nothing, &nothing).as_deref(), Ok(KEY));
        // What is no key is not used.
        std::fs::write(file_of(folder), "garbage").expect("written");
        assert_eq!(of_project(folder, &later, &nothing, &nothing).as_deref(), Ok(KEY), "the one of the settings");
    }

    #[test]
    fn a_database_of_supabase_has_the_key_of_the_cli() {
        let nothing = nothing();
        assert_eq!(of_supabase(&project("project_id = \"a\"\n"), &nothing), OF_THE_CLI);
        let own = project(&format!("project_id = \"a\"\n\n[db]\nroot_key = \"{KEY}\"\n"));
        assert_eq!(of_supabase(&own, &nothing), KEY);
        assert!(is_for("public.ecr.aws/supabase/postgres:17.12.0.006") && !is_for("postgres:17"));
    }
}
