//! The UI libraries a website loads in its pages : CSS frameworks, components, icons, charts.
//!
//! They are the website's own list, `libraries.json` at its root, apart from the packages the sandboxes of the
//! account install : those run on the server, these in the browser of the visitor. An entry is
//!
//! - a library of the catalog (`{ "id": "bootstrap" }`), at the version and with the files the catalog gives, each
//!   with its hash (SRI) ;
//! - any package of npm (`{ "package": "canvas-confetti", "version": "1.9.3", "files": ["dist/confetti.browser.js"] }`),
//!   from jsDelivr ;
//! - any address (`{ "url": "https://fonts.googleapis.com/css2?family=Inter", "type": "css" }`).
//!
//! An entry can be kept to some pages (`"pages": ["/admin/*"]`), turned off (`"enabled": false`), and served by the
//! website itself (`"selfHost": true` : the panel copies its files to `public/_lib/<package>@<version>/`). A page
//! says which libraries it loads (`config.libraries`), else it loads all of them.
//!
//! Every file goes into the head of the page : a style sheet as a `<link>`, a script as a `<script defer>` with the
//! nonce of the page, both with their hash when they have one. The origins the files come from are the ones the
//! CSP of the page allows ([`Tags::csp`]).

use std::collections::BTreeSet;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

/// The catalog : what the panel offers, with the versions and the hashes of their files.
static CATALOG: &str = include_str!("../assets/ui-libraries.json");

/// The libraries the panel offers (`assets/ui-libraries.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// Where the packages of npm are loaded from : jsDelivr.
    pub cdn: String,
    /// The libraries.
    pub libraries: Vec<Known>,
}

/// A library of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    /// What a website names it by in its list : `bootstrap`.
    pub id: String,
    /// Its package of npm.
    pub package: String,
    /// Its name for people.
    pub title: String,
    /// What it is : `CSS framework`, `Icons`, `Charts`...
    pub category: String,
    /// Its site.
    pub homepage: String,
    /// What it does.
    pub description: String,
    /// The version the catalog gives.
    pub version: String,
    /// Its files at that version, with their hashes.
    pub files: Vec<KnownFile>,
    /// What the CSP of a page which loads it allows beyond its origin : `{ "script": ["'unsafe-eval'"] }`.
    #[serde(default)]
    pub csp: CspNeeds,
    /// How a page uses it.
    pub example: String,
}

/// A file of a library of the catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownFile {
    /// Its path in the package.
    pub path: String,
    /// Its hash, as `integrity` takes it (`sha384-…`).
    pub integrity: String,
}

/// What a library needs of the CSP of a page beyond its origin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CspNeeds {
    /// Sources of `script-src`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub script: Vec<String>,
    /// Sources of `style-src`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style: Vec<String>,
    /// Sources of `img-src`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub img: Vec<String>,
    /// Sources of `font-src`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub font: Vec<String>,
    /// Sources of `connect-src`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connect: Vec<String>,
}

static KNOWN: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(CATALOG).unwrap_or_else(|_| Catalog { cdn: String::new(), libraries: Vec::new() })
});

/// The catalog.
#[must_use]
pub fn catalog() -> &'static Catalog {
    &KNOWN
}

/// A library of the catalog, by its id.
#[must_use]
pub fn known(id: &str) -> Option<&'static Known> {
    KNOWN.libraries.iter().find(|library| library.id == id)
}

/// The list of a website (`libraries.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct List {
    /// Its entries, in the order their files load.
    #[serde(default)]
    pub libraries: Vec<Entry>,
}

/// An entry of the list of a website (see the module).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// A library of the catalog.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// A package of npm (or the package of a library of the catalog).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    /// Its version (the one of the catalog for a library of the catalog which names none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Its files : paths in the package, or addresses, each with its hash when it has one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileEntry>,
    /// An address of its own, for an entry which is no package.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// What the address is : `css`, `js` or `module` (else read from its end).
    #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The hash of the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub integrity: Option<String>,
    /// The pages it loads in : paths, a `*` at the end for the paths which start so. Every page when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<String>,
    /// Whether it loads at all.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub enabled: bool,
    /// Its files are copied to the website (`public/_lib/<package>@<version>/`) and served from there.
    #[serde(default, skip_serializing_if = "is_no")]
    pub self_host: bool,
    /// What the CSP needs beyond its origin, over what the catalog says.
    #[serde(default, skip_serializing_if = "is_empty")]
    pub csp: CspNeeds,
}

fn yes() -> bool {
    true
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde asks for")]
fn is_yes(flag: &bool) -> bool {
    *flag
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "the signature serde asks for")]
fn is_no(flag: &bool) -> bool {
    !*flag
}

fn is_empty(needs: &CspNeeds) -> bool {
    needs == &CspNeeds::default()
}

/// A file of an entry : its path in the package (or its address), or that with its hash and what it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FileEntry {
    /// The path or the address alone.
    Path(String),
    /// The path or the address, its hash, and what it is.
    Full {
        /// The path in the package, or an address.
        path: String,
        /// Its hash (`sha384-…`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        integrity: Option<String>,
        /// `css`, `js` or `module`.
        #[serde(default, rename = "type", skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
    },
}

impl FileEntry {
    fn parts(&self) -> (&str, Option<&str>, Option<&str>) {
        match self {
            Self::Path(path) => (path, None, None),
            Self::Full { path, integrity, kind } => (path, integrity.as_deref(), kind.as_deref()),
        }
    }
}

impl List {
    /// The list a website wrote. What can not be read is told in the words of JSON, with its place.
    ///
    /// # Errors
    ///
    /// The text is no list of libraries.
    pub fn parse(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        let list: Self = serde_json::from_str(text).map_err(|error| format!("libraries.json : {error}"))?;
        for entry in &list.libraries {
            entry.check()?;
        }
        Ok(list)
    }

    /// The entries a page loads : the ones which are on, for its path, and among the ones it names when it names
    /// some (`config.libraries`). `chosen` is `None` for a page which names none, `Some([])` for one which loads
    /// none.
    #[must_use]
    pub fn for_page<'a>(&'a self, path: &str, chosen: Option<&[String]>) -> Vec<&'a Entry> {
        self.libraries
            .iter()
            .filter(|entry| entry.enabled)
            .filter(|entry| entry.pages.is_empty() || entry.pages.iter().any(|pattern| page_matches(pattern, path)))
            .filter(|entry| chosen.is_none_or(|chosen| chosen.iter().any(|name| entry.names(name))))
            .collect()
    }
}

/// Whether a path is one a pattern of pages names : the path itself, or the paths which start with what stands
/// before its `*`.
fn page_matches(pattern: &str, path: &str) -> bool {
    match pattern.strip_suffix('*') {
        Some(start) => path.starts_with(start) || path == start.trim_end_matches('/'),
        None => pattern.trim_end_matches('/') == path.trim_end_matches('/'),
    }
}

impl Entry {
    /// Whether the entry is the one a page names : by the id of the catalog, the package, or the address.
    fn names(&self, name: &str) -> bool {
        self.id.as_deref() == Some(name) || self.package.as_deref() == Some(name) || self.url.as_deref() == Some(name)
    }

    /// What is wrong with an entry.
    fn check(&self) -> Result<(), String> {
        let said = |message: &str| Err(format!("libraries.json : {message}"));
        match (&self.id, &self.package, &self.url) {
            (Some(id), _, _) if known(id).is_none() => {
                return said(&format!(
                    "`{id}` is no library of the catalog : name a `package` of npm and its `version`."
                ));
            }
            (None, None, None) => return said("an entry names a library (`id`), a `package` of npm or a `url`."),
            (None, Some(package), _) if self.version.is_none() => {
                return said(&format!(
                    "`{package}` names no `version` : a library is loaded at the version it was tried with."
                ));
            }
            _ => {}
        }
        let addresses = self.url.iter().cloned().chain(self.files.iter().map(|file| file.parts().0.to_owned()));
        for address in addresses {
            let lower = address.to_ascii_lowercase();
            if lower.starts_with("http://") {
                return said(&format!(
                    "`{address}` : a library is loaded over https (a page over https refuses http)."
                ));
            }
            if lower.contains("javascript:") || address.contains(['"', '<', '>', '\'', ' ']) || address.contains("..") {
                return said(&format!("`{address}` is no address of a file."));
            }
        }
        if let Some(version) = &self.version
            && !version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        {
            return said(&format!("`{version}` is no version."));
        }
        Ok(())
    }

    /// The files a website copies to host an entry itself (`selfHost`) : where each goes in the website, where it is
    /// taken from, and its hash. None for an entry which is an address.
    #[must_use]
    pub fn copies(&self) -> Vec<HostedFile> {
        if self.url.is_some() {
            return Vec::new();
        }
        let Some((package, version)) = self.package_and_version() else { return Vec::new() };
        let remote = Self { self_host: false, ..self.clone() };
        let paths: Vec<String> = if self.files.is_empty() {
            self.id
                .as_deref()
                .and_then(known)
                .map(|known| known.files.iter().map(|file| file.path.clone()).collect())
                .unwrap_or_default()
        } else {
            self.files.iter().map(|file| file.parts().0.to_owned()).collect()
        };
        paths
            .into_iter()
            .zip(remote.files())
            .filter(|(path, _)| !path.starts_with("https://"))
            .map(|(path, file)| HostedFile {
                path: format!("public/_lib/{package}@{version}/{}", path.trim_start_matches('/')),
                address: file.address,
                integrity: file.integrity,
            })
            .collect()
    }

    /// The package and the version of an entry which is a package, with the ones of the catalog.
    #[must_use]
    pub fn package_and_version(&self) -> Option<(String, String)> {
        let of_catalog = self.id.as_deref().and_then(known);
        let package = self.package.clone().or_else(|| of_catalog.map(|known| known.package.clone()))?;
        let version = self.version.clone().or_else(|| of_catalog.map(|known| known.version.clone()))?;
        Some((package, version))
    }

    /// The files of an entry : their addresses (with the base path marker for a file the website serves), their
    /// hashes, and what they are.
    #[must_use]
    pub fn files(&self) -> Vec<File> {
        if let Some(url) = &self.url {
            return vec![File {
                address: url.clone(),
                integrity: self.integrity.clone(),
                kind: kind_of(url, self.kind.as_deref()),
            }];
        }
        let Some((package, version)) = self.package_and_version() else { return Vec::new() };
        let of_catalog = self.id.as_deref().and_then(known);
        // The files of the catalog keep their hashes at the version of the catalog only.
        let same_version = of_catalog.is_some_and(|known| known.version == version);
        let listed: Vec<(String, Option<String>, Option<String>)> = if self.files.is_empty() {
            of_catalog
                .map(|known| {
                    known
                        .files
                        .iter()
                        .map(|file| (file.path.clone(), same_version.then(|| file.integrity.clone()), None))
                        .collect()
                })
                .unwrap_or_default()
        } else {
            self.files
                .iter()
                .map(|file| {
                    let (path, integrity, kind) = file.parts();
                    let integrity = integrity.map(str::to_owned).or_else(|| {
                        of_catalog
                            .filter(|_| same_version)
                            .and_then(|known| known.files.iter().find(|known| known.path == path))
                            .map(|known| known.integrity.clone())
                    });
                    (path.to_owned(), integrity, kind.map(str::to_owned))
                })
                .collect()
        };
        let cdn = &KNOWN.cdn;
        listed
            .into_iter()
            .map(|(path, integrity, kind)| {
                let address = if path.starts_with("https://") {
                    path.clone()
                } else if self.self_host {
                    format!("\0B/_lib/{package}@{version}/{}", path.trim_start_matches('/'))
                } else {
                    format!("{cdn}/{package}@{version}/{}", path.trim_start_matches('/'))
                };
                File { kind: kind_of(&path, kind.as_deref()), address, integrity }
            })
            .collect()
    }

    /// What the CSP needs for this entry : the origins of its files and what it says beyond them.
    fn csp(&self) -> CspNeeds {
        let mut needs = self.id.as_deref().and_then(known).map(|known| known.csp.clone()).unwrap_or_default();
        needs.script.extend(self.csp.script.iter().cloned());
        needs.style.extend(self.csp.style.iter().cloned());
        needs.img.extend(self.csp.img.iter().cloned());
        needs.font.extend(self.csp.font.iter().cloned());
        needs.connect.extend(self.csp.connect.iter().cloned());
        needs
    }
}

/// A file a website copies to host a library itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HostedFile {
    /// Its path in the website : `public/_lib/<package>@<version>/<path in the package>`.
    pub path: String,
    /// Where it is taken from : the CDN.
    pub address: String,
    /// Its hash, which the copy has to have.
    pub integrity: Option<String>,
}

/// What a file of a library is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A style sheet.
    Css,
    /// A classic script.
    Js,
    /// A module of JavaScript.
    Module,
}

fn kind_of(path: &str, said: Option<&str>) -> Kind {
    match said.map(str::to_ascii_lowercase).as_deref() {
        Some("css" | "style" | "stylesheet") => return Kind::Css,
        Some("module" | "esm") => return Kind::Module,
        Some("js" | "script") => return Kind::Js,
        _ => {}
    }
    let path = path.split(['?', '#']).next().unwrap_or(path).to_ascii_lowercase();
    if path.ends_with(".css") || path.contains("/css2") || path.contains("/css?") {
        Kind::Css
    } else if path.ends_with(".mjs") || path.ends_with(".module.js") || path.ends_with(".esm.js") {
        Kind::Module
    } else {
        Kind::Js
    }
}

/// A file a page loads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct File {
    /// Its address : on a CDN, or of the website (with the marker of the base path).
    pub address: String,
    /// Its hash.
    pub integrity: Option<String>,
    /// What it is.
    pub kind: Kind,
}

/// What the libraries of a page write into its head, and what its CSP allows for them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    /// The `<link>` and `<script>` elements, the scripts with the marker of the nonce.
    pub head: String,
    /// The sources the CSP of the page adds for them.
    pub csp: Sources,
}

/// Sources of the directives of a CSP.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Sources {
    /// `script-src`.
    pub script: BTreeSet<String>,
    /// `style-src`.
    pub style: BTreeSet<String>,
    /// `img-src`.
    pub img: BTreeSet<String>,
    /// `font-src`.
    pub font: BTreeSet<String>,
    /// `connect-src`.
    pub connect: BTreeSet<String>,
}

/// The tags of the entries a page loads.
#[must_use]
pub fn tags(entries: &[&Entry]) -> Tags {
    let mut tags = Tags::default();
    for entry in entries {
        for file in entry.files() {
            // An address of the website starts with the marker of the base path, which escaping would take away.
            let address = match file.address.strip_prefix("\0B") {
                Some(path) => format!("\0B{}", crate::html::escape(path)),
                None => crate::html::escape(&file.address),
            };
            let integrity = file
                .integrity
                .as_deref()
                .map(|integrity| format!(" integrity=\"{}\" crossorigin=\"anonymous\"", crate::html::escape(integrity)))
                .unwrap_or_default();
            match file.kind {
                Kind::Css => tags.head.push_str(&format!("<link rel=\"stylesheet\" href=\"{address}\"{integrity}>")),
                Kind::Js => {
                    tags.head.push_str(&format!("<script src=\"{address}\"{integrity} defer nonce=\"\0N\"></script>"));
                }
                Kind::Module => {
                    tags.head.push_str(&format!(
                        "<script type=\"module\" src=\"{address}\"{integrity} nonce=\"\0N\"></script>"
                    ));
                }
            }
            if let Some(origin) = origin_of(&file.address) {
                match file.kind {
                    Kind::Css => {
                        tags.csp.style.insert(origin.clone());
                        // A style sheet loads its fonts and images from where it is.
                        tags.csp.font.insert(origin.clone());
                        tags.csp.img.insert(origin);
                    }
                    Kind::Js | Kind::Module => {
                        tags.csp.script.insert(origin.clone());
                        tags.csp.connect.insert(origin);
                    }
                }
            }
        }
        let needs = entry.csp();
        tags.csp.script.extend(needs.script);
        tags.csp.style.extend(needs.style);
        tags.csp.img.extend(needs.img);
        tags.csp.font.extend(needs.font);
        tags.csp.connect.extend(needs.connect);
    }
    tags
}

/// The origin of an address of another host (`https://cdn.jsdelivr.net`), `None` for one of the website.
fn origin_of(address: &str) -> Option<String> {
    let rest = address.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next()?;
    (!host.is_empty()).then(|| format!("https://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_is_read_and_every_file_has_its_hash() {
        let catalog = catalog();
        assert!(catalog.libraries.len() >= 40, "{}", catalog.libraries.len());
        assert_eq!(catalog.cdn, "https://cdn.jsdelivr.net/npm");
        for library in &catalog.libraries {
            assert!(!library.files.is_empty(), "{}", library.id);
            for file in &library.files {
                assert!(
                    file.integrity.starts_with("sha384-") && file.integrity.len() == 71,
                    "{} {}",
                    library.id,
                    file.path
                );
            }
            assert_eq!(catalog.libraries.iter().filter(|other| other.id == library.id).count(), 1, "{}", library.id);
        }
        assert_eq!(known("bootstrap").map(|known| known.version.as_str()), Some("5.3.3"));
    }

    #[test]
    fn a_library_of_the_catalog_loads_its_files_with_their_hashes() {
        let list = List::parse(r#"{ "libraries": [ { "id": "bootstrap" }, { "id": "alpinejs" } ] }"#).expect("a list");
        let entries = list.for_page("/", None);
        let tags = tags(&entries);
        assert!(tags.head.starts_with("<link rel=\"stylesheet\" href=\"https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/css/bootstrap.min.css\" integrity=\"sha384-QWTKZyjpPEjISv5WaRU9OFeRpok6YctnYmDr5pNlyT2bRjXh0JMhjY6hW+ALEwIH\" crossorigin=\"anonymous\">"), "{}", tags.head);
        assert!(tags.head.contains("<script src=\"https://cdn.jsdelivr.net/npm/bootstrap@5.3.3/dist/js/bootstrap.bundle.min.js\" integrity=\"sha384-"), "{}", tags.head);
        assert!(tags.head.contains("defer nonce=\"\0N\"></script>"), "{}", tags.head);
        assert!(tags.csp.script.contains("https://cdn.jsdelivr.net"));
        assert!(tags.csp.script.contains("'unsafe-eval'"), "Alpine asks for it : {:?}", tags.csp.script);
        assert!(tags.csp.font.contains("https://cdn.jsdelivr.net"));
    }

    #[test]
    fn a_library_the_website_hosts_is_copied_from_the_cdn_with_its_hashes() {
        let list = List::parse(r#"{ "libraries": [ { "id": "bootstrap-icons", "selfHost": true }, { "url": "https://fonts.googleapis.com/css2?family=Inter" } ] }"#)
            .expect("a list");
        let copies = list.libraries[0].copies();
        assert_eq!(copies.len(), 1);
        assert_eq!(copies[0].path, "public/_lib/bootstrap-icons@1.11.3/font/bootstrap-icons.min.css");
        assert_eq!(
            copies[0].address,
            "https://cdn.jsdelivr.net/npm/bootstrap-icons@1.11.3/font/bootstrap-icons.min.css"
        );
        assert!(copies[0].integrity.as_deref().is_some_and(|hash| hash.starts_with("sha384-")));
        assert_eq!(
            list.libraries[0].files()[0].address,
            "\0B/_lib/bootstrap-icons@1.11.3/font/bootstrap-icons.min.css"
        );
        assert!(list.libraries[1].copies().is_empty(), "an address is loaded from its place");
    }

    #[test]
    fn another_version_loads_without_the_hashes_of_the_catalog() {
        let list = List::parse(r#"{ "libraries": [ { "id": "bootstrap", "version": "5.3.2" } ] }"#).expect("a list");
        let files = list.libraries[0].files();
        assert_eq!(files[0].address, "https://cdn.jsdelivr.net/npm/bootstrap@5.3.2/dist/css/bootstrap.min.css");
        assert_eq!(files[0].integrity, None);
    }

    #[test]
    fn packages_and_addresses_load_too() {
        let list = List::parse(
            r#"{ "libraries": [
                { "package": "canvas-confetti", "version": "1.9.3", "files": [{ "path": "dist/confetti.browser.js", "integrity": "sha384-abc" }] },
                { "url": "https://fonts.googleapis.com/css2?family=Inter&display=swap" },
                { "package": "three", "version": "0.169.0", "files": [{ "path": "build/three.module.min.js", "type": "module" }] },
                { "id": "htmx", "selfHost": true }
            ] }"#,
        )
        .expect("a list");
        let tags = tags(&list.for_page("/", None));
        assert!(tags.head.contains("<script src=\"https://cdn.jsdelivr.net/npm/canvas-confetti@1.9.3/dist/confetti.browser.js\" integrity=\"sha384-abc\""), "{}", tags.head);
        assert!(
            tags.head.contains(
                "<link rel=\"stylesheet\" href=\"https://fonts.googleapis.com/css2?family=Inter&amp;display=swap\">"
            ),
            "{}",
            tags.head
        );
        assert!(
            tags.head.contains(
                "<script type=\"module\" src=\"https://cdn.jsdelivr.net/npm/three@0.169.0/build/three.module.min.js\""
            ),
            "{}",
            tags.head
        );
        assert!(
            tags.head.contains("<script src=\"\0B/_lib/htmx.org@2.0.3/dist/htmx.min.js\" integrity=\"sha384-"),
            "self hosted : {}",
            tags.head
        );
        assert!(tags.csp.style.contains("https://fonts.googleapis.com"));
        assert!(!tags.csp.script.iter().any(|source| source.contains("_lib")), "{:?}", tags.csp.script);
    }

    #[test]
    fn entries_are_kept_to_their_pages_and_to_the_choice_of_a_page() {
        let list = List::parse(
            r#"{ "libraries": [
                { "id": "bootstrap" },
                { "id": "chartjs", "pages": ["/admin/*", "/reports"] },
                { "id": "jquery", "enabled": false }
            ] }"#,
        )
        .expect("a list");
        let ids = |entries: Vec<&Entry>| entries.into_iter().filter_map(|entry| entry.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(list.for_page("/", None)), vec!["bootstrap"]);
        assert_eq!(ids(list.for_page("/admin/sales", None)), vec!["bootstrap", "chartjs"]);
        assert_eq!(ids(list.for_page("/admin", None)), vec!["bootstrap", "chartjs"]);
        assert_eq!(ids(list.for_page("/reports/", None)), vec!["bootstrap", "chartjs"]);
        assert_eq!(ids(list.for_page("/admin/x", Some(&["chartjs".to_owned()]))), vec!["chartjs"]);
        assert!(list.for_page("/", Some(&[])).is_empty());
    }

    #[test]
    fn what_can_not_be_loaded_is_refused() {
        for (text, said) in [
            (r#"{ "libraries": [ { "id": "nothing-known" } ] }"#, "no library of the catalog"),
            (r#"{ "libraries": [ { "package": "x" } ] }"#, "names no `version`"),
            (r#"{ "libraries": [ {} ] }"#, "an entry names"),
            (r#"{ "libraries": [ { "url": "http://cdn.example/x.js" } ] }"#, "over https"),
            (r#"{ "libraries": [ { "url": "https://x.example/a.js\"><script>" } ] }"#, "no address"),
            (r#"{ "libraries": [ { "package": "x", "version": "1.0.0", "files": ["../../etc"] } ] }"#, "no address"),
            (r#"{ "libraries": [ { "package": "x", "version": "1 || evil" } ] }"#, "no version"),
            (r#"{ "libraries": 5 }"#, "libraries.json :"),
        ] {
            let error = List::parse(text).expect_err(text);
            assert!(error.contains(said), "{text} : {error}");
        }
        assert_eq!(List::parse("").expect("an empty list"), List::default());
    }
}
