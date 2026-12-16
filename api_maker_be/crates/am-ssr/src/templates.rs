//! The websites a new website starts from, and the files a new page, layout or endpoint starts as : the folder
//! `templates/` of this crate, in the binary (`build.rs`).
//!
//! - `templates/catalog.json` : what the panel shows of each.
//! - `templates/<website>/...` : the files of a website. `__SITE_NAME__`, `__SITE_TITLE__` and `__ACCOUNT_PATH__` in
//!   them are the name and the title of the new website and the path of its account (`/ssr/__ACCOUNT_PATH__/__SITE_NAME__`
//!   is its address), written as the kind of the file writes a text (in a string of code, of JSON...).
//! - `templates/_pages/...` : a file each, what a new file starts as. `__NAME__` in them is the name of the new file
//!   (`ProductCard` for `components/ProductCard.tsx`).

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/templates.rs"));

/// What the panel offers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// The websites, in the order they are shown.
    pub websites: Vec<WebsiteTemplate>,
    /// The files a new file starts as.
    pub pages: Vec<PageTemplate>,
}

/// A website a new website starts from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WebsiteTemplate {
    /// Its folder in `templates/` : what the panel asks for.
    pub id: String,
    /// Its name for people.
    pub title: String,
    /// What it is.
    pub description: String,
    /// `Start`, `Content`, `Commerce`, `App`, `Marketing`.
    pub category: String,
    /// What it shows how to do.
    #[serde(default)]
    pub features: Vec<String>,
    /// The UI libraries it loads.
    #[serde(default)]
    pub libraries: Vec<String>,
    /// What it needs beyond itself (tables, an auth provider), else that it runs as it is.
    #[serde(default)]
    pub needs: String,
    /// The pages worth opening first : the panel offers them, and the tests render each.
    #[serde(default, rename = "try")]
    pub try_paths: Vec<String>,
    /// How many files it has.
    #[serde(default)]
    pub files: usize,
}

/// A file a new file starts as.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageTemplate {
    /// What the panel asks for.
    pub id: String,
    /// Its name for people.
    pub title: String,
    /// What it is.
    pub description: String,
    /// `Page`, `Layout`, `Endpoint`, `Component`, `Code`.
    pub kind: String,
    /// Its file below `templates/_pages/`.
    pub file: String,
    /// Where the panel offers to put it : `pages/new-page.tsx`.
    pub suggested: String,
    /// What it holds.
    #[serde(default)]
    pub content: String,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let text = FILES.iter().find(|(path, _)| *path == "catalog.json").map_or(&[][..], |(_, bytes)| *bytes);
    let mut catalog: Catalog = serde_json::from_slice(text).unwrap_or_default();
    for website in &mut catalog.websites {
        let prefix = format!("{}/", website.id);
        website.files = FILES.iter().filter(|(path, _)| path.starts_with(&prefix)).count();
    }
    for page in &mut catalog.pages {
        let path = format!("_pages/{}", page.file);
        page.content = FILES
            .iter()
            .find(|(file, _)| *file == path)
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
            .unwrap_or_default();
    }
    catalog
});

/// What the panel offers.
#[must_use]
pub fn catalog() -> &'static Catalog {
    &CATALOG
}

/// The files of a new website made from a template, by their paths in the website : `None` for no template of that
/// id.
#[must_use]
pub fn website(id: &str, name: &str, title: &str, account: &str) -> Option<Vec<(String, Vec<u8>)>> {
    if !CATALOG.websites.iter().any(|website| website.id == id) {
        return None;
    }
    let prefix = format!("{id}/");
    Some(
        FILES
            .iter()
            .filter_map(|(path, bytes)| {
                let path = path.strip_prefix(&prefix)?;
                let words = [("__SITE_NAME__", name), ("__SITE_TITLE__", title), ("__ACCOUNT_PATH__", account)];
                Some((path.to_owned(), fill(path, bytes, &words)))
            })
            .collect(),
    )
}

/// What a new file of a template of [`Catalog::pages`] holds, `__NAME__` written as `name`.
#[must_use]
pub fn page(id: &str, name: &str) -> Option<String> {
    let template = CATALOG.pages.iter().find(|page| page.id == id)?;
    let bytes = fill(&template.suggested, template.content.as_bytes(), &[("__NAME__", name)]);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The content of a file with its words written : each as the kind of the file writes a text. A file which is no
/// text is kept as it is.
#[must_use]
pub fn fill(path: &str, bytes: &[u8], words: &[(&str, &str)]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(bytes) else { return bytes.to_vec() };
    if !words.iter().any(|(word, _)| text.contains(word)) {
        return bytes.to_vec();
    }
    let extension = path.rsplit('.').next().unwrap_or_default().to_ascii_lowercase();
    let mut out = text.to_owned();
    for (word, value) in words {
        // A value is one line : a title is no place for a line break.
        let value: String = value.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        let written = match extension.as_str() {
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" | "mts" => in_code(&value),
            "json" | "webmanifest" | "map" => in_json(&value),
            "html" | "htm" | "svg" | "xml" => crate::html::escape(&value),
            _ => value,
        };
        out = out.replace(word, &written);
    }
    out.into_bytes()
}

/// A text written inside a string of code, between any quotes : `'`, `"` or `` ` ``.
fn in_code(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for character in text.chars() {
        match character {
            '\\' | '\'' | '"' | '`' | '$' => {
                out.push('\\');
                out.push(character);
            }
            // `</script>` never ends an element a string of code is written into.
            '<' => out.push_str("\\x3c"),
            other => out.push(other),
        }
    }
    out
}

/// A text written inside a string of JSON.
fn in_json(text: &str) -> String {
    let quoted = serde_json::to_string(text).unwrap_or_default();
    quoted.get(1..quoted.len().saturating_sub(1)).unwrap_or_default().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_lists_websites_and_pages_with_their_files() {
        let catalog = catalog();
        assert!(catalog.websites.iter().any(|website| website.id == "starter"), "{catalog:?}");
        for website in &catalog.websites {
            assert!(website.files > 0, "{} has no files", website.id);
            let files = super::website(&website.id, "demo", "Demo", "acme").unwrap_or_default();
            for needed in ["site.config.ts", "README.md", "libraries.json"] {
                assert!(files.iter().any(|(path, _)| path == needed), "{} has no {needed}", website.id);
            }
        }
        for page in &catalog.pages {
            assert!(!page.content.is_empty(), "{} has no content : {}", page.id, page.file);
            assert!(page.suggested.contains('/') || page.suggested.ends_with(".ts"), "{}", page.suggested);
        }
        assert!(super::website("nothing", "demo", "Demo", "acme").is_none());
    }

    #[test]
    fn the_words_of_a_template_are_written_as_their_file_writes_a_text() {
        let title = "Ann's \"shop\" `${x}` <b>\\";
        let code = fill("site.config.ts", b"title: '__SITE_TITLE__',", &[("__SITE_TITLE__", title)]);
        assert_eq!(String::from_utf8_lossy(&code), r#"title: 'Ann\'s \"shop\" \`\${x}\` \x3cb>\\',"#);
        let json = fill("public/site.webmanifest", br#"{"name":"__SITE_TITLE__"}"#, &[("__SITE_TITLE__", title)]);
        let read: serde_json::Value = serde_json::from_slice(&json).unwrap_or_default();
        assert_eq!(read["name"], title);
        let svg = fill("public/logo.svg", b"<title>__SITE_TITLE__</title>", &[("__SITE_TITLE__", "a<b")]);
        assert_eq!(svg, b"<title>a&lt;b</title>");
        let markdown = fill("README.md", b"# __SITE_TITLE__\n", &[("__SITE_TITLE__", "Line\none")]);
        assert_eq!(markdown, b"# Line one\n");
        let image = [0x89, b'P', b'N', b'G', 0xff, 0xfe];
        assert_eq!(fill("public/x.png", &image, &[("__SITE_TITLE__", "x")]), image.to_vec());
    }
}
