//! A server API Maker Launchpad installed (its Cloud mode) : the folder of API Maker (`/root/projects/sava_api_maker`)
//! holds the record Launchpad reads and writes ([`RECORD`] : the version installed there, its package and its
//! integrity), and the reverse proxy of the server serves a copy of the admin panel made for that version, the address
//! of the API written in its code (`/root/projects/sava_api_maker_admin_panel/<the folder its configuration names>`).
//! A deployment from the admin panel keeps both true :
//! - while the server deploys, a copy of the admin panel of the new version is made next to the one the reverse proxy
//!   serves ([`prepare_panel`]) ;
//! - as the program switches, that copy takes the place of the one served, under the name the configuration of the
//!   reverse proxy says, and the record says the new version ([`switched`]) ;
//! - a switch which is undone puts both back ([`undone`]).
//!
//! Launchpad then finds on the server the version which runs : it keeps it, and the next deployment of the environment
//! changes nothing of it. A reverse proxy on another server (the gateway of an environment) is out of reach : its copy
//! is made for the new version when the environment is deployed from Launchpad.
//!
//! API Maker Cloud lays its servers out in the same way, with a record of its own ([`CLOUD_RECORD`]) : what is done here
//! is done for both.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

/// The record of the installation, in the folder of API Maker (a file of Launchpad : no package replaces it).
pub(super) const RECORD: &str = ".amcr-install.json";
/// The record of an installation of API Maker Cloud, in the folder of API Maker : what it holds is the same.
pub(super) const CLOUD_RECORD: &str = ".amc-install.json";
/// The record of a copy of the admin panel, in its folder.
const PANEL_RECORD: &str = ".amcr-admin-panel.json";
/// The file which says the copy the reverse proxy serves, in the folder of the copies.
const SERVING: &str = ".serving";
/// The folder of the copies of the admin panel is the folder of API Maker with this after its name.
const PANELS_AFTER: &str = "_admin_panel";
/// A copy made for a new version waits under a name which starts with this : hidden, so that Launchpad never takes it
/// for a copy it made.
const PREPARED: &str = ".am-deploy-";
/// The copy a switch replaced waits under its name with this after it : the way back.
const PREVIOUS: &str = ".am-previous";
/// Who installed the version a record says, when it is not Launchpad.
pub(super) const INSTALLED_BY: &str = "api_maker_be";
/// The placeholders the admin panel is built with : the address of the API and the version.
const API_PLACEHOLDER: &[u8] = b"____BE_HOST_PORT____";
const VERSION_PLACEHOLDER: &[u8] = b"____VERSION____";

/// What a deployment of a server Launchpad installed carries to its switch.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Staged {
    /// The integrity of npm of the package of the new version (`sha512-…`) : the record says it, so that Launchpad
    /// knows the package of npm is the one in place. None for a package sent to the page.
    pub(super) integrity: Option<String>,
    /// The copies of the admin panel made for the new version, one per reverse proxy of the server.
    pub(super) panels: Vec<Panel>,
}

/// A copy of the admin panel a reverse proxy of this server serves.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Panel {
    /// The folder of the copies (`…_admin_panel`).
    pub(super) folder: PathBuf,
    /// The copy the reverse proxy serves : the name its configuration says.
    pub(super) served: String,
    /// The copy made for the new version, until it takes the place of the one served.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) prepared: Option<PathBuf>,
}

impl Panel {
    fn served_path(&self) -> PathBuf {
        self.folder.join(&self.served)
    }

    fn previous_path(&self) -> PathBuf {
        self.folder.join(format!("{}{PREVIOUS}", self.served))
    }
}

/// Whether API Maker Launchpad installed the folder of the program : its record is there.
pub(super) fn installed_by_launchpad(folder: &Path) -> bool {
    folder.join(RECORD).is_file()
}

/// Whether API Maker Cloud installed the folder of the program : its record is there.
pub(super) fn installed_by_cloud(folder: &Path) -> bool {
    folder.join(CLOUD_RECORD).is_file()
}

/// The copies of the admin panel the reverse proxies of this server serve for the installation of `folder` : the
/// folder of its copies (the one its record names, else the folder of API Maker with [`PANELS_AFTER`] after its name),
/// and the copy each one serves ([`SERVING`]). None when no reverse proxy of this server serves one.
pub(super) fn served_panels(folder: &Path) -> Vec<Panel> {
    let named = read_record(folder)
        .and_then(|record| record.get("adminPanels").and_then(Value::as_str).map(PathBuf::from))
        .filter(|named| named.is_absolute());
    let beside =
        folder.file_name().map(|name| folder.with_file_name(format!("{}{PANELS_AFTER}", name.to_string_lossy())));
    let mut panels = Vec::new();
    for copies in named.into_iter().chain(beside) {
        if panels.iter().any(|panel: &Panel| panel.folder == copies) {
            continue;
        }
        let Ok(served) = std::fs::read_to_string(copies.join(SERVING)) else { continue };
        let served = served.trim().to_owned();
        let plain = !served.is_empty()
            && !served.starts_with('.')
            && served.chars().all(|character| character != '/' && character != '\\');
        if plain && copies.join(&served).join(PANEL_RECORD).is_file() {
            panels.push(Panel { folder: copies, served, prepared: None });
        }
    }
    panels
}

/// Makes the copy of the admin panel of the new version (`admin_panel`, the folder of its package) for a reverse proxy
/// which serves `panel` : its files, the address of the API the served copy calls and the version written in its code,
/// with its record. The copies an earlier deployment left there go. The copy, ready to take the place of the one served.
///
/// # Errors
///
/// A served copy without the address of the API in its record, a copy which can not be made : said in words.
pub(super) fn prepare_panel(panel: &Panel, admin_panel: &Path, version: &str) -> Result<Panel, String> {
    let served = panel.served_path();
    let record = read_json(&served.join(PANEL_RECORD))
        .ok_or_else(|| format!("{} can not be read", served.join(PANEL_RECORD).display()))?;
    let api = record.get("api").and_then(Value::as_str).filter(|api| !api.is_empty()).ok_or_else(|| {
        format!("{} does not say the address of the API it calls", served.join(PANEL_RECORD).display())
    })?;
    if !admin_panel.join("index.html").is_file() {
        return Err(format!(
            "the package has no admin panel ({} is missing)",
            admin_panel.join("index.html").display()
        ));
    }
    remove_prepared(&panel.folder);
    let safe: String = version
        .chars()
        .map(|character| if character.is_ascii_alphanumeric() || ".-".contains(character) { character } else { '_' })
        .collect();
    let prepared = panel.folder.join(format!("{PREPARED}{safe}-{}", uuid::Uuid::new_v4().simple()));
    let made = copy_panel(admin_panel, &prepared, api.as_bytes(), version.as_bytes()).and_then(|()| {
        let mut said = record.clone();
        said.insert("version".to_owned(), Value::from(version));
        said.insert("preparedAt".to_owned(), Value::from(now()));
        said.insert("preparedBy".to_owned(), Value::from(INSTALLED_BY));
        write_json(&prepared.join(PANEL_RECORD), &Value::Object(said))
    });
    if let Err(error) = made {
        let _ = std::fs::remove_dir_all(&prepared);
        return Err(error);
    }
    Ok(Panel { prepared: Some(prepared), ..panel.clone() })
}

/// What a switch does for Launchpad once the files of the new version are in place : the copies of the admin panel
/// made for it take the place of the ones served, and the record says it. What went wrong is said, never refused : the
/// new version runs whatever its admin panel and its record say. The copies switched and the record before go into the
/// note of the switch, for an undo.
pub(super) fn switched(
    folder: &Path,
    staged: &Staged,
    version: &str,
    from: &str,
    note: &mut super::switch::Note,
) -> Vec<String> {
    let mut said = Vec::new();
    for panel in &staged.panels {
        match swap_in(panel) {
            Ok(()) => note.panels.push(Panel { prepared: None, ..panel.clone() }),
            Err(error) => {
                said.push(format!("the admin panel {} stays as it was : {error}", panel.served_path().display()));
            }
        }
    }
    for (name, before) in [(RECORD, &mut note.record), (CLOUD_RECORD, &mut note.cloud_record)] {
        match record_version(&folder.join(name), version, from, staged.integrity.as_deref()) {
            Ok(kept) => *before = kept,
            Err(error) => said.push(error),
        }
    }
    said
}

/// What an undo of a switch does for Launchpad : the copies of the admin panel served before, and the record before.
/// What could not be put back.
pub(super) fn undone(folder: &Path, note: &super::switch::Note) -> Vec<String> {
    let mut failed = Vec::new();
    for panel in &note.panels {
        if let Err(error) = swap_back(panel) {
            failed.push(error);
        }
    }
    for (name, before) in [(RECORD, &note.record), (CLOUD_RECORD, &note.cloud_record)] {
        if let Some(before) = before
            && let Err(error) = write_json(&folder.join(name), before)
        {
            failed.push(error);
        }
    }
    failed
}

/// The copy made for the new version takes the place of the one served, at once (a rename on one file system) ; the one
/// served waits next to it ([`PREVIOUS`]), in place of the one an earlier switch left there.
fn swap_in(panel: &Panel) -> Result<(), String> {
    let prepared = panel.prepared.as_ref().ok_or("no copy was made for the new version")?;
    let (served, previous) = (panel.served_path(), panel.previous_path());
    remove_entry(&previous)?;
    rename(&served, &previous)?;
    if let Err(error) = rename(prepared, &served) {
        let _ = rename(&previous, &served);
        return Err(error);
    }
    Ok(())
}

/// The copy served before a switch takes its place again : nothing when the switch did not get to it.
fn swap_back(panel: &Panel) -> Result<(), String> {
    let (served, previous) = (panel.served_path(), panel.previous_path());
    if previous.symlink_metadata().is_err() {
        return Ok(());
    }
    remove_entry(&served)?;
    rename(&previous, &served)
}

/// The record at `path` says the version which took the place of `from`, installed by API Maker, with the integrity of its
/// package of npm (none for a package sent to the page) ; what Launchpad wrote stays. The record before, none when
/// there was none.
///
/// # Errors
///
/// A record which can not be written : said in words.
fn record_version(path: &Path, version: &str, from: &str, integrity: Option<&str>) -> Result<Option<Value>, String> {
    let Some(before) = read_json(path) else { return Ok(None) };
    let mut record = before.clone();
    record.insert("version".to_owned(), Value::from(version));
    match integrity {
        Some(integrity) => record.insert("integrity".to_owned(), Value::from(integrity)),
        None => record.remove("integrity"),
    };
    record.insert("installedBy".to_owned(), Value::from(INSTALLED_BY));
    record.insert("installedAt".to_owned(), Value::from(now()));
    record.insert("installedFrom".to_owned(), Value::from(from));
    write_json(path, &Value::Object(record))?;
    Ok(Some(Value::Object(before)))
}

/// The record of the installation of a folder, none when it has none or it can not be read.
pub(super) fn read_record(folder: &Path) -> Option<Map<String, Value>> {
    read_json(&folder.join(RECORD))
}

/// The copies a deployment made and never switched : they go.
fn remove_prepared(copies: &Path) {
    let Ok(entries) = std::fs::read_dir(copies) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(PREPARED) {
            let _ = remove_entry(&entry.path());
        }
    }
}

/// Copies the files of an admin panel, the placeholders of its code replaced : the address of the API and the version.
/// Folders and files are given to everyone to read, as Launchpad gives them (`u=rwX,go=rX`) : a reverse proxy in its
/// container reads them as another user.
fn copy_panel(from: &Path, to: &Path, api: &[u8], version: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|error| format!("{} could not be made : {error}", to.display()))?;
    set_mode(to, 0o755);
    let entries = std::fs::read_dir(from).map_err(|error| format!("{} could not be read : {error}", from.display()))?;
    for entry in entries.flatten() {
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().map_err(|error| format!("{} : {error}", source.display()))?;
        if kind.is_dir() {
            copy_panel(&source, &target, api, version)?;
        } else if kind.is_file() {
            let bytes =
                std::fs::read(&source).map_err(|error| format!("{} could not be read : {error}", source.display()))?;
            let bytes = replaced(&replaced(&bytes, API_PLACEHOLDER, api), VERSION_PLACEHOLDER, version);
            std::fs::write(&target, bytes)
                .map_err(|error| format!("{} could not be written : {error}", target.display()))?;
            set_mode(&target, 0o644);
        }
    }
    Ok(())
}

/// `bytes` with every `placeholder` replaced by `value`.
fn replaced(bytes: &[u8], placeholder: &[u8], value: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(at) = rest.windows(placeholder.len()).position(|window| window == placeholder) {
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(value);
        rest = &rest[at + placeholder.len()..];
    }
    out.extend_from_slice(rest);
    out
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt as _;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode));
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) {}

fn rename(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::rename(from, to)
        .map_err(|error| format!("{} could not be moved to {} : {error}", from.display(), to.display()))
}

fn remove_entry(path: &Path) -> Result<(), String> {
    let removed = match path.symlink_metadata() {
        Err(_) => return Ok(()),
        Ok(found) if found.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
    };
    removed.map_err(|error| format!("{} could not be removed : {error}", path.display()))
}

fn read_json(path: &Path) -> Option<Map<String, Value>> {
    match serde_json::from_slice(&std::fs::read(path).ok()?).ok()? {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

/// Writes JSON as Launchpad does (`jq` : indented by two spaces), whole or not at all (a new file renamed over the
/// old one), readable by everyone as the file before was.
fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    let unwritten = |error: &dyn std::fmt::Display| format!("{} could not be written : {error}", path.display());
    let mut text = serde_json::to_vec_pretty(value).map_err(|error| unwritten(&error))?;
    text.push(b'\n');
    let next = path.with_file_name(format!(
        "{}.next",
        path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
    ));
    std::fs::write(&next, text).map_err(|error| unwritten(&error))?;
    set_mode(&next, 0o644);
    std::fs::rename(&next, path).map_err(|error| unwritten(&error))
}

/// Now, as Launchpad writes times (`date -u +%FT%TZ`).
fn now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("made");
        std::fs::write(path, text).expect("written");
    }

    fn text_of(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{} : {error}", path.display()))
    }

    /// A server as Launchpad installs one (`apimaker_prepare.sh`, `admin_panel.sh`) : the folder of API Maker with its
    /// record, and the copy of the admin panel of version 4.0.0 its reverse proxy serves.
    fn server(root: &Path) -> (PathBuf, PathBuf) {
        let folder = root.join("root/projects/sava_api_maker");
        put(&folder.join("api_maker_be"), "program 4.0.0");
        put(
            &folder.join(RECORD),
            r#"{
  "package": "@sava-info-systems/api-maker",
  "version": "4.0.0",
  "edition": "framework",
  "runtime": "native",
  "integrity": "sha512-of-4.0.0",
  "preparedAt": "2026-11-02T08:41:14Z"
}
"#,
        );
        let copies = root.join("root/projects/sava_api_maker_admin_panel");
        let served = copies.join("4.0.0_0123456789");
        put(&served.join("index.html"), "<html>the panel of 4.0.0</html>");
        put(&served.join("main.js"), r#"{BE_HOST_PORT:"http://203.0.113.10:8080",VERSION:"4.0.0"}"#);
        put(
            &served.join(PANEL_RECORD),
            r#"{"package":"@sava-info-systems/api-maker","version":"4.0.0","api":"http://203.0.113.10:8080","webSocket":"http://203.0.113.10:8080","edition":"framework","preparedAt":"2026-11-02T08:41:22Z"}"#,
        );
        // The copy the reverse proxy served before, which Launchpad keeps while it reloads.
        put(&copies.join("4.0.0-beta.10_abcdef0123/index.html"), "<html>the panel of 4.0.0-beta.10</html>");
        put(&copies.join(SERVING), "4.0.0_0123456789\n");
        (folder, copies)
    }

    /// The admin panel of the package of a new version, its placeholders in its code.
    fn new_panel(root: &Path) -> PathBuf {
        let panel = root.join("package/admin-panel");
        put(&panel.join("index.html"), "<html>the panel of ____VERSION____</html>");
        put(&panel.join("main.js"), r#"{BE_HOST_PORT:"____BE_HOST_PORT____",VERSION:"____VERSION____"}"#);
        put(&panel.join("assets/logo.svg"), "<svg/>");
        panel
    }

    #[test]
    fn the_copy_a_reverse_proxy_serves_is_found() {
        let root = tempfile::tempdir().expect("a folder");
        let (folder, copies) = server(root.path());
        assert!(installed_by_launchpad(&folder));
        assert_eq!(
            served_panels(&folder),
            [Panel { folder: copies.clone(), served: "4.0.0_0123456789".to_owned(), prepared: None }]
        );
        // The folder the record names, when it names one.
        let elsewhere = root.path().join("srv/panels");
        put(&elsewhere.join("4.0.0_aaaaaaaaaa").join(PANEL_RECORD), r#"{"api":"https://api.shop.io"}"#);
        put(&elsewhere.join(SERVING), "4.0.0_aaaaaaaaaa");
        let mut record = read_record(&folder).expect("a record");
        record.insert("adminPanels".to_owned(), Value::from(elsewhere.display().to_string()));
        write_json(&folder.join(RECORD), &Value::Object(record)).expect("written");
        let found: Vec<PathBuf> = served_panels(&folder).into_iter().map(|panel| panel.folder).collect();
        assert_eq!(found, [elsewhere, copies.clone()]);
        // No reverse proxy here (the gateway of the environment is another server), or a copy which says nothing.
        std::fs::remove_file(copies.join(SERVING)).expect("removed");
        put(&root.path().join("srv/panels").join(SERVING), "../../etc");
        assert!(served_panels(&folder).is_empty());
        let plain = root.path().join("opt/api");
        put(&plain.join("api_maker_be"), "x");
        assert!(!installed_by_launchpad(&plain));
        assert!(served_panels(&plain).is_empty());
    }

    #[test]
    fn a_new_version_takes_the_place_of_the_admin_panel_served_and_the_record_says_it() {
        let root = tempfile::tempdir().expect("a folder");
        let (folder, copies) = server(root.path());
        let panel = served_panels(&folder).remove(0);
        // A copy an earlier deployment never switched : it goes.
        put(&copies.join(".am-deploy-4.0.1-0a1b/index.html"), "stale");
        let prepared = prepare_panel(&panel, &new_panel(root.path()), "4.0.1").expect("prepared");
        let made = prepared.prepared.clone().expect("a copy");
        assert!(made.file_name().expect("a name").to_string_lossy().starts_with(".am-deploy-4.0.1-"));
        assert!(!copies.join(".am-deploy-4.0.1-0a1b").exists());
        // Made, not served yet.
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>the panel of 4.0.0</html>");
        assert_eq!(text_of(&made.join("index.html")), "<html>the panel of 4.0.1</html>");
        assert_eq!(text_of(&made.join("main.js")), r#"{BE_HOST_PORT:"http://203.0.113.10:8080",VERSION:"4.0.1"}"#);
        assert_eq!(text_of(&made.join("assets/logo.svg")), "<svg/>");
        let said = read_json(&made.join(PANEL_RECORD)).expect("its record");
        assert_eq!(said["version"], "4.0.1");
        assert_eq!(said["api"], "http://203.0.113.10:8080");
        assert_eq!(said["package"], "@sava-info-systems/api-maker");
        assert_eq!(said["preparedBy"], INSTALLED_BY);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = |path: &Path| std::fs::metadata(path).expect("there").permissions().mode() & 0o777;
            assert_eq!(
                (mode(&made), mode(&made.join("assets")), mode(&made.join("index.html"))),
                (0o755, 0o755, 0o644)
            );
        }

        let staged = Staged { integrity: Some("sha512-of-4.0.1".to_owned()), panels: vec![prepared] };
        let mut note = super::super::switch::Note::new("4.0.1", "4.0.0", super::super::switch::State::Switching);
        assert!(switched(&folder, &staged, "4.0.1", "4.0.0", &mut note).is_empty());
        // The name the configuration of the reverse proxy says serves the new version ; the one before waits next to it.
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>the panel of 4.0.1</html>");
        assert_eq!(text_of(&copies.join("4.0.0_0123456789.am-previous/index.html")), "<html>the panel of 4.0.0</html>");
        assert!(!made.exists());
        assert_eq!(text_of(&copies.join(SERVING)), "4.0.0_0123456789\n", "the configuration says the same name");
        let record = read_record(&folder).expect("a record");
        assert_eq!(record["version"], "4.0.1");
        assert_eq!(record["integrity"], "sha512-of-4.0.1");
        assert_eq!(record["installedBy"], INSTALLED_BY);
        assert_eq!(record["installedFrom"], "4.0.0");
        assert_eq!(
            (&record["package"], &record["runtime"], &record["edition"]),
            (&Value::from("@sava-info-systems/api-maker"), &Value::from("native"), &Value::from("framework"))
        );
        assert_eq!(
            note.panels,
            [Panel { folder: copies.clone(), served: "4.0.0_0123456789".to_owned(), prepared: None }]
        );
        assert_eq!(note.record.as_ref().and_then(|record| record.get("version")), Some(&Value::from("4.0.0")));

        // The new version does not start : both as they were.
        assert!(undone(&folder, &note).is_empty());
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>the panel of 4.0.0</html>");
        assert!(!copies.join("4.0.0_0123456789.am-previous").exists());
        let record = read_record(&folder).expect("a record");
        assert_eq!(record["version"], "4.0.0");
        assert_eq!(record["integrity"], "sha512-of-4.0.0");
        assert!(record.get("installedBy").is_none());
        assert_eq!(
            text_of(&copies.join("4.0.0-beta.10_abcdef0123/index.html")),
            "<html>the panel of 4.0.0-beta.10</html>"
        );
    }

    /// A server of API Maker Cloud has two records : its own, and the one of Launchpad. Both say what runs.
    #[test]
    fn the_record_of_api_maker_cloud_follows_a_switch_and_its_undo() {
        let root = tempfile::tempdir().expect("a folder");
        let (folder, _) = server(root.path());
        assert!(!installed_by_cloud(&folder));
        put(&folder.join(CLOUD_RECORD), r#"{"version":"4.0.0","integrity":"sha512-of-4.0.0"}"#);
        assert!(installed_by_cloud(&folder));
        let staged = Staged { integrity: Some("sha512-of-4.0.1".to_owned()), panels: Vec::new() };
        let mut note = super::super::switch::Note::new("4.0.1", "4.0.0", super::super::switch::State::Switching);
        assert!(switched(&folder, &staged, "4.0.1", "4.0.0", &mut note).is_empty());
        let said = |name: &str| {
            let record = read_json(&folder.join(name)).expect("a record");
            (record["version"].clone(), record["integrity"].clone())
        };
        let (old, new) = (
            (Value::from("4.0.0"), Value::from("sha512-of-4.0.0")),
            (Value::from("4.0.1"), Value::from("sha512-of-4.0.1")),
        );
        assert_eq!((said(CLOUD_RECORD), said(RECORD)), (new.clone(), new));
        assert!(undone(&folder, &note).is_empty());
        assert_eq!((said(CLOUD_RECORD), said(RECORD)), (old.clone(), old));
    }

    #[test]
    fn a_package_sent_to_the_page_has_no_integrity_and_a_second_switch_keeps_one_way_back() {
        let root = tempfile::tempdir().expect("a folder");
        let (folder, copies) = server(root.path());
        let panel = served_panels(&folder).remove(0);
        let first = Staged {
            integrity: None,
            panels: vec![prepare_panel(&panel, &new_panel(root.path()), "4.0.1").expect("made")],
        };
        let mut note = super::super::switch::Note::new("4.0.1", "4.0.0", super::super::switch::State::Switching);
        assert!(switched(&folder, &first, "4.0.1", "4.0.0", &mut note).is_empty());
        assert!(
            read_record(&folder).expect("a record").get("integrity").is_none(),
            "the integrity of 4.0.0 is not the one of 4.0.1"
        );
        // 4.0.2 : the way back is 4.0.1, the copy of 4.0.0 goes.
        let second = Staged {
            integrity: None,
            panels: vec![prepare_panel(&panel, &new_panel(root.path()), "4.0.2").expect("made")],
        };
        let mut note = super::super::switch::Note::new("4.0.2", "4.0.1", super::super::switch::State::Switching);
        assert!(switched(&folder, &second, "4.0.2", "4.0.1", &mut note).is_empty());
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>the panel of 4.0.2</html>");
        assert_eq!(text_of(&copies.join("4.0.0_0123456789.am-previous/index.html")), "<html>the panel of 4.0.1</html>");
        assert_eq!(read_record(&folder).expect("a record")["installedFrom"], "4.0.1");
    }

    #[test]
    fn what_can_not_be_done_is_said_and_never_stops_the_new_version() {
        let root = tempfile::tempdir().expect("a folder");
        let (folder, copies) = server(root.path());
        let panel = served_panels(&folder).remove(0);
        // A package without an admin panel, a served copy which does not say its address.
        assert!(prepare_panel(&panel, &root.path().join("nothing"), "4.0.1").unwrap_err().contains("no admin panel"));
        put(&copies.join("4.0.0_0123456789").join(PANEL_RECORD), r#"{"version":"4.0.0"}"#);
        assert!(prepare_panel(&panel, &new_panel(root.path()), "4.0.1").unwrap_err().contains("address of the API"));
        assert_eq!(
            std::fs::read_dir(&copies)
                .expect("read")
                .flatten()
                .filter(|entry| entry.file_name().to_string_lossy().starts_with(PREPARED))
                .count(),
            0
        );
        // A copy which was never made : the panel served stays, the record still says the new version.
        let staged = Staged { integrity: None, panels: vec![panel] };
        let mut note = super::super::switch::Note::new("4.0.1", "4.0.0", super::super::switch::State::Switching);
        let said = switched(&folder, &staged, "4.0.1", "4.0.0", &mut note);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("stays as it was"), "{said:?}");
        assert!(note.panels.is_empty());
        assert_eq!(text_of(&copies.join("4.0.0_0123456789/index.html")), "<html>the panel of 4.0.0</html>");
        assert_eq!(read_record(&folder).expect("a record")["version"], "4.0.1");
        // A folder without a record : nothing to say, nothing to undo.
        let plain = root.path().join("opt/api");
        std::fs::create_dir_all(&plain).expect("made");
        let mut note = super::super::switch::Note::new("4.0.1", "4.0.0", super::super::switch::State::Switching);
        assert!(switched(&plain, &Staged::default(), "4.0.1", "4.0.0", &mut note).is_empty());
        assert_eq!(note.record, None);
        assert!(undone(&plain, &note).is_empty());
        assert!(!plain.join(RECORD).exists());
    }

    #[test]
    fn placeholders_are_replaced_wherever_they_are() {
        assert_eq!(replaced(b"a____VERSION____b____VERSION____", VERSION_PLACEHOLDER, b"4.1.0"), b"a4.1.0b4.1.0");
        assert_eq!(replaced(b"nothing", VERSION_PLACEHOLDER, b"4.1.0"), b"nothing");
        assert_eq!(replaced(b"", API_PLACEHOLDER, b"x"), b"");
        assert_eq!(replaced(b"____BE_HOST_PORT____", API_PLACEHOLDER, b"https://api.shop.io"), b"https://api.shop.io");
    }
}
