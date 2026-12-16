//! The websites a new website starts from, and the files a new file starts as (`am_ssr::templates`), for the panel.

use serde_json::Value;

/// What the panel offers : the websites (with their files counted) and the files a new file starts as.
#[must_use]
pub fn catalog() -> Value {
    serde_json::to_value(am_ssr::templates::catalog()).unwrap_or(Value::Null)
}

/// The files of a new website made from a template, by their paths : `None` for no template of that id. `account` is
/// the path of the account (`apiPath`) : the address of the website is `/ssr/<account>/<name>`.
#[must_use]
pub fn files_of(template: &str, name: &str, title: &str, account: &str) -> Option<Vec<(String, Vec<u8>)>> {
    am_ssr::templates::website(template, name, title, account)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panel_gets_the_templates_and_their_files() {
        let catalog = catalog();
        let websites = catalog["websites"].as_array().cloned().unwrap_or_default();
        assert!(
            websites.iter().any(|website| website["id"] == "starter" && website["files"].as_u64().unwrap_or(0) > 10)
        );
        assert!(catalog["pages"].as_array().is_some_and(|pages| {
            pages.iter().all(|page| page["content"].as_str().is_some_and(|text| !text.is_empty()))
        }));
        let files = files_of("blank", "my-site", "My site", "acme").unwrap_or_default();
        let config = files
            .iter()
            .find(|(path, _)| path == "site.config.ts")
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
        assert!(
            config.is_some_and(|config| config.contains("title: 'My site'")),
            "the title is written into the settings"
        );
        let readme = files
            .iter()
            .find(|(path, _)| path == "README.md")
            .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned());
        assert!(
            readme.is_some_and(|readme| readme.contains("/ssr/acme/my-site/")),
            "the address of the website is written with the path of its account"
        );
        assert!(files_of("nothing", "x", "x", "acme").is_none());
    }

    #[test]
    fn the_settings_of_every_template_are_read_without_a_problem() {
        for website in &am_ssr::templates::catalog().websites {
            let files = files_of(&website.id, "demo", "Demo", "acme").unwrap_or_default();
            for (path, bytes) in &files {
                if !am_code::ssr::is_code(path) || path.starts_with(am_ssr::routes::PUBLIC) {
                    continue;
                }
                let compiled = am_tsc::ssr::compile(path, &String::from_utf8_lossy(bytes))
                    .unwrap_or_else(|error| panic!("{} : {error}", website.id));
                if path == super::super::build::SITE_CONFIG {
                    let (config, problems) = super::super::config::SiteConfig::of(compiled.facts.default.as_ref());
                    assert!(problems.is_empty(), "{} : {problems:?}", website.id);
                    assert_eq!(config.title.as_deref(), Some("Demo"), "{}", website.id);
                } else if let Err(said) =
                    super::super::config::PageConfig::of(compiled.facts.config.as_ref(), &compiled.facts.dynamic)
                {
                    panic!("{} : {path} : {said}", website.id);
                }
            }
        }
    }
}
