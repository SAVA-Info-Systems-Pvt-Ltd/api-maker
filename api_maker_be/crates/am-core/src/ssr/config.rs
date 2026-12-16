//! The settings of a website (`site.config.ts`) and of its pages (`export const config`), read from their code when
//! they are saved (`am_code::ssr::Facts`) : values only, which the server decides with before any code of a page runs.

use serde_json::Value;

use super::rules::Rules;

/// Who may open a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// Everyone.
    Public,
    /// Nobody : what the settings say can not be read. A page whose `access` is wrong is closed until it is right,
    /// never opened by a typo.
    Nobody,
    /// The visitors these rules let in.
    Rules {
        /// A signed-in visitor.
        authenticated: bool,
        /// In one of these groups.
        groups: Vec<String>,
        /// Signed in with one of these providers.
        providers: Vec<String>,
    },
}

/// What [`Access::decide`] says of a visitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// The visitor may.
    Allowed,
    /// The visitor has to sign in (401).
    SignIn,
    /// The visitor may not (403).
    Forbidden,
}

/// What [`Access::decide`] knows of a visitor.
#[derive(Debug, Clone, Copy)]
pub struct Who<'a> {
    /// The visitor signed in.
    pub signed_in: bool,
    /// The groups of its user.
    pub groups: &'a [String],
    /// The provider it signed in with.
    pub provider: &'a str,
}

impl Access {
    /// The access a value of the settings says : `'public'`, `'authenticated'`, or `{ authenticated, groups,
    /// providers }`.
    ///
    /// # Errors
    ///
    /// A value which says none of those.
    pub fn of(value: &Value) -> Result<Self, String> {
        match value {
            Value::String(word) => match word.as_str() {
                "public" => Ok(Self::Public),
                "authenticated" | "users" | "signedIn" => {
                    Ok(Self::Rules { authenticated: true, groups: Vec::new(), providers: Vec::new() })
                }
                other => Err(format!("access : `{other}` is none of 'public', 'authenticated' or an object of rules.")),
            },
            Value::Object(rules) => {
                let list = |key: &str| -> Result<Vec<String>, String> {
                    match rules.get(key) {
                        None | Some(Value::Null) => Ok(Vec::new()),
                        Some(Value::Array(items)) => {
                            Ok(items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                        }
                        Some(Value::String(one)) => Ok(vec![one.clone()]),
                        Some(_) => Err(format!("access.{key} is a list of names.")),
                    }
                };
                let groups = list("groups")?;
                let providers = list("providers")?;
                let authenticated = rules.get("authenticated").and_then(Value::as_bool).unwrap_or(false)
                    || !groups.is_empty()
                    || !providers.is_empty();
                Ok(Self::Rules { authenticated, groups, providers })
            }
            Value::Null => Ok(Self::Public),
            _ => Err("access is 'public', 'authenticated' or an object of rules.".to_owned()),
        }
    }

    /// Whether a visitor may open what this access guards.
    #[must_use]
    pub fn decide(&self, who: Who<'_>) -> Decision {
        let (authenticated, groups, providers) = match self {
            Self::Public => return Decision::Allowed,
            Self::Nobody => return Decision::Forbidden,
            Self::Rules { authenticated, groups, providers } => (authenticated, groups, providers),
        };
        if *authenticated && !who.signed_in {
            return Decision::SignIn;
        }
        if !providers.is_empty() && !providers.iter().any(|provider| provider == who.provider) {
            return if who.signed_in { Decision::Forbidden } else { Decision::SignIn };
        }
        if !groups.is_empty() && !groups.iter().any(|group| who.groups.contains(group)) {
            return if who.signed_in { Decision::Forbidden } else { Decision::SignIn };
        }
        Decision::Allowed
    }
}

/// How long an answer is kept.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cache {
    /// Seconds an answer is kept.
    pub max_age: u32,
    /// Seconds an older answer is still sent while a new one is made.
    pub stale_while_revalidate: u32,
    /// For whom.
    pub scope: Scope,
    /// The names `ctx.revalidate` drops the answers of.
    pub tags: Vec<String>,
    /// The names of the query which make another answer, `None` for all of them.
    pub query: Option<Vec<String>>,
}

/// For whom an answer is kept.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Scope {
    /// Never.
    #[default]
    None,
    /// One answer for every anonymous visitor.
    Public,
    /// One answer per visitor.
    User,
}

impl Cache {
    /// What a value of the settings says.
    ///
    /// # Errors
    ///
    /// What is no setting of the cache.
    pub fn of(value: &Value) -> Result<Self, String> {
        let Value::Object(cache) = value else { return Err("cache is an object : { maxAge, scope }.".to_owned()) };
        let seconds = |key: &str| -> Result<u32, String> {
            match cache.get(key) {
                None | Some(Value::Null) => Ok(0),
                Some(Value::Number(number)) => number
                    .as_f64()
                    .filter(|number| *number >= 0.0 && *number <= 31_536_000.0)
                    .map(|number| {
                        #[expect(
                            clippy::cast_possible_truncation,
                            clippy::cast_sign_loss,
                            reason = "seconds of a year at most"
                        )]
                        let seconds = number as u32;
                        seconds
                    })
                    .ok_or_else(|| format!("cache.{key} is a number of seconds (a year at most).")),
                Some(_) => Err(format!("cache.{key} is a number of seconds.")),
            }
        };
        let max_age = seconds("maxAge")?;
        let scope = match cache.get("scope").and_then(Value::as_str) {
            None => {
                if max_age > 0 {
                    Scope::Public
                } else {
                    Scope::None
                }
            }
            Some("public") => Scope::Public,
            Some("user" | "private") => Scope::User,
            Some("none") => Scope::None,
            Some(other) => return Err(format!("cache.scope : `{other}` is none of 'public', 'user', 'none'.")),
        };
        let names = |key: &str| -> Option<Vec<String>> {
            cache
                .get(key)
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        };
        Ok(Self {
            max_age,
            stale_while_revalidate: seconds("staleWhileRevalidate")?,
            scope,
            tags: names("tags").unwrap_or_default(),
            query: names("query"),
        })
    }
}

/// The settings of a page, of a layout or of an endpoint, as far as they are values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PageConfig {
    /// Who may open it, as far as values say.
    pub access: Option<Access>,
    /// The page has code which decides who may open it (`access.check`).
    pub checks: bool,
    /// How long its answer is kept.
    pub cache: Option<Cache>,
    /// The UI libraries it loads : `Some([])` none, `None` all.
    pub libraries: Option<Vec<String>>,
    /// `false` : an endpoint which takes requests without the CSRF token.
    pub csrf: bool,
    /// Whether it is in the sitemap.
    pub sitemap: Option<bool>,
    /// `false` : not indexed.
    pub index: bool,
}

impl PageConfig {
    /// The settings `export const config` of a file says, and the parts which are code.
    ///
    /// # Errors
    ///
    /// What is no setting of a page.
    pub fn of(config: Option<&Value>, dynamic: &[String]) -> Result<Self, String> {
        let mut page = Self { csrf: true, index: true, ..Self::default() };
        page.checks = dynamic.iter().any(|path| path == "access.check" || path == "access");
        let Some(Value::Object(config)) = config else { return Ok(page) };
        if let Some(access) = config.get("access") {
            page.access = Some(Access::of(access)?);
        }
        if let Some(cache) = config.get("cache").filter(|cache| !cache.is_null()) {
            page.cache = Some(Cache::of(cache)?);
        }
        page.libraries = match config.get("libraries") {
            None | Some(Value::Null | Value::Bool(true)) => None,
            Some(Value::Bool(false)) => Some(Vec::new()),
            Some(Value::Array(names)) => Some(names.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
            Some(_) => return Err("libraries is false or a list of the names of libraries.".to_owned()),
        };
        page.csrf = config.get("csrf").and_then(Value::as_bool).unwrap_or(true);
        page.index = config.get("index").and_then(Value::as_bool).unwrap_or(true);
        page.sitemap = match config.get("sitemap") {
            Some(Value::Bool(flag)) => Some(*flag),
            Some(Value::Object(_)) => Some(true),
            _ => None,
        };
        Ok(page)
    }
}

/// The settings of a website : `site.config.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteConfig {
    /// The title of the website.
    pub title: Option<String>,
    /// What goes around the title of a page (`%s · Shop`).
    pub title_template: Option<String>,
    /// The description of the website.
    pub description: Option<String>,
    /// The language of its pages.
    pub lang: String,
    /// The hosts a reverse proxy serves the website at, at their root.
    pub domains: Vec<String>,
    /// The auth providers the visitors sign in with.
    pub providers: Vec<String>,
    /// Where a visitor goes to sign in.
    pub login_path: Option<String>,
    /// How long a session lasts.
    pub session_days: u32,
    /// Who may open a page which says nothing.
    pub default_access: Access,
    /// What `ctx.db` reaches.
    pub rules: Rules,
    /// The API user the calls of `ctx.api` carry, by its user name.
    pub api_user: Option<String>,
    /// `ctx.sys` is on.
    pub allow_sys: bool,
    /// The hosts `ctx.fetch` may ask.
    pub fetch: Vec<String>,
    /// How long the pages which say nothing are kept.
    pub cache: Option<Cache>,
    /// The CSP : `strict`, `relaxed`, `off`, or a policy.
    pub csp: String,
    /// Who may show the pages in a frame.
    pub frame_ancestors: Vec<String>,
    /// Headers of every answer.
    pub headers: Vec<(String, String)>,
    /// `/sitemap.xml` is made.
    pub sitemap: bool,
    /// What `/robots.txt` says : `allow`, `disallow`, or a text.
    pub robots: String,
    /// No page is indexed.
    pub no_index: bool,
    /// Paths sent elsewhere : from, to, status.
    pub redirects: Vec<(String, String, u16)>,
    /// `never`, `always` or `ignore`.
    pub trailing_slash: String,
    /// The message of the maintenance, and the groups which still see the website.
    pub maintenance: Option<(String, Vec<String>)>,
    /// The memory of an engine of the website.
    pub memory_mb: Option<u32>,
    /// The time the code of a render may run.
    pub cpu_ms: Option<u32>,
    /// The time a render may take in all.
    pub timeout_ms: Option<u32>,
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            title: None,
            title_template: None,
            description: None,
            lang: "en".to_owned(),
            domains: Vec::new(),
            providers: Vec::new(),
            login_path: None,
            session_days: 7,
            default_access: Access::Public,
            rules: Rules::default(),
            api_user: None,
            allow_sys: false,
            fetch: Vec::new(),
            cache: None,
            csp: "strict".to_owned(),
            frame_ancestors: vec!["'self'".to_owned()],
            headers: Vec::new(),
            sitemap: true,
            robots: "allow".to_owned(),
            no_index: false,
            redirects: Vec::new(),
            trailing_slash: "never".to_owned(),
            maintenance: None,
            memory_mb: None,
            cpu_ms: None,
            timeout_ms: None,
        }
    }
}

impl SiteConfig {
    /// The settings `export default defineSite({ ... })` of `site.config.ts` says. What is wrong is told, and the
    /// default of what is wrong is kept : a website runs with the settings it can read.
    #[must_use]
    pub fn of(value: Option<&Value>) -> (Self, Vec<String>) {
        let mut config = Self::default();
        let mut problems = Vec::new();
        let Some(Value::Object(value)) = value else { return (config, problems) };
        let text =
            |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned).filter(|text| !text.is_empty());
        let names = |value: Option<&Value>| -> Vec<String> {
            value
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default()
        };
        config.title = text("title");
        config.title_template = text("titleTemplate");
        if config.title_template.as_ref().is_some_and(|template| !template.contains("%s")) {
            problems.push("titleTemplate has no `%s` : the title of a page goes there.".to_owned());
        }
        config.description = text("description");
        if let Some(lang) = text("lang") {
            config.lang = lang;
        }
        for domain in names(value.get("domains")) {
            let host = domain
                .trim()
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .trim_end_matches('/')
                .to_ascii_lowercase();
            if host.is_empty() || host.contains(['/', ' ', '@']) {
                problems.push(format!("domains : `{domain}` is no host (`shop.example.com`)."));
            } else {
                config.domains.push(host);
            }
        }
        if let Some(Value::Object(auth)) = value.get("auth") {
            config.providers = names(auth.get("providers"));
            if let Some(path) = auth.get("loginPath").and_then(Value::as_str) {
                if path.starts_with('/') && !path.starts_with("//") {
                    config.login_path = Some(path.to_owned());
                } else {
                    problems.push(format!("auth.loginPath : `{path}` is a path of the website (`/login`)."));
                }
            }
            if let Some(days) = auth.get("sessionDays").and_then(Value::as_f64) {
                if (1.0..=365.0).contains(&days) {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "a number of days of a year"
                    )]
                    let days = days as u32;
                    config.session_days = days;
                } else {
                    problems.push("auth.sessionDays is from 1 to 365.".to_owned());
                }
            }
        }
        if let Some(access) = value.get("defaultAccess") {
            match Access::of(access) {
                Ok(access) => config.default_access = access,
                Err(said) => {
                    // Closed until it is right : a typo never opens the pages which say nothing.
                    config.default_access = Access::Nobody;
                    problems.push(format!(
                        "defaultAccess : {said} The pages which say nothing are closed until it is right."
                    ));
                }
            }
        }
        if let Some(data) = value.get("data") {
            match Rules::of(Some(data)) {
                Ok(rules) => config.rules = rules,
                Err(said) => problems.push(said),
            }
            config.api_user = data.get("apiUser").and_then(Value::as_str).map(str::to_owned);
            config.allow_sys = data.get("allowSys").and_then(Value::as_bool).unwrap_or(false);
            config.fetch = names(data.get("fetch"));
        }
        if let Some(cache) = value.get("cache").filter(|cache| !cache.is_null()) {
            match Cache::of(cache) {
                Ok(cache) => config.cache = Some(cache),
                Err(said) => problems.push(said),
            }
        }
        if let Some(Value::Object(security)) = value.get("security") {
            if let Some(csp) = security.get("csp").and_then(Value::as_str) {
                if csp.contains(['\r', '\n']) {
                    problems.push("security.csp is one line.".to_owned());
                } else {
                    config.csp = csp.to_owned();
                }
            }
            let ancestors = names(security.get("frameAncestors"));
            if !ancestors.is_empty() {
                config.frame_ancestors = ancestors;
            }
            if let Some(Value::Object(headers)) = security.get("headers") {
                for (name, value) in headers {
                    match value.as_str() {
                        Some(value) if is_header(name, value) => {
                            config.headers.push((name.to_ascii_lowercase(), value.to_owned()));
                        }
                        _ => problems.push(format!("security.headers : `{name}` is no header this server sends.")),
                    }
                }
            }
        }
        if let Some(Value::Object(seo)) = value.get("seo") {
            config.sitemap = seo.get("sitemap").and_then(Value::as_bool).unwrap_or(true);
            if let Some(robots) = seo.get("robots").and_then(Value::as_str) {
                config.robots = robots.to_owned();
            }
            config.no_index = seo.get("noIndex").and_then(Value::as_bool).unwrap_or(false);
        }
        for (index, redirect) in value.get("redirects").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let from = redirect.get("from").and_then(Value::as_str).unwrap_or_default();
            let to = redirect.get("to").and_then(Value::as_str).unwrap_or_default();
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a status of a redirect")]
            let status = redirect.get("status").and_then(Value::as_f64).map_or(308, |status| status as u16);
            if !from.starts_with('/') || to.is_empty() || ![301, 302, 307, 308].contains(&status) {
                problems.push(format!(
                    "redirects[{index}] : `from` is a path, `to` an address, `status` 301, 302, 307 or 308."
                ));
            } else {
                config.redirects.push((from.to_owned(), to.to_owned(), status));
            }
        }
        if let Some(slash) = text("trailingSlash") {
            if ["never", "always", "ignore"].contains(&slash.as_str()) {
                config.trailing_slash = slash;
            } else {
                problems.push("trailingSlash is 'never', 'always' or 'ignore'.".to_owned());
            }
        }
        config.maintenance = match value.get("maintenance") {
            Some(Value::Bool(true)) => {
                Some(("The website is being worked on. Please come back soon.".to_owned(), Vec::new()))
            }
            Some(Value::Object(maintenance)) => Some((
                maintenance
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("The website is being worked on. Please come back soon.")
                    .to_owned(),
                names(maintenance.get("allowGroups")),
            )),
            _ => None,
        };
        if let Some(Value::Object(limits)) = value.get("limits") {
            let bounded = |key: &str, low: f64, high: f64, problems: &mut Vec<String>| -> Option<u32> {
                let number = limits.get(key)?.as_f64()?;
                if (low..=high).contains(&number) {
                    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "bounded above")]
                    let number = number as u32;
                    Some(number)
                } else {
                    problems.push(format!("limits.{key} is from {low} to {high}."));
                    None
                }
            };
            config.memory_mb = bounded("memoryMb", 8.0, 1024.0, &mut problems);
            config.cpu_ms = bounded("cpuMs", 10.0, 60_000.0, &mut problems);
            config.timeout_ms = bounded("timeoutMs", 100.0, 600_000.0, &mut problems);
        }
        (config, problems)
    }
}

/// Whether a header of the settings is one this server sends as it is : a name of letters, digits and `-`, a value
/// of one line, and none of the headers the server writes itself.
fn is_header(name: &str, value: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !value.contains(['\r', '\n', '\0'])
        && !matches!(
            lower.as_str(),
            "set-cookie" | "content-length" | "transfer-encoding" | "connection" | "content-type" | "location"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn who<'a>(signed_in: bool, groups: &'a [String], provider: &'a str) -> Who<'a> {
        Who { signed_in, groups, provider }
    }

    #[test]
    fn settings_which_can_not_be_read_close_rather_than_open() {
        assert_eq!(Access::Nobody.decide(who(true, &["admin".to_owned()], "p")), Decision::Forbidden);
        let (config, problems) = SiteConfig::of(Some(&json!({ "defaultAccess": "authenticatd" })));
        assert_eq!(config.default_access, Access::Nobody);
        assert!(problems[0].contains("closed"), "{problems:?}");
    }

    #[test]
    fn access_lets_in_whom_it_says() {
        let staff = vec!["staff".to_owned()];
        assert_eq!(Access::of(&json!("public")).expect("public").decide(who(false, &[], "")), Decision::Allowed);
        let users = Access::of(&json!("authenticated")).expect("users");
        assert_eq!(users.decide(who(false, &[], "")), Decision::SignIn);
        assert_eq!(users.decide(who(true, &[], "p")), Decision::Allowed);
        let admins = Access::of(&json!({ "groups": ["admin"] })).expect("groups");
        assert_eq!(admins.decide(who(false, &[], "")), Decision::SignIn);
        assert_eq!(admins.decide(who(true, &staff, "p")), Decision::Forbidden);
        assert_eq!(admins.decide(who(true, &["admin".to_owned()], "p")), Decision::Allowed);
        let google = Access::of(&json!({ "providers": ["google_login"] })).expect("providers");
        assert_eq!(google.decide(who(true, &[], "customers")), Decision::Forbidden);
        assert_eq!(google.decide(who(true, &[], "google_login")), Decision::Allowed);
        assert!(Access::of(&json!("everyone")).is_err());
        assert!(Access::of(&json!(5)).is_err());
    }

    #[test]
    fn the_cache_of_a_page_says_for_whom_and_how_long() {
        let cache = Cache::of(&json!({ "maxAge": 60, "tags": ["products"] })).expect("a cache");
        assert_eq!((cache.max_age, cache.scope, cache.tags), (60, Scope::Public, vec!["products".to_owned()]));
        assert_eq!(Cache::of(&json!({ "maxAge": 10, "scope": "user" })).expect("a cache").scope, Scope::User);
        assert_eq!(Cache::of(&json!({})).expect("nothing").scope, Scope::None);
        assert!(Cache::of(&json!({ "maxAge": -1 })).is_err());
        assert!(Cache::of(&json!({ "scope": "everyone" })).is_err());
    }

    #[test]
    fn a_page_says_what_it_is_with_values() {
        let page = PageConfig::of(
            Some(&json!({ "access": { "groups": ["admin"] }, "cache": { "maxAge": 5 }, "libraries": ["chartjs"], "csrf": false, "index": false })),
            &["access.check".to_owned()],
        )
        .expect("a page");
        assert!(page.checks);
        assert_eq!(page.libraries, Some(vec!["chartjs".to_owned()]));
        assert!(!page.csrf && !page.index);
        assert_eq!(
            PageConfig::of(Some(&json!({ "libraries": false })), &[]).expect("a page").libraries,
            Some(Vec::new())
        );
        let plain = PageConfig::of(None, &[]).expect("a page");
        assert!(plain.csrf && plain.index && plain.access.is_none() && !plain.checks);
    }

    #[test]
    fn the_settings_of_a_website_are_read_with_their_problems() {
        let (config, problems) = SiteConfig::of(Some(&json!({
            "title": "Shop",
            "titleTemplate": "%s · Shop",
            "domains": ["https://Shop.Example.com/", "bad host/x"],
            "auth": { "providers": ["customers"], "loginPath": "/login", "sessionDays": 30 },
            "defaultAccess": "public",
            "data": { "read": ["mongodb/shop/products"], "allowSys": true, "fetch": ["api.stripe.com"] },
            "security": { "csp": "relaxed", "headers": { "X-Robots-Tag": "noarchive", "Set-Cookie": "x" } },
            "redirects": [{ "from": "/old", "to": "/new" }, { "from": "x", "to": "/y" }],
            "trailingSlash": "always",
            "maintenance": { "message": "Back at 5", "allowGroups": ["admin"] },
            "limits": { "memoryMb": 128, "cpuMs": 5 },
        })));
        assert_eq!(config.title.as_deref(), Some("Shop"));
        assert_eq!(config.domains, vec!["shop.example.com".to_owned()]);
        assert_eq!(config.providers, vec!["customers".to_owned()]);
        assert_eq!(config.login_path.as_deref(), Some("/login"));
        assert_eq!(config.session_days, 30);
        assert_eq!(config.rules.read.len(), 1);
        assert!(config.allow_sys);
        assert_eq!(config.csp, "relaxed");
        assert_eq!(config.headers, vec![("x-robots-tag".to_owned(), "noarchive".to_owned())]);
        assert_eq!(config.redirects, vec![("/old".to_owned(), "/new".to_owned(), 308)]);
        assert_eq!(config.trailing_slash, "always");
        assert_eq!(config.maintenance, Some(("Back at 5".to_owned(), vec!["admin".to_owned()])));
        assert_eq!((config.memory_mb, config.cpu_ms), (Some(128), None));
        assert_eq!(problems.len(), 4, "{problems:?}");
        let (defaults, none) = SiteConfig::of(None);
        assert!(none.is_empty());
        assert_eq!(defaults.csp, "strict");
        assert!(defaults.rules.is_empty());
    }
}
