//! Where a database goes on the machine of a server : where API Maker Launchpad would put a database of that name
//! there, so that Launchpad finds it and can take it over.
//!
//! - **Cloud** : a server Launchpad's Cloud mode installed (its record `/root/config/api_maker_cloud_run.json` is
//!   there). The container is `db_<name>`, its data the folder `/root/docker-data/db_<name>`, and its label
//!   `dev.apimaker.cloud-run.ready` says how to know it answers, as Launchpad's databases do.
//! - **Local Run** : a folder of Launchpad's Local mode (Launchpad started API Maker, `AM_LOCAL_RUN=true`, and its
//!   state file is next to the folder of API Maker). The container and the Docker volume are the ones Launchpad gives a
//!   database of that name (`amlr_<folder id>_db_<name>`, `…_data`) ; its port is published on the address Launchpad
//!   publishes the ports of the folder on, and its instance goes into the block of the secret Launchpad manages.
//! - **Standalone** : anywhere else. `db_<name>` with the Docker volume `db_<name>_data`.
//!
//! On a server of Launchpad, the databases are also listed in [`MANIFEST`], next to Launchpad's own configuration :
//! Launchpad reads it to show them, and takes them into its own records (Local mode). The file holds passwords : it is
//! readable by its owner only, as Launchpad's own state file.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Installed, Place, Storage};
use crate::app::App;

/// The record Launchpad's Cloud mode keeps on the servers it installed.
const CLOUD_RECORD: &str = "/root/config/api_maker_cloud_run.json";
/// The folder of the configuration of a server of Launchpad's Cloud mode.
const CLOUD_CONFIG: &str = "/root/config";
/// Where Launchpad's Cloud mode keeps the data of containers.
pub const CLOUD_DATA: &str = "/root/docker-data";
/// The state file of a folder of Launchpad's Local mode, in the folder.
const LOCAL_STATE: &str = ".api_maker_launchpad_state";
/// The file which lists the databases of the installer, in the folder of the configuration of Launchpad.
pub const MANIFEST: &str = "api_maker_databases.json";
/// What the file says it is.
pub const MANIFEST_FORMAT: &str = "api-maker-databases";

/// How the machine of a server is laid out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layout {
    /// A server of Launchpad's Cloud mode.
    Cloud,
    /// A folder of Launchpad's Local mode.
    LocalRun {
        /// The folder.
        root: PathBuf,
        /// The id of the folder (its containers are `amlr_<id>_…`).
        id: String,
        /// The address Launchpad publishes the ports of the folder on : `127.0.0.1`, or `0.0.0.0` on Linux.
        bind: String,
    },
    /// Anywhere else.
    Standalone,
}

impl Layout {
    /// What the label of a container and the page say : `cloud`, `local-run`, `standalone`.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Cloud => "cloud",
            Self::LocalRun { .. } => "local-run",
            Self::Standalone => "standalone",
        }
    }

    /// Where the manifest goes : none outside Launchpad.
    #[must_use]
    pub fn manifest(&self) -> Option<PathBuf> {
        match self {
            Self::Cloud => Some(Path::new(CLOUD_CONFIG).join(MANIFEST)),
            Self::LocalRun { root, .. } => Some(root.join("config").join(MANIFEST)),
            Self::Standalone => None,
        }
    }
}

/// The layout of the machine of this server.
#[must_use]
pub fn layout(app: &App) -> Layout {
    let local_run = app.settings.env.get("AM_LOCAL_RUN").is_some_and(|value| value.eq_ignore_ascii_case("true"));
    if local_run && let Some(found) = app.settings.app_root.parent().and_then(local_run_of) {
        return found;
    }
    if Path::new(CLOUD_RECORD).is_file() {
        return Layout::Cloud;
    }
    Layout::Standalone
}

/// The folder of Launchpad's Local mode at `root` : its id and the address of its ports, from its state file.
fn local_run_of(root: &Path) -> Option<Layout> {
    let text = std::fs::read_to_string(root.join(LOCAL_STATE)).ok()?;
    let state: serde_json::Value = serde_json::from_str(&text).ok()?;
    let id = state["id"].as_str().filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))?;
    let bind = match state["network"]["bindAddress"].as_str() {
        Some(address @ ("127.0.0.1" | "0.0.0.0")) => address.to_owned(),
        _ => "127.0.0.1".to_owned(),
    };
    Some(Layout::LocalRun { root: root.to_owned(), id: id.to_owned(), bind })
}

/// Where a database named `name` goes. `network` : the other servers reach it (its port is published on every address
/// of the machine) ; else this machine and its containers only : on Linux the address of the bridge of Docker
/// (`gateway`), which the sandboxes reach, with `127.0.0.1`.
#[must_use]
pub fn place(layout: &Layout, name: &str, network: bool, linux: bool, gateway: Option<&str>) -> Place {
    let service = format!("db_{name}");
    let project = format!("amdb_{name}");
    let local = |bind: &str| -> Vec<String> {
        if network {
            return vec!["0.0.0.0".to_owned()];
        }
        let mut addresses = vec![bind.to_owned()];
        if linux
            && bind != "0.0.0.0"
            && let Some(gateway) = gateway.filter(|gateway| !gateway.is_empty())
        {
            addresses.push(gateway.to_owned());
        }
        addresses
    };
    match layout {
        Layout::Cloud => Place {
            layout: "cloud",
            container: service.clone(),
            storage: Storage::Folder(format!("{CLOUD_DATA}/{service}")),
            addresses: local("127.0.0.1"),
            project,
            service,
            launchpad_ready: true,
        },
        Layout::LocalRun { id, bind, .. } => {
            let container = format!("amlr_{id}_{service}");
            Place {
                layout: "local-run",
                storage: Storage::Volume(format!("{container}_data")),
                container,
                addresses: local(bind),
                project,
                service,
                launchpad_ready: false,
            }
        }
        Layout::Standalone => Place {
            layout: "standalone",
            storage: Storage::Volume(format!("{service}_data")),
            container: service.clone(),
            addresses: local("127.0.0.1"),
            project,
            service,
            launchpad_ready: false,
        },
    }
}

/// The instance API Maker made for a database, as Launchpad records it.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct LinkedInstance {
    pub name: String,
    pub api_path: String,
    pub secret_path: String,
}

/// A database of the manifest : what Launchpad needs to show it and to take it over.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub engine: String,
    pub version: String,
    pub image: String,
    pub container: String,
    pub port: u16,
    pub container_port: u16,
    pub username: String,
    pub password: String,
    pub database: String,
    /// `volume` or `folder`.
    pub storage: String,
    /// The Docker volume of its data.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub volume: String,
    /// The folder of its data.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub folder: String,
    /// The options of the engine, as Launchpad names them (`replicaSet`, `storage`).
    pub options: std::collections::BTreeMap<String, String>,
    /// RFC 3339.
    pub created_at: String,
    pub layout: String,
    pub account: String,
    pub server: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instance: Option<LinkedInstance>,
}

impl Entry {
    /// The entry of a database just installed.
    #[must_use]
    pub fn of(db: &Installed, password: &str, server: &str) -> Self {
        let container_port = super::engine(&db.engine).map_or(0, |engine| engine.container_port);
        let folder = db.storage.starts_with('/');
        let mut options = std::collections::BTreeMap::new();
        options.insert("storage".to_owned(), if folder { "folder" } else { "volume" }.to_owned());
        if db.engine == "mongodb" {
            options.insert("replicaSet".to_owned(), db.replica_set.to_string());
        }
        let created = chrono::DateTime::from_timestamp_millis(db.created_at).unwrap_or_default();
        Self {
            id: db.id.clone(),
            name: db.name.clone(),
            engine: db.engine.clone(),
            version: db.version.clone(),
            image: db.image.clone(),
            container: db.container.clone(),
            port: db.port,
            container_port,
            username: db.username.clone(),
            password: password.to_owned(),
            database: db.database.clone(),
            storage: if folder { "folder" } else { "volume" }.to_owned(),
            volume: if folder { String::new() } else { db.storage.clone() },
            folder: if folder { db.storage.clone() } else { String::new() },
            options,
            created_at: created.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            layout: db.layout.clone(),
            account: db.account.clone(),
            server: server.to_owned(),
            instance: None,
        }
    }
}

/// The manifest.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Manifest {
    pub format: String,
    pub version: u32,
    pub note: String,
    pub databases: Vec<Entry>,
}

impl Default for Manifest {
    fn default() -> Self {
        Self {
            format: MANIFEST_FORMAT.to_owned(),
            version: 1,
            note: "Databases installed from the Database Installer page of API Maker. API Maker Launchpad reads this file \
                   and can take them over. API Maker rewrites it : change the databases from the page or from Launchpad."
                .to_owned(),
            databases: Vec::new(),
        }
    }
}

/// One change of a manifest at a time on this server.
static WRITING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Changes the manifest at `path` : read (a file which is not there, or not one, is an empty manifest), changed,
/// written whole under another name, then renamed over it.
///
/// # Errors
///
/// The file could not be written.
pub fn change(path: &Path, change: impl FnOnce(&mut Manifest)) -> Result<(), String> {
    let _turn = WRITING.lock();
    let mut manifest = read(path);
    change(&mut manifest);
    let text = serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?;
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| format!("{} : {error}", folder.display()))?;
    }
    let next = path.with_extension("json.next");
    std::fs::write(&next, format!("{text}\n")).map_err(|error| format!("{} : {error}", next.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&next, path).map_err(|error| format!("{} : {error}", path.display()))
}

/// The manifest at `path`.
#[must_use]
pub fn read(path: &Path) -> Manifest {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<Manifest>(&text).ok())
        .filter(|manifest| manifest.format == MANIFEST_FORMAT)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_goes_where_launchpad_puts_its_own() {
        let cloud = place(&Layout::Cloud, "shop", false, true, Some("172.17.0.1"));
        assert_eq!(cloud.container, "db_shop");
        assert_eq!(cloud.storage, Storage::Folder("/root/docker-data/db_shop".into()));
        assert_eq!(cloud.addresses, ["127.0.0.1", "172.17.0.1"]);
        assert!(cloud.launchpad_ready);
        let local = Layout::LocalRun { root: PathBuf::from("/p"), id: "k3x9".into(), bind: "127.0.0.1".into() };
        let local = place(&local, "shop", false, false, Some("172.17.0.1"));
        assert_eq!(local.container, "amlr_k3x9_db_shop");
        assert_eq!(local.storage, Storage::Volume("amlr_k3x9_db_shop_data".into()));
        assert_eq!(local.addresses, ["127.0.0.1"], "macOS and Windows : the gateway is no address of the machine");
        let alone = place(&Layout::Standalone, "shop", true, true, Some("172.17.0.1"));
        assert_eq!((alone.container.as_str(), alone.addresses.as_slice()), ("db_shop", &["0.0.0.0".to_owned()][..]));
        assert_eq!((alone.project.as_str(), alone.service.as_str()), ("amdb_shop", "db_shop"));
    }

    #[test]
    fn the_folder_of_launchpad_is_read_from_its_state_file() {
        let folder = std::env::temp_dir().join(format!("amdb-host-{}", super::super::new_id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        assert_eq!(local_run_of(&folder), None);
        std::fs::write(folder.join(LOCAL_STATE), r#"{"id":"ab12","network":{"bindAddress":"0.0.0.0"}}"#)
            .expect("state");
        assert_eq!(
            local_run_of(&folder),
            Some(Layout::LocalRun { root: folder.clone(), id: "ab12".into(), bind: "0.0.0.0".into() })
        );
        assert_eq!(
            Layout::LocalRun { root: folder.clone(), id: "ab12".into(), bind: String::new() }.manifest(),
            Some(folder.join("config").join(MANIFEST))
        );
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_manifest_is_changed_in_place_and_keeps_the_others() {
        let folder = std::env::temp_dir().join(format!("amdb-manifest-{}", super::super::new_id()));
        let path = folder.join("config").join(MANIFEST);
        let db = Installed {
            id: "ab12cd34".into(),
            name: "shop".into(),
            engine: "mongodb".into(),
            storage: "db_shop_data".into(),
            created_at: 1_700_000_000_000,
            replica_set: true,
            ..Installed::default()
        };
        change(&path, |manifest| manifest.databases.push(Entry::of(&db, "pw", "s1"))).expect("written");
        change(&path, |manifest| manifest.databases.push(Entry { id: "x".into(), ..Entry::default() }))
            .expect("written");
        let read = read(&path);
        assert_eq!(read.format, MANIFEST_FORMAT);
        assert_eq!(read.databases.len(), 2);
        let first = &read.databases[0];
        assert_eq!(
            (first.storage.as_str(), first.volume.as_str(), first.password.as_str()),
            ("volume", "db_shop_data", "pw")
        );
        assert_eq!(first.options.get("replicaSet").map(String::as_str), Some("true"));
        assert_eq!(first.created_at, "2023-11-14T22:13:20Z");
        change(&path, |manifest| manifest.databases.retain(|entry| entry.id != "x")).expect("written");
        assert_eq!(super::read(&path).databases.len(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).expect("the file").permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "it holds passwords");
        }
        let _ = std::fs::remove_dir_all(&folder);
    }
}
