//! The routes of the SSR Websites page of the admin panel : `POST /api/sites/ssr/:apiPath/<name>`, for the account
//! of the path (`sites::admit` lets through its persons and the token of the process).
//!
//! | Name | Body | Gives |
//! |---|---|---|
//! | `list` | | the websites of the account |
//! | `get` | `website` | the website, its files (without their content), its routes, what is wrong |
//! | `create` | `name`, `title`, `description`, `template` | the new website, its files made from the template |
//! | `update` | `website`, `title`, `description`, `active`, `name` | the website |
//! | `remove` | `website` | |
//! | `duplicate` | `website`, `name` | the copy |
//! | `file` | `website`, `path` | the file, its content and what the compiler said |
//! | `sources` | `website` | the texts of its code and of its JSON, for the code editor (its imports, its types) |
//! | `save-file` | `website`, `path`, `content` (or `base64`) | what the compiler said, and what is wrong with the website |
//! | `remove-file` | `website`, `path` | (a folder and every file below it) |
//! | `move-file` | `website`, `from`, `to` | (a folder and every file below it) |
//! | `copy-file` | `website`, `from`, `to` | (a folder and every file below it) |
//! | `templates` | | the templates a website starts from, and the pages a new page starts from |
//! | `preview` | `website`, `path` | the address of the preview, with its pass |
//! | `libraries` | | the catalog of UI libraries |
//! | `add-library` | `website`, `id` or `package` + `version` + `files`, `selfHost` | the list of the website |
//! | `types` | | the declarations of `am-ssr` and of JSX, for the code editor |
//! | `stats` | | what the websites take in this process |
//! | `file-history` | `website`, `path` (a file, a folder, none for the website), `depth` | its versions in git (`history`) |
//! | `revert-file` | `website`, `path`, `oid`, `depth` | the history, once the path is what the commit has |
//! | `images` | `website`, `folder`, `recursive` | the images below the folder, with their formats and pixels |
//! | `compress-images` | `website`, `paths`, `options`, `dryRun`, `preview`, `saveAs` | what became of each image (`images`) |

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use serde_json::{Value, json};

use super::{build, store};
use crate::app::App;
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A route of the SSR Websites page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names of the routes, see the module")]
pub enum Name {
    List,
    Get,
    Create,
    Update,
    Remove,
    Duplicate,
    File,
    Sources,
    SaveFile,
    RemoveFile,
    MoveFile,
    CopyFile,
    Templates,
    Preview,
    Libraries,
    AddLibrary,
    Types,
    Stats,
    FileHistory,
    RevertFile,
    Images,
    CompressImages,
}

impl Name {
    const ALL: [(Self, &'static str); 22] = [
        (Self::List, "list"),
        (Self::Get, "get"),
        (Self::Create, "create"),
        (Self::Update, "update"),
        (Self::Remove, "remove"),
        (Self::Duplicate, "duplicate"),
        (Self::File, "file"),
        (Self::Sources, "sources"),
        (Self::SaveFile, "save-file"),
        (Self::RemoveFile, "remove-file"),
        (Self::MoveFile, "move-file"),
        (Self::CopyFile, "copy-file"),
        (Self::Templates, "templates"),
        (Self::Preview, "preview"),
        (Self::Libraries, "libraries"),
        (Self::AddLibrary, "add-library"),
        (Self::Types, "types"),
        (Self::Stats, "stats"),
        (Self::FileHistory, "file-history"),
        (Self::RevertFile, "revert-file"),
        (Self::Images, "images"),
        (Self::CompressImages, "compress-images"),
    ];

    /// The route of a request : `POST /api/sites/ssr/:apiPath/<name>`, with its `apiPath`.
    #[must_use]
    pub fn of_path(method: &str, path: &str) -> Option<(Self, String)> {
        if method != "POST" {
            return None;
        }
        let rest = path.strip_prefix("/api/sites/ssr/")?;
        let (api_path, name) = rest.split_once('/')?;
        if api_path.is_empty() || api_path.contains('/') {
            return None;
        }
        let found = Self::ALL.iter().find(|(_, written)| *written == name)?.0;
        Some((found, api_path.to_owned()))
    }

    /// The name the requests of the route are counted under.
    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            Self::List => "POST /api/sites/ssr/:apiPath/list",
            Self::Get => "POST /api/sites/ssr/:apiPath/get",
            Self::Create => "POST /api/sites/ssr/:apiPath/create",
            Self::Update => "POST /api/sites/ssr/:apiPath/update",
            Self::Remove => "POST /api/sites/ssr/:apiPath/remove",
            Self::Duplicate => "POST /api/sites/ssr/:apiPath/duplicate",
            Self::File => "POST /api/sites/ssr/:apiPath/file",
            Self::Sources => "POST /api/sites/ssr/:apiPath/sources",
            Self::SaveFile => "POST /api/sites/ssr/:apiPath/save-file",
            Self::RemoveFile => "POST /api/sites/ssr/:apiPath/remove-file",
            Self::MoveFile => "POST /api/sites/ssr/:apiPath/move-file",
            Self::CopyFile => "POST /api/sites/ssr/:apiPath/copy-file",
            Self::Templates => "POST /api/sites/ssr/:apiPath/templates",
            Self::Preview => "POST /api/sites/ssr/:apiPath/preview",
            Self::Libraries => "POST /api/sites/ssr/:apiPath/libraries",
            Self::AddLibrary => "POST /api/sites/ssr/:apiPath/add-library",
            Self::Types => "POST /api/sites/ssr/:apiPath/types",
            Self::Stats => "POST /api/sites/ssr/:apiPath/stats",
            Self::FileHistory => "POST /api/sites/ssr/:apiPath/file-history",
            Self::RevertFile => "POST /api/sites/ssr/:apiPath/revert-file",
            Self::Images => "POST /api/sites/ssr/:apiPath/images",
            Self::CompressImages => "POST /api/sites/ssr/:apiPath/compress-images",
        }
    }
}

/// Answers a route of the page, for the account of `api_path`. The local clients of the account are told what the
/// person changed.
///
/// # Errors
///
/// What is wrong with the request (400), a website of another account or none (404), what MongoDB throws.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    api_path: &str,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    let Some(account) = app.account_of_path(api_path).await? else {
        return Err(Thrown::bad_request(format!("No account has the path '{api_path}'.")));
    };
    let account_id = account.get_object_id("_id").map_err(|_| Thrown::exception("An account without an id."))?;
    let empty = Document::new();
    let body = request.body.as_document().unwrap_or(&empty);
    let text = |key: &str| body.get_str(key).ok().map(str::trim).filter(|text| !text.is_empty());
    let answer = match name {
        Name::List => list(app, account_id, api_path).await,
        Name::Get => {
            let website = website(app, account_id, body).await?;
            describe(app, &website, api_path).await
        }
        Name::Create => {
            let name = text("name").unwrap_or_default().to_ascii_lowercase();
            let title = text("title").unwrap_or(&name).to_owned();
            let template = text("template").unwrap_or("starter");
            let made =
                Made { name: &name, title: &title, description: text("description").unwrap_or_default(), template };
            create(app, account_id, api_path, made).await
        }
        Name::Update => {
            let website = website(app, account_id, body).await?;
            update(app, account_id, api_path, &website, body).await
        }
        Name::Remove => {
            let website = website(app, account_id, body).await?;
            let id = id_of(&website)?;
            let files = app.meta.database().collection::<Document>(store::FILES);
            files.delete_many(doc! { "website": id }).await.map_err(crate::engine::mongo::exception)?;
            let websites = app.meta.database().collection::<Document>(store::WEBSITES);
            websites.delete_one(doc! { "_id": id }).await.map_err(crate::engine::mongo::exception)?;
            store::written(app).await;
            app.ssr.forget(app, id);
            Ok(Bson::Document(doc! { "removed": true }))
        }
        Name::Duplicate => {
            let website = website(app, account_id, body).await?;
            let name = text("name").unwrap_or_default().to_ascii_lowercase();
            duplicate(app, account_id, api_path, &website, &name).await
        }
        Name::File => {
            let website = website(app, account_id, body).await?;
            let path = text("path").unwrap_or_default();
            let Some(file) = store::file_of(app, id_of(&website)?, path).await? else {
                return Err(Thrown::Errors(vec![
                    doc! { "code": 404, "message": format!("The website has no file `{path}`.") },
                ]));
            };
            Ok(Bson::Document(doc! {
                "path": path,
                "content": file.get("content").cloned().unwrap_or(Bson::String(String::new())),
                "encoding": file.get("encoding").cloned().unwrap_or(Bson::String("utf8".to_owned())),
                "size": file.get("size").cloned().unwrap_or(Bson::Int64(0)),
                "error": file.get("error").cloned().unwrap_or(Bson::Null),
                "updatedAt": file.get("updatedAt").cloned().unwrap_or(Bson::Null),
                "language": language_of(path),
            }))
        }
        Name::Sources => {
            let website = website(app, account_id, body).await?;
            sources(app, id_of(&website)?).await
        }
        Name::SaveFile => {
            let website = website(app, account_id, body).await?;
            let id = id_of(&website)?;
            let path = text("path").unwrap_or_default().to_owned();
            let content = match (body.get_str("base64"), body.get_str("content")) {
                (Ok(base64), _) => am_value::base64::decode_like_node(base64),
                (_, Ok(content)) => content.as_bytes().to_vec(),
                _ => Vec::new(),
            };
            let stored = store::put_file(app, account_id, id, &path, &content).await?;
            let refreshed = store::website_of(app, account_id, id).await?.unwrap_or(website);
            let built = app.ssr.build(app, &refreshed).await?;
            Ok(Bson::Document(doc! {
                "path": path,
                "error": stored.error.map_or(Bson::Null, Bson::String),
                "problems": problems_of(&built),
                "version": super::version_of(&refreshed),
            }))
        }
        Name::RemoveFile => {
            let website = website(app, account_id, body).await?;
            let path = text("path").unwrap_or_default();
            if path == build::SITE_CONFIG {
                return Err(Thrown::bad_request(
                    "site.config.ts is the settings of the website : change it, it can not go.",
                ));
            }
            let removed = store::remove_files(app, id_of(&website)?, path).await?;
            Ok(Bson::Document(doc! { "removed": i64::try_from(removed).unwrap_or(i64::MAX) }))
        }
        Name::MoveFile => {
            let website = website(app, account_id, body).await?;
            let (from, to) = (text("from").unwrap_or_default(), text("to").unwrap_or_default());
            let moved = store::move_files(app, id_of(&website)?, from, to).await?;
            Ok(Bson::Document(doc! { "moved": i64::try_from(moved).unwrap_or(i64::MAX) }))
        }
        Name::CopyFile => {
            let website = website(app, account_id, body).await?;
            let (from, to) = (text("from").unwrap_or_default(), text("to").unwrap_or_default());
            let copied = store::copy_files(app, account_id, id_of(&website)?, from, to).await?;
            Ok(Bson::Document(doc! { "copied": i64::try_from(copied).unwrap_or(i64::MAX) }))
        }
        Name::Templates => Ok(bson_of(&super::templates::catalog())),
        Name::Preview => {
            let website = website(app, account_id, body).await?;
            let id = id_of(&website)?;
            let now = crate::instance::now_millis() / 1000;
            let pass = super::session::Preview { account: account_id.to_hex(), ends: now + 12 * 3600 };
            let sealed = pass.seal(&app.settings.am.pass_jwt, &id.to_hex()).map_err(Thrown::exception)?;
            let path = text("path").unwrap_or("/");
            let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
            let name = website.get_str("name").unwrap_or_default();
            let encoded = percent_encoding::utf8_percent_encode(&sealed, percent_encoding::NON_ALPHANUMERIC);
            let base = base_of(api_path, name);
            Ok(Bson::Document(doc! {
                "url": format!("{base}{path}?__am_preview={encoded}"),
                "public": format!("{base}{path}"),
            }))
        }
        Name::Libraries => Ok(bson_of(&serde_json::to_value(am_ssr::libraries::catalog()).unwrap_or(Value::Null))),
        Name::AddLibrary => {
            let website = website(app, account_id, body).await?;
            super::libraries::add(app, account_id, &website, body).await
        }
        Name::Types => Ok(Bson::Document(doc! { "amSsr": am_ssr::TYPES, "path": "am-types/am-ssr.d.ts" })),
        Name::Stats => Ok(bson_of(&app.ssr.stats())),
        Name::FileHistory => {
            let website = website(app, account_id, body).await?;
            let path = body.get_str("path").unwrap_or_default();
            let depth = body.get("depth").cloned().unwrap_or(Bson::Null);
            super::history::history(app, &website, path, &depth).await.map(Bson::Document)
        }
        Name::RevertFile => {
            let website = website(app, account_id, body).await?;
            let path = body.get_str("path").unwrap_or_default();
            let oid = body.get("oid").cloned().unwrap_or(Bson::Null);
            let depth = body.get("depth").cloned().unwrap_or(Bson::Null);
            super::history::revert(app, &website, path, &oid, &depth).await.map(Bson::Document)
        }
        Name::Images => {
            let website = website(app, account_id, body).await?;
            let folder = body.get_str("folder").unwrap_or_default();
            let recursive = body.get("recursive").is_none_or(am_value::js::value::is_truthy);
            super::images::list(app, id_of(&website)?, folder, recursive).await
        }
        Name::CompressImages => {
            let website = website(app, account_id, body).await?;
            let asked = super::images::asked_of(body)?;
            super::images::compress(app, &website, &asked).await
        }
    };
    if let Ok(answered) = &answer
        && let Some(told) = told(name, body, answered)
    {
        super::git::tell_local_client(app, &account, told, crate::git::files::origin_of_person(person));
    }
    answer
}

/// What the local client of the account is told after a route wrote : the website whose files were written, or
/// everything when files or websites went. A route which reads tells nothing.
fn told(name: Name, body: &Document, answer: &Bson) -> Option<super::git::Told> {
    let id_in = |value: Option<&Bson>| match value {
        Some(Bson::ObjectId(id)) => Some(*id),
        Some(Bson::String(text)) => ObjectId::parse_str(text).ok(),
        _ => None,
    };
    match name {
        Name::Create | Name::Duplicate => {
            id_in(answer.as_document().and_then(|answer| answer.get("_id"))).map(super::git::Told::Website)
        }
        Name::SaveFile | Name::AddLibrary | Name::CopyFile => id_in(body.get("website")).map(super::git::Told::Website),
        // A rename moves the folder of the website : the one of the old name goes. A file put back from a commit
        // may be one the website had not, or one it has no more.
        Name::Update | Name::Remove | Name::RemoveFile | Name::MoveFile | Name::RevertFile => {
            Some(super::git::Told::Everything)
        }
        // A trial writes nothing ; images written as another format take their originals away.
        Name::CompressImages if body.get("dryRun").is_some_and(am_value::js::value::is_truthy) => None,
        Name::CompressImages
            if answer
                .as_document()
                .and_then(|answer| answer.get("removed"))
                .is_some_and(|removed| am_value::js::value::to_number(removed) > 0.0) =>
        {
            Some(super::git::Told::Everything)
        }
        Name::CompressImages => id_in(body.get("website")).map(super::git::Told::Website),
        Name::List
        | Name::Get
        | Name::File
        | Name::Sources
        | Name::Templates
        | Name::Preview
        | Name::Libraries
        | Name::Types
        | Name::Stats
        | Name::FileHistory
        | Name::Images => None,
    }
}

/// The website a body names (`website` : its id), in the account.
async fn website(app: &App, account: ObjectId, body: &Document) -> Result<Document, Thrown> {
    let id = match body.get("website") {
        Some(Bson::ObjectId(id)) => Some(*id),
        Some(Bson::String(text)) => ObjectId::parse_str(text).ok(),
        _ => None,
    };
    let Some(id) = id else { return Err(Thrown::bad_request("Name the website : `website` is its id.")) };
    store::website_of(app, account, id)
        .await?
        .ok_or_else(|| Thrown::Errors(vec![doc! { "code": 404, "message": "The account has no such website." }]))
}

fn id_of(website: &Document) -> Result<ObjectId, Thrown> {
    website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))
}

async fn list(app: &Arc<App>, account: ObjectId, api_path: &str) -> Result<Bson, Thrown> {
    let websites = store::websites_of(app, account).await?;
    let mut listed = Vec::with_capacity(websites.len());
    for website in websites {
        let id = id_of(&website)?;
        let files = app.meta.database().collection::<Document>(store::FILES);
        let count = files.count_documents(doc! { "website": id }).await.map_err(crate::engine::mongo::exception)?;
        let pages = files
            .count_documents(doc! { "website": id, "path": { "$regex": "^pages/.*\\.(tsx|jsx)$" } })
            .await
            .map_err(crate::engine::mongo::exception)?;
        let errors = files
            .count_documents(doc! { "website": id, "error": { "$type": "string" } })
            .await
            .map_err(crate::engine::mongo::exception)?;
        let mut item = summary(&website, api_path);
        item.insert("files", i64::try_from(count).unwrap_or(0));
        item.insert("pages", i64::try_from(pages).unwrap_or(0));
        item.insert("errors", i64::try_from(errors).unwrap_or(0));
        listed.push(Bson::Document(item));
    }
    Ok(Bson::Array(listed))
}

/// The base path of a website : `/ssr/<apiPath>/<name>`, the path of its account written as a part of a URL.
#[must_use]
pub fn base_of(api_path: &str, name: &str) -> String {
    let account = percent_encoding::utf8_percent_encode(api_path, PATH_PART);
    format!("/ssr/{account}/{name}")
}

/// What `encodeURIComponent` leaves of a part of a path as it is.
const PATH_PART: &percent_encoding::AsciiSet = &percent_encoding::NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')');

/// What the page shows of a website in a list.
fn summary(website: &Document, api_path: &str) -> Document {
    let field = |key: &str| website.get(key).cloned().unwrap_or(Bson::Null);
    let name = website.get_str("name").unwrap_or_default();
    doc! {
        "_id": field("_id"),
        "name": name,
        "title": field("title"),
        "description": field("description"),
        "template": field("template"),
        "active": website.get_bool("active").unwrap_or(true),
        "version": super::version_of(website),
        "url": format!("{}/", base_of(api_path, name)),
        "createdAt": field("createdAt"),
        "updatedAt": field("updatedAt"),
    }
}

/// The website, its files, its routes, its settings and what is wrong.
async fn describe(app: &Arc<App>, website: &Document, api_path: &str) -> Result<Bson, Thrown> {
    let id = id_of(website)?;
    let files = store::files_of(
        app,
        id,
        Some(doc! { "path": 1, "size": 1, "hash": 1, "error": 1, "encoding": 1, "updatedAt": 1 }),
    )
    .await?;
    let built = app.ssr.build(app, website).await?;
    let routes: Vec<Bson> = built
        .routes
        .all()
        .iter()
        .map(|route| {
            use super::config::{Access, Scope};
            let facts = built.facts(&route.file);
            // Its layouts decide with it, as when it is served : the outermost first
            let layouts: Vec<_> = built
                .routes
                .layouts_of(am_ssr::routes::folder_of(&route.file))
                .iter()
                .filter_map(|layout| built.facts(layout))
                .collect();
            let words = |access: &Access| match access {
                Access::Public => "public".to_owned(),
                Access::Nobody => "nobody : its settings can not be read".to_owned(),
                Access::Rules { groups, providers, .. } if groups.is_empty() && providers.is_empty() => "authenticated".to_owned(),
                Access::Rules { groups, providers, .. } => {
                    let mut said = Vec::new();
                    if !groups.is_empty() {
                        said.push(format!("groups: {}", groups.join(",")));
                    }
                    if !providers.is_empty() {
                        said.push(format!("providers: {}", providers.join(",")));
                    }
                    said.join(" · ")
                }
            };
            let own = facts.and_then(|facts| facts.config.access.as_ref());
            let closed_by_layouts: Vec<String> = layouts
                .iter()
                .filter_map(|layout| layout.config.access.as_ref())
                .filter(|access| **access != Access::Public)
                .map(|access| format!("{} (its layout)", words(access)))
                .collect();
            let access = if closed_by_layouts.is_empty() {
                own.map(words)
            } else {
                let mut said = closed_by_layouts;
                said.extend(own.filter(|access| **access != Access::Public).map(words));
                Some(said.join(" and "))
            };
            // The page's own cache, else the one of its nearest layout which says one
            let cache = facts
                .and_then(|facts| facts.config.cache.as_ref())
                .or_else(|| layouts.iter().rev().find_map(|layout| layout.config.cache.as_ref()));
            Bson::Document(doc! {
                "path": &route.path,
                "file": &route.file,
                "kind": match route.kind { am_ssr::routes::Kind::Page => "page", am_ssr::routes::Kind::Endpoint => "endpoint" },
                "access": access.map_or(Bson::Null, Bson::String),
                "cached": cache.is_some_and(|cache| cache.scope != Scope::None),
            })
        })
        .collect();
    let mut described = summary(website, api_path);
    described.insert(
        "files",
        files
            .into_iter()
            .map(|mut file| {
                file.remove("_id");
                Bson::Document(file)
            })
            .collect::<Vec<_>>(),
    );
    described.insert("routes", routes);
    described.insert("problems", problems_of(&built));
    described.insert("libraries", bson_of(&serde_json::to_value(&built.libraries).unwrap_or(Value::Null)));
    described.insert(
        "config",
        bson_of(&json!({
            "domains": built.config.domains,
            "providers": built.config.providers,
            "loginPath": built.config.login_path,
            "apiUser": built.config.api_user,
            "allowSys": built.config.allow_sys,
            "read": built.config.rules.read.iter().map(|rule| format!("{}/{}/{}", rule.instance, rule.database, rule.table)).collect::<Vec<_>>(),
            "write": built.config.rules.write.iter().map(|rule| format!("{}/{}/{}", rule.instance, rule.database, rule.table)).collect::<Vec<_>>(),
            "csp": built.config.csp,
        })),
    );
    Ok(Bson::Document(described))
}

fn problems_of(built: &build::Build) -> Bson {
    Bson::Array(
        built
            .problems
            .iter()
            .map(|problem| Bson::Document(doc! { "file": &problem.file, "message": &problem.message }))
            .collect(),
    )
}

/// What a new website is.
struct Made<'a> {
    name: &'a str,
    title: &'a str,
    description: &'a str,
    template: &'a str,
}

/// Why a name can not be the name of a new website of the account : none when it can.
async fn name_problem(app: &App, account: ObjectId, name: &str) -> Result<Option<String>, Thrown> {
    if !store::is_name(name) {
        return Ok(Some(
            "The name of a website is its part of the address (/ssr/<apiPath>/<name>) : small letters, digits, `-` and `_`, up to 64."
                .to_owned(),
        ));
    }
    if store::website_named(app, account, name).await?.is_some() {
        return Ok(Some(format!("The account has a website named '{name}' already : names are unique in an account.")));
    }
    Ok(None)
}

/// Makes a website from a template.
async fn create(app: &Arc<App>, account: ObjectId, api_path: &str, made: Made<'_>) -> Result<Bson, Thrown> {
    let Made { name, title, description, template } = made;
    if let Some(problem) = name_problem(app, account, name).await? {
        return Err(Thrown::bad_request(problem));
    }
    let Some(files) = super::templates::files_of(template, name, title, api_path) else {
        return Err(Thrown::bad_request(format!("`{template}` is no template.")));
    };
    let id = ObjectId::new();
    let now = bson::DateTime::now();
    let website = doc! {
        "_id": id, "user": account, "guid": crate::sites::new_guid(), "name": name, "title": title, "description": description,
        "template": template, "active": true, "version": 1_i64, "createdAt": now, "updatedAt": now,
    };
    let websites = app.meta.database().collection::<Document>(store::WEBSITES);
    websites
        .insert_one(&website)
        .await
        .map_err(|error| Thrown::Errors(vec![crate::sites::refused_by_database(&error)]))?;
    write_files(app, account, id, files.iter().map(|(path, content)| (path.as_str(), content.as_slice()))).await?;
    let made = store::website_of(app, account, id).await?.unwrap_or(website);
    describe(app, &made, api_path).await
}

/// Writes files of a website, the website gets one new version for all of them.
pub(super) async fn write_files<'a>(
    app: &App,
    account: ObjectId,
    website: ObjectId,
    files: impl Iterator<Item = (&'a str, &'a [u8])>,
) -> Result<(), Thrown> {
    let collection = app.meta.database().collection::<Document>(store::FILES);
    let now = bson::DateTime::now();
    for (path, content) in files {
        if let Some(problem) = store::path_problem(path) {
            return Err(Thrown::bad_request(problem));
        }
        let stored = store::stored(path, content).await?;
        let mut set = stored.fields;
        set.insert("updatedAt", now);
        let update = doc! { "$set": set, "$setOnInsert": { "user": account, "website": website, "createdAt": now } };
        let options = am_internal_db::options::UpdateOptions::builder().upsert(true).build();
        collection
            .update_one(doc! { "website": website, "path": path }, update)
            .with_options(options)
            .await
            .map_err(crate::engine::mongo::exception)?;
    }
    store::bump(app, website).await
}

async fn update(
    app: &Arc<App>,
    account: ObjectId,
    api_path: &str,
    website: &Document,
    body: &Document,
) -> Result<Bson, Thrown> {
    let id = id_of(website)?;
    let mut set = Document::new();
    for key in ["title", "description"] {
        if let Ok(text) = body.get_str(key) {
            set.insert(key, text.trim());
        }
    }
    if let Ok(active) = body.get_bool("active") {
        set.insert("active", active);
    }
    if let Ok(name) = body.get_str("name") {
        let name = name.trim().to_ascii_lowercase();
        if name != website.get_str("name").unwrap_or_default() {
            if let Some(problem) = name_problem(app, account, &name).await? {
                return Err(Thrown::bad_request(problem));
            }
            set.insert("name", name);
        }
    }
    if !set.is_empty() {
        set.insert("updatedAt", bson::DateTime::now());
        let websites = app.meta.database().collection::<Document>(store::WEBSITES);
        (websites.update_one(doc! { "_id": id, "user": account }, doc! { "$set": set, "$inc": { "version": 1_i64 } }))
            .await
            .map_err(crate::engine::mongo::exception)?;
        store::written(app).await;
        app.ssr.forget(app, id);
    }
    let updated = store::website_of(app, account, id).await?.unwrap_or_else(|| website.clone());
    Ok(Bson::Document(summary(&updated, api_path)))
}

async fn duplicate(
    app: &Arc<App>,
    account: ObjectId,
    api_path: &str,
    website: &Document,
    name: &str,
) -> Result<Bson, Thrown> {
    if let Some(problem) = name_problem(app, account, name).await? {
        return Err(Thrown::bad_request(problem));
    }
    let files = store::files_of(app, id_of(website)?, None).await?;
    let id = ObjectId::new();
    let now = bson::DateTime::now();
    let title = format!("{} (copy)", website.get_str("title").unwrap_or(name));
    let copy = doc! {
        "_id": id, "user": account, "guid": crate::sites::new_guid(), "name": name, "title": &title,
        "description": website.get("description").cloned().unwrap_or(Bson::Null),
        "template": website.get("template").cloned().unwrap_or(Bson::Null), "active": true, "version": 1_i64,
        "createdAt": now, "updatedAt": now,
    };
    let websites = app.meta.database().collection::<Document>(store::WEBSITES);
    websites.insert_one(&copy).await.map_err(crate::engine::mongo::exception)?;
    let contents: Vec<(String, Vec<u8>)> = files
        .iter()
        .filter_map(|file| file.get_str("path").ok().map(|path| (path.to_owned(), store::content_of(file))))
        .collect();
    write_files(app, account, id, contents.iter().map(|(path, content)| (path.as_str(), content.as_slice()))).await?;
    Ok(Bson::Document(summary(&copy, api_path)))
}

/// The most the texts of [`sources`] hold in all : what an editor takes in at once.
const MOST_SOURCES: usize = 4 << 20;

/// The texts of the code and of the JSON of a website, by their paths : what the code editor resolves imports and
/// types with. The files of `public/` are left out (they run in the browser), and what is past [`MOST_SOURCES`].
async fn sources(app: &Arc<App>, website: ObjectId) -> Result<Bson, Thrown> {
    let files = store::files_of(app, website, Some(doc! { "path": 1, "content": 1, "encoding": 1 })).await?;
    let mut out = Document::new();
    let mut total = 0;
    for file in files {
        let (Ok(path), Ok("utf8")) = (file.get_str("path"), file.get_str("encoding")) else { continue };
        let code = am_code::ssr::is_code(path) || path.ends_with(".json");
        if !code || path.starts_with(am_ssr::routes::PUBLIC) {
            continue;
        }
        let content = file.get_str("content").unwrap_or_default();
        total += content.len();
        if total > MOST_SOURCES {
            break;
        }
        out.insert(path, content);
    }
    Ok(Bson::Document(doc! { "files": out }))
}

/// The language the code editor shows a file in.
#[must_use]
pub fn language_of(path: &str) -> &'static str {
    let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    match extension.as_str() {
        "ts" | "tsx" | "mts" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "json" | "map" | "webmanifest" => "json",
        "css" => "css",
        "scss" => "scss",
        "html" | "htm" | "svg" => "html",
        "md" => "markdown",
        "xml" => "xml",
        "yaml" | "yml" => "yaml",
        _ => "plaintext",
    }
}

/// A JSON value as a value of BSON.
fn bson_of(value: &Value) -> Bson {
    am_value::json5::from_json(value.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routes_of_the_page_are_found_by_their_paths() {
        assert_eq!(Name::of_path("POST", "/api/sites/ssr/shop/list"), Some((Name::List, "shop".to_owned())));
        assert_eq!(Name::of_path("POST", "/api/sites/ssr/shop/save-file"), Some((Name::SaveFile, "shop".to_owned())));
        assert_eq!(Name::of_path("GET", "/api/sites/ssr/shop/list"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/ssr/shop/nothing"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/ssr//list"), None);
        assert_eq!(Name::of_path("POST", "/api/sites/ssr/shop/copy-file"), Some((Name::CopyFile, "shop".to_owned())));
        assert_eq!(
            Name::of_path("POST", "/api/sites/ssr/shop/compress-images"),
            Some((Name::CompressImages, "shop".to_owned()))
        );
        assert_eq!(
            Name::of_path("POST", "/api/sites/ssr/shop/file-history"),
            Some((Name::FileHistory, "shop".to_owned()))
        );
        for (name, written) in Name::ALL {
            assert!(name.id().ends_with(&format!("/{written}")), "{written}");
        }
    }

    #[test]
    fn the_local_client_is_told_of_what_a_route_wrote() {
        use super::super::git::Told;
        let id = ObjectId::new();
        let body = doc! { "website": id.to_hex() };
        let answer = Bson::Document(doc! { "_id": id });
        assert_eq!(told(Name::SaveFile, &body, &Bson::Null), Some(Told::Website(id)));
        assert_eq!(told(Name::AddLibrary, &body, &Bson::Null), Some(Told::Website(id)));
        assert_eq!(told(Name::CopyFile, &body, &Bson::Null), Some(Told::Website(id)), "a copy writes files");
        assert_eq!(told(Name::Create, &Document::new(), &answer), Some(Told::Website(id)));
        assert_eq!(told(Name::Duplicate, &body, &Bson::Document(doc! { "_id": id.to_hex() })), Some(Told::Website(id)));
        for gone in [Name::Update, Name::Remove, Name::RemoveFile, Name::MoveFile, Name::RevertFile] {
            assert_eq!(told(gone, &body, &answer), Some(Told::Everything), "{gone:?}");
        }
        // Images made smaller : nothing for a trial, the website when they were written in place, everything when
        // originals went.
        let trial = doc! { "website": id.to_hex(), "dryRun": true };
        assert_eq!(told(Name::CompressImages, &trial, &Bson::Document(doc! { "removed": 0 })), None);
        let written = Bson::Document(doc! { "removed": 0_i64 });
        assert_eq!(told(Name::CompressImages, &body, &written), Some(Told::Website(id)));
        let moved = Bson::Document(doc! { "removed": 2_i64 });
        assert_eq!(told(Name::CompressImages, &body, &moved), Some(Told::Everything));
        for (name, _) in Name::ALL {
            if matches!(
                name,
                Name::List
                    | Name::Get
                    | Name::File
                    | Name::Sources
                    | Name::Templates
                    | Name::Preview
                    | Name::Libraries
                    | Name::Types
                    | Name::Stats
                    | Name::FileHistory
                    | Name::Images
            ) {
                assert_eq!(told(name, &body, &answer), None, "{name:?} reads");
            }
        }
        assert_eq!(told(Name::SaveFile, &Document::new(), &answer), None, "no website named");
    }

    #[test]
    fn a_website_answers_after_the_path_of_its_account() {
        assert_eq!(base_of("acme", "shop"), "/ssr/acme/shop");
        assert_eq!(base_of("Acme_2.x", "shop"), "/ssr/Acme_2.x/shop", "a path of an account is kept as it is");
        assert_eq!(base_of("my team", "shop"), "/ssr/my%20team/shop", "what a URL can not hold is encoded");
        assert_eq!(base_of("a/b", "shop"), "/ssr/a%2Fb/shop", "the path of an account is one part of the address");
        assert_eq!(
            super::super::serve::route(&format!("{}/about", base_of("acme", "shop"))),
            Some(super::super::serve::Address { account: "acme", site: "shop", tail: "/about" })
        );
    }

    #[test]
    fn files_are_shown_in_their_languages() {
        assert_eq!(language_of("pages/index.tsx"), "typescript");
        assert_eq!(language_of("public/app.js"), "javascript");
        assert_eq!(language_of("libraries.json"), "json");
        assert_eq!(language_of("public/site.css"), "css");
        assert_eq!(language_of("README.md"), "markdown");
        assert_eq!(language_of("public/logo.png"), "plaintext");
    }
}
