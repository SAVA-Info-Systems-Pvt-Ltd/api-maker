//! The websites and their files in API Maker's own database.
//!
//! - `am_ssr_websites` : one document per website. `name` is its part of the address
//!   (`/ssr/<apiPath>/<name>`, after the path of its account) : unique in its account. `version` grows with every
//!   change of the website or of a file : the engines and the pages kept in the cache of an older version are not used
//!   again.
//! - `am_ssr_files` : one document per file, by its `path` in its website (`pages/index.tsx`). A text is kept as it
//!   is (`encoding: utf8`), anything else as Base64. Code is compiled when it is saved : `compiled` holds the
//!   JavaScript, its source map and what the file says of itself, `error` what the compiler refused.
//!
//! Every write goes through [`written`] : every process of the installation reads the website again.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use crate::app::App;
use crate::error::{Outcome, Thrown};

/// The websites.
pub const WEBSITES: &str = "am_ssr_websites";
/// The files of the websites.
pub const FILES: &str = "am_ssr_files";

/// The largest file a website keeps : 8 MiB.
pub const LARGEST_FILE: usize = 8 << 20;
/// The most files a website has.
pub const MOST_FILES: usize = 5_000;

/// Whether a name can be the name of a website : its part of the address. Small letters, digits, `-` and `_`, 1 to
/// 64, starting with a letter or a digit.
#[must_use]
pub fn is_name(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// What is wrong with the path of a file in a website : none for a path made of parts which a file system and a
/// URL both take, without `.` and `..`, at most 300 long.
#[must_use]
pub fn path_problem(path: &str) -> Option<String> {
    if path.is_empty() || path.len() > 300 {
        return Some("A path of a file is 1 to 300 characters long.".to_owned());
    }
    if path.starts_with('/') || path.ends_with('/') || path.contains("//") || path.contains('\\') {
        return Some(format!(
            "`{path}` : a path is relative to the website (`pages/index.tsx`), without `/` around it."
        ));
    }
    for part in path.split('/') {
        if part == "." || part == ".." {
            return Some(format!("`{path}` : `.` and `..` are no parts of a path here."));
        }
        let allowed =
            |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')' | '[' | ']' | '@' | '+' | ' ');
        if !part.chars().all(allowed) || part.trim() != part {
            return Some(format!(
                "`{part}` : a part of a path is letters, digits and `. - _ ( ) [ ] @ +` (a space inside)."
            ));
        }
    }
    None
}

/// Whether the content of a file is kept as text : by what its name says it is.
#[must_use]
pub fn is_text(path: &str) -> bool {
    let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    matches!(
        extension.as_str(),
        "ts" | "tsx"
            | "js"
            | "jsx"
            | "mjs"
            | "cjs"
            | "json"
            | "css"
            | "scss"
            | "html"
            | "htm"
            | "md"
            | "txt"
            | "xml"
            | "svg"
            | "csv"
            | "yaml"
            | "yml"
            | "webmanifest"
            | "map"
            | "ics"
    ) || !path.rsplit('/').next().unwrap_or(path).contains('.')
}

/// The website of a name in an account (from the cache of API Maker's own data).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn website_named(app: &App, account: ObjectId, name: &str) -> Outcome<Option<Arc<Document>>> {
    if !is_name(name) {
        return Ok(None);
    }
    app.find_one(WEBSITES, doc! { "user": account, "name": name }).await
}

/// The website of an address : the account of its path (`apiPath`, as the APIs of the account have it) and the name
/// of the website in that account. `None` for a path of no account, or a name the account has no website of.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn website_at(app: &App, api_path: &str, name: &str) -> Outcome<Option<Arc<Document>>> {
    if !is_name(name) {
        return Ok(None);
    }
    let Some(account) = app.account_of_path(api_path).await? else { return Ok(None) };
    let Ok(account) = account.get_object_id("_id") else { return Ok(None) };
    website_named(app, account, name).await
}

/// The website of an id, in an account.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn website_of(app: &App, account: ObjectId, id: ObjectId) -> Outcome<Option<Document>> {
    let collection = app.meta.database().collection::<Document>(WEBSITES);
    collection.find_one(doc! { "_id": id, "user": account }).await.map_err(crate::engine::mongo::exception)
}

/// The websites of an account, by their names.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn websites_of(app: &App, account: ObjectId) -> Outcome<Vec<Document>> {
    let collection = app.meta.database().collection::<Document>(WEBSITES);
    let found = crate::db::all(collection.find(doc! { "user": account }).sort(doc! { "name": 1 })).await;
    found.map_err(crate::engine::mongo::exception)
}

/// Every file of a website, by their paths, with what `projection` keeps of each (everything for `None`).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn files_of(app: &App, website: ObjectId, projection: Option<Document>) -> Outcome<Vec<Document>> {
    let collection = app.meta.database().collection::<Document>(FILES);
    let mut find = collection.find(doc! { "website": website }).sort(doc! { "path": 1 });
    if let Some(projection) = projection {
        find = find.projection(projection);
    }
    let found: Result<Vec<Document>, am_internal_db::Error> = crate::db::all(find).await;
    found.map_err(crate::engine::mongo::exception)
}

/// One file of a website.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn file_of(app: &App, website: ObjectId, path: &str) -> Outcome<Option<Document>> {
    let collection = app.meta.database().collection::<Document>(FILES);
    collection.find_one(doc! { "website": website, "path": path }).await.map_err(crate::engine::mongo::exception)
}

/// What a file is kept as : its content (text, or Base64 of its bytes), what code is compiled to, and its hash.
#[derive(Debug, Clone, PartialEq)]
pub struct Stored {
    /// The fields of the document, but its ids and dates.
    pub fields: Document,
    /// What the compiler refused, for code which does not compile.
    pub error: Option<String>,
}

/// What a file is kept as, its code compiled (see [`Stored`]) by the program `am_tools`.
///
/// # Errors
///
/// The program could not compile the file : nothing is kept of it, so that a file is never kept as code which does
/// not compile only because the compiler was not there.
pub async fn stored(path: &str, content: &[u8]) -> Result<Stored, Thrown> {
    let hash = am_crypto::hash::sha256_hex(content);
    let mut fields = doc! { "path": path, "size": i64::try_from(content.len()).unwrap_or(i64::MAX), "hash": &hash };
    let text = std::str::from_utf8(content).ok().filter(|_| is_text(path));
    match text {
        Some(text) => {
            fields.insert("encoding", "utf8");
            fields.insert("content", text);
        }
        None => {
            fields.insert("encoding", "base64");
            fields.insert("content", am_value::base64::encode(content));
        }
    }
    let mut error = None;
    // The code the server runs is compiled ; the files of `public/` go to the browser as they are.
    if let Some(text) = text.filter(|_| am_code::ssr::is_code(path) && !path.starts_with(am_ssr::routes::PUBLIC)) {
        let compiled = crate::tools::tools().compile_page(path, text).await.map_err(|unavailable| {
            crate::tools::unavailable(&format!("`{path}` could not be compiled"), &unavailable)
        })?;
        match compiled {
            Ok(compiled) => {
                let facts = &compiled.facts;
                let json =
                    |value: &Option<serde_json::Value>| value.clone().map_or(Bson::Null, am_value::json5::from_json);
                fields.insert(
                    "compiled",
                    doc! {
                        "code": compiled.code.clone(),
                        "map": compiled.map.clone(),
                        "exports": facts.exports.clone(),
                        "imports": facts.imports.clone(),
                        "config": json(&facts.config),
                        "dynamic": facts.dynamic.clone(),
                        "default": json(&facts.default),
                        "defaultDynamic": facts.default_dynamic.clone(),
                        "hash": &hash,
                    },
                );
                fields.insert("error", Bson::Null);
            }
            Err(refused) => {
                fields.insert("compiled", Bson::Null);
                fields.insert("error", refused.as_str());
                error = Some(refused);
            }
        }
    } else {
        fields.insert("compiled", Bson::Null);
        fields.insert("error", Bson::Null);
    }
    Ok(Stored { fields, error })
}

/// The bytes of a file a document holds.
#[must_use]
pub fn content_of(file: &Document) -> Vec<u8> {
    let content = file.get_str("content").unwrap_or_default();
    match file.get_str("encoding") {
        Ok("base64") => am_value::base64::decode_like_node(content),
        _ => content.as_bytes().to_vec(),
    }
}

/// Writes a file of a website : a new one, or the one of its path anew. The website gets a new version.
///
/// # Errors
///
/// When MongoDB fails, or the website has as many files as it may.
pub async fn put_file(app: &App, account: ObjectId, website: ObjectId, path: &str, content: &[u8]) -> Outcome<Stored> {
    if let Some(problem) = path_problem(path) {
        return Err(Thrown::bad_request(problem));
    }
    if content.len() > LARGEST_FILE {
        return Err(Thrown::bad_request(format!("A file of a website is {} MiB at most.", LARGEST_FILE >> 20)));
    }
    let collection = app.meta.database().collection::<Document>(FILES);
    let count =
        collection.count_documents(doc! { "website": website }).await.map_err(crate::engine::mongo::exception)?;
    let stored = stored(path, content).await?;
    let now = bson::DateTime::now();
    let mut set = stored.fields.clone();
    set.insert("updatedAt", now);
    let existing = file_of(app, website, path).await?;
    if existing.is_none() && usize::try_from(count).unwrap_or(usize::MAX) >= MOST_FILES {
        return Err(Thrown::bad_request(format!("A website has {MOST_FILES} files at most.")));
    }
    let update = doc! {
        "$set": set,
        "$setOnInsert": { "user": account, "website": website, "createdAt": now },
    };
    let options = am_internal_db::options::UpdateOptions::builder().upsert(true).build();
    collection
        .update_one(doc! { "website": website, "path": path }, update)
        .with_options(options)
        .await
        .map_err(crate::engine::mongo::exception)?;
    bump(app, website).await?;
    Ok(stored)
}

/// Removes files of a website : the file of a path, and every file below it when it is a folder.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn remove_files(app: &App, website: ObjectId, path: &str) -> Outcome<u64> {
    let collection = app.meta.database().collection::<Document>(FILES);
    let below = format!("^{}/", regex_escape(path));
    let filter = doc! { "website": website, "$or": [{ "path": path }, { "path": { "$regex": below } }] };
    let removed = collection.delete_many(filter).await.map_err(crate::engine::mongo::exception)?;
    bump(app, website).await?;
    Ok(removed.deleted_count)
}

/// Moves a file, or a folder and every file below it, to another path.
///
/// # Errors
///
/// A path which is no path, one which is taken, or what MongoDB throws.
pub async fn move_files(app: &App, website: ObjectId, from: &str, to: &str) -> Outcome<u64> {
    if from == super::build::SITE_CONFIG {
        return Err(Thrown::bad_request("site.config.ts is the settings of the website : it stays where it is."));
    }
    let files = files_of(app, website, Some(doc! { "path": 1 })).await?;
    let moved = destinations(&files, from, to)?;
    let collection = app.meta.database().collection::<Document>(FILES);
    for (old, new) in &moved {
        let Some(file) = file_of(app, website, old).await? else { continue };
        let content = content_of(&file);
        // The path is part of what code is compiled with (its source map, its imports) : it is compiled anew.
        let stored = stored(new, &content).await?;
        let mut set = stored.fields;
        set.insert("updatedAt", bson::DateTime::now());
        collection
            .update_one(doc! { "website": website, "path": old }, doc! { "$set": set })
            .await
            .map_err(crate::engine::mongo::exception)?;
    }
    bump(app, website).await?;
    Ok(u64::try_from(moved.len()).unwrap_or(u64::MAX))
}

/// The new path of each file a move or a copy of `from` (a file, or a folder and every file below it) to `to` takes,
/// from the paths of the files of the website.
fn destinations(files: &[Document], from: &str, to: &str) -> Outcome<Vec<(String, String)>> {
    if let Some(problem) = path_problem(to) {
        return Err(Thrown::bad_request(problem));
    }
    if to.starts_with(&format!("{from}/")) {
        return Err(Thrown::bad_request(format!("`{from}` can not go inside itself (`{to}`).")));
    }
    let taken: Vec<&str> = files.iter().filter_map(|file| file.get_str("path").ok()).collect();
    let found: Vec<(String, String)> = taken
        .iter()
        .filter_map(|path| {
            if *path == from {
                Some(((*path).to_owned(), to.to_owned()))
            } else {
                path.strip_prefix(&format!("{from}/")).map(|rest| ((*path).to_owned(), format!("{to}/{rest}")))
            }
        })
        .collect();
    if found.is_empty() {
        return Err(Thrown::bad_request(format!("The website has no file `{from}`.")));
    }
    if let Some((_, clash)) = found.iter().find(|(_, new)| taken.contains(&new.as_str())) {
        return Err(Thrown::bad_request(format!("The website has a file `{clash}` already.")));
    }
    Ok(found)
}

/// Copies a file, or a folder and every file below it, to another path : the copies are new files, compiled at their
/// paths.
///
/// # Errors
///
/// A path which is no path, one which is taken, more files than a website has, or what MongoDB throws.
pub async fn copy_files(app: &App, account: ObjectId, website: ObjectId, from: &str, to: &str) -> Outcome<u64> {
    let files = files_of(app, website, Some(doc! { "path": 1 })).await?;
    let copied = destinations(&files, from, to)?;
    if files.len() + copied.len() > MOST_FILES {
        return Err(Thrown::bad_request(format!("A website has {MOST_FILES} files at most.")));
    }
    let collection = app.meta.database().collection::<Document>(FILES);
    let now = bson::DateTime::now();
    for (old, new) in &copied {
        let Some(file) = file_of(app, website, old).await? else { continue };
        let stored = stored(new, &content_of(&file)).await?;
        let mut copy = stored.fields;
        copy.insert("user", account);
        copy.insert("website", website);
        copy.insert("createdAt", now);
        copy.insert("updatedAt", now);
        collection.insert_one(copy).await.map_err(crate::engine::mongo::exception)?;
    }
    bump(app, website).await?;
    Ok(u64::try_from(copied.len()).unwrap_or(u64::MAX))
}

/// A text matched as it is by a regular expression of MongoDB.
fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        if "\\^$.|?*+()[]{}/".contains(character) {
            out.push('\\');
        }
        out.push(character);
    }
    out
}

/// A new version of a website : what was kept of it goes, in every process.
///
/// # Errors
///
/// When MongoDB fails.
pub async fn bump(app: &App, website: ObjectId) -> Outcome<()> {
    let collection = app.meta.database().collection::<Document>(WEBSITES);
    let update = doc! { "$inc": { "version": 1_i64 }, "$set": { "updatedAt": bson::DateTime::now() } };
    collection.update_one(doc! { "_id": website }, update).await.map_err(crate::engine::mongo::exception)?;
    written(app).await;
    Ok(())
}

/// Tells every process that the websites changed.
pub async fn written(app: &App) {
    crate::sites::written(app, WEBSITES).await;
    crate::sites::written(app, FILES).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_of_websites_are_parts_of_an_address() {
        for name in ["shop", "my-shop", "shop_2", "1st", "a"] {
            assert!(is_name(name), "{name}");
        }
        for name in ["", "Shop", "-shop", "my shop", "shop/x", "ü", &"a".repeat(65), "_x"] {
            assert!(!is_name(name), "{name}");
        }
    }

    #[test]
    fn the_paths_of_files_stay_in_their_website() {
        for path in [
            "pages/index.tsx",
            "pages/blog/[slug].tsx",
            "pages/(shop)/cart.tsx",
            "public/img/logo@2x.png",
            "site.config.ts",
            "pages/docs/[[...path]].tsx",
        ] {
            assert_eq!(path_problem(path), None, "{path}");
        }
        for path in [
            "",
            "/pages/x.tsx",
            "pages/",
            "pages//x",
            "../x",
            "pages/../../x",
            "a\\b",
            "pages/<x>.tsx",
            "pages/ x.tsx",
            &"a".repeat(301),
        ] {
            assert!(path_problem(path).is_some(), "{path}");
        }
    }

    #[test]
    fn texts_are_kept_as_text_and_the_rest_as_base64() {
        assert!(
            is_text("pages/index.tsx") && is_text("public/site.css") && is_text("README") && is_text("public/logo.svg")
        );
        assert!(!is_text("public/logo.png") && !is_text("public/font.woff2"));
        assert_eq!(regex_escape("pages/(shop)/[id].tsx"), r"pages\/\(shop\)\/\[id\]\.tsx");
    }

    #[test]
    fn a_move_or_a_copy_takes_a_file_or_a_folder_with_what_is_below_it() {
        let files: Vec<Document> = ["pages/index.tsx", "pages/blog/index.tsx", "pages/blog/[slug].tsx", "lib/a.ts"]
            .iter()
            .map(|path| doc! { "path": *path })
            .collect();
        let said = |result: Outcome<Vec<(String, String)>>| match result {
            Err(Thrown::Errors(errors)) => errors[0].get_str("message").unwrap_or_default().to_owned(),
            other => panic!("refused : {other:?}"),
        };
        assert_eq!(
            destinations(&files, "lib/a.ts", "lib/b.ts").expect("a file"),
            vec![("lib/a.ts".to_owned(), "lib/b.ts".to_owned())]
        );
        assert_eq!(
            destinations(&files, "pages/blog", "pages/news").expect("a folder"),
            vec![
                ("pages/blog/index.tsx".to_owned(), "pages/news/index.tsx".to_owned()),
                ("pages/blog/[slug].tsx".to_owned(), "pages/news/[slug].tsx".to_owned()),
            ]
        );
        // `pages/blog-old` is no file below `pages/blog`.
        assert!(said(destinations(&files, "pages/blo", "x")).contains("no file"));
        assert!(said(destinations(&files, "pages/blog", "pages/blog/inner")).contains("inside itself"));
        assert!(said(destinations(&files, "lib/a.ts", "pages/index.tsx")).contains("already"));
        assert!(said(destinations(&files, "pages/blog", "pages/blog/../x")).contains("`..`"));
    }

    #[tokio::test]
    async fn code_is_compiled_when_it_is_kept() {
        let page =
            stored("pages/index.tsx", b"export const config = { title: 'Home' };\nexport default () => <p>hi</p>;")
                .await
                .expect("compiled");
        assert_eq!(page.error, None);
        let compiled = page.fields.get_document("compiled").expect("compiled");
        assert!(compiled.get_str("code").expect("code").contains("__amj.h("));
        assert_eq!(compiled.get_document("config").expect("config"), &doc! { "title": "Home" });
        assert_eq!(page.fields.get_str("encoding").ok(), Some("utf8"));
        let broken = stored("pages/broken.tsx", b"export default () => <p>;").await.expect("kept");
        assert!(broken.error.as_deref().is_some_and(|error| error.contains("pages/broken.tsx")), "{broken:?}");
        let style = stored("public/site.css", b"body{}").await.expect("kept");
        assert_eq!(style.fields.get("compiled"), Some(&Bson::Null));
        let script = stored("public/app.js", b"const a = <b>;").await.expect("kept");
        assert_eq!(script.error, None, "a script of public/ goes to the browser as it is");
        let image = stored("public/x.png", &[0x89, b'P', b'N', b'G', 0xff]).await.expect("kept");
        assert_eq!(image.fields.get_str("encoding").ok(), Some("base64"));
        assert_eq!(content_of(&image.fields), vec![0x89, b'P', b'N', b'G', 0xff]);
    }
}
