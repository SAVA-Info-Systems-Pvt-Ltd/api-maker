//! The routes of a website, from the paths of its files.
//!
//! - `pages/` holds the routes. A `.tsx` (or `.jsx`) file is a **page** : `pages/index.tsx` is `/`,
//!   `pages/about.tsx` is `/about`, `pages/blog/index.tsx` is `/blog`. A `.ts` (or `.js`) file is an **endpoint**,
//!   which answers with data : `pages/api/items.ts` is `/api/items`, `pages/sitemap.xml.ts` is `/sitemap.xml`.
//! - A part of a name between brackets takes a value : `[id]` one part of the path, `[...rest]` one part or more,
//!   `[[...rest]]` any number of parts (none too). A folder between parentheses (`(shop)`) is no part of the path :
//!   it gathers pages under a layout of their own.
//! - A name which starts with `_` is no route : `_layout.tsx` wraps the pages of its folder and of the folders
//!   below it, `_middleware.ts` runs before them, `_404.tsx` answers a path nothing else answers and `_error.tsx`
//!   a page which failed. A folder which starts with `_` (`_parts/`) holds no routes at all.
//! - `public/` holds files which are sent as they are : `public/logo.png` is `/logo.png`.
//!
//! When two routes take a path, the one whose parts are fixed earliest wins : a fixed part beats `[id]`, which beats
//! `[...rest]`, which beats `[[...rest]]`. Two files of the same route are a problem of the website, told when it is
//! built ([`Routes::problems`]) : the first one in the order of their paths answers.

use std::collections::{BTreeMap, HashMap};

/// The folder of the routes.
pub const PAGES: &str = "pages/";

/// The folder of a file of `pages/`, below `pages/` (`blog/` for `pages/blog/[slug].tsx`, `` for `pages/index.tsx`) :
/// the folder whose layouts the file renders in.
#[must_use]
pub fn folder_of(file: &str) -> &str {
    file.strip_prefix(PAGES).and_then(|inside| inside.rfind('/').map(|at| &inside[..=at])).unwrap_or("")
}
/// The folder of the files which are sent as they are.
pub const PUBLIC: &str = "public/";

/// What a route answers with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A page : HTML, from a component.
    Page,
    /// An endpoint : what its function for the method of the request gives (JSON, text, a file).
    Endpoint,
}

/// A part of the path of a route.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    /// Itself.
    Fixed(String),
    /// `[name]` : one part.
    One(String),
    /// `[...name]` : one part or more.
    Rest(String),
    /// `[[...name]]` : any number of parts.
    Any(String),
}

impl Segment {
    /// How strongly the part holds to a path : the lower, the earlier it is tried.
    fn rank(&self) -> u8 {
        match self {
            Self::Fixed(_) => 0,
            Self::One(_) => 1,
            Self::Rest(_) => 2,
            Self::Any(_) => 3,
        }
    }

    fn of(part: &str) -> Self {
        if let Some(name) = part.strip_prefix("[[...").and_then(|rest| rest.strip_suffix("]]")) {
            return Self::Any(name.to_owned());
        }
        if let Some(name) = part.strip_prefix("[...").and_then(|rest| rest.strip_suffix(']')) {
            return Self::Rest(name.to_owned());
        }
        if let Some(name) = part.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) {
            return Self::One(name.to_owned());
        }
        Self::Fixed(part.to_owned())
    }
}

/// A route : a page or an endpoint, and the path it answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    /// The file (`pages/blog/[slug].tsx`).
    pub file: String,
    /// What it answers with.
    pub kind: Kind,
    /// The path it answers, as people write it : `/blog/[slug]`.
    pub path: String,
    /// The folder of the file, below `pages/` (`blog/`, the groups too) : its layouts are the ones of this folder
    /// and of the folders above it.
    folder: String,
    segments: Vec<Segment>,
}

/// The value a part of the path gave a route.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(untagged)]
pub enum Param {
    /// `[id]` : one part, decoded.
    One(String),
    /// `[...rest]`, `[[...rest]]` : the parts, decoded.
    Many(Vec<String>),
}

/// A route a path is answered by, with what the path gave it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Matched<'a> {
    /// The route.
    pub route: &'a Route,
    /// The values of its parts, by their names, in their order.
    pub params: Vec<(String, Param)>,
    /// Its layouts, the outermost first.
    pub layouts: Vec<String>,
    /// Its middlewares, the outermost first.
    pub middlewares: Vec<String>,
    /// The page which answers when it fails : the `_error.tsx` nearest to it.
    pub error_page: Option<String>,
}

/// A page which answers a path no route answers, with its layouts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFound {
    /// The `_404.tsx` nearest to the path.
    pub page: String,
    /// Its layouts, the outermost first.
    pub layouts: Vec<String>,
    /// The middlewares of its folder, the outermost first.
    pub middlewares: Vec<String>,
}

/// A problem of the files of a website : the route it is about, and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Problem {
    /// The file.
    pub file: String,
    /// What is wrong.
    pub message: String,
}

/// The routes of a website (see the module).
#[derive(Debug, Clone, Default)]
pub struct Routes {
    /// Every route, in the order they are tried.
    routes: Vec<Route>,
    /// The special files by their folder below `pages/` : `_layout`, `_middleware`, `_404`, `_error`.
    layouts: HashMap<String, String>,
    middlewares: HashMap<String, String>,
    not_found: HashMap<String, String>,
    errors: HashMap<String, String>,
    /// The files of `public/` by the path they are sent at (`/logo.png`).
    public: HashMap<String, String>,
    /// What is wrong with the files.
    problems: Vec<Problem>,
}

impl Routes {
    /// The routes of a website whose files have these paths.
    #[must_use]
    pub fn of<'a>(paths: impl IntoIterator<Item = &'a str>) -> Self {
        let mut routes = Self::default();
        let mut paths: Vec<&str> = paths.into_iter().collect();
        paths.sort_unstable();
        let mut taken: BTreeMap<Vec<Segment>, String> = BTreeMap::new();
        for path in paths {
            if let Some(file) = path.strip_prefix(PUBLIC) {
                if !file.is_empty() && !file.ends_with('/') {
                    routes.public.insert(format!("/{file}"), path.to_owned());
                }
                continue;
            }
            let Some(inside) = path.strip_prefix(PAGES) else { continue };
            let (folder, name) = match inside.rfind('/') {
                Some(at) => (&inside[..=at], &inside[at + 1..]),
                None => ("", inside),
            };
            let Some((stem, kind)) = stem_and_kind(name) else { continue };
            if let Some(special) = stem.strip_prefix('_') {
                let table = match (special, kind) {
                    ("layout", Kind::Page) => &mut routes.layouts,
                    ("middleware", _) => &mut routes.middlewares,
                    ("404", Kind::Page) => &mut routes.not_found,
                    ("error", Kind::Page) => &mut routes.errors,
                    _ => continue,
                };
                if let Some(first) = table.get(folder) {
                    routes.problems.push(Problem {
                        file: path.to_owned(),
                        message: format!("{first} is the `_{special}` of this folder already : this one is not used."),
                    });
                } else {
                    table.insert(folder.to_owned(), path.to_owned());
                }
                continue;
            }
            // A folder of its own (`_parts/`) holds no routes.
            if folder.split('/').any(|part| part.starts_with('_')) {
                continue;
            }
            let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
            if stem != "index" {
                parts.push(stem);
            }
            let segments: Vec<Segment> =
                parts.iter().filter(|part| !is_group(part)).map(|part| Segment::of(part)).collect();
            if let Some(problem) = problem_of(&segments) {
                routes.problems.push(Problem { file: path.to_owned(), message: problem });
                continue;
            }
            let shown = path_of(&segments);
            let shape: Vec<Segment> = segments.iter().map(|segment| segment.shape()).collect();
            if let Some(first) = taken.get(&shape) {
                routes.problems.push(Problem {
                    file: path.to_owned(),
                    message: format!("{first} answers `{shown}` already : this file is not used."),
                });
                continue;
            }
            taken.insert(shape, path.to_owned());
            routes.routes.push(Route { file: path.to_owned(), kind, path: shown, folder: folder.to_owned(), segments });
        }
        routes.routes.sort_by(|left, right| {
            let ranks = |route: &Route| route.segments.iter().map(Segment::rank).collect::<Vec<_>>();
            ranks(left).cmp(&ranks(right)).then_with(|| left.file.cmp(&right.file))
        });
        routes
    }

    /// The route of a path (`/blog/hello`, without the base path and without the query), with what it gave the
    /// route. The parts of the path are decoded (`%20`) ; a path which can not be decoded matches nothing.
    #[must_use]
    pub fn find(&self, path: &str) -> Option<Matched<'_>> {
        let parts: Vec<String> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(|part| percent_encoding::percent_decode_str(part).decode_utf8().map(|part| part.into_owned()))
            .collect::<Result<_, _>>()
            .ok()?;
        if parts.iter().any(|part| part == "." || part == "..") {
            return None;
        }
        self.routes.iter().find_map(|route| {
            let params = matched(&route.segments, &parts)?;
            Some(Matched {
                route,
                params,
                layouts: self.chain(&self.layouts, &route.folder),
                middlewares: self.chain(&self.middlewares, &route.folder),
                error_page: self.nearest(&self.errors, &route.folder),
            })
        })
    }

    /// The page which answers a path no route answers : the `_404.tsx` of the deepest folder of `pages/` the path
    /// leads into, else of a folder above it.
    #[must_use]
    pub fn not_found(&self, path: &str) -> Option<NotFound> {
        let mut folder = String::new();
        let mut deepest = String::new();
        for part in path.split('/').filter(|part| !part.is_empty()) {
            folder.push_str(part);
            folder.push('/');
            if self.not_found.contains_key(&folder) || self.layouts.contains_key(&folder) {
                deepest.clone_from(&folder);
            }
        }
        let page = self.nearest(&self.not_found, &deepest)?;
        let folder =
            page.strip_prefix(PAGES).and_then(|inside| inside.rfind('/').map(|at| &inside[..=at])).unwrap_or("");
        Some(NotFound {
            layouts: self.chain(&self.layouts, folder),
            middlewares: self.chain(&self.middlewares, folder),
            page,
        })
    }

    /// The layouts a page of the folder `folder` (below `pages/`) renders in, the outermost first.
    #[must_use]
    pub fn layouts_of(&self, folder: &str) -> Vec<String> {
        self.chain(&self.layouts, folder)
    }

    /// The `_error.tsx` nearest to the root of the website.
    #[must_use]
    pub fn root_error_page(&self) -> Option<String> {
        self.errors.get("").cloned()
    }

    /// The file of `public/` sent at a path (`/logo.png`), when there is one : the path itself, or the
    /// `index.html` of its folder.
    #[must_use]
    pub fn public_file(&self, path: &str) -> Option<&str> {
        if let Some(file) = self.public.get(path) {
            return Some(file);
        }
        let folder = path.trim_end_matches('/');
        self.public.get(&format!("{folder}/index.html")).map(String::as_str)
    }

    /// The routes, in the order they are tried.
    #[must_use]
    pub fn all(&self) -> &[Route] {
        &self.routes
    }

    /// The paths of `public/` the website sends, with their files.
    #[must_use]
    pub fn public_files(&self) -> &HashMap<String, String> {
        &self.public
    }

    /// What is wrong with the files.
    #[must_use]
    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// The special files of a table which a folder and the folders above it have, the outermost first.
    fn chain(&self, table: &HashMap<String, String>, folder: &str) -> Vec<String> {
        let mut found = Vec::new();
        let mut at = String::new();
        if let Some(file) = table.get("") {
            found.push(file.clone());
        }
        for part in folder.split('/').filter(|part| !part.is_empty()) {
            at.push_str(part);
            at.push('/');
            if let Some(file) = table.get(&at) {
                found.push(file.clone());
            }
        }
        found
    }

    /// The special file of a table nearest to a folder : of the folder, else of the nearest folder above it.
    fn nearest(&self, table: &HashMap<String, String>, folder: &str) -> Option<String> {
        self.chain(table, folder).pop()
    }
}

impl Segment {
    /// The part with its name forgotten : two routes of the same shape answer the same paths.
    fn shape(&self) -> Self {
        match self {
            Self::Fixed(text) => Self::Fixed(text.clone()),
            Self::One(_) => Self::One(String::new()),
            Self::Rest(_) => Self::Rest(String::new()),
            Self::Any(_) => Self::Any(String::new()),
        }
    }
}

impl PartialOrd for Segment {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Segment {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        let text = |segment: &Self| match segment {
            Self::Fixed(text) | Self::One(text) | Self::Rest(text) | Self::Any(text) => text.clone(),
        };
        self.rank().cmp(&other.rank()).then_with(|| text(self).cmp(&text(other)))
    }
}

/// The name of a file without its extension, and what it is : a page (`.tsx`, `.jsx`) or an endpoint (`.ts`,
/// `.js`). `None` for any other file (a declaration, a style, a text).
fn stem_and_kind(name: &str) -> Option<(&str, Kind)> {
    if name.ends_with(".d.ts") {
        return None;
    }
    for (extension, kind) in
        [(".tsx", Kind::Page), (".jsx", Kind::Page), (".ts", Kind::Endpoint), (".js", Kind::Endpoint)]
    {
        if let Some(stem) = name.strip_suffix(extension) {
            return (!stem.is_empty()).then_some((stem, kind));
        }
    }
    None
}

/// Whether a folder gathers routes without being a part of their path : `(shop)`.
fn is_group(part: &str) -> bool {
    part.len() > 2 && part.starts_with('(') && part.ends_with(')')
}

/// What is wrong with the parts of a route : a part which takes the rest of the path anywhere but last, or a name
/// given twice.
fn problem_of(segments: &[Segment]) -> Option<String> {
    let mut names: Vec<&str> = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        let name = match segment {
            Segment::Fixed(text) => {
                if text.contains('[') || text.contains(']') {
                    return Some(format!(
                        "`{text}` : a part which takes a value is written `[name]`, `[...name]` or `[[...name]]`."
                    ));
                }
                continue;
            }
            Segment::One(name) => name,
            Segment::Rest(name) | Segment::Any(name) => {
                if index + 1 != segments.len() {
                    return Some(format!("`[...{name}]` takes the rest of the path : it is the last part of a route."));
                }
                name
            }
        };
        if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Some(format!("`{name}` : the name of a part is letters, digits and `_`."));
        }
        if names.contains(&name.as_str()) {
            return Some(format!("`{name}` names two parts of the route."));
        }
        names.push(name);
    }
    None
}

/// The path of a route as people write it : `/blog/[slug]`.
fn path_of(segments: &[Segment]) -> String {
    if segments.is_empty() {
        return "/".to_owned();
    }
    segments
        .iter()
        .map(|segment| match segment {
            Segment::Fixed(text) => format!("/{text}"),
            Segment::One(name) => format!("/[{name}]"),
            Segment::Rest(name) => format!("/[...{name}]"),
            Segment::Any(name) => format!("/[[...{name}]]"),
        })
        .collect()
}

/// What the parts of a path give the parts of a route, when the route takes the path.
fn matched(segments: &[Segment], parts: &[String]) -> Option<Vec<(String, Param)>> {
    let mut params = Vec::new();
    for (index, segment) in segments.iter().enumerate() {
        match segment {
            Segment::Fixed(text) => {
                if parts.get(index) != Some(text) {
                    return None;
                }
            }
            Segment::One(name) => params.push((name.clone(), Param::One(parts.get(index)?.clone()))),
            Segment::Rest(name) => {
                let rest = parts.get(index..).filter(|rest| !rest.is_empty())?;
                params.push((name.clone(), Param::Many(rest.to_vec())));
                return Some(params);
            }
            Segment::Any(name) => {
                params.push((name.clone(), Param::Many(parts.get(index..).unwrap_or_default().to_vec())));
                return Some(params);
            }
        }
    }
    (parts.len() == segments.len()).then_some(params)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn routes() -> Routes {
        Routes::of([
            "pages/index.tsx",
            "pages/about.tsx",
            "pages/_layout.tsx",
            "pages/_404.tsx",
            "pages/_error.tsx",
            "pages/_middleware.ts",
            "pages/blog/index.tsx",
            "pages/blog/[slug].tsx",
            "pages/blog/new.tsx",
            "pages/blog/_layout.tsx",
            "pages/blog/_404.tsx",
            "pages/docs/[...path].tsx",
            "pages/shop/[[...filters]].tsx",
            "pages/(account)/_layout.tsx",
            "pages/(account)/_middleware.ts",
            "pages/(account)/orders/[id].tsx",
            "pages/api/items.ts",
            "pages/api/items/[id].ts",
            "pages/sitemap.xml.ts",
            "pages/_parts/Header.tsx",
            "pages/blog/notes.md",
            "public/logo.png",
            "public/css/site.css",
            "public/docs/index.html",
            "components/Card.tsx",
            "site.config.ts",
        ])
    }

    fn file<'a>(routes: &'a Routes, path: &str) -> Option<&'a str> {
        routes.find(path).map(|found| found.route.file.as_str())
    }

    #[test]
    fn the_files_of_pages_are_the_routes() {
        let routes = routes();
        assert_eq!(file(&routes, "/"), Some("pages/index.tsx"));
        assert_eq!(file(&routes, "/about"), Some("pages/about.tsx"));
        assert_eq!(file(&routes, "/about/"), Some("pages/about.tsx"), "a slash at the end changes nothing");
        assert_eq!(file(&routes, "/blog"), Some("pages/blog/index.tsx"));
        assert_eq!(file(&routes, "/api/items"), Some("pages/api/items.ts"));
        assert_eq!(file(&routes, "/sitemap.xml"), Some("pages/sitemap.xml.ts"));
        assert_eq!(file(&routes, "/nothing"), None);
        assert_eq!(file(&routes, "/_parts/Header"), None, "a folder of its own holds no route");
        assert_eq!(file(&routes, "/components/Card"), None);
    }

    #[test]
    fn a_fixed_part_beats_a_value_which_beats_the_rest() {
        let routes = routes();
        assert_eq!(file(&routes, "/blog/new"), Some("pages/blog/new.tsx"));
        let found = routes.find("/blog/hello%20world").expect("a route");
        assert_eq!(found.route.file, "pages/blog/[slug].tsx");
        assert_eq!(found.params, vec![("slug".to_owned(), Param::One("hello world".to_owned()))]);
        assert_eq!(found.route.path, "/blog/[slug]");
        assert!(routes.find("/blog/a/b").is_none(), "[slug] is one part");
    }

    #[test]
    fn the_rest_of_a_path_is_one_value() {
        let routes = routes();
        let found = routes.find("/docs/guide/install").expect("a route");
        assert_eq!(
            found.params,
            vec![("path".to_owned(), Param::Many(vec!["guide".to_owned(), "install".to_owned()]))]
        );
        assert!(routes.find("/docs").is_none(), "[...path] takes one part at least");
        let found = routes.find("/shop").expect("[[...filters]] takes none too");
        assert_eq!(found.params, vec![("filters".to_owned(), Param::Many(Vec::new()))]);
        assert_eq!(
            routes.find("/shop/red/xl").expect("a route").params[0].1,
            Param::Many(vec!["red".into(), "xl".into()])
        );
    }

    #[test]
    fn groups_are_no_part_of_the_path_but_keep_their_layouts() {
        let routes = routes();
        let found = routes.find("/orders/7").expect("a route");
        assert_eq!(found.route.file, "pages/(account)/orders/[id].tsx");
        assert_eq!(found.layouts, vec!["pages/_layout.tsx".to_owned(), "pages/(account)/_layout.tsx".to_owned()]);
        assert_eq!(
            found.middlewares,
            vec!["pages/_middleware.ts".to_owned(), "pages/(account)/_middleware.ts".to_owned()]
        );
        assert_eq!(found.error_page.as_deref(), Some("pages/_error.tsx"));
    }

    #[test]
    fn layouts_wrap_the_pages_of_their_folder_and_below() {
        let routes = routes();
        assert_eq!(
            routes.find("/blog/x").expect("a route").layouts,
            vec!["pages/_layout.tsx", "pages/blog/_layout.tsx"]
        );
        assert_eq!(routes.find("/about").expect("a route").layouts, vec!["pages/_layout.tsx"]);
    }

    #[test]
    fn the_nearest_404_answers_a_path_nothing_answers() {
        let routes = routes();
        let blog = routes.not_found("/blog/a/b/c").expect("a 404 page");
        assert_eq!(blog.page, "pages/blog/_404.tsx");
        assert_eq!(blog.layouts, vec!["pages/_layout.tsx", "pages/blog/_layout.tsx"]);
        assert_eq!(routes.not_found("/elsewhere").expect("a 404 page").page, "pages/_404.tsx");
        assert!(Routes::of(["pages/index.tsx"]).not_found("/x").is_none());
    }

    #[test]
    fn public_files_are_sent_at_their_paths() {
        let routes = routes();
        assert_eq!(routes.public_file("/logo.png"), Some("public/logo.png"));
        assert_eq!(routes.public_file("/css/site.css"), Some("public/css/site.css"));
        assert_eq!(routes.public_file("/docs/"), Some("public/docs/index.html"));
        assert_eq!(routes.public_file("/docs"), Some("public/docs/index.html"));
        assert_eq!(routes.public_file("/missing.png"), None);
    }

    #[test]
    fn paths_which_leave_the_website_match_nothing() {
        let routes = Routes::of(["pages/[a]/[b].tsx", "pages/[...all].tsx"]);
        assert!(routes.find("/../secret").is_none());
        assert!(routes.find("/a/%2e%2e").is_none());
        assert!(routes.find("/%FF").is_none(), "not UTF-8");
    }

    #[test]
    fn the_problems_of_the_files_are_told() {
        let routes = Routes::of([
            "pages/about.tsx",
            "pages/about/index.tsx",
            "pages/[...a]/x.tsx",
            "pages/[id]/[id].tsx",
            "pages/[bad-name].tsx",
            "pages/_layout.tsx",
            "pages/_layout.jsx",
            "pages/[one].tsx",
            "pages/[two].tsx",
        ]);
        let problems: Vec<(&str, &str)> =
            routes.problems().iter().map(|problem| (problem.file.as_str(), problem.message.as_str())).collect();
        assert!(
            problems.iter().any(|(file, message)| *file == "pages/about/index.tsx"
                && message.contains("pages/about.tsx answers `/about`")),
            "{problems:?}"
        );
        assert!(
            problems.iter().any(|(file, message)| *file == "pages/[...a]/x.tsx" && message.contains("last part")),
            "{problems:?}"
        );
        assert!(
            problems
                .iter()
                .any(|(file, message)| *file == "pages/[id]/[id].tsx" && message.contains("names two parts")),
            "{problems:?}"
        );
        assert!(problems.iter().any(|(file, _)| *file == "pages/[bad-name].tsx"), "{problems:?}");
        assert!(problems.iter().any(|(file, _)| *file == "pages/_layout.tsx"), "{problems:?}");
        assert!(
            problems.iter().any(|(file, message)| *file == "pages/[two].tsx" && message.contains("pages/[one].tsx")),
            "{problems:?}"
        );
        assert_eq!(file(&routes, "/about"), Some("pages/about.tsx"));
    }
}
