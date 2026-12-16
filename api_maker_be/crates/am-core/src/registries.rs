//! The registry of packages of the runtimes, as the settings of the sandboxes search it : npm.
//!
//! A search gives a few packages with their latest version and what they are; the versions of a package come newest
//! first. Both are kept for a while on the Redis of the installation, so that a page which asks again does not ask the
//! registry again.

use std::time::Duration;

use am_sandbox::Registry;
use bson::{Bson, Document, doc};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};

use crate::app::App;

/// How long a registry may take.
const PATIENCE: Duration = Duration::from_secs(10);
/// The most bytes of an answer of a registry which are read.
const MOST: usize = 16 * 1024 * 1024;
/// How many packages a search gives.
const FOUND: usize = 20;
/// How long a search and the versions of a package are kept.
const KEPT_SECONDS: u64 = 15 * 60;

/// A package a search found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its name in the registry.
    pub name: String,
    /// Its latest version.
    pub version: String,
    /// What it is, as its authors say.
    pub description: String,
}

impl Found {
    fn to_document(&self) -> Document {
        doc! { "name": &self.name, "version": &self.version, "description": &self.description }
    }
}

/// The registry of a name (`npm`).
#[must_use]
pub fn registry_of(name: &str) -> Option<Registry> {
    [Registry::Npm].into_iter().find(|registry| registry.name() == name)
}

/// A text as a part of an address.
fn encoded(text: &str) -> String {
    utf8_percent_encode(text, NON_ALPHANUMERIC).to_string()
}

/// GETs an address of a registry and reads its answer as JSON. `None` for what is not there.
async fn json_of(url: &str) -> Result<Option<Bson>, String> {
    let text = text_of(url).await?;
    Ok(text.and_then(|text| am_value::json::parse(&text).ok()))
}

/// GETs an address of a registry. `None` for what is not there.
async fn text_of(url: &str) -> Result<Option<String>, String> {
    let asked = crate::fetch::Asked {
        method: "GET".to_owned(),
        url: url.to_owned(),
        headers: vec![
            ("user-agent".to_owned(), "api-maker (https://apimaker.dev)".to_owned()),
            ("accept".to_owned(), "application/json".to_owned()),
        ],
        body: Vec::new(),
    };
    let answered = crate::fetch::request(asked, PATIENCE, MOST).await?;
    match answered.status {
        200..=299 => Ok(Some(String::from_utf8_lossy(&answered.body).into_owned())),
        404 | 410 => Ok(None),
        status => Err(format!("the registry answered {status}")),
    }
}

/// A text of a value found at a path of a document.
fn text_at<'a>(value: &'a Bson, path: &str) -> &'a str {
    am_value::js::value::get_path(value, path).and_then(Bson::as_str).unwrap_or_default()
}

/// Where a search of a registry is asked.
fn search_address(registry: Registry, query: &str) -> String {
    match registry {
        Registry::Npm => format!("https://registry.npmjs.org/-/v1/search?text={}&size={FOUND}", encoded(query)),
    }
}

/// The packages the answer of a search of a registry names (`None` : there was no answer, the package is not there).
fn found_in(registry: Registry, answer: Option<&Bson>) -> Vec<Found> {
    let Some(answer) = answer else { return Vec::new() };
    let list = |name: &str| {
        answer.as_document().and_then(|answer| answer.get_array(name).ok()).map(Vec::as_slice).unwrap_or_default()
    };
    let found = |item: &Bson, name: &str, version: &str, description: &str| Found {
        name: text_at(item, name).to_owned(),
        version: if version.is_empty() { String::new() } else { text_at(item, version).to_owned() },
        description: text_at(item, description).trim().to_owned(),
    };
    let found: Vec<Found> = match registry {
        Registry::Npm => list("objects")
            .iter()
            .map(|object| found(object, "package.name", "package.version", "package.description"))
            .collect(),
    };
    found.into_iter().filter(|found| !found.name.is_empty()).collect()
}

/// The packages a search of a registry finds.
///
/// # Errors
///
/// When the registry can not be reached or answers what is no answer of a search.
pub async fn search(app: &App, registry: Registry, query: &str) -> Result<Vec<Found>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("AM:temp:internal:registry-search:{}:{}", registry.name(), query.to_lowercase());
    if let Some(kept) = crate::kv::get(app, &key).await
        && let Ok(Bson::Array(kept)) = am_value::json::parse(&kept)
    {
        return Ok(kept.iter().filter_map(Bson::as_document).map(found_of).collect());
    }
    let answer = json_of(&search_address(registry, query)).await?;
    let found = found_in(registry, answer.as_ref());
    let kept = Bson::Array(found.iter().map(|found| Bson::Document(found.to_document())).collect());
    crate::kv::set(app, &key, &am_value::json::to_string(&kept), KEPT_SECONDS).await;
    Ok(found)
}

fn found_of(found: &Document) -> Found {
    let text = |name: &str| found.get_str(name).unwrap_or_default().to_owned();
    Found { name: text("name"), version: text("version"), description: text("description") }
}

/// Where the versions of a package of a registry are asked.
fn versions_address(registry: Registry, name: &str) -> String {
    match registry {
        Registry::Npm => format!("https://registry.npmjs.org/{}", name.replace('/', "%2F")),
    }
}

/// The versions the answer of a registry names (the text of its answer, `None` : the package is not there), newest
/// first.
fn versions_in(registry: Registry, answer: Option<&str>) -> Vec<String> {
    let Some(answer) = answer else { return Vec::new() };
    let mut found: Vec<String> = {
        let Ok(json) = am_value::json::parse(answer) else { return Vec::new() };
        let document = json.as_document();
        match registry {
            Registry::Npm => document
                .and_then(|json| json.get_document("versions").ok())
                .map(|versions| versions.keys().cloned().collect())
                .unwrap_or_default(),
        }
    };
    found.retain(|version| !version.is_empty());
    sort_newest_first(&mut found);
    found
}

/// The versions of a package of a registry, newest first, without the ones withdrawn (yanked). Empty for a package
/// which is not there.
///
/// # Errors
///
/// When the registry can not be reached.
pub async fn versions(app: &App, registry: Registry, name: &str) -> Result<Vec<String>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Ok(Vec::new());
    }
    let key = format!("AM:temp:internal:registry-versions:{}:{name}", registry.name());
    if let Some(kept) = crate::kv::get(app, &key).await
        && let Ok(Bson::Array(kept)) = am_value::json::parse(&kept)
    {
        return Ok(kept.iter().filter_map(Bson::as_str).map(str::to_owned).collect());
    }
    let answer = text_of(&versions_address(registry, name)).await?;
    let found = versions_in(registry, answer.as_deref());
    crate::kv::set(
        app,
        &key,
        &am_value::json::to_string(&Bson::Array(found.iter().cloned().map(Bson::String).collect())),
        KEPT_SECONDS,
    )
    .await;
    Ok(found)
}

/// What puts versions in order : their numbers (`v1.10.0` after `v1.9.2`), then a release after its previews.
#[must_use]
pub fn version_order(version: &str) -> (Vec<u64>, bool, String) {
    let version = version.trim_start_matches(['v', 'V']);
    let (release, preview) =
        version.split_once(['-', '+']).map_or((version, ""), |(release, preview)| (release, preview));
    let numbers: Vec<u64> = release
        .split('.')
        .map(|part| part.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0))
        .collect();
    // A release (no preview) comes after its previews.
    (numbers, preview.is_empty(), preview.to_owned())
}

/// Versions newest first : by their numbers (`v1.10.0` after `v1.9.2`), a release before its previews.
pub fn sort_newest_first(versions: &mut [String]) {
    // The key of a version is worked out once, not at every comparison.
    versions.sort_by_cached_key(|version| std::cmp::Reverse(version_order(version)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registries_are_known_by_their_names() {
        assert_eq!(registry_of("npm").map(Registry::name), Some("npm"));
        for other in ["pypi", "packagist", "nuget", "go", "crates", "maven", "hex"] {
            assert_eq!(registry_of(other), None, "{other}");
        }
    }

    #[test]
    fn versions_come_newest_first() {
        let mut versions: Vec<String> = ["1.9.2", "v1.10.0", "1.10.0-beta.1", "2.0.0", "0.1", "1.10.0"]
            .iter()
            .map(|version| (*version).to_owned())
            .collect();
        sort_newest_first(&mut versions);
        assert_eq!(versions, ["2.0.0", "v1.10.0", "1.10.0", "1.10.0-beta.1", "1.9.2", "0.1"]);
    }

    fn json(text: &str) -> Bson {
        am_value::json::parse(text).expect("JSON")
    }

    fn names(found: &[Found]) -> Vec<(&str, &str, &str)> {
        found.iter().map(|found| (found.name.as_str(), found.version.as_str(), found.description.as_str())).collect()
    }

    #[test]
    fn every_registry_is_asked_at_its_own_address() {
        assert_eq!(
            search_address(Registry::Npm, "left pad"),
            "https://registry.npmjs.org/-/v1/search?text=left%20pad&size=20"
        );
        assert_eq!(versions_address(Registry::Npm, "@types/node"), "https://registry.npmjs.org/@types%2Fnode");
    }

    #[test]
    fn searches_read_the_answer_of_each_registry() {
        let npm = json(
            r#"{"objects":[{"package":{"name":"lodash","version":"4.17.21","description":"Lodash modular utilities."}},{"package":{"version":"1"}}],"total":2}"#,
        );
        assert_eq!(
            names(&found_in(Registry::Npm, Some(&npm))),
            [("lodash", "4.17.21", "Lodash modular utilities.")],
            "a package without a name is left out"
        );
        // An answer of another shape, and no answer.
        assert!(found_in(Registry::Npm, Some(&json(r#"{"error":"boom"}"#))).is_empty());
        assert!(found_in(Registry::Npm, None).is_empty());
    }

    #[test]
    fn versions_read_the_answer_of_each_registry_newest_first() {
        let npm = r#"{"name":"left-pad","versions":{"1.0.0":{},"1.3.0":{},"1.10.0":{}}}"#;
        assert_eq!(versions_in(Registry::Npm, Some(npm)), ["1.10.0", "1.3.0", "1.0.0"]);
        assert!(versions_in(Registry::Npm, None).is_empty());
        assert!(versions_in(Registry::Npm, Some("<html>not json</html>")).is_empty());
    }

    #[test]
    fn texts_are_encoded_as_parts_of_an_address() {
        assert_eq!(encoded("a b/c"), "a%20b%2Fc");
    }
}
