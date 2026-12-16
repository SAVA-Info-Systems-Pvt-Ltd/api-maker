//! `api_maker_be store …` : the tools of the stores of API Maker's data, without starting a server. Launchpad and the
//! installer run them over SSH.
//!
//! | Command | What it does |
//! |---|---|
//! | `store info [--store=URL] [--logs] [--json]` | the kind, the format, the collections, counts and sizes |
//! | `store copy --from=URL --to=URL [--logs=with\|skip\|only] [--replace] [--progress=json]` | every collection and index, in batches of 1,000, then `verify` ; `--replace` : the target ends holding the source and nothing else |
//! | `store verify --from=URL --to=URL [--logs=with\|skip\|only] [--json]` | per collection : the count, and a SHA-256 of the documents in `_id` order |
//! | `store backup --to=FILE [--store=URL] [--logs]` | SQLite's online backup into one file, then its SHA-256 (embedded only) |
//! | `store migrate [--dry-run] [--store=URL] [--logs]` | upgrades the format of an embedded file, after a copy of it |
//! | `store dump --to=FOLDER [--store=URL] [--logs]` | the layout of `mongodump` : a `.bson` and a `.metadata.json` per collection |
//! | `store restore --from=FOLDER [--store=URL] [--logs] [--replace]` | reads that layout, also what `mongodump` wrote (`.gz` too) |
//! | `store check [--store=URL] [--logs] [--json]` | SQLite's `integrity_check`, and every index entry against its document |
//! | `store compact [--store=URL] [--logs]` | SQLite's `VACUUM` |
//! | `store moved --to=URL \| --clear [--store=URL]` | marks an embedded store as moved (a server refuses it then), or unmarks it |
//!
//! `--store` is the store of the settings by default (`dataStore`, read from `.env` and the environment) ; `--logs` takes
//! the store of the logs instead. Exit code 0 : done ; 1 : the stores differ, the
//! check found problems ; 2 : the command could not be done.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use am_internal_db::tools::{self, Compared, CopyOptions};
use am_internal_db::{Operation, Store, StoreOptions};
use am_settings::{LoadOptions, RunMode, Settings};
use bson::{Bson, Document, doc};
use futures_util::TryStreamExt as _;

/// What `api_maker_be store` was asked, read from its arguments.
struct Asked {
    args: Vec<String>,
    settings: Option<Settings>,
}

impl Asked {
    fn value(&self, name: &str) -> Option<String> {
        let prefix = format!("--{name}=");
        self.args
            .iter()
            .find_map(|argument| argument.strip_prefix(&prefix).map(str::to_owned))
            .filter(|value| !value.is_empty())
    }

    fn flag(&self, name: &str) -> bool {
        self.args.contains(&format!("--{name}"))
    }

    /// The store a command works on : `--store`, else the one of the settings (`--logs` : the store of the logs).
    fn store_url(&self) -> Result<String, String> {
        if let Some(url) = self.value("store") {
            return Ok(url);
        }
        let settings = self.settings.as_ref().ok_or("No settings were found : name the store with --store=<URL>.")?;
        if self.flag("logs") {
            if let Some(url) = settings.am.logs.store_url() {
                return Ok(url.to_owned());
            }
            let main = settings.am.store_url();
            return logs_beside(main, &settings.app_root)
                .ok_or_else(|| "The settings name no store of the logs : name it with --store=<URL>.".to_owned());
        }
        let main = settings.am.store_url();
        if main.is_empty() {
            Err("The settings name no store (dataStore) : name it with --store=<URL>.".to_owned())
        } else {
            Ok(main.to_owned())
        }
    }

    /// How the tools open a store : never a new one unless `create`, and a store which moved is read anyway.
    fn options(&self, create: bool) -> StoreOptions {
        let mut options = match &self.settings {
            Some(settings) => am_core::data_store::options(settings, self.flag("logs")),
            None => StoreOptions::default(),
        };
        options.create = create;
        options.ignore_moved = true;
        options.quick_check = false;
        options
    }

    /// The collections a copy or a comparison leaves out : the ones of the logs with `--logs=skip`.
    fn skipped(&self) -> Vec<String> {
        let mut skipped: Vec<String> =
            self.value("skip").map(|names| names.split(',').map(str::to_owned).collect()).unwrap_or_default();
        if self.value("logs").as_deref() == Some("skip") {
            skipped.extend(am_core::model_indexes::logs_collections());
        }
        skipped
    }

    /// The only collections a copy or a comparison looks at : the ones of the logs with `--logs=only` (a store of the
    /// logs of its own).
    fn only(&self) -> Vec<String> {
        let mut only: Vec<String> =
            self.value("only").map(|names| names.split(',').map(str::to_owned).collect()).unwrap_or_default();
        if self.value("logs").as_deref() == Some("only") {
            only.extend(am_core::model_indexes::logs_collections());
        }
        only
    }
}

/// The store of the logs beside an embedded store of the main data (`data/api_maker_logs.db`).
fn logs_beside(main: &str, app_root: &Path) -> Option<String> {
    match am_internal_db::url::parse(main, Some(app_root)).ok()? {
        am_internal_db::url::Target::Sqlite(am_internal_db::url::SqliteLocation::File(file)) => {
            let stem = file.file_stem()?.to_string_lossy().into_owned();
            let name = match file.extension() {
                Some(extension) => format!("{stem}_logs.{}", extension.to_string_lossy()),
                None => format!("{stem}_logs"),
            };
            Some(format!("sqlite:{}", file.with_file_name(name).display()))
        }
        _ => None,
    }
}

fn out(text: &str) {
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn json_line(value: &serde_json::Value) {
    out(&format!("{value}\n"));
}

/// `api_maker_be store …`.
pub(crate) fn command(args: &[String]) -> ExitCode {
    let process_env = std::env::vars().collect::<am_settings::EnvMap>();
    let app_root = args
        .iter()
        .find_map(|argument| argument.strip_prefix("--appRoot=").map(PathBuf::from))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    let settings = Settings::load(LoadOptions {
        app_root,
        args: args
            .iter()
            .filter(|argument| {
                argument.starts_with("--envPath=")
                    || argument.starts_with("--settingsPath=")
                    || argument.starts_with("--am.")
            })
            .cloned()
            .collect(),
        process_env,
        run_mode: RunMode::ApiMaker,
    })
    .ok();
    let asked = Asked { args: args.to_vec(), settings };
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            out(&format!("The command could not start : {error}\n"));
            return ExitCode::from(2);
        }
    };
    let done = runtime.block_on(async {
        match args.first().map(String::as_str) {
            Some("info") => info(&asked).await,
            Some("copy") => copy(&asked).await,
            Some("verify") => verify(&asked).await,
            Some("backup") => backup(&asked).await,
            Some("migrate") => migrate(&asked).await,
            Some("dump") => dump(&asked).await,
            Some("restore") => restore(&asked).await,
            Some("check") => check(&asked).await,
            Some("compact") => compact(&asked).await,
            Some("moved") => moved(&asked).await,
            _ => {
                Err("api_maker_be store info|copy|verify|backup|migrate|dump|restore|check|compact|moved (see --help)"
                    .to_owned())
            }
        }
    });
    match done {
        Ok(code) => code,
        Err(error) => {
            out(&format!("❌ {error}\n"));
            ExitCode::from(2)
        }
    }
}

async fn open(asked: &Asked, url: &str, create: bool) -> Result<Store, String> {
    Store::open(url, &asked.options(create)).await.map_err(|error| error.to_string())
}

fn bson_to_json(value: Bson) -> serde_json::Value {
    value.into_relaxed_extjson()
}

async fn info(asked: &Asked) -> Result<ExitCode, String> {
    let url = asked.store_url()?;
    let store = open(asked, &url, false).await?;
    let info = store.info().await.map_err(|error| error.to_string())?;
    store.close().await;
    if asked.flag("json") {
        json_line(&bson_to_json(Bson::Document(info)));
        return Ok(ExitCode::SUCCESS);
    }
    out(&format!(
        "Store : {} ({})\n",
        am_internal_db::url::without_password(&url),
        info.get_str("kind").unwrap_or_default()
    ));
    out(&format!("Database : {}\n", info.get_str("database").unwrap_or_default()));
    if let Ok(format) = info.get_i64("format") {
        out(&format!("Format : {format}, made by {}\n", info.get_str("madeBy").unwrap_or_default()));
    }
    for (label, name) in [("Data", "dataSize"), ("Storage", "storageSize"), ("Indexes", "indexSize")] {
        if let Some(size) = info.get(name).and_then(|value| {
            value.as_i64().or_else(|| value.as_i32().map(i64::from)).or_else(|| value.as_f64().map(|size| size as i64))
        }) {
            out(&format!("{label} : {} KB\n", size / 1024));
        }
    }
    for collection in
        info.get_array("collections").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
    {
        out(&format!(
            "  {:<40} {:>10}\n",
            collection.get_str("name").unwrap_or_default(),
            collection.get("count").map(ToString::to_string).unwrap_or_default()
        ));
    }
    Ok(ExitCode::SUCCESS)
}

fn compared_lines(compared: &[Compared]) -> (bool, Vec<String>) {
    let mut lines = Vec::new();
    let mut same = true;
    for item in compared {
        let count = |summary: &Option<tools::Summary>| {
            summary.as_ref().map_or_else(|| "-".to_owned(), |summary| summary.count.to_string())
        };
        if item.same() {
            lines.push(format!("  ✔ {:<40} {:>10}", item.collection, count(&item.from)));
        } else {
            same = false;
            lines.push(format!("  ✖ {:<40} {:>10} ≠ {:>10}", item.collection, count(&item.from), count(&item.to)));
        }
    }
    (same, lines)
}

fn compared_json(compared: &[Compared]) -> serde_json::Value {
    let summary = |summary: &Option<tools::Summary>| match summary {
        Some(summary) => {
            serde_json::json!({ "count": summary.count, "sha256": summary.sha256, "indexes": summary.indexes })
        }
        None => serde_json::Value::Null,
    };
    serde_json::json!({
        "same": compared.iter().all(Compared::same),
        "collections": compared.iter().map(|item| serde_json::json!({
            "collection": item.collection, "same": item.same(), "from": summary(&item.from), "to": summary(&item.to),
        })).collect::<Vec<_>>(),
    })
}

async fn copy(asked: &Asked) -> Result<ExitCode, String> {
    let from_url = asked.value("from").ok_or("store copy needs --from=<URL>")?;
    let to_url = asked.value("to").ok_or("store copy needs --to=<URL>")?;
    let from = open(asked, &from_url, false).await?;
    // A new embedded target keeps the name of the database of the source : the texts of its errors stay the same.
    let mut target_options = asked.options(true);
    target_options.database = Some(from.name().to_owned());
    let to = Store::open(&to_url, &target_options).await.map_err(|error| error.to_string())?;
    let options = CopyOptions {
        only: asked.only(),
        skip: asked.skipped(),
        replace: asked.flag("replace"),
        ..CopyOptions::default()
    };
    let json = asked.value("progress").as_deref() == Some("json");
    let mut told = |progress: &tools::Progress| {
        if json {
            json_line(
                &serde_json::json!({ "collection": progress.collection, "copied": progress.copied, "total": progress.total }),
            );
        }
    };
    let copied = tools::copy(&from, &to, &options, &mut told).await.map_err(|error| error.to_string())?;
    if !json {
        for done in &copied {
            out(&format!("  {:<40} {:>10} documents, {} indexes\n", done.collection, done.documents, done.indexes));
        }
    }
    let compared = tools::verify(&from, &to, &options.only, &options.skip).await.map_err(|error| error.to_string())?;
    from.close().await;
    to.close().await;
    let (same, lines) = compared_lines(&compared);
    if json {
        json_line(&serde_json::json!({ "copied": copied.len(), "verified": compared_json(&compared) }));
    } else {
        for line in lines {
            out(&format!("{line}\n"));
        }
        out(if same {
            "✅ Copied and verified : both stores hold the same.\n"
        } else {
            "❌ Copied, but the stores differ.\n"
        });
    }
    Ok(if same { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

async fn verify(asked: &Asked) -> Result<ExitCode, String> {
    let from_url = asked.value("from").ok_or("store verify needs --from=<URL>")?;
    let to_url = asked.value("to").ok_or("store verify needs --to=<URL>")?;
    let from = open(asked, &from_url, false).await?;
    let to = open(asked, &to_url, false).await?;
    let compared =
        tools::verify(&from, &to, &asked.only(), &asked.skipped()).await.map_err(|error| error.to_string())?;
    from.close().await;
    to.close().await;
    let (same, lines) = compared_lines(&compared);
    if asked.flag("json") {
        json_line(&compared_json(&compared));
    } else {
        for line in lines {
            out(&format!("{line}\n"));
        }
        out(if same { "✅ Both stores hold the same.\n" } else { "❌ The stores differ.\n" });
    }
    Ok(if same { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

async fn backup(asked: &Asked) -> Result<ExitCode, String> {
    let target = asked.value("to").map(PathBuf::from).ok_or("store backup needs --to=<file>")?;
    let store = open(asked, &asked.store_url()?, false).await?;
    let backup = store.backup(&target).await.map_err(|error| error.to_string());
    store.close().await;
    let backup = backup?;
    if asked.flag("json") {
        json_line(&serde_json::json!({ "file": backup.file, "bytes": backup.bytes, "sha256": backup.sha256 }));
    } else {
        out(&format!("✅ {} : {} bytes, SHA-256 {}\n", backup.file.display(), backup.bytes, backup.sha256));
    }
    Ok(ExitCode::SUCCESS)
}

async fn migrate(asked: &Asked) -> Result<ExitCode, String> {
    let url = asked.store_url()?;
    let am_internal_db::url::Target::Sqlite(am_internal_db::url::SqliteLocation::File(file)) =
        am_internal_db::url::parse(&url, asked.settings.as_ref().map(|settings| settings.app_root.as_path()))
            .map_err(|error| error.to_string())?
    else {
        out("The store is no embedded file : it has no format to upgrade.\n");
        return Ok(ExitCode::SUCCESS);
    };
    let format = am_internal_db::sqlite::file_format(&file)
        .map_err(|error| error.to_string())?
        .ok_or("The file is no store of API Maker.")?;
    let wanted = am_internal_db::sqlite::FORMAT;
    if asked.flag("dry-run") || format >= wanted {
        out(&format!(
            "{} : format {format}, this API Maker writes the format {wanted}{}\n",
            file.display(),
            if format < wanted { " : it would be upgraded, after a copy of the file" } else { "" }
        ));
        return Ok(ExitCode::SUCCESS);
    }
    // The opening upgrades it, after a copy next to it.
    let mut options = asked.options(false);
    options.ignore_moved = false;
    let store = Store::open(&url, &options).await.map_err(|error| error.to_string())?;
    store.close().await;
    out(&format!("✅ {} upgraded from the format {format} to {wanted}.\n", file.display()));
    Ok(ExitCode::SUCCESS)
}

async fn check(asked: &Asked) -> Result<ExitCode, String> {
    let store = open(asked, &asked.store_url()?, false).await?;
    let checked = store.check().await.map_err(|error| error.to_string());
    store.close().await;
    let checked = checked?;
    if asked.flag("json") {
        json_line(&serde_json::json!({
            "collections": checked.collections, "documents": checked.documents, "keys": checked.keys, "problems": checked.problems,
        }));
    } else {
        out(&format!(
            "{} collections, {} documents, {} keys of indexes\n",
            checked.collections, checked.documents, checked.keys
        ));
        for problem in &checked.problems {
            out(&format!("  ✖ {problem}\n"));
        }
        out(if checked.problems.is_empty() { "✅ The store is sound.\n" } else { "❌ The store has problems.\n" });
    }
    Ok(if checked.problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::from(1) })
}

async fn compact(asked: &Asked) -> Result<ExitCode, String> {
    let store = open(asked, &asked.store_url()?, false).await?;
    let sizes = store.compact().await.map_err(|error| error.to_string());
    store.close().await;
    let (before, after) = sizes?;
    out(&format!("✅ Compacted : {} KB → {} KB\n", before / 1024, after / 1024));
    Ok(ExitCode::SUCCESS)
}

async fn moved(asked: &Asked) -> Result<ExitCode, String> {
    let store = open(asked, &asked.store_url()?, false).await?;
    let target = asked.value("to");
    if target.is_none() && !asked.flag("clear") {
        store.close().await;
        return Err("store moved needs --to=<URL of the new store> or --clear".to_owned());
    }
    let done = store.mark_moved(target.as_deref()).await.map_err(|error| error.to_string());
    store.close().await;
    done?;
    out(&match target {
        Some(target) => format!(
            "✅ Marked as moved to {} : a server refuses this store now.\n",
            am_internal_db::url::without_password(&target)
        ),
        None => "✅ The mark of a move is removed : a server opens this store again.\n".to_owned(),
    });
    Ok(ExitCode::SUCCESS)
}

// ───────────────────────────────────────── the layout of mongodump ─────────────────────────────────────────

/// Writes every collection in the layout of `mongodump` : `<folder>/<database>/<collection>.bson` (the documents one
/// after the other) and `<collection>.metadata.json` (its indexes, in canonical Extended JSON). `mongorestore` takes it.
async fn dump(asked: &Asked) -> Result<ExitCode, String> {
    let folder = asked.value("to").map(PathBuf::from).ok_or("store dump needs --to=<folder>")?;
    let store = open(asked, &asked.store_url()?, false).await?;
    let done = dump_into(&store, &folder).await;
    store.close().await;
    let (folder, counts) = done?;
    for (collection, count) in &counts {
        out(&format!("  {collection:<40} {count:>10}\n"));
    }
    out(&format!("✅ Dumped into {}\n", folder.display()));
    Ok(ExitCode::SUCCESS)
}

async fn dump_into(store: &Store, folder: &Path) -> Result<(PathBuf, BTreeMap<String, u64>), String> {
    let folder = folder.join(store.name());
    std::fs::create_dir_all(&folder).map_err(|error| format!("{} can not be made : {error}", folder.display()))?;
    let mut counts = BTreeMap::new();
    let mut names = store.list_collection_names().await.map_err(|error| error.to_string())?;
    names.sort();
    for name in names.into_iter().filter(|name| !name.starts_with("system.")) {
        let collection = store.collection::<Document>(&name);
        let path = folder.join(format!("{name}.bson"));
        let mut file = std::io::BufWriter::new(
            std::fs::File::create(&path).map_err(|error| format!("{} : {error}", path.display()))?,
        );
        let mut cursor = collection.find(doc! {}).await.map_err(|error| error.to_string())?;
        let mut count = 0_u64;
        while let Some(document) = cursor.try_next().await.map_err(|error| error.to_string())? {
            let bytes = document.to_vec().map_err(|error| error.to_string())?;
            file.write_all(&bytes).map_err(|error| format!("{} : {error}", path.display()))?;
            count += 1;
        }
        file.flush().map_err(|error| format!("{} : {error}", path.display()))?;
        let indexes: Vec<serde_json::Value> = collection
            .list_indexes()
            .await
            .map_err(|error| error.to_string())?
            .into_iter()
            .map(|spec| Bson::Document(spec).into_canonical_extjson())
            .collect();
        let metadata =
            serde_json::json!({ "indexes": indexes, "uuid": "", "collectionName": name, "type": "collection" });
        let path = folder.join(format!("{name}.metadata.json"));
        std::fs::write(&path, metadata.to_string()).map_err(|error| format!("{} : {error}", path.display()))?;
        counts.insert(name, count);
    }
    Ok((folder, counts))
}

/// Reads the layout of `mongodump` (`--gzip` too) : the `.bson` files of a folder, or of the one folder of a database
/// in it, into the store, with the indexes of their `.metadata.json`.
async fn restore(asked: &Asked) -> Result<ExitCode, String> {
    let folder = asked.value("from").map(PathBuf::from).ok_or("store restore needs --from=<folder>")?;
    let store = open(asked, &asked.store_url()?, true).await?;
    let done = restore_from(&store, &folder, asked.flag("replace")).await;
    store.close().await;
    for (collection, count) in &done? {
        out(&format!("  {collection:<40} {count:>10}\n"));
    }
    out("✅ Restored.\n");
    Ok(ExitCode::SUCCESS)
}

/// The `.bson` files of a dump : in the folder, else in its only sub-folder (`<dump>/<database>/`).
fn dump_files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let list = |folder: &Path| -> Result<Vec<PathBuf>, String> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
            .map_err(|error| format!("{} : {error}", folder.display()))?
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|path| {
                let name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
                name.ends_with(".bson") || name.ends_with(".bson.gz")
            })
            .collect();
        files.sort();
        Ok(files)
    };
    let files = list(folder)?;
    if !files.is_empty() {
        return Ok(files);
    }
    let folders: Vec<PathBuf> = std::fs::read_dir(folder)
        .map_err(|error| format!("{} : {error}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.is_dir())
        .collect();
    match folders.as_slice() {
        [only] => list(only),
        [] => Err(format!("{} holds no dump", folder.display())),
        _ => Err(format!("{} holds the dumps of several databases : name the folder of one", folder.display())),
    }
}

async fn restore_from(store: &Store, folder: &Path, replace: bool) -> Result<BTreeMap<String, u64>, String> {
    let mut counts = BTreeMap::new();
    for path in dump_files(folder)? {
        let file_name = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let gzip = file_name.ends_with(".gz");
        let name = file_name.trim_end_matches(".gz").trim_end_matches(".bson").to_owned();
        if name.starts_with("system.") {
            continue;
        }
        let raw = std::fs::read(&path).map_err(|error| format!("{} : {error}", path.display()))?;
        let bytes = if gzip {
            let mut plain = Vec::new();
            flate2::read::GzDecoder::new(raw.as_slice())
                .read_to_end(&mut plain)
                .map_err(|error| format!("{} : {error}", path.display()))?;
            plain
        } else {
            raw
        };
        let collection = store.collection::<Document>(&name);
        if collection.estimated_document_count().await.map_err(|error| error.to_string())? > 0 {
            if !replace {
                return Err(format!(
                    "The store already holds documents of '{name}' : restore with --replace to empty it first."
                ));
            }
            collection.drop().await.map_err(|error| error.to_string())?;
        }
        store.create_collection(&name).await.map_err(|error| error.to_string())?;
        let mut count = 0_u64;
        let mut batch = Vec::with_capacity(1_000);
        let mut rest = bytes.as_slice();
        while !rest.is_empty() {
            let size = rest.get(..4).map(|size| i32::from_le_bytes([size[0], size[1], size[2], size[3]])).unwrap_or(0);
            let size =
                usize::try_from(size).map_err(|_| format!("{} : a document of a negative size", path.display()))?;
            if size < 5 || size > rest.len() {
                return Err(format!("{} : a document is cut short", path.display()));
            }
            let document =
                Document::from_reader(&mut &rest[..size]).map_err(|error| format!("{} : {error}", path.display()))?;
            rest = &rest[size..];
            batch.push(document);
            if batch.len() == 1_000 {
                count += u64::try_from(batch.len()).unwrap_or(0);
                collection.insert_many(std::mem::take(&mut batch)).await.map_err(|error| error.to_string())?;
            }
        }
        if !batch.is_empty() {
            count += u64::try_from(batch.len()).unwrap_or(0);
            collection.insert_many(batch).await.map_err(|error| error.to_string())?;
        }
        for spec in metadata_indexes(&path.with_file_name(format!("{name}.metadata.json")))? {
            if spec.get_str("name").ok() == Some("_id_") {
                continue;
            }
            store
                .execute(Operation::CreateIndexes { collection: name.clone(), indexes: vec![spec] })
                .await
                .map_err(|error| format!("an index of '{name}' : {error}"))?;
        }
        counts.insert(name, count);
    }
    Ok(counts)
}

/// The indexes a `.metadata.json` of `mongodump` holds (`.metadata.json.gz` too) : none without one.
fn metadata_indexes(path: &Path) -> Result<Vec<Document>, String> {
    let gz = PathBuf::from(format!("{}.gz", path.display()));
    let text = if path.exists() {
        std::fs::read_to_string(path).map_err(|error| format!("{} : {error}", path.display()))?
    } else if gz.exists() {
        let mut text = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(&gz).map_err(|error| format!("{} : {error}", gz.display()))?)
            .read_to_string(&mut text)
            .map_err(|error| format!("{} : {error}", gz.display()))?;
        text
    } else {
        return Ok(Vec::new());
    };
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("{} : {error}", path.display()))?;
    let Some(indexes) = value.get("indexes").and_then(serde_json::Value::as_array) else { return Ok(Vec::new()) };
    indexes
        .iter()
        .map(|index| match Bson::try_from(index.clone()) {
            Ok(Bson::Document(mut spec)) => {
                spec.remove("ns");
                Ok(spec)
            }
            Ok(other) => Err(format!("{} : an index which is no document : {other}", path.display())),
            Err(error) => Err(format!("{} : {error}", path.display())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn embedded() -> Store {
        Store::open("sqlite::memory:", &StoreOptions { create: true, ..StoreOptions::default() })
            .await
            .expect("a store")
    }

    #[tokio::test]
    async fn a_dump_is_restored_whole_with_its_indexes() {
        let folder = tempfile::tempdir().expect("a folder");
        let from = embedded().await;
        let users = from.collection::<Document>("am_users");
        users
            .insert_many(
                (0..1_500).map(|n| doc! { "_id": n, "email": format!("u{n}@x"), "at": bson::DateTime::from_millis(n) }),
            )
            .await
            .expect("inserted");
        users
            .create_index(
                am_internal_db::IndexModel::builder()
                    .keys(doc! { "email": 1 })
                    .options(am_internal_db::options::IndexOptions::builder().unique(true).build())
                    .build(),
            )
            .await
            .expect("an index");
        from.create_collection("am_empty").await.expect("made");
        let (dumped, counts) = dump_into(&from, folder.path()).await.expect("dumped");
        assert_eq!(counts.get("am_users"), Some(&1_500));
        assert!(dumped.join("am_users.bson").exists() && dumped.join("am_users.metadata.json").exists());
        let metadata = std::fs::read_to_string(dumped.join("am_users.metadata.json")).expect("read");
        assert!(
            metadata.contains(r#""$numberInt":"2""#),
            "canonical Extended JSON, as mongodump writes it : {metadata}"
        );

        let to = embedded().await;
        let restored = restore_from(&to, folder.path(), false).await.expect("restored");
        assert_eq!(restored.get("am_users"), Some(&1_500));
        assert_eq!(restored.get("am_empty"), Some(&0));
        let compared = tools::verify(&from, &to, &[], &[]).await.expect("compared");
        assert!(compared.iter().all(Compared::same), "{compared:?}");
        assert!(restore_from(&to, folder.path(), false).await.is_err(), "never mixed");
        restore_from(&to, &dumped, true).await.expect("restored again, from the folder of the database");
        from.close().await;
        to.close().await;
    }

    #[test]
    fn the_logs_are_beside_an_embedded_store() {
        assert_eq!(
            logs_beside("sqlite:data/api_maker.db", Path::new("/srv/am")),
            Some("sqlite:/srv/am/data/api_maker_logs.db".to_owned())
        );
        assert_eq!(logs_beside("mongodb://h/db", Path::new("/srv/am")), None);
    }
}
