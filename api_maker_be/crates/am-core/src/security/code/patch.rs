//! Small changes of the code of an account, made by the fixes of the report : the guard of the internal calls put at
//! the top of `main` of a hook, in the words of its language, and the access of an API turned to a token in its
//! settings. Each is the smallest change which does it : the rest of the code stays as it was written.

use std::ops::Range;

use am_sandbox::Family;
use am_value::js::value::is_truthy;
use bson::Bson;

use super::lexer::Kind;
use super::reader::{Source, norm};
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

/// How wide a value of a setting may be on its line.
const WIDTH: usize = 116;

/// A value as the settings (TypeScript) write it, `indent` blanks from the left : `{ column: 'user_id' }`, each key on its
/// own line when it is a long one.
#[must_use]
pub fn literal(value: &Bson, indent: usize) -> String {
    let quoted = |text: &str| {
        let text = text.replace('\\', "\\\\").replace('\'', "\\'").replace('\n', "\\n").replace('\r', "\\r");
        format!("'{text}'")
    };
    let is_name = |key: &str| {
        !key.is_empty()
            && !key.starts_with(|letter: char| letter.is_ascii_digit())
            && key.chars().all(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '_' | '$'))
    };
    match value {
        Bson::String(text) => quoted(text),
        Bson::Array(items) => {
            format!("[{}]", items.iter().map(|item| literal(item, indent)).collect::<Vec<_>>().join(", "))
        }
        Bson::Document(fields) if !fields.is_empty() => {
            let field = |indent: usize| {
                fields
                    .iter()
                    .map(|(key, value)| {
                        format!("{}: {}", if is_name(key) { key.clone() } else { quoted(key) }, literal(value, indent))
                    })
                    .collect::<Vec<_>>()
            };
            let on_a_line = format!("{{ {} }}", field(0).join(", "));
            if indent + on_a_line.len() <= WIDTH && !on_a_line.contains('\n') {
                return on_a_line;
            }
            let inner = " ".repeat(indent + 4);
            let lines: Vec<String> = field(indent + 4).iter().map(|field| format!("{inner}{field},\n")).collect();
            format!("{{\n{}{}}}", lines.concat(), " ".repeat(indent))
        }
        Bson::Document(_) => "{}".to_owned(),
        other => am_value::json::to_string(other),
    }
}

/// A value of a setting as code : an access by its enum, with the types as the code of the settings imports them
/// (`T.EAPIAccessType.TOKEN_ACCESS`), anything else as [`literal`].
#[must_use]
pub fn setting_value(code: Option<&str>, key: &str, value: &Bson) -> String {
    if let (true, Some(access)) = (key == "apiAccessType", value.as_str()) {
        // `import * as T from 'types'` : the name before `from`.
        let module = code.map_or(Some("T".to_owned()), |code| {
            let source = Source::read(code, Family::JavaScript);
            let from = (2..source.tokens.len()).find(|at| {
                source.tokens[*at].is_name("from") && source.at(at + 1).is_some_and(|module| module.value == "types")
            })?;
            let is_whole = source.tokens[from - 2].is_name("as");
            is_whole.then(|| source.tokens[from - 1].text.clone())
        });
        return match module {
            Some(types) => format!("{types}.EAPIAccessType.{access}"),
            None => format!("<any>{}", literal(value, 0)),
        };
    }
    literal(value, 4)
}

/// The object the code of settings exports : `module.exports = { … }`, or the object of the name it exports.
fn exported_object(source: &Source<'_>) -> Option<Range<usize>> {
    let assignments = source.assignments();
    let exported = assignments
        .iter()
        .find(|assignment| {
            assignment
                .chain
                .as_ref()
                .is_some_and(|chain| chain.path.len() == 2 && chain.path[0] == "module" && chain.path[1] == "exports")
        })
        .map(|assignment| source.skip_casts(&assignment.value))?;
    // `module.exports = <T.IInstanceApiSettingsTypes>{ … }` : the cast of TypeScript before the value.
    let after_cast = |exported: Range<usize>| match source.tokens.get(exported.start) {
        Some(cast) if cast.is("<") => {
            let after =
                exported.clone().find(|at| source.tokens[*at].is(">") && source.tokens[*at].depth == cast.depth);
            after.map_or(exported.start, |at| source.significant(at + 1))..exported.end
        }
        _ => exported,
    };
    let exported = after_cast(exported);
    let first = source.tokens.get(exported.start)?;
    if first.is("{") {
        return Some(exported);
    }
    let name = (first.kind == Kind::Ident).then(|| norm(&first.text))?;
    assignments
        .iter()
        .filter(|assignment| {
            assignment.name.as_ref() == Some(&name)
                || assignment.chain.as_ref().is_some_and(|chain| chain.path.len() == 1 && chain.path[0] == name)
        })
        .map(|assignment| source.skip_casts(&assignment.value))
        .find(|value| source.tokens.get(value.start).is_some_and(|open| open.is("{")))
}

/// The code of settings with some of them written, each with its value as code ([`literal`]) : in the place of the value the
/// code has, else after the last setting. The rest of the code stays as it is. `None` for code which exports no object
/// that can be seen.
#[must_use]
pub fn with_settings(code: &str, settings: &[(&str, String)]) -> Option<String> {
    settings.iter().try_fold(code.to_owned(), |code, (name, value)| with_setting(&code, name, value))
}

fn with_setting(code: &str, name: &str, value: &str) -> Option<String> {
    let source = Source::read(code, Family::JavaScript);
    let object = exported_object(&source)?;
    set_in(code, &source, &object, name, value)
}

/// The code of an object (the keys of a secret) with one key more, below the objects `path` names, which are made when
/// they are not there. `None` when there is such a key already, or no object that can be seen.
#[must_use]
pub fn with_key(code: &str, path: &[&str], name: &str, value: &str) -> Option<String> {
    let source = Source::read(code, Family::JavaScript);
    let mut object = exported_object(&source)?;
    for (at, step) in path.iter().enumerate() {
        let entries = source.entries(&object)?;
        let Some(below) = entries.into_iter().find(|entry| entry.key.as_ref() == Some(&norm(step))) else {
            // `common: { apiToken: '…' }`
            let made = path[at + 1..]
                .iter()
                .rev()
                .fold(format!("{{ {name}: {value} }}"), |inner, step| format!("{{ {step}: {inner} }}"));
            return set_in(code, &source, &object, step, &made);
        };
        object = source.skip_casts(&below.value);
        if !source.tokens.get(object.start).is_some_and(|open| open.is("{")) {
            return None;
        }
    }
    let is_there = source.entries(&object)?.iter().any(|entry| entry.key.as_ref() == Some(&norm(name)));
    if is_there { None } else { set_in(code, &source, &object, name, value) }
}

/// The code with a key of one of its objects set : its value written in the place of the one it has, or after the last
/// key.
fn set_in(code: &str, source: &Source<'_>, object: &Range<usize>, name: &str, value: &str) -> Option<String> {
    let tokens = &source.tokens;
    let wanted = norm(name);
    if let Some(entry) = source.entries(object)?.into_iter().find(|entry| entry.key.as_ref() == Some(&wanted)) {
        let (first, last) = (tokens.get(entry.value.start)?, tokens.get(entry.value.end.checked_sub(1)?)?);
        return Some(format!("{}{value}{}", &code[..first.start], &code[last.end..]));
    }
    let close = tokens.get(source.closing(object.start)).filter(|close| close.is("}"))?;
    let last = tokens.get(source.significant_before(source.closing(object.start))?)?;
    let comma = if last.is(",") || last.is("{") { "" } else { "," };
    let line_start = code[..close.start].rfind('\n').map_or(0, |at| at + 1);
    if code[line_start..close.start].trim().is_empty() && line_start > last.end {
        // As deep as the first setting is, else one step into the object.
        let first = tokens.get(source.significant(object.start + 1)).filter(|first| first.start < close.start);
        let indent = first
            .map(|first| (code[..first.start].rfind('\n').map_or(0, |at| at + 1), first.start))
            .map(|(from, to)| &code[from..to])
            .filter(|indent| indent.trim().is_empty())
            .map_or_else(|| format!("{}    ", &code[line_start..close.start]), str::to_owned);
        return Some(format!(
            "{}{comma}{}{indent}{name}: {value},\n{}",
            &code[..last.end],
            &code[last.end..line_start],
            &code[line_start..]
        ));
    }
    let end = if code[..close.start].ends_with(' ') { "" } else { " " };
    Some(format!("{}{comma} {name}: {value}{end}{}", &code[..last.end], code[last.end..].trim_start_matches(',')))
}

/// Whether the code can ask for a secret of the account in the place of the literal which starts at `start` (in bytes) : it
/// is in `main` (or another function which is given `g`), which waits for its calls. Elsewhere (a constant of the file) it
/// is moved by hand.
#[must_use]
pub fn can_ask_there(code: &str, family: Family, start: usize) -> bool {
    let source = Source::read(code, family);
    let tokens = &source.tokens;
    let Some(at) = tokens.iter().position(|token| token.start == start && token.is_literal()) else { return false };
    let methods = source.methods();
    let Some(function) = methods.iter().find(|method| method.body.contains(&at)) else { return false };
    let has_root = function
        .parameters
        .iter()
        .any(|parameter| matches!(parameter, super::methods::Parameter::Name(name) if *name == source.root));
    // `async` stands in the statement which declares the function, before its body.
    let mut declared = source.statement_start(function.at)..function.body.start;
    let waits = declared.any(|at| tokens[at].is_name("async"));
    // A function inside the function (a callback) has its own way to wait : nothing is guessed there.
    let is_inside_another =
        (function.body.start..at).any(|before| tokens[before].is("=>") || tokens[before].is_name("function"));
    has_root && waits && !is_inside_another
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
    fn a_setting_is_written_into_the_settings_which_are_there() {
        let owner = literal(&Bson::Document(doc! { "column": "user_id", "identity": "authAMDB._id" }), 4);
        assert_eq!(owner, "{ column: 'user_id', identity: 'authAMDB._id' }");
        let settings = "import * as T from 'types';\n\nlet settings: T.IInstanceApiSettingsTypes = {\n    name: 'orders', // kept\n    acceptOnlyEncryptedData: true,\n    // more\n};\nmodule.exports = settings;\n";
        let changes = [("rowAccess", literal(&Bson::from("owner"), 4)), ("rowOwner", owner)];
        let changed = with_settings(settings, &changes).expect("changed");
        assert_eq!(
            changed,
            "import * as T from 'types';\n\nlet settings: T.IInstanceApiSettingsTypes = {\n    name: 'orders', // kept\n    acceptOnlyEncryptedData: true,\n    // more\n    rowAccess: 'owner',\n    rowOwner: { column: 'user_id', identity: 'authAMDB._id' },\n};\nmodule.exports = settings;\n"
        );
        // Once more with another value : in its place.
        let again = with_settings(&changed, &[("rowAccess", "'shared'".to_owned())]).expect("changed");
        assert_eq!(again, changed.replace("rowAccess: 'owner'", "rowAccess: 'shared'"));
        // The last setting without a comma, an object on one line, one which is exported as it is, an empty one.
        for (before, after) in [
            ("const s = {\n  a: 1\n};\nmodule.exports = s;", "const s = {\n  a: 1,\n  b: 2,\n};\nmodule.exports = s;"),
            ("module.exports = { a: 1 };", "module.exports = { a: 1, b: 2 };"),
            ("module.exports = {\n};", "module.exports = {\n    b: 2,\n};"),
            ("module.exports = <any>{ a: { b: 1 } };", "module.exports = <any>{ a: { b: 1 }, b: 2 };"),
        ] {
            assert_eq!(with_settings(before, &[("b", "2".to_owned())]).as_deref(), Some(after), "{before}");
        }
        assert_eq!(with_settings("module.exports = make();", &[("b", "2".to_owned())]), None);
        // An access is written by its enum, as the code imports the types.
        let access = Bson::from("TOKEN_ACCESS");
        for (code, expected) in [
            (None, "T.EAPIAccessType.TOKEN_ACCESS"),
            (Some("import * as T from 'types';"), "T.EAPIAccessType.TOKEN_ACCESS"),
            (Some("import * as Types from \"types\";\nmodule.exports = {};"), "Types.EAPIAccessType.TOKEN_ACCESS"),
            (Some("module.exports = {};"), "<any>'TOKEN_ACCESS'"),
        ] {
            assert_eq!(setting_value(code, "apiAccessType", &access), expected, "{code:?}");
        }
        assert_eq!(setting_value(None, "authProviders", &Bson::Array(vec![Bson::from("people")])), "['people']");
        // A long value takes lines of its own.
        let long = literal(
            &Bson::Document(doc! { "through": { "column": "a".repeat(60), "table": "b".repeat(60) }, "it's": 1 }),
            4,
        );
        assert!(
            long.starts_with("{\n        through: {\n            column: 'aaa")
                && long.ends_with("\n        'it\\'s': 1,\n    }"),
            "{long}"
        );
    }

    #[test]
    fn a_key_is_added_to_the_keys_of_a_secret() {
        let code = "const secret = {\n    common: {\n        mysql: 'mysql://x',\n    },\n};\nmodule.exports = secret;";
        assert_eq!(
            with_key(code, &["common"], "apiToken", "'t'").as_deref(),
            Some(
                "const secret = {\n    common: {\n        mysql: 'mysql://x',\n        apiToken: 't',\n    },\n};\nmodule.exports = secret;"
            )
        );
        // Not there, there under a name which reads the same, and no object.
        assert_eq!(
            with_key("module.exports = { a: 1 };", &["common"], "apiToken", "'t'").as_deref(),
            Some("module.exports = { a: 1, common: { apiToken: 't' } };")
        );
        assert_eq!(with_key(code, &["common"], "my_sql", "'t'"), None);
        assert_eq!(with_key("module.exports = { common: 5 };", &["common"], "a", "'t'"), None);
    }

    #[test]
    fn a_secret_is_asked_for_only_where_the_code_can_wait_for_it() {
        for (family, code, expected) in [
            (Family::JavaScript, "async function main(g) {\n  const key = 'S3CR3T';\n}", true),
            (Family::JavaScript, "const main = async (g) => {\n  call('S3CR3T');\n};", true),
            (Family::JavaScript, "const key = 'S3CR3T';\nasync function main(g) {}", false),
            (Family::JavaScript, "function main(g) {\n  const key = 'S3CR3T';\n}", false),
            (Family::JavaScript, "async function main(g) {\n  rows.map(row => sign(row, 'S3CR3T'));\n}", false),
            (
                Family::JavaScript,
                "async function sign(row) {\n  return hash(row, 'S3CR3T');\n}\nasync function main(g) {}",
                false,
            ),
        ] {
            assert_eq!(can_ask_there(code, family, code.find("'S3CR3T'").expect("the literal")), expected, "{code}");
        }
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
