//! Code coverage of a test run, on the side of the backend (`TestCoverageUtils`). While a run of an account is
//! on, every code of the account this process runs is marked for its runner (`req.coverage`), and what the
//! runner answers is kept here until the run is over. Then the ranges of V8 are mapped to the TypeScript of the
//! account, and go to the files of its git repository.
//!
//! One session per account at a time.

use std::collections::{BTreeMap, HashMap};

use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};
use parking_lot::Mutex;

use super::map;
use crate::app::{App, collection};
use crate::error::Outcome;

/// The code of the request which ends the coverage session in the runner : never code of an account.
pub const COVERAGE_END_CODE: &str = "module.exports = async () => undefined;";
/// The start of the url of every script compiled while a session is on (`SCoverageUtils.URL_PREFIX`).
const URL_PREFIX: &str = "am-coverage/";

/// One run collecting coverage, for one account.
#[derive(Debug, Clone, Default)]
pub struct Session {
    /// The id of the run.
    pub session_id: String,
    /// What every covered request answered, in order.
    pub raws: Vec<Document>,
    /// What could not be collected, each once, in order.
    pub warnings: Vec<String>,
}

/// The sessions of this process, by account.
#[derive(Debug, Default)]
pub struct Sessions {
    sessions: Mutex<HashMap<String, Session>>,
}

impl Sessions {
    /// Starts the session of a run of an account.
    pub fn start(&self, user: &str, session_id: &str) {
        self.sessions
            .lock()
            .insert(user.to_owned(), Session { session_id: session_id.to_owned(), ..Session::default() });
    }

    /// Ends the session of an account, and gives it.
    pub fn stop(&self, user: &str) -> Option<Session> {
        self.sessions.lock().remove(user)
    }

    /// Whether a run of an account collects coverage right now.
    #[must_use]
    pub fn is_on(&self, user: &str) -> bool {
        self.sessions.lock().contains_key(user)
    }

    /// A request of an account whose run collects coverage carries the session to the runner (`attachToRequest`).
    pub fn attach(&self, user: &str, req: &mut Document) {
        let Some(session_id) = self.sessions.lock().get(user).map(|session| session.session_id.clone()) else { return };
        if !req.get("coverage").is_some_and(is_truthy) {
            req.insert("coverage", doc! { "sessionId": session_id });
        }
    }

    /// What the runner answered goes to the session, and never further (`collectFromResponse`) : the scripts of V8 the
    /// runner of JavaScript ran.
    pub fn collect(&self, user: &str, res: &mut Document) {
        let Some(Bson::Document(raw)) = res.remove("coverage") else { return };
        let mut sessions = self.sessions.lock();
        let Some(session) = sessions.get_mut(user) else { return };
        if let Some(unavailable) = raw.get("unavailable").filter(|reason| is_truthy(reason)).map(to_text) {
            if !session.warnings.contains(&unavailable) {
                session.warnings.push(unavailable);
            }
        } else if raw.get_array("scripts").is_ok_and(|scripts| !scripts.is_empty()) {
            session.raws.push(raw);
        }
    }
}

/// A source of the account a script can be : with what is needed to map it.
#[derive(Debug, Clone)]
struct Source {
    kind: &'static str,
    name: String,
    js: String,
    map: String,
    /// The path in the git repository of the account.
    repo_path: String,
    /// The language it is written in (`codeLanguage`) : `typescript` unless it says another.
    language: String,
}

/// The language of an item, or of a version of it (`codeLanguage`).
fn language_of(document: &Document) -> String {
    document.get_str("codeLanguage").ok().filter(|language| !language.is_empty()).unwrap_or("typescript").to_owned()
}

/// The file `writeVersionsToGit` writes the code of one version to : `<name><extension>` for the one implicit version,
/// else `versions/<version>/<name of the version><extension>`, the extension of the language of the item (`.ts`,
/// `.js`).
fn file_of_version(versions: &[&Document], version: &Document, item_name: &str, extension: &str) -> String {
    let number = version.get("version").map(to_text).unwrap_or_default();
    if versions.len() == 1 && number == "-1" {
        return code_file(item_name, extension);
    }
    let name = if number == "-1" { item_name.to_owned() } else { version.get("name").map(to_text).unwrap_or_default() };
    format!("versions/{number}/{}", code_file(&name, extension))
}

/// The file the code of something of a name is written to in the repository of the account, in its folder : the
/// name as a folder takes it, with the extension of its language (`writeVersionsToGit`, [`crate::git::write::code_path`]).
fn code_file(name: &str, extension: &str) -> String {
    format!("{}{extension}", crate::git::kinds::folder_name(name))
}

/// `hc(text, true)` : the hash of a code, as the url of its script carries it.
fn positive_hash(text: &str) -> String {
    let hash = crate::code::hash_code(text).parse::<i64>().unwrap_or(0);
    hash.abs().to_string()
}

/// The category and the hash a url of a script carries (`parseScriptUrl`).
fn parse_script_url(url: &str) -> Option<(&str, &str)> {
    let rest = url.strip_prefix(URL_PREFIX)?;
    let parts: Vec<&str> = rest.split('/').collect();
    (parts.len() >= 3).then(|| (parts[0], parts[1]))
}

/// The account and the key of a utility class a url of a file of the folder of the runner is
/// (`parseUtilityClassUrl`) : `<tempDir>/<account>/<folderPath><name>.js`.
fn parse_utility_class_url(url: &str, temp_dir: &str) -> Option<(String, String)> {
    if url.is_empty() || temp_dir.is_empty() {
        return None;
    }
    let path = match url.strip_prefix("file://") {
        Some(rest) => percent_decoded(rest)?,
        None => url.to_owned(),
    };
    let rest = path.strip_prefix(temp_dir)?.strip_prefix(['/', '\\'])?;
    let parts: Vec<&str> = rest.split(['/', '\\']).collect();
    if parts.len() < 2 {
        return None;
    }
    let user = parts[0].to_owned();
    let joined = parts[1..].join("/");
    let key = joined.strip_suffix(".js").unwrap_or(&joined).to_owned();
    (!user.is_empty() && !key.is_empty()).then_some((user, key))
}

/// `decodeURIComponent`, `None` for a text it refuses.
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            let hex = std::str::from_utf8(bytes.get(at + 1..at + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The name of a kind of code which is no part of the report, for its warning (`categoryLabel`).
fn category_label(category: &str) -> String {
    match category {
        "INSTANCE_API_HOOKS_JSON" => "instance API hooks".to_owned(),
        "INSTANCE_HOOKS" => "instance hooks".to_owned(),
        "DATABASE_HOOKS" => "database hooks".to_owned(),
        "COLLECTION_HOOKS" => "collection hooks".to_owned(),
        "SYSTEM_API_HOOKS_JSON" => "system API hooks".to_owned(),
        "SCHEDULERS" => "schedulers".to_owned(),
        "EVENTS" => "events".to_owned(),
        "PROCESS_INITIALIZER" => "process initializers".to_owned(),
        "MIGRATION_SCRIPT" => "migration scripts".to_owned(),
        "WEB_SOCKET_EVENT" => "WebSocket events".to_owned(),
        other => other.to_lowercase().replace('_', " "),
    }
}

/// What a file name of git can not hold (`removeCharsFromFileName`).
fn file_name(name: &str) -> String {
    crate::git::kinds::folder_name(&name.replace(['@', '/'], ""))
}

/// The file `writeVersionsToGit` writes the served code to (`versionFileOf`) : `<name><extension>` for an item with
/// its one implicit version, else `versions/<version>/<name of the version><extension>` of the version whose code is
/// served (the active one when none matches, the last one when none is active).
fn version_file_of(versions: Option<&Vec<Bson>>, item_name: &str, served: Option<&str>, extension: &str) -> String {
    let versions: Vec<&Document> =
        versions.map(|versions| versions.iter().filter_map(Bson::as_document).collect()).unwrap_or_default();
    let version_of = |version: &Document| version.get("version").map(to_text).unwrap_or_default();
    if versions.is_empty() || (versions.len() == 1 && version_of(versions[0]) == "-1") {
        return code_file(item_name, extension);
    }
    let empty = Document::new();
    let chosen = versions
        .iter()
        .find(|version| served.is_some() && version.get_str("apiCodeStr").ok() == served)
        .or_else(|| versions.iter().find(|version| version.get("isActive").is_some_and(is_truthy)))
        .or_else(|| versions.last())
        .copied()
        .unwrap_or(&empty);
    let number = version_of(chosen);
    let name = if number == "-1" { item_name.to_owned() } else { chosen.get("name").map(to_text).unwrap_or_default() };
    format!("versions/{number}/{}", code_file(&name, extension))
}

/// Every source of the account a script can be, by kind and by what its url carries : the hash of the
/// JavaScript of a custom API or a test case, the key (`folderPath + name`) of a utility class (`loadSources`).
async fn sources_of(app: &App, user: &Document) -> Outcome<HashMap<String, Source>> {
    use futures_util::TryStreamExt as _;
    let mut sources = HashMap::new();
    let Ok(user_id) = user.get_object_id("_id") else { return Ok(sources) };
    let of_account = |name: &'static str| async move {
        app.meta
            .database()
            .collection::<Document>(name)
            .find(doc! { "user": user_id, "active": true })
            .await
            .map_err(crate::engine::mongo::exception)?
            .try_collect::<Vec<Document>>()
            .await
            .map_err(crate::engine::mongo::exception)
    };
    let text = |document: &Document, name: &str| {
        document.get_str(name).ok().filter(|text| !text.is_empty()).map(str::to_owned)
    };
    for api in of_account(collection::CUSTOM_APIS).await? {
        let name = api.get("name").map(to_text).unwrap_or_default();
        let folder = format!("src/{}/{}", crate::git::kinds::SyncType::CustomApis.folder(), file_name(&name));
        let language = language_of(&api);
        let extension = am_sandbox::Family::extension_of_language(Some(&language));
        // Every version, so a test which runs one of them (`g.sys.test.runCustomApi({ version })`) is known too; the
        // code the API serves last, as it wins when a version has the same code.
        let versions: Vec<&Document> = api
            .get_array("versions")
            .map(|versions| versions.iter().filter_map(Bson::as_document).collect())
            .unwrap_or_default();
        for version in &versions {
            let Some(js) = text(version, "apiCodeStrJS") else { continue };
            let file = file_of_version(&versions, version, &name, extension);
            sources.insert(
                format!("CUSTOM_API:{}", positive_hash(&js)),
                Source {
                    kind: "CUSTOM_API",
                    repo_path: format!("{folder}/{file}"),
                    name: name.clone(),
                    map: text(version, "apiCodeStrMap").unwrap_or_default(),
                    js,
                    language: language.clone(),
                },
            );
        }
        let Some(js) = text(&api, "functionCodeJS") else { continue };
        let file = version_file_of(api.get_array("versions").ok(), &name, api.get_str("functionCode").ok(), extension);
        sources.insert(
            format!("CUSTOM_API:{}", positive_hash(&js)),
            Source {
                kind: "CUSTOM_API",
                repo_path: format!("{folder}/{file}"),
                name,
                map: text(&api, "functionCodeMap").unwrap_or_default(),
                js,
                language,
            },
        );
    }
    for test_case in of_account(collection::TEST_CASES).await? {
        let Some(js) = text(&test_case, "testCaseCodeJS") else { continue };
        let name = test_case.get("name").map(to_text).unwrap_or_default();
        let folder = file_name(&name);
        // The file of a test case is named for the language it is written in.
        let language = language_of(&test_case);
        let file = code_file(&folder, am_sandbox::Family::extension_of_language(Some(&language)));
        sources.insert(
            format!("TEST_CASE:{}", positive_hash(&js)),
            Source {
                kind: "TEST_CASE",
                repo_path: format!("src/{}/{folder}/{file}", crate::git::kinds::SyncType::TestCases.folder()),
                name,
                map: text(&test_case, "testCaseCodeMap").unwrap_or_default(),
                js,
                language,
            },
        );
    }
    for class in of_account(collection::UTILITY_CLASSES).await? {
        // The runner of JavaScript counts the lines of the JavaScript of a class, mapped back to it. A class in a
        // language API Maker does not run ran nowhere.
        let Some(family) = am_sandbox::Family::of_language(crate::code::language_of(&class).as_deref()) else {
            continue;
        };
        let Some(js) = text(&class, "utilityClassCodeJS") else { continue };
        let folder_path = class.get("folderPath").map(to_text).unwrap_or_default();
        let name = class.get("name").map(to_text).unwrap_or_default();
        let folder = file_name(&format!("{} -- {name}", folder_path.replace('/', " - ")));
        let file = version_file_of(
            class.get_array("versions").ok(),
            &name,
            class.get_str("utilityClassCode").ok(),
            family.extension(),
        );
        sources.insert(
            format!("UTILITY_CLASS:{folder_path}{name}"),
            Source {
                kind: "UTILITY_CLASS",
                name: format!("{folder_path}{name}"),
                repo_path: format!("src/{}/{folder}/{file}", crate::git::kinds::SyncType::UtilityClasses.folder()),
                map: text(&class, "utilityClassCodeMap").unwrap_or_default(),
                js,
                language: "typescript".to_owned(),
            },
        );
    }
    Ok(sources)
}

/// What a script is : a source of the account, nothing (`None, false`), or code of the report's kinds the
/// account has no source for (`None, true`) (`sourceOfScript`).
fn source_of<'a>(
    url: &str,
    raw: &Document,
    user: &str,
    sources: &'a HashMap<String, Source>,
    others: &mut Vec<String>,
) -> (Option<&'a Source>, bool) {
    let found = |key: String| match sources.get(&key) {
        Some(source) => (Some(source), false),
        None => (None, true),
    };
    if let Some((category, hash)) = parse_script_url(url) {
        if hash == positive_hash(COVERAGE_END_CODE) {
            return (None, false);
        }
        return match category {
            "CUSTOM_APIS" => found(format!("CUSTOM_API:{hash}")),
            "AM_TEST_CASE" => found(format!("TEST_CASE:{hash}")),
            other => {
                let label = category_label(other);
                if !others.contains(&label) {
                    others.push(label);
                }
                (None, false)
            }
        };
    }
    let temp_dir = raw.get("tempDir").map(to_text).unwrap_or_default();
    match parse_utility_class_url(url, &temp_dir) {
        Some((owner, key)) if owner == user => found(format!("UTILITY_CLASS:{key}")),
        _ => (None, false),
    }
}

/// The report of a session : the lines of the TypeScript which ran, by file of the git repository
/// (`buildReport`).
///
/// # Errors
///
/// When MongoDB fails.
pub async fn report(app: &App, user: &Document, session: &Session) -> Outcome<Document> {
    let mut warnings = session.warnings.clone();
    if session.raws.is_empty() {
        if warnings.is_empty() {
            warnings.push("Nothing ran in a sandbox during this run, so there is no coverage.".to_owned());
        }
        return Ok(report_of(Vec::new(), warnings));
    }
    let user_id = user.get("_id").map(to_text).unwrap_or_default();
    let sources = sources_of(app, user).await?;
    let mut others: Vec<String> = Vec::new();
    let mut unknown = 0;
    let mut files: BTreeMap<String, ReportFile> = BTreeMap::new();
    for raw in &session.raws {
        let body_offset = raw.get("bodyOffset").and_then(am_value::js::value::as_number).unwrap_or(-1.0);
        for script in
            raw.get_array("scripts").map(Vec::as_slice).unwrap_or_default().iter().filter_map(Bson::as_document)
        {
            let url = script.get("url").map(to_text).unwrap_or_default();
            let (source, is_unknown) = source_of(&url, raw, &user_id, &sources, &mut others);
            let Some(source) = source else {
                if is_unknown {
                    unknown += 1;
                }
                continue;
            };
            #[expect(clippy::cast_possible_truncation, reason = "an offset")]
            let offset = if url.starts_with(URL_PREFIX) { body_offset as i64 } else { 0 };
            if offset < 0 {
                continue; // the runner could not measure its wrapper.
            }
            let entry = files.entry(source.repo_path.clone()).or_insert_with(|| ReportFile::of(source));
            let ranges = map::ranges_of(script.get_array("functions").map(Vec::as_slice).unwrap_or_default());
            let js_counts = map::js_line_counts(&source.js, &ranges, offset);
            match map::ts_line_counts(&source.map, &js_counts) {
                Ok(ts_counts) => map::merge(&mut entry.lines, &ts_counts),
                Err(error) => {
                    let message = format!("Unable to map the coverage of '{}' : {error}", source.repo_path);
                    if !warnings.contains(&message) {
                        warnings.push(message);
                    }
                }
            }
        }
    }
    let list: Vec<Document> = files
        .into_iter()
        .filter(|(_, file)| !file.lines.is_empty())
        .map(|(path, file)| {
            let totals = map::totals_of(&file.lines);
            let lines: Document = file.lines.into_iter().map(|(line, count)| (line.to_string(), Bson::Int64(count))).collect();
            doc! { "path": path, "kind": file.kind, "name": file.name, "language": file.language, "lines": lines, "totals": totals }
        })
        .collect();
    if !others.is_empty() {
        others.sort();
        warnings.push(format!(
            "Code of other kinds ran during the tests and is not part of the report : {}.",
            others.join(", ")
        ));
    }
    if unknown > 0 {
        warnings.push(format!(
            "{unknown} script{} which ran could not be matched to a custom API, a utility class or a test case of the account (a version which is not the one saved, or an item deleted meanwhile).",
            if unknown == 1 { "" } else { "s" }
        ));
    }
    Ok(report_of(list, warnings))
}

/// A file of the report while it is put together : what it is, and the times each of its lines ran.
struct ReportFile {
    kind: &'static str,
    name: String,
    language: String,
    lines: BTreeMap<usize, i64>,
}

impl ReportFile {
    fn of(source: &Source) -> Self {
        Self { kind: source.kind, name: source.name.clone(), language: source.language.clone(), lines: BTreeMap::new() }
    }
}

fn report_of(files: Vec<Document>, warnings: Vec<String>) -> Document {
    let totals = map::sum_totals(&files);
    doc! { "files": files, "totals": totals, "warnings": warnings }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_of_scripts_name_their_code() {
        assert_eq!(
            parse_script_url("am-coverage/CUSTOM_APIS/123/custom-api/Hello%20World.ts"),
            Some(("CUSTOM_APIS", "123"))
        );
        assert_eq!(parse_script_url("am-coverage/CUSTOM_APIS/123"), None);
        assert_eq!(parse_script_url("/x/y.js"), None);
        assert_eq!(
            parse_utility_class_url("/tmp/am/temp/6ac3/helpers/Money.js", "/tmp/am/temp"),
            Some(("6ac3".to_owned(), "helpers/Money".to_owned()))
        );
        assert_eq!(
            parse_utility_class_url("file:///tmp/am/temp/6ac3/My%20Class.js", "/tmp/am/temp"),
            Some(("6ac3".to_owned(), "My Class".to_owned()))
        );
        assert_eq!(parse_utility_class_url("/elsewhere/6ac3/a.js", "/tmp/am/temp"), None);
    }

    #[test]
    fn the_hash_of_a_url_is_positive() {
        let hash = crate::code::hash_code(COVERAGE_END_CODE);
        assert_eq!(positive_hash(COVERAGE_END_CODE), hash.trim_start_matches('-'));
    }

    #[test]
    fn the_file_of_the_served_version() {
        let versions = vec![
            Bson::Document(doc! { "version": "-1", "name": "Original", "apiCodeStr": "a" }),
            Bson::Document(doc! { "version": "2", "name": "Faster", "apiCodeStr": "b", "isActive": true }),
        ];
        assert_eq!(version_file_of(None, "Orders", Some("a"), ".ts"), "Orders.ts");
        assert_eq!(version_file_of(Some(&versions[..1].to_vec()), "Orders", Some("a"), ".ts"), "Orders.ts");
        assert_eq!(version_file_of(Some(&versions), "Orders", Some("a"), ".ts"), "versions/-1/Orders.ts");
        assert_eq!(version_file_of(Some(&versions), "Orders", Some("b"), ".ts"), "versions/2/Faster.ts");
        assert_eq!(
            version_file_of(Some(&versions), "Orders", Some("other"), ".ts"),
            "versions/2/Faster.ts",
            "the active one"
        );
        assert_eq!(version_file_of(None, "Orders", Some("a"), ".ts"), "Orders.ts");
        assert_eq!(file_name("a@b/c"), "abc");
        // The names of the repository : as a folder takes them.
        assert_eq!(file_name("Orders are listed"), "Orders_are_listed");
        assert_eq!(version_file_of(Some(&versions), "My orders", Some("a"), ".ts"), "versions/-1/My_orders.ts");
    }

    #[test]
    fn a_session_keeps_what_the_runner_answered() {
        let sessions = Sessions::default();
        let mut req = Document::new();
        sessions.attach("u1", &mut req);
        assert!(req.is_empty(), "no session, no mark");
        sessions.start("u1", "run-1");
        sessions.attach("u1", &mut req);
        assert_eq!(
            req.get_document("coverage").ok().and_then(|coverage| coverage.get_str("sessionId").ok()),
            Some("run-1")
        );
        let mut res = doc! { "output": 1, "coverage": { "bodyOffset": 60, "tempDir": "/t", "scripts": [{ "url": "am-coverage/X/1/a" }] } };
        sessions.collect("u1", &mut res);
        assert!(!res.contains_key("coverage"), "never further than the session");
        let mut unavailable = doc! { "coverage": { "unavailable": "no V8" } };
        sessions.collect("u1", &mut unavailable);
        sessions.collect("u1", &mut doc! { "coverage": { "unavailable": "no V8" } });
        let session = sessions.stop("u1").expect("the session");
        assert_eq!(session.raws.len(), 1);
        assert_eq!(session.warnings, vec!["no V8".to_owned()]);
    }

    #[test]
    fn the_file_of_each_version() {
        let only = doc! { "version": "-1", "name": "Orders" };
        assert_eq!(file_of_version(&[&only], &only, "Orders", ".ts"), "Orders.ts");
        let original = doc! { "version": "-1", "name": "Original" };
        let faster = doc! { "version": "2", "name": "Faster" };
        let both = [&original, &faster];
        assert_eq!(file_of_version(&both, &original, "Orders", ".ts"), "versions/-1/Orders.ts");
        assert_eq!(file_of_version(&both, &faster, "Orders", ".ts"), "versions/2/Faster.ts");
        // Code of another extension is in files of that extension.
        assert_eq!(file_of_version(&[&only], &only, "Orders", ".js"), "Orders.js");
        assert_eq!(file_of_version(&both, &faster, "Orders", ".js"), "versions/2/Faster.js");
        assert_eq!(language_of(&doc! { "codeLanguage": "javascript" }), "javascript");
        assert_eq!(language_of(&doc! { "codeLanguage": "" }), "typescript");
        assert_eq!(language_of(&doc! {}), "typescript");
    }

    /// A source map which says that each line of a code is the same line of its source.
    fn same_lines(code: &str) -> String {
        let lines = code.lines().count().max(1);
        let mappings: String = std::iter::once("AAAA").chain(std::iter::repeat_n(";AACA", lines - 1)).collect();
        format!(r#"{{"version":3,"sources":["x.ts"],"names":[],"mappings":"{mappings}"}}"#)
    }

    /// A script as the runner of JavaScript says it ran : its url, and a range of V8 (`[start, end, count]`) around the
    /// text of each line counted.
    fn script(url: &str, code: &str, counted: &[(usize, i64)]) -> Bson {
        let mut starts = vec![0_usize];
        starts.extend(code.match_indices('\n').map(|(at, _)| at + 1));
        let offset = |at: usize| i64::try_from(at).unwrap_or_default();
        let ranges: Vec<Bson> = counted
            .iter()
            .map(|&(line, count)| {
                let end = starts.get(line).map_or(code.len(), |next| next - 1);
                bson::bson!([offset(starts[line - 1]), offset(end), count])
            })
            .collect();
        bson::bson!({ "url": url, "functions": [{ "ranges": ranges }] })
    }

    /// The report of a run puts the lines the runner of JavaScript counted in the files of the repository of the
    /// account : the custom APIs and the test cases by the hash of their code, the utility classes by their folder and
    /// their name, through the source map of each. Needs `AM_TEST_MONGODB`.
    #[tokio::test]
    async fn the_report_puts_what_the_runner_counted_in_the_files_of_the_repository() {
        let Some((app, _root)) = crate::testing::app_on_store_with("coverage_report", &[]).await else { return };
        let user_id = bson::oid::ObjectId::new();
        let user = doc! { "_id": user_id };
        let database = app.meta.database();
        let api = "const main = async (g) => {\n    const total = g.req.body.total;\n    if (total > 100) {\n        return 1;\n    }\n    return 0;\n};\nmodule.exports = main;\n";
        let test = "const main = async (g) => {\n    return true;\n};\nmodule.exports = main;\n";
        let tax = "export const add = (amount: number) => {\n    if (amount > 1000) {\n        return 0;\n    }\n    return amount;\n};\n";
        let round = "export const cents = (value: number) => {\n    const cents = Math.round(value * 100);\n    return cents / 100;\n};\n";
        let ts_class = "export const x = 1;\n";
        database
            .collection::<Document>(collection::CUSTOM_APIS)
            .insert_one(doc! { "user": user_id, "active": true, "name": "Shipping cost", "codeLanguage": "typescript", "functionCode": api, "functionCodeJS": api, "functionCodeMap": same_lines(api) })
            .await
            .expect("a custom API");
        database
            .collection::<Document>(collection::TEST_CASES)
            .insert_one(doc! { "user": user_id, "active": true, "name": "Cost tests", "codeLanguage": "typescript", "testCaseCode": test, "testCaseCodeJS": test, "testCaseCodeMap": same_lines(test) })
            .await
            .expect("a test case");
        database
            .collection::<Document>(collection::UTILITY_CLASSES)
            .insert_many([
                doc! { "user": user_id, "active": true, "name": "Tax", "folderPath": "utils/", "codeLanguage": "typescript", "utilityClassCode": tax, "utilityClassCodeJS": tax, "utilityClassCodeMap": same_lines(tax) },
                doc! { "user": user_id, "active": true, "name": "Round", "folderPath": "money/", "codeLanguage": "javascript", "utilityClassCode": round, "utilityClassCodeJS": round, "utilityClassCodeMap": same_lines(round) },
                // A class nothing counted has no file in the report.
                doc! { "user": user_id, "active": true, "name": "Shared", "folderPath": "", "utilityClassCode": ts_class, "utilityClassCodeJS": ts_class, "utilityClassCodeMap": same_lines(ts_class) },
                // Another account has its own classes.
                doc! { "user": bson::oid::ObjectId::new(), "active": true, "name": "Other", "folderPath": "utils/", "codeLanguage": "typescript", "utilityClassCode": tax, "utilityClassCodeJS": tax, "utilityClassCodeMap": same_lines(tax) },
            ])
            .await
            .expect("utility classes");
        let sessions = Sessions::default();
        let user_key = user_id.to_hex();
        sessions.start(&user_key, "run-1");
        let temp = "/tmp/am/temp";
        let of_code = |category: &str, code: &str| format!("{URL_PREFIX}{category}/{}/x.ts", positive_hash(code));
        let of_class = |key: &str| format!("{temp}/{user_key}/{key}.js");
        let ran = |scripts: Vec<Bson>| doc! { "coverage": { "bodyOffset": 0, "tempDir": temp, "scripts": scripts } };
        // The test case, then the custom API it runs (a request of its own), twice : the counts add up.
        sessions.collect(&user_key, &mut ran(vec![script(&of_code("AM_TEST_CASE", test), test, &[(1, 1), (2, 1)])]));
        let hook = "const main = async (g) => {};\nmodule.exports = main;\n";
        for _ in 0..2 {
            sessions.collect(
                &user_key,
                &mut ran(vec![
                    script(&of_code("INSTANCE_HOOKS", hook), hook, &[(1, 0)]),
                    script(&of_code("CUSTOM_APIS", api), api, &[(1, 1), (3, 1), (4, 1), (5, 0), (6, 1)]),
                    script(&of_class("utils/Tax"), tax, &[(1, 1), (2, 1), (3, 0), (4, 1)]),
                    script(&of_class("money/Round"), round, &[(4, 2)]),
                    script(&of_class("utils/Gone"), tax, &[(1, 1)]),
                    script(&of_class("utils/Other"), tax, &[(1, 1)]),
                ]),
            );
        }
        let session = sessions.stop(&user_key).expect("the session");
        let report = report(&app, &user, &session).await.expect("the report");
        let files: Vec<&Document> =
            report.get_array("files").expect("the files").iter().filter_map(Bson::as_document).collect();
        let paths: Vec<&str> = files.iter().filter_map(|file| file.get_str("path").ok()).collect();
        assert_eq!(
            paths,
            [
                "src/custom_apis/Shipping_cost/Shipping_cost.ts",
                "src/test_cases/Cost_tests/Cost_tests.ts",
                "src/utility_classes/money---Round/Round.ts",
                "src/utility_classes/utils---Tax/Tax.ts",
            ],
            "{report}"
        );
        let file = |path: &str| *files.iter().find(|file| file.get_str("path").ok() == Some(path)).expect("the file");
        let api_file = file("src/custom_apis/Shipping_cost/Shipping_cost.ts");
        assert_eq!(api_file.get_str("kind").ok(), Some("CUSTOM_API"));
        assert_eq!(api_file.get_str("language").ok(), Some("typescript"));
        assert_eq!(
            api_file.get_document("lines").ok(),
            Some(&doc! { "1": 2_i64, "3": 2_i64, "4": 2_i64, "5": 0_i64, "6": 2_i64 })
        );
        assert_eq!(api_file.get_document("totals").ok().and_then(|totals| totals.get_i64("covered").ok()), Some(4));
        let tax_file = file("src/utility_classes/utils---Tax/Tax.ts");
        assert_eq!(
            (tax_file.get_str("kind").ok(), tax_file.get_str("name").ok(), tax_file.get_str("language").ok()),
            (Some("UTILITY_CLASS"), Some("utils/Tax"), Some("typescript"))
        );
        assert_eq!(tax_file.get_document("lines").ok(), Some(&doc! { "1": 2_i64, "2": 2_i64, "3": 0_i64, "4": 2_i64 }));
        let totals = tax_file.get_document("totals").expect("its totals");
        assert_eq!((totals.get_i64("lines").ok(), totals.get_i64("covered").ok()), (Some(4), Some(3)));
        assert_eq!(
            totals.get("percent").and_then(am_value::js::value::as_number),
            Some(75.0),
            "a whole number is written as one"
        );
        let round_file = file("src/utility_classes/money---Round/Round.ts");
        assert_eq!(round_file.get_str("language").ok(), Some("typescript"));
        assert_eq!(round_file.get_document("lines").ok(), Some(&doc! { "4": 4_i64 }));
        let all = report.get_document("totals").expect("the totals");
        assert_eq!((all.get_i64("lines").ok(), all.get_i64("covered").ok()), (Some(12), Some(10)));
        let warnings: Vec<&str> =
            report.get_array("warnings").expect("the warnings").iter().filter_map(Bson::as_str).collect();
        assert_eq!(
            warnings,
            [
                "Code of other kinds ran during the tests and is not part of the report : instance hooks.",
                "4 scripts which ran could not be matched to a custom API, a utility class or a test case of the account (a version which is not the one saved, or an item deleted meanwhile).",
            ],
            "a class which is gone, and one of another account, twice each"
        );
    }
}
