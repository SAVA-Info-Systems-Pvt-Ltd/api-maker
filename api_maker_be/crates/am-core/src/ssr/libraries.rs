//! The UI libraries of a website (`libraries.json`), as the panel adds them : a library of the catalog, a package of
//! npm or an address goes into the list (in place of the entry of the same library). A library the website hosts
//! itself (`selfHost`) has its files copied into `public/_lib/<package>@<version>/`, each checked against its hash,
//! with the files its style sheets name (fonts, images) beside them.

use std::sync::Arc;
use std::time::Duration;

use am_ssr::libraries::{Entry, HostedFile, List};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};
use serde_json::Value;

use super::build::LIBRARIES;
use super::store;
use crate::app::App;
use crate::error::Thrown;

/// The longest a file of a library is waited for.
const TIMEOUT: Duration = Duration::from_secs(30);
/// The most files a style sheet of a library brings with it.
const MOST_LINKED: usize = 40;

/// Adds an entry to the list of a website : the body is the entry (`id`, `package`, `version`, `files`, `url`,
/// `pages`, `selfHost`...) with `website` beside it.
///
/// # Errors
///
/// An entry which is wrong, a list which can not be read, a file of the CDN which does not come or does not have its
/// hash, what MongoDB throws.
pub async fn add(app: &Arc<App>, account: ObjectId, website: &Document, body: &Document) -> Result<Bson, Thrown> {
    let id = website.get_object_id("_id").map_err(|_| Thrown::exception("A website without an id."))?;
    let mut given = super::json_of(&Bson::Document(body.clone()));
    if let Value::Object(fields) = &mut given {
        fields.remove("website");
    }
    let entry: Entry = serde_json::from_value(given)
        .map_err(|error| Thrown::bad_request(format!("No entry of libraries.json : {error}")))?;
    // The checks of a list : a library of the catalog, a version for a package, addresses over https...
    let alone = serde_json::to_string(&List { libraries: vec![entry.clone()] }).unwrap_or_default();
    List::parse(&alone).map_err(Thrown::bad_request)?;
    if entry.self_host && entry.url.is_some() {
        return Err(Thrown::bad_request(
            "An address is loaded from its place : `selfHost` is for a library of the catalog or a package.",
        ));
    }

    let mut list = match store::file_of(app, id, LIBRARIES).await? {
        Some(file) => List::parse(&String::from_utf8_lossy(&store::content_of(&file)))
            .map_err(|said| Thrown::bad_request(format!("{said} : correct the file first.")))?,
        None => List::default(),
    };
    let same = |other: &Entry| {
        (entry.id.is_some() && other.id == entry.id)
            || (entry.id.is_none() && entry.package.is_some() && other.package == entry.package)
            || (entry.url.is_some() && other.url == entry.url)
    };
    match list.libraries.iter_mut().find(|other| same(other)) {
        Some(other) => *other = entry.clone(),
        None => list.libraries.push(entry.clone()),
    }

    let mut copied = Vec::new();
    if entry.self_host {
        let files = copies_of(&entry).await?;
        copied = files.iter().map(|(path, _)| path.clone()).collect();
        super::routes::write_files(
            app,
            account,
            id,
            files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())),
        )
        .await?;
    }
    let text = serde_json::to_string_pretty(&list).unwrap_or_default() + "\n";
    store::put_file(app, account, id, LIBRARIES, text.as_bytes()).await?;
    Ok(Bson::Document(doc! {
        "libraries": am_value::json5::from_json(serde_json::to_value(&list).unwrap_or(Value::Null)),
        "copied": copied,
    }))
}

/// The files of a library the website hosts : each file of the entry from the CDN, with its hash checked, and what its
/// style sheets name.
async fn copies_of(entry: &Entry) -> Result<Vec<(String, Vec<u8>)>, Thrown> {
    let wanted = entry.copies();
    if wanted.is_empty() {
        return Err(Thrown::bad_request("The entry names no file to copy."));
    }
    let mut out = Vec::new();
    for file in &wanted {
        let bytes = fetched(&file.address).await?;
        if let Some(integrity) = &file.integrity
            && !has_hash(&bytes, integrity)
        {
            return Err(Thrown::bad_request(format!(
                "{} does not have its hash ({integrity}) : it was not copied.",
                file.address
            )));
        }
        if file.path.ends_with(".css") {
            out.extend(linked_files(file, &String::from_utf8_lossy(&bytes)).await);
        }
        out.push((file.path.clone(), bytes));
    }
    Ok(out)
}

/// The bytes of a file of the CDN.
async fn fetched(address: &str) -> Result<Vec<u8>, Thrown> {
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: address.to_owned(),
        headers: Vec::new(),
        body: Vec::new(),
    };
    let answered = crate::fetch::request(asked, TIMEOUT, store::LARGEST_FILE)
        .await
        .map_err(|error| Thrown::bad_request(format!("{address} could not be read : {error}")))?;
    if answered.status != 200 {
        return Err(Thrown::bad_request(format!("{address} answered {}.", answered.status)));
    }
    Ok(answered.body)
}

/// Whether bytes have one of the hashes of an `integrity` (`sha384-…`, several apart by spaces).
fn has_hash(bytes: &[u8], integrity: &str) -> bool {
    integrity.split_whitespace().any(|one| {
        let Some((algorithm, expected)) = one.split_once('-') else { return false };
        am_crypto::hash::digest(algorithm, None, bytes)
            .is_some_and(|digest| am_value::base64::encode(&digest) == expected)
    })
}

/// The files a style sheet of a library names with `url(...)` beside itself (its fonts, its images), copied next to
/// it. One which would leave the folder of the package, or which does not come, is left out : the style sheet still
/// loads.
async fn linked_files(sheet: &HostedFile, css: &str) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let (Some((sheet_folder, _)), Some((address_folder, _))) =
        (sheet.path.rsplit_once('/'), sheet.address.rsplit_once('/'))
    else {
        return out;
    };
    // `public/_lib/<package>@<version>`, a package of a scope (`@tabler/icons-webfont@3.19.0`) one part longer.
    let scoped = sheet.path.split('/').nth(2).is_some_and(|part| part.starts_with('@'));
    let package_root = sheet.path.split('/').take(if scoped { 4 } else { 3 }).collect::<Vec<_>>().join("/");
    for reference in css_urls(css) {
        if out.len() >= MOST_LINKED {
            break;
        }
        let Some(relative) = resolved(sheet_folder, &reference) else { continue };
        if !relative.starts_with(&format!("{package_root}/")) || out.iter().any(|(path, _)| *path == relative) {
            continue;
        }
        let Some(address) = resolved(address_folder, &reference) else { continue };
        if store::path_problem(&relative).is_some() {
            continue;
        }
        if let Ok(bytes) = fetched(&address).await {
            out.push((relative, bytes));
        }
    }
    out
}

/// The addresses `url(...)` of a style sheet names, which are files beside it : not `data:`, not another site.
fn css_urls(css: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = css;
    while let Some(at) = rest.find("url(") {
        rest = &rest[at + 4..];
        let Some(end) = rest.find(')') else { break };
        let reference = rest[..end].trim().trim_matches(['"', '\'']).trim();
        rest = &rest[end..];
        let path = reference.split(['?', '#']).next().unwrap_or_default();
        if path.is_empty()
            || reference.starts_with("data:")
            || reference.contains("://")
            || reference.starts_with("//")
            || reference.starts_with('/')
        {
            continue;
        }
        if !found.iter().any(|known: &String| known == path) {
            found.push(path.to_owned());
        }
    }
    found
}

/// A path relative to a folder (`../fonts/x.woff2`), as a path from the root : `None` when it would leave it.
fn resolved(folder: &str, relative: &str) -> Option<String> {
    let (start, rest) = match folder.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            (format!("{scheme}://{host}/"), path)
        }
        None => (String::new(), folder),
    };
    let mut parts: Vec<&str> = rest.split('/').filter(|part| !part.is_empty()).collect();
    for part in relative.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other),
        }
    }
    Some(format!("{start}{}", parts.join("/")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_a_style_sheet_names_are_found_beside_it() {
        let css = r#"@font-face{src:url("./fonts/bootstrap-icons.woff2?dd67030699838ea613ee6dbda90effa6") format("woff2"),url(fonts/bootstrap-icons.woff?x)}
            .a{background:url(data:image/png;base64,AAAA)} .b{background:url('../img/x.png')} .c{background:url(https://example.com/y.png)} .d{background:url(/z.png)}"#;
        assert_eq!(css_urls(css), ["./fonts/bootstrap-icons.woff2", "fonts/bootstrap-icons.woff", "../img/x.png"]);
        assert_eq!(
            resolved("public/_lib/bootstrap-icons@1.11.3/font", "./fonts/a.woff2").as_deref(),
            Some("public/_lib/bootstrap-icons@1.11.3/font/fonts/a.woff2")
        );
        assert_eq!(
            resolved("public/_lib/x@1/dist/css", "../img/x.png").as_deref(),
            Some("public/_lib/x@1/dist/img/x.png")
        );
        assert_eq!(
            resolved("https://cdn.jsdelivr.net/npm/x@1/dist/css", "../img/x.png").as_deref(),
            Some("https://cdn.jsdelivr.net/npm/x@1/dist/img/x.png")
        );
        assert_eq!(resolved("a", "../../x"), None, "a path which leaves the root");
    }

    #[test]
    fn a_copy_has_the_hash_of_its_entry() {
        let bytes = b"alert(1)";
        let digest = am_crypto::hash::digest("sha384", None, bytes).unwrap_or_default();
        let integrity = format!("sha384-{}", am_value::base64::encode(&digest));
        assert!(has_hash(bytes, &integrity));
        assert!(has_hash(bytes, &format!("sha256-nothing {integrity}")), "one of several");
        assert!(!has_hash(b"alert(2)", &integrity));
        assert!(!has_hash(bytes, "md4-xyz"));
    }
}
