//! The settings of PostgREST which a project says in its database (`alter role authenticator set pgrst.db_max_rows = '500'`,
//! then `notify pgrst, 'reload config'`), as PostgREST reads them. What the database says stands over the settings of the
//! project's file ; what it does not say is theirs.

use serde_json::{Map, Value};

use super::schema::SchemaCache;

/// How the transaction of a request ends (`db_tx_end`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ends {
    /// What it did is taken back, unless the request says otherwise.
    pub rolls_back: bool,
    /// A request may say it itself (`Prefer: tx=rollback`, `tx=commit`).
    pub may_be_said: bool,
}

/// Where the role of a token is among its claims (`jwt_role_claim_key`) : `.app_metadata.role`, `$.roles[0]`,
/// `.roles[?(@ == "admin")]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolePath(Vec<Step>);

/// A step of a [`RolePath`].
#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// The value of a name.
    Name(String),
    /// The item at a place of a list, from its end when it is below 0.
    Place(i64),
    /// Each item, or each value.
    Each,
    /// The items which are texts a comparison holds for.
    Which(Compare, String),
}

/// The comparisons of a [`Step::Which`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Compare {
    Is,
    IsNot,
    StartsWith,
    EndsWith,
    Contains,
}

/// The comparisons as they are written ; one which starts like another one comes first.
const COMPARISONS: [(&str, Compare); 5] = [
    ("==^", Compare::EndsWith),
    ("==", Compare::Is),
    ("!=", Compare::IsNot),
    ("^==", Compare::StartsWith),
    ("*==", Compare::Contains),
];

impl RolePath {
    /// Reads a path. `None` : it is none, and PostgREST goes on with the one it had.
    #[must_use]
    pub fn read(text: &str) -> Option<Self> {
        let mut rest = text.trim();
        rest = rest.strip_prefix('$').unwrap_or(rest);
        let mut steps = Vec::new();
        while !rest.is_empty() {
            let step;
            (step, rest) = step_of(rest)?;
            steps.push(step);
        }
        (!steps.is_empty()).then_some(Self(steps))
    }

    /// The role of a token : the first value the path leads to, a text as it is, anything else as JSON.
    #[must_use]
    pub fn role_of(&self, claims: &Map<String, Value>) -> Option<String> {
        let (first, others) = self.0.split_first()?;
        let mut found: Vec<&Value> = match first {
            Step::Name(name) => claims.get(name).into_iter().collect(),
            Step::Each => claims.values().collect(),
            Step::Place(_) | Step::Which(..) => Vec::new(),
        };
        for step in others {
            found = found.into_iter().flat_map(|value| step.of(value)).collect();
        }
        found.first().map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_owned))
    }
}

/// One step at the start of a path, and what follows it.
fn step_of(path: &str) -> Option<(Step, &str)> {
    let quoted = |text: &str| -> Option<(String, usize)> {
        let mark = text.chars().next().filter(|mark| matches!(mark, '"' | '\''))?;
        let end = text[1..].find(mark)? + 1;
        Some((text[1..end].to_owned(), end + 1))
    };
    if let Some(name) = path.strip_prefix('.') {
        if let Some((name, end)) = quoted(name) {
            return Some((Step::Name(name), &path[end + 1..]));
        }
        if let Some(rest) = name.strip_prefix('*') {
            return Some((Step::Each, rest));
        }
        let end = name.find(|found: char| !found.is_alphanumeric() && !"_$@".contains(found)).unwrap_or(name.len());
        return (end > 0).then(|| (Step::Name(name[..end].to_owned()), &name[end..]));
    }
    let inside = path.strip_prefix('[')?;
    if let Some((name, end)) = quoted(inside) {
        return Some((Step::Name(name), inside[end..].strip_prefix(']')?));
    }
    if let Some(filter) = inside.strip_prefix('?') {
        let (filter, closes) = filter.strip_prefix('(').map_or((filter, "]"), |filter| (filter, ")]"));
        let filter = filter.strip_prefix('@')?.trim_start();
        let (word, compare) = COMPARISONS.into_iter().find(|(word, _)| filter.starts_with(word))?;
        let value = filter[word.len()..].trim_start();
        let (text, end) = quoted(value)?;
        return Some((Step::Which(compare, text), value[end..].trim_start().strip_prefix(closes)?));
    }
    let (place, rest) = inside.split_once(']')?;
    if place == "*" { Some((Step::Each, rest)) } else { Some((Step::Place(place.parse().ok()?), rest)) }
}

impl Step {
    fn of<'a>(&self, value: &'a Value) -> Vec<&'a Value> {
        match (self, value) {
            (Self::Name(name), Value::Object(object)) => object.get(name).into_iter().collect(),
            (Self::Each, Value::Object(object)) => object.values().collect(),
            (Self::Each, Value::Array(list)) => list.iter().collect(),
            (Self::Place(place), Value::Array(list)) => {
                let at = if *place < 0 { i64::try_from(list.len()).unwrap_or(0) + place } else { *place };
                usize::try_from(at).ok().and_then(|at| list.get(at)).into_iter().collect()
            }
            (Self::Which(compare, wanted), Value::Array(list)) => {
                let fits = |text: &str| match compare {
                    Compare::Is => text == wanted,
                    Compare::IsNot => text != wanted,
                    Compare::StartsWith => text.starts_with(wanted),
                    Compare::EndsWith => text.ends_with(wanted),
                    Compare::Contains => text.contains(wanted),
                };
                list.iter().filter(|item| item.as_str().is_some_and(fits)).collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The names of a list with commas between them.
fn listed(text: &str) -> Vec<String> {
    text.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect()
}

impl SchemaCache {
    /// A setting which says something.
    #[must_use]
    pub fn said(&self, name: &str) -> Option<&str> {
        self.postgrest_setting(name).map(str::trim).filter(|value| !value.is_empty())
    }

    /// A setting which is on or off.
    #[must_use]
    pub fn said_flag(&self, name: &str) -> Option<bool> {
        self.said(name).map(|value| matches!(value.to_ascii_lowercase().as_str(), "true" | "on" | "yes" | "1"))
    }

    /// The schemas the database exposes (`db_schemas`), the default first. Never the ones of PostgreSQL itself, which
    /// PostgREST refuses with the whole list.
    #[must_use]
    pub fn said_schemas(&self) -> Option<Vec<String>> {
        let schemas = listed(self.said("db_schemas")?);
        let is_allowed = !schemas.iter().any(|schema| matches!(schema.as_str(), "pg_catalog" | "information_schema"));
        (is_allowed && !schemas.is_empty()).then_some(schemas)
    }

    /// The schemas a request looks into after its own (`db_extra_search_path`) ; an empty text is none.
    #[must_use]
    pub fn said_search_path(&self) -> Option<Vec<String>> {
        self.postgrest_setting("db_extra_search_path").map(listed)
    }

    /// The most rows of an answer (`db_max_rows`) : an empty text is no limit.
    #[must_use]
    pub fn said_max_rows(&self) -> Option<Option<u64>> {
        self.postgrest_setting("db_max_rows").map(|most| most.trim().parse().ok())
    }

    /// How a transaction ends (`db_tx_end`).
    #[must_use]
    pub fn said_ends(&self) -> Option<Ends> {
        let (rolls_back, may_be_said) = match self.said("db_tx_end")? {
            "commit" => (false, false),
            "commit-allow-override" => (false, true),
            "rollback" => (true, false),
            "rollback-allow-override" => (true, true),
            _ => return None,
        };
        Some(Ends { rolls_back, may_be_said })
    }

    /// Where the role of a token is (`jwt_role_claim_key`).
    #[must_use]
    pub fn said_role_path(&self) -> Option<RolePath> {
        RolePath::read(self.said("jwt_role_claim_key")?)
    }

    /// Whether a token is for this project (`jwt_aud`) : its `aud` is the one of the setting, or one of several is. One without
    /// any is.
    #[must_use]
    pub fn said_audience_has(&self, claims: &Map<String, Value>) -> bool {
        let Some(wanted) = self.said("jwt_aud") else { return true };
        match claims.get("aud") {
            None | Some(Value::Null) => true,
            Some(Value::Array(all)) => all.is_empty() || all.iter().any(|one| one.as_str() == Some(wanted)),
            Some(one) => one.as_str() == Some(wanted),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::rest::schema::{AUTHENTICATOR, RoleSetting};

    fn cache(settings: &[(&str, &str)]) -> SchemaCache {
        let one = |(name, value): &(&str, &str)| RoleSetting {
            role: AUTHENTICATOR.to_owned(),
            name: format!("pgrst.{name}"),
            value: (*value).to_owned(),
            user: false,
        };
        SchemaCache { settings: settings.iter().map(one).collect(), ..SchemaCache::default() }
    }

    #[test]
    fn the_role_is_where_the_path_leads() {
        let claims = json!({
            "role": "authenticated", "app": { "role": "editor", "n": 5 }, "roles": ["user", "org:admin", "org:owner"],
            "https://x/role": "far", "sets": [{ "name": "one" }, { "name": "two" }]
        });
        let claims = claims.as_object().expect("an object");
        let role = |path: &str| RolePath::read(path).map(|path| path.role_of(claims));
        let found = |role: &str| Some(Some(role.to_owned()));
        for (path, wanted) in [
            (".role", "authenticated"),
            ("$.role", "authenticated"),
            (".app.role", "editor"),
            ("$['app'][\"role\"]", "editor"),
            (".roles[0]", "user"),
            ("$.roles[-1]", "org:owner"),
            (".\"https://x/role\"", "far"),
            (".roles[?(@ == \"org:admin\")]", "org:admin"),
            (".roles[?(@ ^== \"org\")]", "org:admin"),
            (".roles[?(@ ==^ \"owner\")]", "org:owner"),
            (".roles[?(@ *== \":\")]", "org:admin"),
            (".roles[?(@ != \"user\")]", "org:admin"),
            ("$.sets[*].name", "one"),
            (".app.n", "5"),
        ] {
            assert_eq!(role(path), found(wanted), "{path}");
        }
        for nowhere in [".nope", ".app.nope", ".roles[9]", ".role[0]", ".roles[?(@ == \"x\")]"] {
            assert_eq!(role(nowhere), Some(None), "{nowhere}");
        }
        for none in ["", "nonsense", ".", ".a b", "[x]", ".roles[?(@ > \"x\")]", ".roles[0", "$"] {
            assert_eq!(role(none), None, "{none}");
        }
    }

    #[test]
    fn what_the_database_says_is_read_as_postgrest_reads_it() {
        let said = cache(&[("db_schemas", " api, public ,"), ("db_extra_search_path", ""), ("db_max_rows", "")]);
        assert_eq!(said.said_schemas(), Some(vec!["api".to_owned(), "public".to_owned()]));
        assert_eq!((said.said_search_path(), said.said_max_rows()), (Some(Vec::new()), Some(None)));
        assert_eq!(cache(&[("db_schemas", "api, pg_catalog")]).said_schemas(), None);
        let nothing = cache(&[]);
        assert_eq!((nothing.said_schemas(), nothing.said_search_path(), nothing.said_max_rows()), (None, None, None));
        assert_eq!(cache(&[("db_max_rows", "5")]).said_max_rows(), Some(Some(5)));
        let ends =
            |text: &str| cache(&[("db_tx_end", text)]).said_ends().map(|ends| (ends.rolls_back, ends.may_be_said));
        assert_eq!(ends("commit"), Some((false, false)));
        assert_eq!(ends("rollback-allow-override"), Some((true, true)));
        assert_eq!(ends("later"), None);
        assert_eq!(cache(&[("server_timing_enabled", "True")]).said_flag("server_timing_enabled"), Some(true));
        let audience = cache(&[("jwt_aud", "app")]);
        let is_for = |claims: Value| audience.said_audience_has(claims.as_object().expect("an object"));
        assert!(
            is_for(json!({ "aud": "app" })) && is_for(json!({ "aud": ["x", "app"] })) && is_for(json!({ "aud": [] }))
        );
        assert!(is_for(json!({})) && !is_for(json!({ "aud": "x" })) && !is_for(json!({ "aud": ["x"] })));
        assert!(nothing.said_audience_has(json!({ "aud": "x" }).as_object().expect("an object")));
    }
}
