//! Small changes of the code of an account, made by the fixes of the report : the guard of the internal calls put at
//! the top of `main` of a hook, in the words of its language, and the access of an API turned to a token in its
//! settings. Each is the smallest change which does it : the rest of the code stays as it was written.

use am_sandbox::Family;
use am_value::js::value::is_truthy;

use super::lexer::Kind;
use super::reader::Source;
use crate::security::fix_templates;

/// The code of a hook with the guard of the internal calls at the top of its `main` : custom APIs, schedulers and
/// events which call `g.sys.db` run unscoped, the callers of the APIs stay scoped. `None` when the code has no
/// `main` to put it in.
#[must_use]
pub fn add_internal_guard(code: &str, family: Family) -> Option<String> {
    let source = Source::read(code, family);
    let body = source.main_body()?;
    let root = source.root.clone();
    let lines: Vec<String> = fix_templates::internal_guard(family)
        .iter()
        .map(|line| {
            if root == "g" {
                (*line).to_owned()
            } else {
                line.replace("$g->", &format!("${root}->"))
                    .replace("g.req", &format!("{root}.req"))
                    .replace("g.Req", &format!("{root}.Req"))
            }
        })
        .collect();
    let first = source.tokens.get(body.start).filter(|_| body.start < body.end);
    // After the `{` which opens the body, at the indentation of the body.
    let open = source.tokens.get(body.start.checked_sub(1)?).filter(|open| open.is("{"))?;
    let indent = match first {
        Some(first) if source.starts_line(body.start) => {
            let line_start = code[..first.start].rfind('\n').map_or(0, |at| at + 1);
            code[line_start..first.start].to_owned()
        }
        _ => {
            let line_start = code[..open.start].rfind('\n').map_or(0, |at| at + 1);
            let outer: String =
                code[line_start..].chars().take_while(|letter| *letter == ' ' || *letter == '\t').collect();
            format!("{outer}    ")
        }
    };
    let guard: String = lines.iter().map(|line| format!("\n{indent}{line}")).collect();
    let rest = &code[open.end..];
    let blank = if rest.trim_start_matches([' ', '\t']).starts_with('\n') { "\n" } else { "\n\n" };
    Some(format!(
        "{}{guard}{blank}{}",
        &code[..open.end],
        if blank == "\n" { rest } else { rest.trim_start_matches([' ', '\t']) }
    ))
}

/// The settings of an API (TypeScript) with `apiAccessType` turned from `IS_PUBLIC` to `TOKEN_ACCESS` : every caller
/// needs a token again. `None` when the settings do not say `IS_PUBLIC`.
#[must_use]
pub fn token_access(code: &str) -> Option<String> {
    let source = Source::read(code, Family::JavaScript);
    let tokens = &source.tokens;
    for at in 0..tokens.len() {
        if !(tokens[at].is_name("apiAccessType") && source.at(at + 1).is_some_and(|colon| colon.is(":"))) {
            continue;
        }
        let value = source.value_after(at + 1);
        for index in value {
            let token = &tokens[index];
            if token.kind == Kind::Ident && token.text == "IS_PUBLIC" {
                return Some(format!("{}TOKEN_ACCESS{}", &code[..token.start], &code[token.end..]));
            }
            if token.is_literal() && token.value == "IS_PUBLIC" {
                let quote = &token.text[..1];
                return Some(format!("{}{quote}TOKEN_ACCESS{quote}{}", &code[..token.start], &code[token.end..]));
            }
        }
    }
    None
}

/// Whether a text can name a column carried in a token (`/^[a-zA-Z0-9_.$-]+$/`).
#[must_use]
pub fn is_token_field(field: &str) -> bool {
    !field.is_empty()
        && field.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '.' | '$' | '-'))
}

/// Whether the `select` of a provider names a column already : a list of names in a text, or the keys of an object.
#[must_use]
pub fn selects(select: Option<&bson::Bson>, field: &str) -> bool {
    match select {
        Some(bson::Bson::String(list)) => list.split(',').any(|name| name.trim() == field),
        Some(bson::Bson::Document(columns)) => columns.get(field).is_some_and(is_truthy),
        _ => false,
    }
}

/// The first place at or after `from` which is no blank (`\s*`).
fn after_blanks(code: &str, from: usize) -> usize {
    code[from..].char_indices().find(|(_, letter)| !letter.is_whitespace()).map_or(code.len(), |(at, _)| from + at)
}

/// Every `select :` of a text (`/select\s*:\s*/`) : where the value after it starts.
fn selects_of(code: &str) -> impl Iterator<Item = usize> + '_ {
    code.match_indices("select").filter_map(move |(at, word)| {
        let colon = after_blanks(code, at + word.len());
        code[colon..].starts_with(':').then(|| after_blanks(code, colon + 1))
    })
}

/// Where [`with_token_field`] puts the column : the object of a `select`, its text, or a `select` of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectOf {
    Object,
    Text,
    Own,
}

/// [`with_token_field`], and where it put the column.
fn token_field_change(code: &str, field: &str) -> Option<(String, SelectOf)> {
    if let Some(value) = selects_of(code).find(|value| code[*value..].starts_with('{')) {
        return Some((format!("{} {field}: 1,{}", &code[..=value], &code[value + 1..]), SelectOf::Object));
    }
    // A text between two quotes of one kind, with no quote of either kind inside (`(['"])([^'"]*)\2`).
    let text = selects_of(code).find_map(|value| {
        let quote = code[value..].chars().next().filter(|quote| matches!(quote, '\'' | '"'))?;
        let inside = value + 1;
        let end = inside + code[inside..].find(['\'', '"'])?;
        code[end..].starts_with(quote).then_some((inside, end))
    });
    if let Some((inside, end)) = text {
        let separator = if inside == end { "" } else { "," };
        return Some((format!("{}{separator}{field}{}", &code[..end], &code[end..]), SelectOf::Text));
    }
    let object = code
        .match_indices('=')
        .map(|(at, _)| after_blanks(code, at + 1))
        .find(|value| code[*value..].starts_with('{'))?;
    Some((
        format!(
            "{}\n    select: {{ {field}: 1 }}, // added by the API Security Report : carried in the token for the row scoping hooks{}",
            &code[..=object],
            &code[object + 1..]
        ),
        SelectOf::Own,
    ))
}

/// The code of a DB token generator with a column added to its `select` (`addTokenField`, the fix `ADD_TOKEN_FIELD`) :
/// into the object of the first `select: {`, else into the text of the first `select: '…'`, else as a `select` of its
/// own at the start of the object of the generator (the first `= {`). `None` for code which has no object to add it
/// to.
#[must_use]
pub fn with_token_field(code: &str, field: &str) -> Option<String> {
    token_field_change(code, field).map(|(code, _)| code)
}

/// The `select` a DB token generator has once [`with_token_field`] added `field` to its code and the code is run
/// again (its route takes `select` from the code) : the object of its `select` with `field` too, its text with
/// `field` at the end, or `{ field: 1 }`. `None` when what the generator has (`select`) is not what its code says.
#[must_use]
pub fn token_field_select(code: &str, field: &str, select: Option<&bson::Bson>) -> Option<bson::Bson> {
    use bson::Bson;
    match (token_field_change(code, field)?.1, select) {
        (SelectOf::Object, Some(Bson::Document(columns))) => {
            let mut out = bson::doc! { field: 1 };
            out.extend(columns.clone());
            Some(Bson::Document(out))
        }
        (SelectOf::Text, Some(Bson::String(list))) => {
            Some(Bson::String(if list.is_empty() { field.to_owned() } else { format!("{list},{field}") }))
        }
        (SelectOf::Own, None | Some(Bson::Null | Bson::Undefined)) => Some(Bson::Document(bson::doc! { field: 1 })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;
    use crate::security::hook_analyzer;

    /// A hook without the guard, in every language : the guard comes first in `main`, the code still reads as it did,
    /// and now as a hook which lets the internal calls through.
    #[test]
    fn the_guard_goes_to_the_top_of_main_in_every_language() {
        for family in Family::ALL {
            let code = fix_templates::row_scope_hook_code(&fix_templates::RowScopeHook {
                level: "COLLECTION".to_owned(),
                owner_column: "customer_id".to_owned(),
                identity: "authAMDB".to_owned(),
                identity_field: "_id".to_owned(),
                deny_unscopable_apis: true,
                stamp_owner_on_writes: true,
                guard_internal_calls: false,
                generated_at: Some(0),
                language: Some(family),
                ..fix_templates::RowScopeHook::default()
            });
            let language = Some(family.language().0);
            assert!(!hook_analyzer::analyze_in_now(&code, language).guards_internal_calls, "{family:?}");
            let guarded = add_internal_guard(&code, family).unwrap_or_else(|| panic!("a main in {family:?}"));
            let analysis = hook_analyzer::analyze_in_now(&guarded, language);
            assert_eq!(analysis.parse_error, None, "{family:?}\n{guarded}");
            assert!(analysis.guards_internal_calls, "{family:?}\n{guarded}");
            assert_eq!(analysis.verdict(), "SCOPES", "{family:?}\n{guarded}");
            assert_eq!(
                analysis.covered_families(),
                ["QUERY_FIND", "BODY_FIND", "STAMP_OWNER", "UNSCOPABLE"],
                "{family:?}"
            );
            // Only lines were added.
            assert!(guarded.lines().count() > code.lines().count(), "{family:?}");
            let kept: Vec<&str> = code.lines().filter(|line| !line.trim().is_empty()).collect();
            let after: Vec<&str> = guarded.lines().filter(|line| !line.trim().is_empty()).collect();
            assert!(kept.iter().all(|line| after.contains(line)), "{family:?}\n{guarded}");
        }
    }

    #[test]
    fn the_guard_is_written_at_the_indentation_of_the_body() {
        let typescript = "async function main(g) {\n    const me = g.req.auth.authAMDB._id;\n}";
        assert_eq!(
            add_internal_guard(typescript, Family::JavaScript).as_deref(),
            Some(
                "async function main(g) {\n    if (!g.req.isApiRequestFromUser) return;\n\n    const me = g.req.auth.authAMDB._id;\n}"
            )
        );
        assert_eq!(add_internal_guard("const a = 1;", Family::JavaScript), None, "no main");
    }

    #[test]
    fn an_api_which_is_public_needs_a_token() {
        let settings = "import * as T from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'report',\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n};\nmodule.exports = customApi;";
        let changed = token_access(settings).expect("changed");
        assert!(changed.contains("apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,"));
        assert_eq!(changed.replace("TOKEN_ACCESS", "IS_PUBLIC"), settings);
        assert_eq!(
            token_access("let s = { apiAccessType: 'IS_PUBLIC' };").as_deref(),
            Some("let s = { apiAccessType: 'TOKEN_ACCESS' };")
        );
        assert_eq!(token_access("let s = { apiAccessType: T.EAPIAccessType.TOKEN_ACCESS };"), None);
        // `IS_PUBLIC` elsewhere is not the access of the API.
        assert_eq!(token_access("// IS_PUBLIC\nlet s = { note: 'IS_PUBLIC' };"), None);
    }

    #[test]
    fn a_column_of_a_token_is_a_plain_name() {
        for field in ["customer_id", "a.b", "$id", "x-y", "A1"] {
            assert!(is_token_field(field), "{field}");
        }
        for field in ["", "a b", "a;b", "x}", "é"] {
            assert!(!is_token_field(field), "{field}");
        }
    }

    #[test]
    fn a_select_names_its_columns_in_a_text_or_an_object() {
        assert!(selects(Some(&bson::Bson::String("id, customer_id ,name".to_owned())), "customer_id"));
        assert!(!selects(Some(&bson::Bson::String("id,customer".to_owned())), "customer_id"));
        assert!(selects(Some(&bson::Bson::Document(doc! { "customer_id": 1 })), "customer_id"));
        assert!(!selects(Some(&bson::Bson::Document(doc! { "customer_id": 0 })), "customer_id"));
        assert!(!selects(None, "customer_id"));
        assert!(!selects(Some(&bson::Bson::Null), "customer_id"));
    }

    /// The `select` the route of the generator takes from the code the fix writes : what its YAML then says.
    #[test]
    fn the_select_of_a_generator_is_the_one_its_changed_code_says() {
        use bson::Bson;
        let object = "let g = {\n  select: { id: 1 },\n};";
        assert_eq!(
            token_field_select(object, "customer_id", Some(&Bson::Document(doc! { "id": 1 }))),
            Some(Bson::Document(doc! { "customer_id": 1, "id": 1 }))
        );
        assert_eq!(
            token_field_select("let g = { select: 'id' };", "c", Some(&Bson::String("id".to_owned()))),
            Some(Bson::String("id,c".to_owned()))
        );
        assert_eq!(
            token_field_select("let g = { select: '' };", "c", Some(&Bson::String(String::new()))),
            Some(Bson::String("c".to_owned()))
        );
        assert_eq!(
            token_field_select("let g = {\n    instance: 'mongodb',\n};", "c", Some(&Bson::Null)),
            Some(Bson::Document(doc! { "c": 1 }))
        );
        // What the generator has is not what its code says : nothing is said of it.
        assert_eq!(token_field_select(object, "c", Some(&Bson::String("id".to_owned()))), None);
        assert_eq!(token_field_select("module.exports = generator();", "c", None), None);
    }

    #[test]
    fn a_column_is_added_to_the_select_of_the_code_of_a_generator() {
        // Into the object of a `select`.
        assert_eq!(
            with_token_field("let g = {\n  select: { id: 1 },\n};", "customer_id").as_deref(),
            Some("let g = {\n  select: { customer_id: 1, id: 1 },\n};")
        );
        // Into its text, between the quotes it has; an empty one becomes the column.
        assert_eq!(
            with_token_field("let g = { select: 'id,name' };", "customer_id").as_deref(),
            Some("let g = { select: 'id,name,customer_id' };")
        );
        assert_eq!(
            with_token_field("let g = { select : \"\" };", "customer_id").as_deref(),
            Some("let g = { select : \"customer_id\" };")
        );
        // Without a `select` : one of its own, first in the object of the generator.
        assert_eq!(
            with_token_field("let g: T.X = {\n    instance: 'mongodb',\n};\nmodule.exports = g;", "customer_id")
                .as_deref(),
            Some(
                "let g: T.X = {\n    select: { customer_id: 1 }, // added by the API Security Report : carried in the token for the row scoping hooks\n    instance: 'mongodb',\n};\nmodule.exports = g;"
            )
        );
        // An object comes before a text, wherever they are; code with no object is left to the person.
        assert_eq!(
            with_token_field("a = { select: 'x' }; b = { select: { y: 1 } }", "c").as_deref(),
            Some("a = { select: 'x' }; b = { select: { c: 1, y: 1 } }")
        );
        assert_eq!(with_token_field("module.exports = generator();", "customer_id"), None);
        // A `$` in the name is a letter of the name.
        assert_eq!(with_token_field("x = { select: {} }", "$1").as_deref(), Some("x = { select: { $1: 1,} }"));
        // Blanks and line breaks around the colon; a text which another kind of quote ends is no text of a select.
        assert_eq!(with_token_field("g = {\n select\n :\t'a' }", "b").as_deref(), Some("g = {\n select\n :\t'a,b' }"));
        assert_eq!(
            with_token_field("g = { select: 'a\" }", "b").as_deref(),
            Some(
                "g = {\n    select: { b: 1 }, // added by the API Security Report : carried in the token for the row scoping hooks select: 'a\" }"
            )
        );
        assert_eq!(after_blanks("a  \n b", 1), 5);
        assert_eq!(after_blanks("a  ", 1), 3);
        assert_eq!(selects_of("select: 1, preselect :2, selected, select").collect::<Vec<_>>(), [8, 22]);
    }
}
