//! The code of a schema changed to follow its table : a property added, removed or renamed, and inside a property
//! only the keys which say what the table says (`__type`, `isPrimaryKey`, `isAutoIncrementByDB`,
//! `validations.required`, `validations.maxLength`).
//!
//! The code of a schema is a person's : it holds validations, conversions and comments of their own. It is read with
//! the parser of TypeScript, and changed by the places of what it read, nowhere else. The program `am_tools` does it
//! when the page of a table asks (`Ask::PatchSchema`) : the server finds what differs, and is given the code back.

use am_code::schema::{Column, Patched, Settle, reindented, value_code, written_key};
use swc_common::sync::Lrc;
use swc_common::{FileName, SourceMap, Spanned};
use swc_ecma_ast::{
    Decl, Expr, ImportSpecifier, ModuleDecl, ModuleItem, ObjectLit, Pat, Program, Prop, PropName, PropOrSpread, Stmt,
};
use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax};

/// A key of an object of the code, with its places.
#[derive(Debug, Clone)]
struct Key<'a> {
    name: String,
    /// The name as written (`'a b'`, `name`).
    key: (usize, usize),
    value: &'a Expr,
    /// The whole of `key: value`.
    whole: (usize, usize),
}

/// The object an expression is, through the casts TypeScript writes around one (`<ISchemaProperty>{ ... }`).
fn object_of(expression: &Expr) -> Option<&ObjectLit> {
    match expression {
        Expr::Object(object) => Some(object),
        Expr::TsTypeAssertion(cast) => object_of(&cast.expr),
        Expr::TsAs(cast) => object_of(&cast.expr),
        Expr::TsSatisfies(cast) => object_of(&cast.expr),
        Expr::TsConstAssertion(cast) => object_of(&cast.expr),
        Expr::Paren(inner) => object_of(&inner.expr),
        _ => None,
    }
}

/// A place of the code as the index of its byte.
fn at(start: u32, position: swc_common::BytePos) -> usize {
    position.0.saturating_sub(start) as usize
}

/// The keys of an object, in their order : spreads and methods are no keys.
fn keys_of(object: &ObjectLit, start: u32) -> Vec<Key<'_>> {
    let mut keys = Vec::new();
    for prop in &object.props {
        let PropOrSpread::Prop(prop) = prop else { continue };
        let Prop::KeyValue(pair) = &**prop else { continue };
        let name = match &pair.key {
            PropName::Ident(ident) => ident.sym.to_string(),
            PropName::Str(text) => text.value.to_string_lossy().into_owned(),
            PropName::Num(number) => number.value.to_string(),
            _ => continue,
        };
        let key_span = pair.key.span();
        let value_span = pair.value.span();
        keys.push(Key {
            name,
            key: (at(start, key_span.lo), at(start, key_span.hi)),
            value: &pair.value,
            whole: (at(start, key_span.lo), at(start, value_span.hi)),
        });
    }
    keys
}

/// The code read : its text, and the object the schema is.
struct Code<'a> {
    text: &'a str,
    start: u32,
    object: ObjectLit,
}

/// Parses the code of a schema : its items, and the place its text starts at.
fn parse(text: &str) -> Result<(Vec<ModuleItem>, u32), String> {
    let map: Lrc<SourceMap> = Lrc::default();
    let file = map.new_source_file(Lrc::new(FileName::Custom("schema.ts".to_owned())), text.to_owned());
    let mut parser = Parser::new(Syntax::Typescript(TsSyntax::default()), StringInput::from(&*file), None);
    let items = match parser.parse_program() {
        Ok(Program::Module(module)) => module.body,
        Ok(Program::Script(script)) => script.body.into_iter().map(ModuleItem::Stmt).collect(),
        Err(error) => return Err(format!("The code of the schema can not be read : {:?}", error.kind())),
    };
    Ok((items, file.start_pos.0))
}

/// Reads the code of a schema : the object of `let schema = { ... }`.
fn read(text: &str) -> Result<Code<'_>, String> {
    let (items, start) = parse(text)?;
    for item in items {
        let ModuleItem::Stmt(Stmt::Decl(Decl::Var(declaration))) = item else { continue };
        for declarator in declaration.decls {
            let Pat::Ident(name) = &declarator.name else { continue };
            if name.id.sym != *"schema" {
                continue;
            }
            if let Some(object) = declarator.init.as_deref().and_then(object_of) {
                return Ok(Code { text, start, object: object.clone() });
            }
        }
    }
    Err("The code of the schema declares no `schema` object : it is changed by hand.".to_owned())
}

/// The changes of the text of the code, applied from the last one.
#[derive(Debug, Default)]
struct Edits {
    edits: Vec<(usize, usize, String)>,
}

impl Edits {
    fn replace(&mut self, from: usize, to: usize, text: impl Into<String>) {
        self.edits.push((from, to, text.into()));
    }

    /// The text with every edit : from the last place to the first, a removal before an insertion at its start,
    /// insertions at one place in the order they were made.
    fn apply(self, text: &str) -> String {
        let mut numbered: Vec<(usize, (usize, usize, String))> = self.edits.into_iter().enumerate().collect();
        numbered.sort_by(|(left_order, left), (right_order, right)| {
            right.0.cmp(&left.0).then(right.1.cmp(&left.1)).then(right_order.cmp(left_order))
        });
        let mut written = text.to_owned();
        for (_, (from, to, replacement)) in numbered {
            if from <= to && to <= written.len() && written.is_char_boundary(from) && written.is_char_boundary(to) {
                written.replace_range(from..to, &replacement);
            }
        }
        written
    }
}

/// The spaces at the start of the line a place is on.
fn indent_at(text: &str, place: usize) -> String {
    let line = text[..place].rfind('\n').map_or(0, |at| at + 1);
    text[line..].chars().take_while(|character| *character == ' ' || *character == '\t').collect()
}

/// The place of the comma after a key, when one follows it.
fn comma_after(text: &str, key: &Key<'_>) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut after = key.whole.1;
    while after < bytes.len() && bytes[after].is_ascii_whitespace() {
        after += 1;
    }
    (after < bytes.len() && bytes[after] == b',').then_some(after)
}

/// Removes keys of an object and adds others after its last key that stays, in the way the object writes its keys.
fn edit_object(text: &str, object: &ObjectLit, start: u32, removed: &[String], added: &[String], edits: &mut Edits) {
    let keys = keys_of(object, start);
    let bytes = text.as_bytes();
    let gone = |key: &Key<'_>| removed.contains(&key.name);
    let kept_last = keys.iter().rposition(|key| !gone(key));
    // The keys removed after the last one which stays go with the comma of that one : nothing is left behind it.
    let tail_from = kept_last.map_or(0, |at| at + 1);
    let tail_removed = tail_from < keys.len() && keys[tail_from..].iter().all(gone);
    for (at, key) in keys.iter().enumerate() {
        if !gone(key) || (tail_removed && at >= tail_from) {
            continue;
        }
        let mut from = key.whole.0;
        let line = text[..from].rfind('\n').map_or(0, |line| line + 1);
        let alone = text[line..from].trim().is_empty();
        let mut to = comma_after(text, key).map_or(key.whole.1, |comma| comma + 1);
        let mut end = to;
        while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'\t') {
            end += 1;
        }
        if alone && end < bytes.len() && bytes[end] == b'\n' {
            from = line;
            to = end + 1;
        }
        edits.replace(from, to, "");
    }
    let close = at(start, object.span.hi).saturating_sub(1);
    if tail_removed {
        let from = kept_last.map_or_else(|| keys[0].whole.0, |at| keys[at].whole.1);
        let to = keys.last().map_or(from, |last| comma_after(text, last).map_or(last.whole.1, |comma| comma + 1));
        edits.replace(from, to, "");
    }
    if added.is_empty() {
        return;
    }
    match kept_last.map(|at| &keys[at]) {
        Some(anchor) => {
            let indent = indent_at(text, anchor.whole.0);
            let one_line = !text[at(start, object.span.lo)..close].contains('\n');
            // An object which ends its keys with a comma keeps doing so.
            let trailing = !tail_removed && keys.last().is_some_and(|last| comma_after(text, last).is_some());
            let place = if trailing {
                comma_after(text, anchor).map_or(anchor.whole.1, |comma| comma + 1)
            } else {
                anchor.whole.1
            };
            let mut written = String::new();
            for (number, line) in added.iter().enumerate() {
                if number == 0 && !trailing {
                    written.push(',');
                }
                if one_line {
                    written.push(' ');
                    written.push_str(line);
                } else {
                    written.push('\n');
                    written.push_str(&indent);
                    written.push_str(&reindented(line, &indent));
                }
                if trailing || number + 1 < added.len() {
                    written.push(',');
                }
            }
            edits.replace(place, place, written);
        }
        None => {
            let outer = indent_at(text, close);
            let indent = format!("{outer}    ");
            let body: Vec<String> = added.iter().map(|line| format!("{indent}{}", reindented(line, &indent))).collect();
            let from = keys.first().map_or(close, |first| first.whole.0.min(close));
            let from = text[..from].rfind('{').map_or(from, |brace| brace + 1).max(at(start, object.span.lo) + 1);
            edits.replace(from, close, format!("\n{}\n{outer}", body.join(",\n")));
        }
    }
}

/// Sets a key of an object of the code : its value replaced, or the key added.
fn set_key(edits: &mut Edits, adds: &mut Vec<String>, keys: &[Key<'_>], name: &str, value: &str) {
    match keys.iter().find(|key| key.name == name) {
        Some(key) => edits.replace(key.whole.0, key.whole.1, format!("{}: {value}", written_key(name))),
        None => adds.push(format!("{}: {value}", written_key(name))),
    }
}

/// The code of a schema changed to say what its table says : `differences` are the ones to settle, `columns` what
/// the table says, `renames` the columns the table renamed (`from`, `to`) : their properties keep what they say.
pub fn patched(
    code: &str,
    columns: &[Column],
    differences: &[Settle],
    renames: &[(String, String)],
) -> Result<Patched, String> {
    let read = read(code)?;
    let text = read.text;
    let keys = keys_of(&read.object, read.start);
    let mut edits = Edits::default();
    let mut added: Vec<String> = Vec::new();
    let mut removed: Vec<String> = Vec::new();
    let mut changed: Vec<String> = Vec::new();
    // A property renamed with its column keeps what it says : a property missing under the new name and one too
    // many under the old name are that rename.
    let mut settled: Vec<&str> = Vec::new();
    for (from, to) in renames {
        let missing =
            differences.iter().any(|difference| difference.what == "missingInSchema" && &difference.field == to);
        let Some(key) = keys.iter().find(|key| &key.name == from) else { continue };
        if !missing || keys.iter().any(|key| &key.name == to) {
            continue;
        }
        edits.replace(key.key.0, key.key.1, written_key(to));
        changed.push(format!("'{from}' renamed '{to}'"));
        settled.push(to);
        settled.push(from);
    }
    for difference in differences {
        if settled.contains(&difference.field.as_str()) {
            continue;
        }
        let column = columns.iter().find(|column| column.name == difference.field);
        let key = keys.iter().find(|key| key.name == difference.field);
        match (difference.what.as_str(), column, key) {
            ("missingInSchema", Some(column), None) => {
                added.push(format!("{}: {}", written_key(&column.name), value_code(column)));
                changed.push(format!("'{}' added", column.name));
            }
            ("missingInTable", _, Some(key)) => {
                removed.push(key.name.clone());
                changed.push(format!("'{}' removed", key.name));
            }
            _ => {}
        }
    }
    // The properties which differ in what they say : changed key by key in an object, made again when they are one
    // type.
    let mut fields: Vec<&str> = Vec::new();
    for difference in differences {
        let settles = !matches!(difference.what.as_str(), "missingInSchema" | "missingInTable");
        if settles && !fields.contains(&difference.field.as_str()) && !settled.contains(&difference.field.as_str()) {
            fields.push(difference.field.as_str());
        }
    }
    for field in fields {
        let (Some(column), Some(key)) =
            (columns.iter().find(|column| column.name == field), keys.iter().find(|key| key.name == field))
        else {
            continue;
        };
        let whats: Vec<&str> = differences
            .iter()
            .filter(|difference| difference.field == field)
            .map(|difference| difference.what.as_str())
            .collect();
        let typed = object_of(key.value)
            .filter(|object| keys_of(object, read.start).iter().any(|inner| inner.name == "__type"));
        let Some(object) = typed else {
            let value = reindented(&value_code(column), &indent_at(text, key.whole.0));
            edits.replace(key.whole.0, key.whole.1, format!("{}: {value}", written_key(field)));
            changed.push(format!("'{field}' : {}", whats.join(", ")));
            continue;
        };
        let inner = keys_of(object, read.start);
        let mut adds: Vec<String> = Vec::new();
        let mut drops: Vec<String> = Vec::new();
        for what in &whats {
            match *what {
                "type" => set_key(&mut edits, &mut adds, &inner, "__type", &format!("EType.{}", column.etype)),
                "primaryKey" | "autoIncrement" => {
                    let (name, on) = if *what == "primaryKey" {
                        ("isPrimaryKey", column.primary_key)
                    } else {
                        ("isAutoIncrementByDB", column.auto_increment)
                    };
                    if on {
                        set_key(&mut edits, &mut adds, &inner, name, "true");
                    } else {
                        drops.push(name.to_owned());
                    }
                }
                _ => {}
            }
        }
        let wants_required = whats.contains(&"required");
        let wants_length = whats.contains(&"maxLength");
        if wants_required || wants_length {
            match inner.iter().find(|key| key.name == "validations").and_then(|key| object_of(key.value)) {
                Some(validations) => {
                    let checks = keys_of(validations, read.start);
                    let mut more: Vec<String> = Vec::new();
                    if wants_required && (column.required || checks.iter().any(|key| key.name == "required")) {
                        set_key(
                            &mut edits,
                            &mut more,
                            &checks,
                            "required",
                            if column.required { "true" } else { "false" },
                        );
                    }
                    if wants_length && let Some(length) = column.max_length {
                        set_key(&mut edits, &mut more, &checks, "maxLength", &length.to_string());
                    }
                    edit_object(text, validations, read.start, &[], &more, &mut edits);
                }
                None => {
                    let mut said = Vec::new();
                    if wants_required && column.required {
                        said.push("required: true".to_owned());
                    }
                    if wants_length && let Some(length) = column.max_length {
                        said.push(format!("maxLength: {length}"));
                    }
                    if !said.is_empty() {
                        adds.push(format!("validations: <IPropertyValidation>{{ {} }}", said.join(", ")));
                    }
                }
            }
        }
        edit_object(text, object, read.start, &drops, &adds, &mut edits);
        changed.push(format!("'{field}' : {}", whats.join(", ")));
    }
    edit_object(text, &read.object, read.start, &removed, &added, &mut edits);
    let mut code = edits.apply(text);
    if !changed.is_empty() {
        code = with_imports(&code)
            .map_err(|error| format!("The schema could not be changed safely ({error}) : change it by hand."))?;
    }
    // What was written is read again : a change which breaks the code is no change.
    read_again(&code)?;
    Ok(Patched { code, changed })
}

/// The names of `types` a change of a schema writes (`<ISchemaProperty>`, `EType.number`, `<IPropertyValidation>`).
const WRITTEN_TYPES: [&str; 3] = ["EType", "ISchemaProperty", "IPropertyValidation"];

/// The code with every name a change writes imported from `types`, used or not : added to the first import of names
/// from `types`, or imported on a line of its own at the top when the code has none.
fn with_imports(code: &str) -> Result<String, String> {
    let (items, start) = parse(code)?;
    let mut imported: Vec<String> = Vec::new();
    let mut after_last: Option<usize> = None;
    for item in &items {
        let ModuleItem::ModuleDecl(ModuleDecl::Import(import)) = item else { continue };
        let mut last_named = None;
        for specifier in &import.specifiers {
            match specifier {
                ImportSpecifier::Named(named) => {
                    imported.push(named.local.sym.to_string());
                    last_named = Some(named.span.hi);
                }
                ImportSpecifier::Default(default) => imported.push(default.local.sym.to_string()),
                ImportSpecifier::Namespace(namespace) => imported.push(namespace.local.sym.to_string()),
            }
        }
        if after_last.is_none() && !import.type_only && import.src.value.to_string_lossy() == "types" {
            after_last = last_named.map(|hi| at(start, hi));
        }
    }
    let missing: Vec<&str> =
        WRITTEN_TYPES.into_iter().filter(|name| !imported.iter().any(|seen| seen == name)).collect();
    if missing.is_empty() {
        return Ok(code.to_owned());
    }
    let mut written = code.to_owned();
    match after_last.filter(|place| written.is_char_boundary(*place)) {
        Some(place) => written.insert_str(place, &format!(", {}", missing.join(", "))),
        None => written.insert_str(0, &format!("import {{ {} }} from 'types';\n", missing.join(", "))),
    }
    Ok(written)
}

/// Reads changed code again, to be sure it still is a schema.
fn read_again(code: &str) -> Result<(), String> {
    read(code)
        .map(|_| ())
        .map_err(|error| format!("The schema could not be changed safely ({error}) : change it by hand."))
}

/// The keys of the object of a schema, in their order : what the tests read the code of a schema with.
///
/// # Errors
///
/// Code which declares no `schema` object, in words.
pub fn keys(code: &str) -> Result<Vec<String>, String> {
    let read = read(code)?;
    Ok(keys_of(&read.object, read.start).into_iter().map(|key| key.name).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';
import * as T from 'types';

let name: string = 'orders'; // Folder name of this schema in git. It has to be unique.

let schema: ISchemaType = {
    id: <ISchemaProperty>{
        __type: EType.number,
        isPrimaryKey: true,
        isAutoIncrementByDB: true
    },
    // Who bought it.
    email: <ISchemaProperty>{
        __type: EType.string,
        validations: <IPropertyValidation>{
            required: true,
            maxLength: 100,
            validatorFun: (value) => value.includes('@')
        },
        conversions: { toLowerCase: true }
    },
    note: EType.string,
    old: EType.number,
    total: EType.string
};

module.exports = { name, schema };";

    fn columns() -> Vec<Column> {
        let column =
            |name: &str, etype: &str| Column { name: name.to_owned(), etype: etype.to_owned(), ..Column::default() };
        vec![
            Column { primary_key: true, auto_increment: true, ..column("id", "number") },
            Column { required: true, max_length: Some(255), ..column("email", "string") },
            column("note", "string"),
            Column { required: true, ..column("total", "number") },
            Column { max_length: Some(20), ..column("code", "string") },
        ]
    }

    fn settle(differences: &[(&str, &str)]) -> Vec<Settle> {
        differences
            .iter()
            .map(|(field, what)| Settle { field: (*field).to_owned(), what: (*what).to_owned() })
            .collect()
    }

    #[test]
    fn the_code_of_a_schema_follows_its_table_and_keeps_what_the_person_wrote() {
        // What differs between the table and the schema (the server finds it).
        let found = settle(&[
            ("email", "maxLength"),
            ("total", "type"),
            ("total", "required"),
            ("code", "missingInSchema"),
            ("old", "missingInTable"),
        ]);
        let made = patched(CODE, &columns(), &found, &[]).expect("a patch");
        let code = &made.code;
        assert!(code.contains("maxLength: 255,\n            validatorFun: (value) => value.includes('@')"), "{code}");
        assert!(code.contains("conversions: { toLowerCase: true }"), "{code}");
        assert!(code.contains("// Who bought it."), "{code}");
        assert!(!code.contains("old:"), "{code}");
        assert!(code.contains("    total: <ISchemaProperty>{\n        __type: EType.number,\n        validations: <IPropertyValidation>{\n            required: true\n        }\n    },"), "{code}");
        assert!(code.contains("    code: <ISchemaProperty>{\n        __type: EType.string,\n        validations: <IPropertyValidation>{\n            maxLength: 20\n        }\n    }\n};"), "{code}");
        assert_eq!(made.changed.len(), 4, "{:?}", made.changed);
        assert_eq!(keys(code).expect("a schema"), ["id", "email", "note", "total", "code"]);
        // Every name it writes was imported already : the imports stay as they were.
        assert!(code.starts_with("import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n"), "{code}");
    }

    #[test]
    fn a_change_imports_the_names_it_writes_from_types() {
        let without = CODE.replacen(", IPropertyValidation }", " }", 1);
        let found = settle(&[("code", "missingInSchema")]);
        let made = patched(&without, &columns(), &found, &[]).expect("a patch");
        assert!(made.code.starts_with("import { ISchemaType, EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n"), "{}", made.code);
        // Imported even when no line of the change uses it : a property removed.
        let found = settle(&[("note", "missingInTable")]);
        let made = patched(&without, &columns(), &found, &[]).expect("a patch");
        assert!(made.code.contains("ISchemaProperty, IPropertyValidation } from 'types';"), "{}", made.code);
        // Nothing to change : the code stays as it was.
        let made = patched(&without, &columns(), &[], &[]).expect("a patch");
        assert_eq!(made.code, without);
        // Only a namespace from `types` : the names get a line of their own.
        let spaced = "import * as T from 'types';\nlet schema = { a: EType.string };\nmodule.exports = { schema };";
        let columns = vec![Column { name: "b".to_owned(), etype: "number".to_owned(), ..Column::default() }];
        let made = patched(spaced, &columns, &settle(&[("b", "missingInSchema")]), &[]).expect("a patch");
        assert!(
            made.code.starts_with(
                "import { EType, ISchemaProperty, IPropertyValidation } from 'types';\nimport * as T from 'types';\n"
            ),
            "{}",
            made.code
        );
    }

    #[test]
    fn a_property_renamed_with_its_column_keeps_what_it_says() {
        let mut renamed = columns();
        renamed[1].name = "mail".to_owned();
        renamed[1].max_length = Some(100);
        let found = settle(&[
            ("mail", "missingInSchema"),
            ("total", "type"),
            ("total", "required"),
            ("code", "missingInSchema"),
            ("email", "missingInTable"),
            ("old", "missingInTable"),
        ]);
        let made = patched(CODE, &renamed, &found, &[("email".to_owned(), "mail".to_owned())]).expect("a patch");
        assert!(
            made.code.contains("    mail: <ISchemaProperty>{\n        __type: EType.string,\n        validations"),
            "{}",
            made.code
        );
        assert!(made.code.contains("validatorFun"), "{}", made.code);
        assert!(made.changed.iter().any(|line| line.contains("renamed")));
    }

    #[test]
    fn a_property_of_one_type_becomes_an_object_when_it_says_more() {
        let code = "let schema = { a: EType.string, b: EType.number };\nmodule.exports = { schema };";
        let columns =
            vec![Column { name: "a".to_owned(), etype: "string".to_owned(), required: true, ..Column::default() }];
        let found = settle(&[("a", "required"), ("b", "missingInTable")]);
        let made = patched(code, &columns, &found, &[]).expect("a patch");
        assert!(
            made.code.starts_with(
                "import { EType, ISchemaProperty, IPropertyValidation } from 'types';\nlet schema = { a: <ISchemaProperty>{"
            ),
            "{}",
            made.code
        );
        assert!(!made.code.contains(" b:"), "{}", made.code);
        assert_eq!(keys(&made.code).expect("a schema"), ["a"]);
        assert!(patched("let other = 1;", &columns, &found, &[]).is_err());
        assert!(keys("let other = 1;").is_err());
    }
}
