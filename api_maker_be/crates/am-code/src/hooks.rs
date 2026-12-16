//! What a pre-hook does with the request (`IHookCodeAnalysis`), as the security report decides with it.
//!
//! The report needs to know whether a hook limits a request to the rows of the person behind it : read a person
//! identity off `g.req.auth`, write it into the filter of the request (`g.req.query.find` for the row driven APIs,
//! `g.req.body.find` for the query driven ones, the body itself for count) and stamp it on the rows a write
//! carries. A hook written in TypeScript is read by the program `am_tools` (`am_parse::hooks`, a walk over the tree of
//! swc) ; the other languages are read by the server, through their tokens.

use serde::{Deserialize, Serialize};

/// The properties of `g.req.auth` a hook can scope rows by (`ESecurityIdentity`).
pub const IDENTITIES: [&str; 5] = ["authAMDB", "authCustom", "authAWS", "authGoogle", "authAzure"];
/// The instance APIs no hook can scope : aggregate and distinct (`SECURITY_API_FAMILIES.UNSCOPABLE`).
pub const UNSCOPABLE_IDS: [&str; 4] =
    ["SCHEMA_POST_AGGREGATE", "SCHEMA_GET_DISTINCT", "GEN_POST_AGGREGATE", "GEN_GET_DISTINCT"];
/// get-all, get-by-id, update-by-id ... : the filter is `g.req.query.find` (`SECURITY_API_FAMILIES.QUERY_FIND`).
pub const QUERY_FIND_APIS: [&str; 12] = [
    "SCHEMA_GET_ALL",
    "SCHEMA_GET_ALL_STREAM",
    "SCHEMA_GET_BY_ID",
    "SCHEMA_PUT_UPDATE_BY_ID",
    "SCHEMA_PUT_REPLACE_BY_ID",
    "SCHEMA_DEL_DELETE_BY_ID",
    "GEN_GET_ALL",
    "GEN_GET_ALL_STREAM",
    "GEN_GET_BY_ID",
    "GEN_PUT_UPDATE_BY_ID",
    "GEN_PUT_REPLACE_BY_ID",
    "GEN_DEL_DELETE_BY_ID",
];
/// query, update-many, count ... : the filter is `g.req.body.find` (`SECURITY_API_FAMILIES.BODY_FIND`).
pub const BODY_FIND_APIS: [&str; 14] = [
    "SCHEMA_POST_QUERY",
    "SCHEMA_POST_QUERY_STREAM",
    "SCHEMA_POST_QUERY_DELETE",
    "SCHEMA_UPDATE_MANY",
    "SCHEMA_POST_DISTINCT_QUERY",
    "SCHEMA_ARRAY_OPERATIONS",
    "SCHEMA_POST_COUNT",
    "GEN_POST_QUERY",
    "GEN_POST_QUERY_STREAM",
    "GEN_POST_QUERY_DELETE",
    "GEN_UPDATE_MANY",
    "GEN_POST_DISTINCT_QUERY",
    "GEN_ARRAY_OPERATIONS",
    "GEN_POST_COUNT",
];
/// save and master-save : the owner has to be stamped on the rows (`SECURITY_API_FAMILIES.STAMP_OWNER`).
pub const STAMP_OWNER_APIS: [&str; 4] =
    ["SCHEMA_POST_BULK_INSERT", "SCHEMA_MASTER_SAVE", "GEN_POST_BULK_INSERT", "GEN_MASTER_SAVE"];
/// How a hook writes the filter of a request : not at all, in place of it, spread into it, or `$and` with it ; or in a
/// way which lets other rows through : the person as one choice of an `$or` beside the filter of the caller (or under
/// `$nor`), which any caller widens with `find={}` (`OR`), or under an operator which keeps the rows of the others
/// (`$ne`, `$nin`, `$not`, `$gt` ... : `NOT`).
pub const MERGE_STYLES: [&str; 6] = ["NONE", "REPLACE", "SPREAD", "AND", "OR", "NOT"];
/// The operators which keep rows a value does not name, put on the person they keep the rows of the others.
pub const NEGATIONS: [&str; 7] = ["$ne", "$nin", "$not", "$gt", "$gte", "$lt", "$lte"];

/// What the walk found (`IHookCodeAnalysis`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    /// The properties of `g.req.auth` the code reads.
    pub identities: Vec<String>,
    /// Writes `g.req.query.find`, or merges into it.
    pub scopes_query_find: bool,
    /// Writes `g.req.body.find`, or merges into it.
    pub scopes_body_find: bool,
    /// Replaces or merges the whole body : the filter of count.
    pub scopes_count_body: bool,
    /// Writes a property of the body, or of a row of it.
    pub stamps_body: bool,
    /// Writes into `g.req.body.updateData`.
    pub stamps_update_data: bool,
    /// Sets an error status or throws.
    pub has_throw_or_forbidden: bool,
    /// A switch whose default refuses, or a refusal next to an unscopable id.
    pub denies_unscopable: bool,
    /// Looks at `isApiRequestFromUser`.
    pub guards_internal_calls: bool,
    /// Reads `g.req.params.collection`.
    pub uses_params_collection: bool,
    /// Reads the id of the API.
    pub uses_api_id: bool,
    /// One of [`MERGE_STYLES`].
    pub merge_style: &'static str,
    /// Every string literal.
    pub string_literals: Vec<String>,
    /// Instance API ids named.
    pub api_ids_mentioned: Vec<String>,
    /// The APIs the person reaches the filter or the rows of, when the hook picks the APIs by their id and leaves out
    /// some of a family it scopes (`if (apiId === 'SCHEMA_GET_ALL') g.req.query.find = …` leaves get-by-id open) :
    /// the other APIs of the family get nothing from it ([`Analysis::reaches`]). Empty when every API of the families
    /// it scopes gets it.
    pub picked_apis: Vec<String>,
    /// When the source did not parse.
    pub parse_error: Option<String>,
}

impl Default for Analysis {
    fn default() -> Self {
        Self {
            identities: Vec::new(),
            scopes_query_find: false,
            scopes_body_find: false,
            scopes_count_body: false,
            stamps_body: false,
            stamps_update_data: false,
            has_throw_or_forbidden: false,
            denies_unscopable: false,
            guards_internal_calls: false,
            uses_params_collection: false,
            uses_api_id: false,
            merge_style: "NONE",
            string_literals: Vec::new(),
            api_ids_mentioned: Vec::new(),
            picked_apis: Vec::new(),
            parse_error: None,
        }
    }
}

impl Analysis {
    /// The verdict the report gives a hook (`getVerdict`) : a hook which picks some APIs of the filters by their id
    /// scopes part of them.
    #[must_use]
    pub fn verdict(&self) -> &'static str {
        if self.identities.is_empty() || self.lets_others_through() {
            return "NOT_A_ROW_SCOPE";
        }
        if !(self.scopes_query_find || self.scopes_body_find || self.scopes_count_body || self.stamps_body) {
            return "NOT_A_ROW_SCOPE";
        }
        let whole = |family: &[&str]| family.iter().all(|api| self.reaches(api));
        if self.scopes_query_find && self.scopes_body_find && whole(&QUERY_FIND_APIS) && whole(&BODY_FIND_APIS) {
            "SCOPES"
        } else {
            "PARTIAL"
        }
    }

    /// Whether what the hook does for the person reaches an API : every API, unless it picks the APIs by their id
    /// ([`Analysis::picked_apis`]) ; aggregate, distinct and the APIs of no family are not picked.
    #[must_use]
    pub fn reaches(&self, api: &str) -> bool {
        let pickable =
            QUERY_FIND_APIS.contains(&api) || BODY_FIND_APIS.contains(&api) || STAMP_OWNER_APIS.contains(&api);
        self.picked_apis.is_empty() || !pickable || self.picked_apis.iter().any(|picked| picked == api)
    }

    /// Whether the filter the hook writes lets the rows of other persons through, the person in it or not
    /// ([`MERGE_STYLES`] : `OR`, `NOT`).
    #[must_use]
    pub fn lets_others_through(&self) -> bool {
        matches!(self.merge_style, "OR" | "NOT")
    }

    /// The families of instance APIs the hook covers (`getCoveredFamilies`).
    #[must_use]
    pub fn covered_families(&self) -> Vec<&'static str> {
        let mut families = Vec::new();
        if self.identities.is_empty() {
            return families;
        }
        if self.scopes_query_find && !self.lets_others_through() {
            families.push("QUERY_FIND");
        }
        if self.scopes_body_find && !self.lets_others_through() {
            families.push("BODY_FIND");
        }
        if self.stamps_body {
            families.push("STAMP_OWNER");
        }
        if self.denies_unscopable {
            families.push("UNSCOPABLE");
        }
        families
    }
}

/// The APIs a part of a hook runs for, when the hook picks them by the id of the API : every API (nothing is known
/// to pick), the ones it names (`if (apiId === 'SCHEMA_GET_ALL')`, a `case`, a list of ids), or all but them (the
/// `else`, the code after `if (apiId === 'SCHEMA_GET_BY_ID') return;`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// Every API.
    Every,
    /// The APIs named.
    Only(Vec<String>),
    /// Every API but the ones named.
    Except(Vec<String>),
}

impl Pick {
    /// The APIs two conditions which both hold let through.
    #[must_use]
    pub fn and(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Every, picked) | (picked, Self::Every) => picked.clone(),
            (Self::Only(first), Self::Only(second)) => Self::Only(kept(first, |api| second.contains(api))),
            (Self::Only(named), Self::Except(left_out)) | (Self::Except(left_out), Self::Only(named)) => {
                Self::Only(kept(named, |api| !left_out.contains(api)))
            }
            (Self::Except(first), Self::Except(second)) => {
                Self::Except(first.iter().chain(second.iter().filter(|api| !first.contains(api))).cloned().collect())
            }
        }
    }

    /// The APIs one of two conditions lets through.
    #[must_use]
    pub fn or(&self, other: &Self) -> Self {
        match (self, other) {
            (Self::Every, _) | (_, Self::Every) => Self::Every,
            (Self::Only(first), Self::Only(second)) => {
                Self::Only(first.iter().chain(second.iter().filter(|api| !first.contains(api))).cloned().collect())
            }
            (Self::Only(named), Self::Except(left_out)) | (Self::Except(left_out), Self::Only(named)) => {
                Self::Except(kept(left_out, |api| !named.contains(api)))
            }
            (Self::Except(first), Self::Except(second)) => Self::Except(kept(first, |api| second.contains(api))),
        }
    }

    /// Whether an API is let through.
    #[must_use]
    pub fn allows(&self, api: &str) -> bool {
        match self {
            Self::Every => true,
            Self::Only(named) => named.iter().any(|named| named == api),
            Self::Except(left_out) => !left_out.iter().any(|left_out| left_out == api),
        }
    }
}

/// The items of a list a test keeps.
fn kept(list: &[String], keep: impl Fn(&String) -> bool) -> Vec<String> {
    list.iter().filter(|item| keep(item)).cloned().collect()
}

/// What each write a hook makes with the person is made for, family by family : the filter of the row driven APIs
/// (`g.req.query.find`), the one of the query driven ones (`g.req.body.find`, the body of count), the owner stamped
/// on the rows of a write.
#[derive(Debug, Default)]
pub struct Picks {
    /// The writes of `g.req.query.find` the person reaches.
    pub query: Vec<Pick>,
    /// The writes of `g.req.body.find`, or of the body of count, the person reaches.
    pub body: Vec<Pick>,
    /// The owner stamped on the rows of the body.
    pub stamps: Vec<Pick>,
    /// The APIs a `throw` of the hook stops, every request of them : nothing of theirs is left open.
    pub refused: Vec<Pick>,
}

impl Picks {
    /// What the writes reach, said in the analysis : a family whose writes reach none of its APIs is not scoped
    /// (`if (apiId === 'SCHEMA_POST_QUERY') g.req.query.find = …` scopes no API whose filter is `query.find`), and
    /// the APIs reached are listed when a write leaves some of its family out ([`Analysis::picked_apis`]). An API
    /// the hook refuses is reached by what it does : a family it refuses all of is as safe as scoped.
    pub fn settle(&self, analysis: &mut Analysis) {
        let refused = |api: &&str| self.refused.iter().any(|pick| pick.allows(api));
        if self.body.is_empty() && BODY_FIND_APIS.iter().all(refused) {
            analysis.scopes_body_find = true;
        }
        if self.query.is_empty() && QUERY_FIND_APIS.iter().all(refused) {
            analysis.scopes_query_find = true;
        }
        // The APIs of a family its writes (or refusals) reach, `None` for all of them (or for a family no write is
        // known of).
        let reached = |writes: &[Pick], family: &[&str]| -> Option<Vec<String>> {
            if writes.is_empty() {
                return None;
            }
            let reached: Vec<String> = family
                .iter()
                .filter(|api| writes.iter().any(|pick| pick.allows(api)) || refused(api))
                .map(|api| (*api).to_owned())
                .collect();
            (reached.len() < family.len()).then_some(reached)
        };
        let query = reached(&self.query, &QUERY_FIND_APIS);
        let body = reached(&self.body, &BODY_FIND_APIS);
        let stamps = reached(&self.stamps, &STAMP_OWNER_APIS);
        // A family whose writes reach none of its APIs is not scoped at all : nothing to pick in it.
        let reaches_none = |reached: &Option<Vec<String>>| reached.as_ref().is_some_and(Vec::is_empty);
        if reaches_none(&query) {
            analysis.scopes_query_find = false;
        }
        if reaches_none(&body) {
            analysis.scopes_body_find = false;
            analysis.scopes_count_body = false;
        }
        if reaches_none(&stamps) {
            analysis.stamps_body = false;
        }
        let families = [(query, &QUERY_FIND_APIS[..]), (body, &BODY_FIND_APIS[..]), (stamps, &STAMP_OWNER_APIS[..])];
        let picks = families.iter().any(|(reached, _)| reached.as_ref().is_some_and(|reached| !reached.is_empty()));
        analysis.picked_apis = if picks {
            families
                .into_iter()
                .flat_map(|(reached, family)| match reached {
                    Some(reached) => reached,
                    None => family.iter().map(|api| (*api).to_owned()).collect(),
                })
                .collect()
        } else {
            Vec::new()
        };
    }
}

/// An analysis as JSON says it : the style of merge a text, read as one of [`MERGE_STYLES`] (`NONE` for any other
/// text), and what is missing nothing.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Read {
    identities: Vec<String>,
    scopes_query_find: bool,
    scopes_body_find: bool,
    scopes_count_body: bool,
    stamps_body: bool,
    stamps_update_data: bool,
    has_throw_or_forbidden: bool,
    denies_unscopable: bool,
    guards_internal_calls: bool,
    uses_params_collection: bool,
    uses_api_id: bool,
    merge_style: String,
    string_literals: Vec<String>,
    api_ids_mentioned: Vec<String>,
    picked_apis: Vec<String>,
    parse_error: Option<String>,
}

impl Default for Read {
    fn default() -> Self {
        Self {
            identities: Vec::new(),
            scopes_query_find: false,
            scopes_body_find: false,
            scopes_count_body: false,
            stamps_body: false,
            stamps_update_data: false,
            has_throw_or_forbidden: false,
            denies_unscopable: false,
            guards_internal_calls: false,
            uses_params_collection: false,
            uses_api_id: false,
            merge_style: "NONE".to_owned(),
            string_literals: Vec::new(),
            api_ids_mentioned: Vec::new(),
            picked_apis: Vec::new(),
            parse_error: None,
        }
    }
}

// (Written by hand : the derive takes a field of type `&'static str` to borrow from the JSON for `'static`.)
impl<'de> Deserialize<'de> for Analysis {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Read::deserialize(deserializer).map(Self::from)
    }
}

impl From<Read> for Analysis {
    fn from(read: Read) -> Self {
        Self {
            identities: read.identities,
            scopes_query_find: read.scopes_query_find,
            scopes_body_find: read.scopes_body_find,
            scopes_count_body: read.scopes_count_body,
            stamps_body: read.stamps_body,
            stamps_update_data: read.stamps_update_data,
            has_throw_or_forbidden: read.has_throw_or_forbidden,
            denies_unscopable: read.denies_unscopable,
            guards_internal_calls: read.guards_internal_calls,
            uses_params_collection: read.uses_params_collection,
            uses_api_id: read.uses_api_id,
            merge_style: MERGE_STYLES.into_iter().find(|known| *known == read.merge_style).unwrap_or("NONE"),
            string_literals: read.string_literals,
            api_ids_mentioned: read.api_ids_mentioned,
            picked_apis: read.picked_apis,
            parse_error: read.parse_error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_analysis_crosses_as_json_and_comes_back_the_same() {
        let analysis = Analysis {
            identities: vec!["authAMDB".to_owned()],
            scopes_query_find: true,
            merge_style: "SPREAD",
            string_literals: vec!["a".to_owned()],
            parse_error: Some("Unexpected token".to_owned()),
            ..Analysis::default()
        };
        let json = serde_json::to_string(&analysis).expect("JSON");
        assert!(json.contains(r#""scopesQueryFind":true"#) && json.contains(r#""mergeStyle":"SPREAD""#), "{json}");
        assert_eq!(serde_json::from_str::<Analysis>(&json).expect("read"), analysis);
        // What is missing is nothing, a style which is none of them is none.
        let read: Analysis = serde_json::from_str(r#"{"mergeStyle":"OTHER"}"#).expect("read");
        assert_eq!(read, Analysis::default());
    }

    #[test]
    fn the_verdict_and_the_families() {
        let scopes = Analysis {
            identities: vec!["authAMDB".to_owned()],
            scopes_query_find: true,
            scopes_body_find: true,
            ..Analysis::default()
        };
        assert_eq!(scopes.verdict(), "SCOPES");
        assert_eq!(scopes.covered_families(), vec!["QUERY_FIND", "BODY_FIND"]);
        let partial = Analysis { scopes_body_find: false, stamps_body: true, ..scopes.clone() };
        assert_eq!(partial.verdict(), "PARTIAL");
        assert_eq!(Analysis { identities: Vec::new(), ..scopes.clone() }.verdict(), "NOT_A_ROW_SCOPE");
        // A filter which lets the rows of others through scopes nothing, whatever it reads.
        for style in ["OR", "NOT"] {
            let widened = Analysis { merge_style: style, stamps_body: true, ..scopes.clone() };
            assert_eq!(widened.verdict(), "NOT_A_ROW_SCOPE", "{style}");
            assert_eq!(widened.covered_families(), vec!["STAMP_OWNER"], "{style}");
        }
        let read: Analysis = serde_json::from_str(r#"{"mergeStyle":"OR"}"#).expect("read");
        assert_eq!(read.merge_style, "OR");
    }

    fn only(apis: &[&str]) -> Pick {
        Pick::Only(apis.iter().map(|api| (*api).to_owned()).collect())
    }

    fn except(apis: &[&str]) -> Pick {
        Pick::Except(apis.iter().map(|api| (*api).to_owned()).collect())
    }

    #[test]
    fn the_apis_conditions_pick() {
        let get_all = only(&["SCHEMA_GET_ALL"]);
        let both = only(&["SCHEMA_GET_ALL", "SCHEMA_POST_QUERY"]);
        assert_eq!(get_all.and(&Pick::Every), get_all);
        assert_eq!(get_all.or(&Pick::Every), Pick::Every, "a condition which may hold for any API picks none");
        assert_eq!(both.and(&except(&["SCHEMA_GET_ALL"])), only(&["SCHEMA_POST_QUERY"]));
        assert_eq!(get_all.or(&only(&["SCHEMA_POST_QUERY"])), both);
        assert_eq!(get_all.or(&except(&["SCHEMA_GET_ALL", "SCHEMA_GET_BY_ID"])), except(&["SCHEMA_GET_BY_ID"]));
        assert_eq!(except(&["A"]).and(&except(&["B"])), except(&["A", "B"]));
        assert_eq!(except(&["A", "B"]).or(&except(&["B"])), except(&["B"]));
        assert!(get_all.allows("SCHEMA_GET_ALL") && !get_all.allows("SCHEMA_GET_BY_ID"));
        assert!(except(&["SCHEMA_GET_BY_ID"]).allows("SCHEMA_GET_ALL") && Pick::Every.allows("ANY"));
    }

    /// A hook which writes the filter for get-all and query only, by the id of the API, leaves the other APIs of both
    /// families open ; one which picks every API of a family (the row scoping hook of the report) picks nothing.
    #[test]
    fn the_writes_of_a_hook_which_picks_its_apis() {
        let scoping = || Analysis {
            identities: vec!["authAMDB".to_owned()],
            scopes_query_find: true,
            scopes_body_find: true,
            stamps_body: true,
            ..Analysis::default()
        };
        let mut picked = scoping();
        Picks {
            query: vec![only(&["SCHEMA_GET_ALL"])],
            body: vec![only(&["SCHEMA_POST_QUERY"])],
            stamps: vec![Pick::Every],
            ..Picks::default()
        }
        .settle(&mut picked);
        assert!(picked.picked_apis.contains(&"SCHEMA_GET_ALL".to_owned()));
        assert!(picked.picked_apis.contains(&"SCHEMA_MASTER_SAVE".to_owned()), "the owner is stamped for every write");
        assert!(
            picked.reaches("SCHEMA_GET_ALL")
                && picked.reaches("SCHEMA_POST_QUERY")
                && picked.reaches("GEN_MASTER_SAVE")
        );
        assert!(!picked.reaches("SCHEMA_GET_BY_ID") && !picked.reaches("SCHEMA_UPDATE_MANY"));
        assert!(picked.reaches("SCHEMA_POST_AGGREGATE"), "aggregate is refused or not, it is never picked");
        assert_eq!(picked.verdict(), "PARTIAL");
        assert_eq!(picked.covered_families(), vec!["QUERY_FIND", "BODY_FIND", "STAMP_OWNER"]);

        let mut whole = scoping();
        Picks {
            query: vec![Pick::Only(QUERY_FIND_APIS.map(str::to_owned).to_vec())],
            body: vec![Pick::Only(BODY_FIND_APIS.map(str::to_owned).to_vec()), Pick::Every],
            stamps: vec![Pick::Only(STAMP_OWNER_APIS.map(str::to_owned).to_vec())],
            ..Picks::default()
        }
        .settle(&mut whole);
        assert_eq!(whole, scoping(), "every API of each family : nothing is picked");
        assert_eq!(whole.verdict(), "SCOPES");

        // A filter written only for APIs of another family reaches none of its own.
        let mut elsewhere = scoping();
        Picks { query: vec![only(&["SCHEMA_POST_QUERY"])], body: vec![Pick::Every], ..Picks::default() }
            .settle(&mut elsewhere);
        assert!(!elsewhere.scopes_query_find && elsewhere.scopes_body_find);
        assert_eq!(elsewhere.verdict(), "PARTIAL");
        assert!(elsewhere.picked_apis.is_empty(), "what is left reaches its whole family");

        // Get by id left out after a return : every other API of the family is reached.
        let mut left_out = scoping();
        Picks {
            query: vec![except(&["SCHEMA_GET_BY_ID"])],
            body: vec![Pick::Every],
            stamps: vec![Pick::Every],
            ..Picks::default()
        }
        .settle(&mut left_out);
        assert!(!left_out.reaches("SCHEMA_GET_BY_ID") && left_out.reaches("GEN_GET_BY_ID"));
        assert_eq!(left_out.verdict(), "PARTIAL");
        // The APIs a hook refuses are as safe as scoped : an allow-list with a refusal for the others scopes.
        let mut allowed = Analysis { scopes_body_find: false, ..scoping() };
        Picks {
            query: vec![only(&["SCHEMA_GET_ALL"])],
            stamps: vec![Pick::Every],
            refused: vec![except(&["SCHEMA_GET_ALL"])],
            ..Picks::default()
        }
        .settle(&mut allowed);
        assert!(allowed.scopes_body_find, "every API of body.find is refused");
        assert!(allowed.picked_apis.is_empty(), "{allowed:?}");
        assert_eq!(allowed.verdict(), "SCOPES");
        // As JSON says it, and back.
        let json = serde_json::to_string(&left_out).expect("JSON");
        assert!(json.contains(r#""pickedApis":["SCHEMA_GET_ALL""#), "{json}");
        assert_eq!(serde_json::from_str::<Analysis>(&json).expect("read"), left_out);
    }
}
