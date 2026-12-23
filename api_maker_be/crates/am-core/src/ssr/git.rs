//! The SSR websites of an account in its git repository : a folder per website in `src/ssr`, named as the website
//! (`src/ssr/shop/pages/index.tsx`), with :
//!
//! - its files, as the website has them ;
//! - `website.yaml` : what the website is (its title, its description, its template, whether it answers) ;
//! - written for the editors, and never read back : `tsconfig.json` (JSX, `@/` the root of the website) and
//!   `am-ssr.d.ts`, the declarations of the module `am-ssr` and of JSX. A folder of a website is a project which
//!   TypeScript checks as it is, in a clone of the repository.
//!
//! A commit writes them ([`write`]). A pull makes every website of the folder what the branch has, file by file, and
//! takes away the websites of the account the branch does not have ([`read`]). A change of the Git page is taken back
//! from the commit of the branch ([`revert`]).
//!
//! The local client of the account has the same folders : it gets them with every file of the account, saves back a
//! folder it changed ([`read`]) and takes away the website of a folder it deleted ([`remove_folder`]). What the panel
//! changes is sent to it ([`tell_local_client`]).

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::store;
use crate::app::App;
use crate::error::Thrown;
use crate::git::kinds::{REPO, SRC, SyncType};
use crate::git::memfs::{MemFs, join};
use crate::git::read::Reader;
use crate::git::write::{Writer, lean_document, status_of, status_of_kind};

/// The folder of the websites in `src`.
pub const FOLDER: &str = "ssr";
/// The file of what a website is.
pub const WEBSITE_YAML: &str = "website.yaml";
/// The settings of TypeScript of a website, written for the editors.
pub const TS_CONFIG: &str = "tsconfig.json";
/// The declarations of `am-ssr` and of JSX, written for the editors.
pub const TYPES: &str = am_ssr::TYPES_FILE;
/// What the status of a file written for the editors says : the Git page does not take it back.
pub const GENERATED: &str = "GENERATED";
/// What the status of a file of a website says.
const FILE: &str = "FILE";

/// The settings of TypeScript of a website, for the editors : `am_ssr::ts_config`.
#[must_use]
pub fn ts_config() -> String {
    am_ssr::ts_config()
}

/// What `website.yaml` says of a website.
pub(crate) fn yaml_of(website: &Document) -> String {
    let field = |key: &str| website.get(key).cloned().unwrap_or(Bson::Null);
    let described = doc! {
        "name": field("name"),
        "title": field("title"),
        "description": field("description"),
        "template": field("template"),
        "active": website.get_bool("active").unwrap_or(true),
    };
    crate::git::write::yaml_of(Bson::Document(described))
}

/// The id of the account a writer writes for : the account of the person.
fn account_of(document: &Document) -> Option<ObjectId> {
    match document.get("_id") {
        Some(Bson::ObjectId(id)) => Some(*id),
        Some(Bson::String(text)) => ObjectId::parse_str(text).ok(),
        _ => None,
    }
}

/// The account whose websites a person reads into : the person for an administrator, its administrator for a
/// developer. The websites are the administrator's, as the panel lists them by the path of the administrator.
fn account_of_person(person: &Document) -> Option<ObjectId> {
    if person.get_str("userType").ok() == Some("DEVELOPER") {
        return crate::sites::id_of(person.get("user"));
    }
    account_of(person)
}

/// Whether a path of a website has a part which starts with `.` (`public/.well-known/security.txt`) : the local
/// client neither reads nor sends such files.
fn is_hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

/// Writes the websites of the account into `src/ssr`.
///
/// # Errors
///
/// What MongoDB throws.
pub async fn write(writer: &mut Writer<'_>) -> Result<(), Thrown> {
    let Some(account) = account_of(&writer.admin).or_else(|| account_of(&writer.user)) else { return Ok(()) };
    let websites = store::websites_of(writer.app, account).await?;
    for website in websites {
        write_website(writer, &website).await?;
    }
    Ok(())
}

/// Writes one website into `src/ssr/<name>` : `website.yaml`, its files, and what is written for the editors.
async fn write_website(writer: &mut Writer<'_>, website: &Document) -> Result<(), Thrown> {
    let (Ok(name), Ok(id)) = (website.get_str("name"), website.get_object_id("_id")) else { return Ok(()) };
    let folder = format!("{SRC}/{FOLDER}/{name}");
    let lean = lean_document(website.clone());
    writer.write_and_add(
        status_of(&lean, SyncType::SsrWebsites, None, Bson::Null, ""),
        &format!("{folder}/{WEBSITE_YAML}"),
        yaml_of(website),
    );
    let files =
        store::files_of(writer.app, id, Some(doc! { "path": 1, "content": 1, "encoding": 1, "updatedAt": 1 })).await?;
    let mut has_ts_config = false;
    for file in &files {
        let Ok(path) = file.get_str("path") else { continue };
        if path == WEBSITE_YAML || path == TYPES {
            continue;
        }
        has_ts_config |= path == TS_CONFIG;
        let mut status = status_of(&lean, SyncType::SsrWebsites, Some(FILE), Bson::String(path.to_owned()), "");
        if let Some(updated) = file.get("updatedAt") {
            status.insert(
                "itemUpdatedAtMain",
                match updated {
                    Bson::DateTime(date) => Bson::Int64(date.timestamp_millis()),
                    other => other.clone(),
                },
            );
        }
        writer.write_and_add(status, &format!("{folder}/{path}"), store::content_of(file));
    }
    let mut generated = status_of_kind(SyncType::SsrWebsites);
    generated.insert("gitSyncSub1", GENERATED);
    if !has_ts_config {
        writer.write_and_add(generated.clone(), &format!("{folder}/{TS_CONFIG}"), ts_config());
    }
    writer.write_and_add(generated, &format!("{folder}/{TYPES}"), am_ssr::TYPES);
    Ok(())
}

/// What the local client of an account is told after the panel changed a website.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Told {
    /// The files of the website : they were written, nothing went.
    Website(ObjectId),
    /// Every file of the account : files or websites went (a file removed or moved, a website renamed or removed),
    /// which only a full sync takes away from the disk of the local client.
    Everything,
}

/// Tells the local clients of an account what the panel changed in its websites, behind the answer of the panel :
/// `origin` changed them. Nothing is read or written when nobody listens.
pub fn tell_local_client(app: &Arc<App>, account: &Arc<Document>, told: Told, origin: Document) {
    let app = Arc::clone(app);
    let account = Arc::clone(account);
    tokio::spawn(async move {
        let Some(user_id) = account_of(&account).map(|id| id.to_hex()) else { return };
        if !crate::sites::hooks::local_client::someone_listens(&app, &user_id).await {
            return;
        }
        let Told::Website(id) = told else {
            crate::git::files::send_everything_to_listeners(&app, &account, &account, origin).await;
            return;
        };
        match website_files(&app, &account, id).await {
            Ok(Some(data)) => {
                let message = crate::git::files::data_modified_message(store::FILES, "PUT", data, origin);
                crate::git::files::publish_to_local_clients(&app, &user_id, &message, None).await;
            }
            Ok(None) => {}
            Err(error) => {
                tracing::warn!("the files of a website were not sent : {}", crate::system::indexes::said(&error));
            }
        }
    });
}

/// The files of one website of the account of a person, as the repository has them (`src/ssr/<name>/…`, all of
/// them). `None` for a website the account does not have.
///
/// # Errors
///
/// What MongoDB throws.
pub async fn website_files(app: &Arc<App>, person: &Document, id: ObjectId) -> Result<Option<Document>, Thrown> {
    let Some(account_id) = account_of_person(person) else { return Ok(None) };
    let Some(website) = store::website_of(app, account_id, id).await? else { return Ok(None) };
    let mut writer = Writer {
        app,
        fs: MemFs::new(),
        status: HashMap::new(),
        user: lean_document(person.clone()),
        admin: lean_document(person.clone()),
        old_admin_user: None,
    };
    writer.fs.mkdir_all(REPO);
    write_website(&mut writer, &website).await?;
    Ok(Some(crate::git::files::serialized(&writer.fs)))
}

/// Takes away the website of a folder the local client deleted (`src/ssr/<name>`), with its files. `false` when the
/// account has no website of that name (taken away already, by the panel or by an earlier message).
///
/// # Errors
///
/// What MongoDB throws.
pub async fn remove_folder(app: &Arc<App>, person: &Document, name: &str) -> Result<bool, Thrown> {
    let Some(account) = account_of_person(person) else { return Ok(false) };
    let Some(website) = store::website_named(app, account, name).await? else { return Ok(false) };
    let Ok(id) = website.get_object_id("_id") else { return Ok(false) };
    remove(app, id).await?;
    store::written(app).await;
    Ok(true)
}

/// The files of a website in a tree : its path in the website and its bytes, without what is written for the editors.
fn files_in(fs: &MemFs, folder: &str) -> BTreeMap<String, Vec<u8>> {
    let prefix = format!("{folder}/");
    fs.files_under(folder)
        .filter_map(|(path, bytes)| path.strip_prefix(&prefix).map(|inside| (inside.to_owned(), bytes)))
        .filter(|(inside, bytes)| {
            inside != WEBSITE_YAML
                && inside != TYPES
                && !(inside == TS_CONFIG && String::from_utf8_lossy(bytes) == ts_config())
        })
        .map(|(inside, bytes)| (inside, bytes.clone()))
        .collect()
}

/// What a website folder says of itself : `website.yaml`, read as values.
fn described(fs: &MemFs, folder: &str) -> Document {
    let text = fs.read_text(&join(&[folder, WEBSITE_YAML])).unwrap_or_default();
    match am_value::yaml_parse::parse_or_empty(&text) {
        Bson::Document(document) => document,
        _ => Document::new(),
    }
}

/// Makes the websites of `src/ssr` of a tree what the tree has : every website of a folder made or changed (its
/// files written, changed or taken away), and, for a pull, the websites of the account the tree has not taken away.
/// What goes wrong with a website is noted under its name. A folder of the local client takes away no file the local
/// client does not send ([`is_hidden`]).
///
/// # Errors
///
/// What MongoDB throws as a whole.
pub async fn read(reader: &mut Reader<'_>) -> Result<(), Thrown> {
    let Some(account) = account_of_person(&reader.user) else { return Ok(()) };
    let keeps_hidden = reader.from_local_client;
    let root = join(&[REPO, SRC, FOLDER]);
    let mut seen: Vec<String> = Vec::new();
    let names: Vec<String> =
        reader.fs.read_dir(&root).into_iter().filter(|entry| entry.is_folder).map(|entry| entry.name).collect();
    for name in names {
        let folder = join(&[&root, &name]);
        if !store::is_name(&name) {
            reader.note(SyncType::SsrWebsites.name(), &name, vec![error_of(&format!(
                "`{name}` is no name of a website : small letters, digits, `-` and `_` (it is its address, /ssr/<apiPath>/<name>)."
            ))]);
            continue;
        }
        seen.push(name.clone());
        let files = files_in(&reader.fs, &folder);
        let said = described(&reader.fs, &folder);
        match crate::boxed(apply(reader.app, account, &name, &said, &files, keeps_hidden)).await {
            Ok(id) => reader.saved.push((None, Bson::ObjectId(id))),
            Err(thrown) => reader.note(SyncType::SsrWebsites.name(), &name, errors_of(thrown)),
        }
    }
    if reader.delete_all {
        for website in store::websites_of(reader.app, account).await? {
            let name = website.get_str("name").unwrap_or_default().to_owned();
            if seen.contains(&name) {
                continue;
            }
            if let Ok(id) = website.get_object_id("_id") {
                remove(reader.app, id).await?;
            }
        }
    }
    store::written(reader.app).await;
    Ok(())
}

/// Makes one website what a tree says : made when the account has none of that name, its settings and its files
/// changed where they differ. With `keeps_hidden`, a file of a hidden path the tree has not stays. Gives the id of
/// the website.
pub(crate) async fn apply(
    app: &std::sync::Arc<crate::app::App>,
    account: ObjectId,
    name: &str,
    said: &Document,
    files: &BTreeMap<String, Vec<u8>>,
    keeps_hidden: bool,
) -> Result<ObjectId, Thrown> {
    let websites = app.meta.database().collection::<Document>(store::WEBSITES);
    let existing =
        websites.find_one(doc! { "user": account, "name": name }).await.map_err(crate::engine::mongo::exception)?;
    let text = |key: &str| said.get_str(key).ok().map(str::to_owned);
    let now = bson::DateTime::now();
    let id = match existing {
        Some(website) => {
            let id = website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))?;
            let mut set = doc! { "updatedAt": now };
            if let Some(title) = text("title") {
                set.insert("title", title);
            }
            if let Some(description) = text("description") {
                set.insert("description", description);
            }
            if let Ok(active) = said.get_bool("active") {
                set.insert("active", active);
            }
            websites
                .update_one(doc! { "_id": id }, doc! { "$set": set })
                .await
                .map_err(crate::engine::mongo::exception)?;
            id
        }
        None => {
            let id = ObjectId::new();
            let website = doc! {
                "_id": id, "user": account, "guid": crate::sites::new_guid(), "name": name,
                "title": text("title").unwrap_or_else(|| name.to_owned()), "description": text("description").unwrap_or_default(),
                "template": text("template").map_or(Bson::Null, Bson::String), "active": said.get_bool("active").unwrap_or(true),
                "version": 1_i64, "createdAt": now, "updatedAt": now,
            };
            websites
                .insert_one(&website)
                .await
                .map_err(|error| Thrown::Errors(vec![crate::sites::refused_by_database(&error)]))?;
            id
        }
    };
    if files.len() > store::MOST_FILES {
        return Err(Thrown::bad_request(format!("A website has {} files at most.", store::MOST_FILES)));
    }
    let collection = app.meta.database().collection::<Document>(store::FILES);
    let there = store::files_of(app, id, Some(doc! { "path": 1, "hash": 1 })).await?;
    let hashes: BTreeMap<String, String> = there
        .iter()
        .filter_map(|file| {
            Some((file.get_str("path").ok()?.to_owned(), file.get_str("hash").unwrap_or_default().to_owned()))
        })
        .collect();
    for (path, bytes) in files {
        if let Some(problem) = store::path_problem(path) {
            return Err(Thrown::bad_request(problem));
        }
        if bytes.len() > store::LARGEST_FILE {
            return Err(Thrown::bad_request(format!(
                "`{path}` : a file of a website is {} MiB at most.",
                store::LARGEST_FILE >> 20
            )));
        }
        if hashes.get(path).is_some_and(|hash| *hash == am_crypto::hash::sha256_hex(bytes)) {
            continue;
        }
        let stored = store::stored(path, bytes).await?;
        let mut set = stored.fields;
        set.insert("updatedAt", now);
        let update = doc! { "$set": set, "$setOnInsert": { "user": account, "website": id, "createdAt": now } };
        let options = am_internal_db::options::UpdateOptions::builder().upsert(true).build();
        collection
            .update_one(doc! { "website": id, "path": path.as_str() }, update)
            .with_options(options)
            .await
            .map_err(crate::engine::mongo::exception)?;
    }
    let gone: Vec<&String> =
        hashes.keys().filter(|path| !files.contains_key(*path) && !(keeps_hidden && is_hidden(path))).collect();
    if !gone.is_empty() {
        let paths: Vec<Bson> = gone.into_iter().map(|path| Bson::String(path.clone())).collect();
        collection
            .delete_many(doc! { "website": id, "path": { "$in": paths } })
            .await
            .map_err(crate::engine::mongo::exception)?;
    }
    store::bump(app, id).await?;
    app.ssr.forget(app, id);
    Ok(id)
}

/// Takes a website away, with its files.
async fn remove(app: &std::sync::Arc<crate::app::App>, id: ObjectId) -> Result<(), Thrown> {
    let files = app.meta.database().collection::<Document>(store::FILES);
    files.delete_many(doc! { "website": id }).await.map_err(crate::engine::mongo::exception)?;
    let websites = app.meta.database().collection::<Document>(store::WEBSITES);
    websites.delete_one(doc! { "_id": id }).await.map_err(crate::engine::mongo::exception)?;
    app.ssr.forget(app, id);
    Ok(())
}

/// Takes back one change of the Git page : the file as the commit of the branch has it (its tree is the reader's),
/// or none when the commit has none. A website the commit has and the account not any more comes back whole.
///
/// # Errors
///
/// What MongoDB throws.
pub async fn revert(reader: &mut Reader<'_>, status: &Document) -> Result<(), Thrown> {
    let Some(account) = account_of_person(&reader.user) else { return Ok(()) };
    let original = status.get_str("filePathOriginal").unwrap_or_default();
    let Some(inside) = original.strip_prefix(&format!("{SRC}/{FOLDER}/")) else { return Ok(()) };
    let Some((name, path)) = inside.split_once('/') else { return Ok(()) };
    if (path == TS_CONFIG && status.get_str("gitSyncSub1").ok() == Some(GENERATED)) || path == TYPES {
        return Ok(());
    }
    let folder = join(&[REPO, SRC, FOLDER, name]);
    let in_commit = reader.fs.is_folder(&folder);
    let website = store::website_named(reader.app, account, name).await?;
    match (website, in_commit) {
        // A website the commit does not have : made since, it goes.
        (Some(website), false) => {
            if let Ok(id) = website.get_object_id("_id") {
                remove(reader.app, id).await?;
            }
        }
        // A website the account does not have any more, or a file of a website : as the commit has it.
        (_, true) => {
            if path == WEBSITE_YAML || reader.fs.read(&join(&[&folder, path])).is_none() {
                // The settings of the website, or a file the commit has not (added since) : the website as the
                // commit has it, every file of it.
                let files = files_in(&reader.fs, &folder);
                apply(reader.app, account, name, &described(&reader.fs, &folder), &files, false).await?;
            } else if let Some(website) = store::website_named(reader.app, account, name).await?
                && let Ok(id) = website.get_object_id("_id")
            {
                let bytes = reader.fs.read(&join(&[&folder, path])).unwrap_or_default().to_vec();
                store::put_file(reader.app, account, id, path, &bytes).await?;
            } else {
                let files = files_in(&reader.fs, &folder);
                apply(reader.app, account, name, &described(&reader.fs, &folder), &files, false).await?;
            }
        }
        (None, false) => {}
    }
    store::written(reader.app).await;
    Ok(())
}

fn error_of(message: &str) -> Bson {
    Bson::Document(doc! { "message": message })
}

fn errors_of(thrown: Thrown) -> Vec<Bson> {
    match thrown {
        Thrown::Errors(errors) => errors.into_iter().map(Bson::Document).collect(),
        Thrown::Exception(exception) => vec![error_of(&exception.message)],
        Thrown::NotDone(what) => vec![error_of(what)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_of_a_website_is_its_files_without_what_is_written_for_the_editors() {
        let mut fs = MemFs::new();
        let folder = "/repo/src/ssr/shop";
        fs.write(&format!("{folder}/{WEBSITE_YAML}"), "name: shop\ntitle: The shop\nactive: false\n");
        fs.write(&format!("{folder}/{TYPES}"), am_ssr::TYPES);
        fs.write(&format!("{folder}/{TS_CONFIG}"), ts_config());
        fs.write(&format!("{folder}/pages/index.tsx"), "export default () => <p>hi</p>;");
        fs.write(&format!("{folder}/public/logo.png"), vec![0x89, b'P', b'N', b'G']);
        let files = files_in(&fs, folder);
        assert_eq!(files.keys().map(String::as_str).collect::<Vec<_>>(), ["pages/index.tsx", "public/logo.png"]);
        let said = described(&fs, folder);
        assert_eq!(said.get_str("title").ok(), Some("The shop"));
        assert_eq!(said.get_bool("active").ok(), Some(false));
        // A tsconfig.json of the website's own is one of its files.
        fs.write(&format!("{folder}/{TS_CONFIG}"), "{ \"compilerOptions\": { \"strict\": false } }");
        assert!(files_in(&fs, folder).contains_key(TS_CONFIG));
    }

    #[test]
    fn a_developer_reads_into_the_websites_of_its_administrator() {
        let admin = ObjectId::new();
        assert_eq!(account_of_person(&doc! { "_id": admin.to_hex(), "userType": "ADMIN" }), Some(admin));
        let developer = doc! { "_id": ObjectId::new().to_hex(), "userType": "DEVELOPER", "user": admin.to_hex() };
        assert_eq!(account_of_person(&developer), Some(admin));
        assert_eq!(account_of_person(&doc! { "_id": ObjectId::new(), "userType": "DEVELOPER" }), None);
        assert_eq!(account_of_person(&doc! { "_id": admin }), Some(admin));
    }

    #[test]
    fn the_files_the_local_client_never_reads_are_hidden() {
        assert!(is_hidden("public/.well-known/security.txt"));
        assert!(is_hidden(".htaccess"));
        assert!(!is_hidden("public/logo.png"));
        assert!(!is_hidden("pages/blog/[slug].tsx"));
        assert!(!is_hidden("public/app.min.js"));
    }

    #[test]
    fn the_settings_of_typescript_take_jsx_and_the_root_of_the_website() {
        let config: serde_json::Value = serde_json::from_str(&ts_config()).unwrap_or_default();
        assert_eq!(config["compilerOptions"]["jsx"], "preserve");
        assert_eq!(config["compilerOptions"]["paths"]["@/*"][0], "./*");
        assert!(config["include"].as_array().is_some_and(|include| include.iter().any(|item| item == TYPES)));
    }
}
