//! What a pre-hook does with the request (`SecurityHookAnalyzer`).
//!
//! The report needs to know whether a hook limits a request to the rows of the person behind it : read a person
//! identity off `g.req.auth`, write it into the filter of the request (`g.req.query.find` for the row driven APIs,
//! `g.req.body.find` for the query driven ones, the body itself for count) and stamp it on the rows a write
//! carries ([`Analysis`]). A hook written in TypeScript is read by the program `am_tools`, with the tree of swc
//! (`am_parse::hooks`) : the server reads no TypeScript.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use bson::{Document, doc};
use parking_lot::Mutex;

pub use am_code::hooks::{Analysis, IDENTITIES, NEGATIONS, UNSCOPABLE_IDS};

/// How many analyses are kept : an account rarely has more hooks, and the oldest goes first.
const CACHE_LIMIT: usize = 500;

/// An analysis as the report keeps it in its documents, and back.
pub trait Stored {
    /// An analysis as the report keeps it.
    fn of(stored: &Document) -> Self;
    /// As the report has it.
    fn to_document(&self) -> Document;
}

impl Stored for Analysis {
    /// An analysis as the report keeps it.
    fn of(stored: &Document) -> Self {
        let flag = |name: &str| stored.get_bool(name).unwrap_or(false);
        let texts = |name: &str| -> Vec<String> {
            stored
                .get_array(name)
                .map(|items| items.iter().filter_map(|item| item.as_str().map(str::to_owned)).collect())
                .unwrap_or_default()
        };
        // One of the styles there are, a text which is none of them none (`OR` and `NOT` let the rows of others through).
        let stored_style = stored.get_str("mergeStyle").unwrap_or_default();
        let merge_style =
            am_code::hooks::MERGE_STYLES.into_iter().find(|style| *style == stored_style).unwrap_or("NONE");
        Self {
            identities: texts("identities"),
            scopes_query_find: flag("scopesQueryFind"),
            scopes_body_find: flag("scopesBodyFind"),
            scopes_count_body: flag("scopesCountBody"),
            stamps_body: flag("stampsBody"),
            stamps_update_data: flag("stampsUpdateData"),
            has_throw_or_forbidden: flag("hasThrowOrForbidden"),
            denies_unscopable: flag("deniesUnscopable"),
            guards_internal_calls: flag("guardsInternalCalls"),
            uses_params_collection: flag("usesParamsCollection"),
            uses_api_id: flag("usesApiId"),
            merge_style,
            string_literals: texts("stringLiterals"),
            api_ids_mentioned: texts("apiIdsMentioned"),
            picked_apis: texts("pickedApis"),
            parse_error: stored.get_str("parseError").ok().map(str::to_owned),
        }
    }

    /// As the report has it.
    fn to_document(&self) -> Document {
        let mut out = doc! {
            "identities": self.identities.clone(),
            "scopesQueryFind": self.scopes_query_find,
            "scopesBodyFind": self.scopes_body_find,
            "scopesCountBody": self.scopes_count_body,
            "stampsBody": self.stamps_body,
            "stampsUpdateData": self.stamps_update_data,
            "hasThrowOrForbidden": self.has_throw_or_forbidden,
            "deniesUnscopable": self.denies_unscopable,
            "guardsInternalCalls": self.guards_internal_calls,
            "usesParamsCollection": self.uses_params_collection,
            "usesApiId": self.uses_api_id,
            "mergeStyle": self.merge_style,
            "stringLiterals": self.string_literals.clone(),
            "apiIdsMentioned": self.api_ids_mentioned.clone(),
        };
        // Only a hook which picks its APIs says which : the analyses kept before say nothing of it.
        if !self.picked_apis.is_empty() {
            out.insert("pickedApis", self.picked_apis.clone());
        }
        if let Some(error) = &self.parse_error {
            out.insert("parseError", error.clone());
        }
        out
    }
}

/// The analyses kept, by their source : the automatic scans read every hook of the account again and again, and
/// reading is the only heavy step of a scan.
/// The analyses by their source, and the sources from the oldest.
type Kept = (HashMap<String, Analysis>, VecDeque<String>);

static CACHE: LazyLock<Mutex<Kept>> = LazyLock::new(|| Mutex::new((HashMap::new(), VecDeque::new())));

/// What a hook written in TypeScript does (`analyze`), as the program `am_tools` reads it. A program which can not
/// answer gives an analysis which says so (`parseError`) and is not kept : the next scan asks again.
pub async fn analyze(code: &str) -> Analysis {
    let source = code.trim();
    if source.is_empty() {
        return Analysis::default();
    }
    if let Some(found) = kept(source) {
        return found;
    }
    match crate::tools::tools().analyze_hook(source).await {
        Ok(analysis) => keep(source.to_owned(), analysis),
        Err(unavailable) => Analysis {
            parse_error: Some(format!("the program am_tools could not read it ({unavailable})")),
            ..Analysis::default()
        },
    }
}

/// What a hook written in a language does (its `codeLanguage`, TypeScript when none is named) : TypeScript through
/// the tree of its compiler. A language API Maker does not run is read as code which does nothing.
pub async fn analyze_in(code: &str, language: Option<&str>) -> Analysis {
    match am_sandbox::Family::of_language(language) {
        Some(am_sandbox::Family::JavaScript) => analyze(code).await,
        None => Analysis::default(),
    }
}

/// [`analyze`], read here by the parser the program reads with : the tests which analyse without a runtime.
#[cfg(test)]
pub fn analyze_now(code: &str) -> Analysis {
    am_parse::hooks::analyze(code)
}

/// [`analyze_in`], read here : the tests which analyse without a runtime.
#[cfg(test)]
pub fn analyze_in_now(code: &str, language: Option<&str>) -> Analysis {
    match am_sandbox::Family::of_language(language) {
        Some(am_sandbox::Family::JavaScript) => analyze_now(code),
        None => Analysis::default(),
    }
}

/// The analysis kept under a key.
fn kept(key: &str) -> Option<Analysis> {
    CACHE.lock().0.get(key).cloned()
}

/// Keeps an analysis under a key, and gives it back.
fn keep(key: String, analysis: Analysis) -> Analysis {
    let mut cache = CACHE.lock();
    if !cache.0.contains_key(&key) {
        if cache.0.len() >= CACHE_LIMIT
            && let Some(oldest) = cache.1.pop_front()
        {
            cache.0.remove(&oldest);
        }
        cache.0.insert(key.clone(), analysis.clone());
        cache.1.push_back(key);
    }
    analysis
}

/// How many analyses are kept (`cacheSize`).
#[must_use]
pub fn cache_size() -> usize {
    CACHE.lock().0.len()
}

/// Forgets the analyses (`clearCache`).
pub fn clear_cache() {
    let mut cache = CACHE.lock();
    cache.0.clear();
    cache.1.clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hook written in TypeScript is read by the program, and its analysis kept : what the parser finds there.
    #[tokio::test]
    async fn a_hook_of_typescript_is_read_by_the_program() {
        let code = "const me = g.req.auth.authAMDB._id;\ng.req.query.find = { ...g.req.query.find, user_id: me };\ng.req.body.find = { $and: [g.req.body.find || {}, { user_id: me }] };";
        let analysis = analyze(code).await;
        assert_eq!(analysis, am_parse::hooks::analyze(code));
        assert_eq!(analysis.verdict(), "SCOPES");
        assert_eq!(kept(code), Some(analysis.clone()), "kept for the next scan");
        assert_eq!(analyze_in(code, Some("typescript")).await, analysis);
        assert_eq!(analyze_in(code, None).await, analysis, "TypeScript when no language is named");
        assert_eq!(analyze("   ").await, Analysis::default());
        // As the report keeps it, and back.
        assert_eq!(Analysis::of(&analysis.to_document()), analysis);
        let broken = analyze("const a = ;").await;
        assert!(broken.parse_error.is_some());
        assert_eq!(Analysis::of(&broken.to_document()), broken);
    }

    /// Every style of merge comes back as it was kept : a filter which lets the rows of others through is not read
    /// back as a filter which scopes.
    #[test]
    fn every_style_of_merge_is_kept() {
        for style in am_code::hooks::MERGE_STYLES {
            let analysis = Analysis {
                identities: vec!["authAMDB".to_owned()],
                scopes_query_find: true,
                scopes_body_find: true,
                merge_style: style,
                ..Analysis::default()
            };
            assert_eq!(Analysis::of(&analysis.to_document()), analysis, "{style}");
        }
        let picked = Analysis { picked_apis: vec!["SCHEMA_GET_ALL".to_owned()], ..Analysis::default() };
        assert_eq!(Analysis::of(&picked.to_document()), picked, "the APIs a hook picks are kept");
        assert!(!Analysis::default().to_document().contains_key("pickedApis"));
        assert_eq!(Analysis::of(&bson::doc! { "mergeStyle": "OTHER" }).merge_style, "NONE");
    }
}
