//! Collections of MongoDB : the commands which make the collection of a design, the script of the shell they are
//! written as, and the commands a script of the shell holds.
//!
//! A design is a collection with checks on its fields (`$jsonSchema`) : the type of each field, whether it has to be
//! there, its limits, the values it takes. Its options make a capped, a time series or a clustered collection. Its
//! indexes are made after it, one command each.
//!
//! A script is read the way a person writes it in `mongosh` :
//!
//! ```js
//! db.createCollection("users", { validator: { $jsonSchema: { required: ["email"] } } });
//! db.users.createIndex({ email: 1 }, { unique: true });
//! db.getCollection("users").insertOne({ email: "a@b.c", at: ISODate("2026-01-01T00:00:00Z") });
//! db.runCommand({ collMod: "users", validationLevel: "moderate" });
//! { "create": "logs", "capped": true, "size": 1048576 }
//! ```
//!
//! Each statement is one command of the server : nothing of it runs in this process but the reading of its values.

use bson::{Bson, Document, doc};

use crate::Kind;
use crate::design::{Column, Index, Table};
use crate::types;

/// The commands which make the collection of a design : `create`, then one `createIndexes` per index.
#[must_use]
pub fn commands(table: &Table) -> Vec<Document> {
    let mut create = doc! { "create": &table.name };
    let options = &table.options;
    if options.capped {
        create.insert("capped", true);
        if let Some(size) = options.size {
            create.insert("size", number(size));
        }
        if let Some(max) = options.max {
            create.insert("max", number(max));
        }
    }
    if let Some(time_field) = &options.time_field {
        let mut series = doc! { "timeField": time_field };
        if let Some(meta) = &options.meta_field {
            series.insert("metaField", meta);
        }
        if let Some(granularity) = &options.granularity {
            series.insert("granularity", granularity);
        }
        create.insert("timeseries", series);
    }
    if options.clustered {
        create.insert("clusteredIndex", doc! { "key": { "_id": 1 }, "unique": true });
    }
    if let Some(seconds) = options.expire_after_seconds {
        create.insert("expireAfterSeconds", number(seconds));
    }
    if let Some(locale) = &options.locale {
        let mut collation = doc! { "locale": locale };
        if let Some(strength) = options.strength {
            collation.insert("strength", number(strength));
        }
        create.insert("collation", collation);
    }
    if !table.columns.is_empty() || options.strict || table.comment.is_some() {
        create.insert("validator", doc! { "$jsonSchema": json_schema(table) });
        if let Some(level) = &options.validation_level {
            create.insert("validationLevel", level);
        }
        if let Some(action) = &options.validation_action {
            create.insert("validationAction", action);
        }
    }
    let mut made = vec![create];
    for index in &table.indexes {
        made.push(doc! { "createIndexes": &table.name, "indexes": [index_of(index)] });
    }
    // A field which is unique is the only key of a unique index, unless an index of the design is that one already.
    for column in table.columns.iter().filter(|column| column.unique) {
        let covered = table
            .indexes
            .iter()
            .any(|index| index.unique && index.columns.len() == 1 && index.columns[0].name == column.name);
        if !covered {
            let key = doc! { &column.name: 1 };
            let name = default_index_name(&key);
            made.push(doc! { "createIndexes": &table.name, "indexes": [{ "key": key, "name": name, "unique": true }] });
        }
    }
    made
}

/// A whole number as JavaScript holds it : of 32 bits when it fits.
pub(crate) fn number(value: i64) -> Bson {
    i32::try_from(value).map_or(Bson::Int64(value), Bson::Int32)
}

/// The checks of the fields of a collection.
pub(crate) fn json_schema(table: &Table) -> Document {
    let mut schema = doc! { "bsonType": "object" };
    if let Some(comment) = &table.comment {
        schema.insert("description", comment);
    }
    let required: Vec<Bson> =
        table.columns.iter().filter(|column| !column.nullable).map(|column| Bson::from(&column.name)).collect();
    if !required.is_empty() {
        schema.insert("required", required);
    }
    let mut properties = Document::new();
    // A collection which takes only the fields of its design takes `_id`, which every document has.
    if table.options.strict && !table.columns.iter().any(|column| column.name == "_id") {
        properties.insert("_id", Document::new());
    }
    for column in &table.columns {
        properties.insert(&column.name, field_schema(column));
    }
    if !properties.is_empty() {
        schema.insert("properties", properties);
    }
    if table.options.strict {
        schema.insert("additionalProperties", false);
    }
    schema
}

/// The checks of one field.
fn field_schema(column: &Column) -> Document {
    let found = types::find(Kind::MongoDb, &column.type_name);
    let name = found.map_or(column.type_name.as_str(), |data_type| data_type.name);
    let mut schema = Document::new();
    schema.insert("bsonType", kinds_of(name, column.nullable));
    if let Some(comment) = &column.comment {
        schema.insert("description", comment);
    }
    if !column.values.is_empty() {
        let is_number = found.is_some_and(|data_type| data_type.group.is_number());
        let mut values: Vec<Bson> = column
            .values
            .iter()
            .map(|value| if is_number { value_of_number(value) } else { Bson::from(value) })
            .collect();
        if column.nullable {
            values.push(Bson::Null);
        }
        schema.insert("enum", values);
    }
    if let Some(minimum) = column.minimum {
        schema.insert("minimum", value_of_number(&minimum.to_string()));
    }
    if let Some(maximum) = column.maximum {
        schema.insert("maximum", value_of_number(&maximum.to_string()));
    }
    if let Some(shortest) = column.min_length {
        schema.insert("minLength", number(shortest));
    }
    if let Some(longest) = column.length {
        schema.insert("maxLength", number(longest));
    }
    if let Some(pattern) = &column.pattern {
        schema.insert("pattern", pattern);
    }
    if let Some(items) = &column.items {
        let items = types::find(Kind::MongoDb, items).map_or(items.as_str(), |data_type| data_type.name);
        schema.insert("items", doc! { "bsonType": kinds_of(items, false) });
    }
    schema
}

/// A type of the designer as `bsonType` names it : one name, or several.
fn kinds_of(name: &str, nullable: bool) -> Bson {
    let names: &[&str] = if name == types::MIXED { &["object", "array"] } else { &[name] };
    let mut kinds: Vec<Bson> = names.iter().copied().map(Bson::from).collect();
    if nullable {
        kinds.push(Bson::from("null"));
    }
    if let [_] = kinds.as_slice() { kinds.swap_remove(0) } else { Bson::Array(kinds) }
}

/// A number of a design as the shell sends it : a whole number as an integer, the others as doubles. MongoDB
/// compares numbers of every type by their values.
fn value_of_number(text: &str) -> Bson {
    let number: f64 = text.trim().parse().unwrap_or(0.0);
    if number.fract() == 0.0 && number.abs() < 9e15 {
        #[expect(clippy::cast_possible_truncation, reason = "a whole number which fits, as it was checked")]
        return self::number(number as i64);
    }
    Bson::Double(number)
}

/// An index as `createIndexes` takes it.
pub(crate) fn index_of(index: &Index) -> Document {
    let mut key = Document::new();
    let method = index.method.as_deref().filter(|method| *method != "1");
    for column in &index.columns {
        let order = match method {
            Some(method) => Bson::from(method),
            None if column.descending => Bson::Int32(-1),
            None => Bson::Int32(1),
        };
        key.insert(&column.name, order);
    }
    let name = index.name.clone().unwrap_or_else(|| default_index_name(&key));
    let mut made = doc! { "key": key, "name": name };
    if index.unique {
        made.insert("unique", true);
    }
    made
}

/// The name MongoDB gives an index of these keys : `email_1`, `at_-1_shop_1`, `body_text`.
#[must_use]
pub fn default_index_name(key: &Document) -> String {
    key.iter()
        .map(|(field, order)| format!("{field}_{}", am_value::js::value::to_text(order)))
        .collect::<Vec<String>>()
        .join("_")
}

/// A command as the shell writes it : `db.createCollection(...)`, `db.getCollection(...).createIndex(...)`, else
/// `db.runCommand(...)`.
#[must_use]
pub fn shell(command: &Document) -> String {
    let first = command.keys().next().map(String::as_str);
    match first {
        Some("create") if !command.contains_key("viewOn") => {
            let name = command.get_str("create").unwrap_or_default();
            let mut options = command.clone();
            options.remove("create");
            if options.is_empty() {
                format!("db.createCollection({});", string(name))
            } else {
                format!("db.createCollection({}, {});", string(name), json(&Bson::Document(options), 0))
            }
        }
        Some("createIndexes") => {
            let collection = command.get_str("createIndexes").unwrap_or_default();
            let indexes = command.get_array("indexes").map(Vec::as_slice).unwrap_or_default();
            let lines: Vec<String> = indexes
                .iter()
                .filter_map(Bson::as_document)
                .map(|index| {
                    let key = index.get("key").cloned().unwrap_or_else(|| Bson::Document(Document::new()));
                    let mut options = index.clone();
                    options.remove("key");
                    format!(
                        "{}.createIndex({}, {});",
                        collection_of(collection),
                        json(&key, 0),
                        json(&Bson::Document(options), 0)
                    )
                })
                .collect();
            lines.join("\n")
        }
        // A collection is renamed by a command of the database `admin`.
        Some("renameCollection") => format!("db.adminCommand({});", json(&Bson::Document(command.clone()), 0)),
        Some("dropIndexes") if command.len() == 2 && command.get_str("index").is_ok() => format!(
            "{}.dropIndex({});",
            collection_of(command.get_str("dropIndexes").unwrap_or_default()),
            string(command.get_str("index").unwrap_or_default())
        ),
        Some("drop") if command.len() == 1 => {
            format!("{}.drop();", collection_of(command.get_str("drop").unwrap_or_default()))
        }
        _ => format!("db.runCommand({});", json(&Bson::Document(command.clone()), 0)),
    }
}

/// `db.getCollection("name")`.
fn collection_of(name: &str) -> String {
    format!("db.getCollection({})", string(name))
}

/// A text as JSON writes it.
fn string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| format!("\"{text}\""))
}

/// A value as the shell reads it, two spaces a level : an object or a list of no more than a few plain values on one
/// line.
fn json(value: &Bson, depth: usize) -> String {
    let pad = "  ".repeat(depth + 1);
    let end = "  ".repeat(depth);
    match value {
        Bson::Document(object) if object.is_empty() => "{}".to_owned(),
        Bson::Document(object) => {
            let parts: Vec<String> =
                object.iter().map(|(key, value)| format!("{}: {}", string(key), json(value, depth + 1))).collect();
            let short = parts.iter().map(String::len).sum::<usize>() < 60 && object.values().all(is_plain);
            if short {
                format!("{{ {} }}", parts.join(", "))
            } else {
                format!("{{\n{pad}{}\n{end}}}", parts.join(&format!(",\n{pad}")))
            }
        }
        Bson::Array(items) if items.is_empty() => "[]".to_owned(),
        Bson::Array(items) => {
            let parts: Vec<String> = items.iter().map(|item| json(item, depth + 1)).collect();
            let short = parts.iter().map(String::len).sum::<usize>() < 60 && items.iter().all(is_plain);
            if short {
                format!("[{}]", parts.join(", "))
            } else {
                format!("[\n{pad}{}\n{end}]", parts.join(&format!(",\n{pad}")))
            }
        }
        Bson::String(text) => string(text),
        Bson::Boolean(flag) => flag.to_string(),
        Bson::Int32(number) => number.to_string(),
        Bson::Int64(number) if i32::try_from(*number).is_ok() => number.to_string(),
        Bson::Double(number) if number.is_finite() => am_value::js::number::number_to_string(*number),
        Bson::Null => "null".to_owned(),
        // What JSON has no words for, as the helpers of the shell write it.
        Bson::Int64(number) => format!("NumberLong(\"{number}\")"),
        Bson::Decimal128(number) => format!("NumberDecimal(\"{number}\")"),
        Bson::ObjectId(id) => format!("ObjectId(\"{}\")", id.to_hex()),
        Bson::DateTime(date) => match am_value::js::date::iso_string(date.timestamp_millis()) {
            Some(iso) => format!("ISODate(\"{iso}\")"),
            None => format!("new Date({})", date.timestamp_millis()),
        },
        other => string(&other.to_string()),
    }
}

/// A value which is no object and no list : a short object of them fits on one line.
fn is_plain(value: &Bson) -> bool {
    !matches!(value, Bson::Document(object) if !object.is_empty())
        && !matches!(value, Bson::Array(items) if !items.is_empty())
}

/// The commands as one script : one statement of the shell each, a line between them.
#[must_use]
pub fn script(commands: &[Document]) -> String {
    commands.iter().map(|command| format!("{}\n", shell(command))).collect::<Vec<String>>().join("\n")
}

/// A command a script holds, with the line it starts on and its text.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The command, as the server takes it.
    pub command: Document,
    /// The line of the script it starts on, from 1.
    pub line: usize,
    /// Its text in the script.
    pub text: String,
}

/// Why a script can not be read : the line, and what is wrong there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The line, from 1.
    pub line: usize,
    /// What is wrong.
    pub message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Line {} : {}", self.line, self.message)
    }
}

/// The commands of a script of the shell, in order. The whole script is read before anything runs : a script with a
/// statement which can not be read runs nothing. The script runs in the database it is given : `use` is refused.
///
/// # Errors
///
/// The first statement which can not be read.
pub fn parse(script: &str) -> Result<Vec<Statement>, Problem> {
    read(script, None)
}

/// The commands of a script of the shell which runs in `database`, in order : a `use` of that database (`use shop`, as
/// `mongosh` takes it before the commands) changes nothing and is no command. A `use` of another database is refused :
/// the commands of the script never run anywhere else.
///
/// # Errors
///
/// The first statement which can not be read, or a `use` of another database.
pub fn parse_in(script: &str, database: &str) -> Result<Vec<Statement>, Problem> {
    read(script, Some(database))
}

/// The commands of a script, in the database it runs in when that one is known.
fn read(script: &str, database: Option<&str>) -> Result<Vec<Statement>, Problem> {
    let mut reader = Cursor { text: script, at: 0 };
    let mut found = Vec::new();
    loop {
        reader.skip_space_and_comments(true)?;
        let Some(next) = reader.peek() else { break };
        let start = reader.at;
        let line = reader.line();
        let commands = if next == '{' || next == '[' {
            let value = reader.balanced(line)?;
            let read = value_of(value, line)?;
            match read {
                Bson::Document(command) => vec![command],
                Bson::Array(items) => {
                    let mut commands = Vec::with_capacity(items.len());
                    for item in items {
                        match item {
                            Bson::Document(command) => commands.push(command),
                            _ => {
                                return Err(Problem {
                                    line,
                                    message: "A list of commands holds objects only.".to_owned(),
                                });
                            }
                        }
                    }
                    commands
                }
                _ => return Err(Problem { line, message: "A command is an object.".to_owned() }),
            }
        } else if reader.rest().starts_with("db")
            && !reader.rest()[2..].starts_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            reader.at += 2;
            call(&mut reader, line)?
        } else if let Some(named) = reader.used() {
            let message = match database {
                _ if named.is_empty() => "use names a database : use shop.".to_owned(),
                Some(database) if named == database => continue,
                Some(database) => {
                    format!("The script runs in the database {database} : use {named} names another one.")
                }
                None => format!("use {named} is not needed : the script runs in the database chosen for it."),
            };
            return Err(Problem { line, message });
        } else {
            return Err(Problem {
                line,
                message: "A statement starts with db. (db.createCollection, db.users.createIndex ...) or is a command between { }.".to_owned(),
            });
        };
        // The `;` which ends the statement is a part of its text.
        let ended = reader.rest().trim_start_matches([' ', '\t']);
        if ended.starts_with(';') {
            reader.at = reader.text.len() - ended.len() + 1;
        }
        let text = script[start..reader.at].trim().to_owned();
        for command in commands {
            if command.is_empty() {
                return Err(Problem { line, message: "A command can not be an empty object.".to_owned() });
            }
            found.push(Statement { command, line, text: text.clone() });
        }
    }
    Ok(found)
}

/// Reads a script.
struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Cursor<'a> {
    fn rest(&self) -> &'a str {
        &self.text[self.at..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn line(&self) -> usize {
        self.text[..self.at].matches('\n').count() + 1
    }

    /// Skips spaces and comments, and `;` between statements when `ends` says so.
    fn skip_space_and_comments(&mut self, ends: bool) -> Result<(), Problem> {
        loop {
            let rest = self.rest();
            if let Some(character) = rest.chars().next()
                && (character.is_whitespace() || (ends && character == ';'))
            {
                self.at += character.len_utf8();
            } else if rest.starts_with("//") {
                self.at += rest.find('\n').unwrap_or(rest.len());
            } else if let Some(comment) = rest.strip_prefix("/*") {
                let line = self.line();
                let Some(end) = comment.find("*/") else {
                    return Err(Problem { line, message: "A comment /* is not closed.".to_owned() });
                };
                self.at += end + 4;
            } else {
                return Ok(());
            }
        }
    }

    /// The database a `use` statement names (`use shop`), with the reader after it ; `None` when the statement is no
    /// `use`. A name of a database holds no space and no `;` : the name ends at the first of them.
    fn used(&mut self) -> Option<&'a str> {
        let rest = self.rest();
        let after = rest.strip_prefix("use")?;
        if !after.starts_with([' ', '\t']) {
            return None;
        }
        let named = after.trim_start_matches([' ', '\t']);
        let length = named.find(|c: char| c.is_whitespace() || c == ';').unwrap_or(named.len());
        self.at = self.text.len() - named.len() + length;
        Some(&named[..length])
    }

    /// A name : letters, digits, `_` and `$`.
    fn name(&mut self) -> &'a str {
        let rest = self.rest();
        let length = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
        self.at += length;
        &rest[..length]
    }

    /// The text of a value which opens here with `{`, `[` or `(` up to the one which closes it, texts and comments
    /// in it included.
    fn balanced(&mut self, line: usize) -> Result<&'a str, Problem> {
        let start = self.at;
        let mut depth = 0_usize;
        let mut characters = self.rest().char_indices().peekable();
        while let Some((offset, character)) = characters.next() {
            match character {
                '"' | '\'' | '`' => {
                    let mut escaped = false;
                    let mut closed = false;
                    for (_, inside) in characters.by_ref() {
                        if escaped {
                            escaped = false;
                        } else if inside == '\\' {
                            escaped = true;
                        } else if inside == character {
                            closed = true;
                            break;
                        }
                    }
                    if !closed {
                        return Err(Problem { line, message: "A text is not closed.".to_owned() });
                    }
                }
                '/' if characters.peek().is_some_and(|(_, next)| *next == '/') => {
                    for (_, inside) in characters.by_ref() {
                        if inside == '\n' {
                            break;
                        }
                    }
                }
                '/' if characters.peek().is_some_and(|(_, next)| *next == '*') => {
                    characters.next();
                    let mut star = false;
                    let mut closed = false;
                    for (_, inside) in characters.by_ref() {
                        if star && inside == '/' {
                            closed = true;
                            break;
                        }
                        star = inside == '*';
                    }
                    if !closed {
                        return Err(Problem { line, message: "A comment /* is not closed.".to_owned() });
                    }
                }
                '{' | '[' | '(' => depth += 1,
                '}' | ']' | ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        self.at = start + offset + 1;
                        return Ok(&self.text[start..self.at]);
                    }
                }
                _ => {}
            }
        }
        Err(Problem { line, message: "A bracket is not closed.".to_owned() })
    }
}

/// The arguments between the parentheses of a call, each as its text : split at the commas outside of any bracket,
/// text or comment.
fn arguments(inside: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut depth = 0_i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut start = 0;
    for (offset, character) in inside.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' | '`' => quote = Some(character),
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => depth -= 1,
            ',' if depth == 0 => {
                found.push(&inside[start..offset]);
                start = offset + 1;
            }
            _ => {}
        }
    }
    found.push(&inside[start..]);
    // `f()` has no arguments, and `f(a, )` one.
    found.into_iter().map(str::trim).filter(|argument| !argument.is_empty()).collect()
}

/// `db` was read : the collection, the method and its arguments, as commands.
fn call(reader: &mut Cursor<'_>, line: usize) -> Result<Vec<Document>, Problem> {
    let wrong = |message: &str| Problem { line, message: message.to_owned() };
    let mut collection: Option<String> = None;
    loop {
        reader.skip_space_and_comments(false)?;
        match reader.peek() {
            Some('.') => {
                reader.at += 1;
                reader.skip_space_and_comments(false)?;
                let name = reader.name().to_owned();
                if name.is_empty() {
                    return Err(wrong("A name is missing after `.`."));
                }
                reader.skip_space_and_comments(false)?;
                if reader.peek() != Some('(') {
                    // A collection, whose name may hold dots : `db.system.views`.
                    collection = Some(match collection {
                        Some(before) => format!("{before}.{name}"),
                        None => name,
                    });
                    continue;
                }
                let inside = reader.balanced(line)?;
                let arguments: Vec<Bson> = arguments(&inside[1..inside.len() - 1])
                    .into_iter()
                    .map(|argument| value_of(argument, line))
                    .collect::<Result<_, _>>()?;
                if name == "getCollection" {
                    let Some(Bson::String(named)) = arguments.first() else {
                        return Err(wrong("db.getCollection() takes the name of a collection."));
                    };
                    collection = Some(named.clone());
                    continue;
                }
                return method(collection.as_deref(), &name, arguments).map_err(|message| Problem { line, message });
            }
            Some('[') => {
                let inside = reader.balanced(line)?;
                match value_of(&inside[1..inside.len() - 1], line)? {
                    Bson::String(named) => collection = Some(named),
                    _ => return Err(wrong("db[...] takes the name of a collection.")),
                }
            }
            _ => {
                return Err(wrong(
                    "A statement of db names a method : db.createCollection(...), db.users.createIndex(...).",
                ));
            }
        }
    }
}

/// The commands of a method of the shell.
fn method(collection: Option<&str>, name: &str, arguments: Vec<Bson>) -> Result<Vec<Document>, String> {
    let mut arguments = arguments.into_iter();
    let mut next = || arguments.next();
    let object = |value: Option<Bson>, what: &str| -> Result<Document, String> {
        match value {
            None => Ok(Document::new()),
            Some(Bson::Document(object)) => Ok(object),
            Some(_) => Err(format!("{what} is an object.")),
        }
    };
    let text = |value: Option<Bson>, what: &str| -> Result<String, String> {
        match value {
            Some(Bson::String(text)) if !text.is_empty() => Ok(text),
            _ => Err(format!("{what} is a text.")),
        }
    };
    match (collection, name) {
        (None, "createCollection") => {
            let name = text(next(), "The name of the collection")?;
            let mut command = doc! { "create": name };
            command.extend(object(next(), "The options of the collection")?);
            Ok(vec![command])
        }
        (None, "createView") => {
            let name = text(next(), "The name of the view")?;
            let source = text(next(), "The collection of the view")?;
            let Some(Bson::Array(pipeline)) = next() else {
                return Err("The pipeline of a view is a list.".to_owned());
            };
            let mut command = doc! { "create": name, "viewOn": source, "pipeline": pipeline };
            command.extend(object(next(), "The options of the view")?);
            Ok(vec![command])
        }
        (None, "runCommand") => match next() {
            Some(Bson::Document(command)) => Ok(vec![command]),
            _ => Err("db.runCommand() takes a command, an object.".to_owned()),
        },
        // A command of the database `admin` : the server runs `renameCollection` there.
        (None, "adminCommand") => match next() {
            Some(Bson::Document(command)) if command.keys().next().is_some_and(|name| name == "renameCollection") => {
                Ok(vec![command])
            }
            Some(Bson::Document(_)) => Err("db.adminCommand() runs renameCollection from a script.".to_owned()),
            _ => Err("db.adminCommand() takes a command, an object.".to_owned()),
        },
        (None, "dropDatabase") => Ok(vec![doc! { "dropDatabase": 1 }]),
        (Some(collection), "createIndex") => {
            let key = object(next(), "The keys of an index")?;
            if key.is_empty() {
                return Err("An index needs its keys.".to_owned());
            }
            let options = object(next(), "The options of an index")?;
            Ok(vec![doc! { "createIndexes": collection, "indexes": [index_command(key, options)] }])
        }
        (Some(collection), "createIndexes") => {
            let Some(Bson::Array(keys)) = next() else {
                return Err("db.collection.createIndexes() takes a list of keys.".to_owned());
            };
            let options = object(next(), "The options of the indexes")?;
            let mut indexes = Vec::with_capacity(keys.len());
            for key in keys {
                let Bson::Document(key) = key else { return Err("A key of an index is an object.".to_owned()) };
                indexes.push(Bson::Document(index_command(key, options.clone())));
            }
            Ok(vec![doc! { "createIndexes": collection, "indexes": indexes }])
        }
        (Some(collection), "insertOne") => {
            let document = object(next(), "A document")?;
            Ok(vec![doc! { "insert": collection, "documents": [document] }])
        }
        (Some(collection), "insertMany") => match next() {
            Some(Bson::Array(documents)) if documents.iter().all(|document| matches!(document, Bson::Document(_))) => {
                Ok(vec![doc! { "insert": collection, "documents": documents }])
            }
            _ => Err("db.collection.insertMany() takes a list of documents.".to_owned()),
        },
        (Some(collection), "drop") => Ok(vec![doc! { "drop": collection }]),
        (Some(collection), "dropIndex") => match next() {
            Some(index @ (Bson::String(_) | Bson::Document(_))) => {
                Ok(vec![doc! { "dropIndexes": collection, "index": index }])
            }
            _ => Err("db.collection.dropIndex() takes the name of an index, or its keys.".to_owned()),
        },
        (Some(collection), method) => Err(format!(
            "db.{collection}.{method}() is not run from a script : createIndex, createIndexes, insertOne, insertMany, dropIndex and drop are."
        )),
        (None, method) => Err(format!(
            "db.{method}() is not run from a script : createCollection, createView, runCommand, adminCommand and dropDatabase are."
        )),
    }
}

/// An index of `createIndexes` : its keys, its name (the one MongoDB would give it when it has none) and its options.
fn index_command(key: Document, mut options: Document) -> Document {
    let name = match options.remove("name") {
        Some(Bson::String(name)) => name,
        _ => default_index_name(&key),
    };
    let mut index = doc! { "key": key, "name": name };
    index.extend(options);
    index
}

/// A value of the shell as the server takes it : JSON5, with the helpers of the shell for what JSON has no words
/// for (`ObjectId("…")`, `ISODate("…")`, `NumberLong(…)`, `NumberDecimal("…")`, `UUID("…")`, `new Date(…)`).
fn value_of(text: &str, line: usize) -> Result<Bson, Problem> {
    let wrong = |message: String| Problem { line, message };
    let plain = helpers(text).map_err(wrong)?;
    let read =
        am_value::json5::parse(&plain).map_err(|error| wrong(format!("The value can not be read : {}", error.0)))?;
    extended(read).map_err(wrong)
}

/// The helpers of the shell in a value, written as the values of Extended JSON they stand for.
fn helpers(text: &str) -> Result<String, String> {
    const HELPERS: [(&str, &str); 7] = [
        ("ObjectId", "$oid"),
        ("ISODate", "$date"),
        ("Date", "$date"),
        ("NumberLong", "$numberLong"),
        ("NumberInt", "$numberInt"),
        ("NumberDecimal", "$numberDecimal"),
        ("UUID", "$uuid"),
    ];
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    let mut quote: Option<char> = None;
    while let Some(character) = rest.chars().next() {
        if let Some(open) = quote {
            written.push(character);
            rest = &rest[character.len_utf8()..];
            if character == '\\' {
                if let Some(escaped) = rest.chars().next() {
                    written.push(escaped);
                    rest = &rest[escaped.len_utf8()..];
                }
            } else if character == open {
                quote = None;
            }
            continue;
        }
        if character == '"' || character == '\'' {
            quote = Some(character);
            written.push(character);
            rest = &rest[1..];
            continue;
        }
        let starts_a_name = character.is_ascii_alphabetic()
            && !written
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '_' || before == '$');
        if starts_a_name {
            let after_new =
                rest.strip_prefix("new").filter(|after| after.starts_with(char::is_whitespace)).map(str::trim_start);
            let candidate = after_new.unwrap_or(rest);
            let found = HELPERS.iter().find(|(helper, _)| {
                candidate.starts_with(helper) && candidate[helper.len()..].trim_start().starts_with('(')
            });
            if let Some((helper, key)) = found {
                let after = candidate[helper.len()..].trim_start();
                let close = closing(after).ok_or_else(|| format!("{helper}( is not closed."))?;
                let inside = after[1..close].trim();
                written.push_str(&helper_value(helper, key, inside)?);
                rest = &after[close + 1..];
                continue;
            }
            let length = rest.find(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$')).unwrap_or(rest.len());
            written.push_str(&rest[..length]);
            rest = &rest[length..];
            continue;
        }
        written.push(character);
        rest = &rest[character.len_utf8()..];
    }
    Ok(written)
}

/// Where the parenthesis which opens a text closes, texts in it included.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0_i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (offset, character) in text.char_indices() {
        if let Some(open) = quote {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == open {
                quote = None;
            }
            continue;
        }
        match character {
            '"' | '\'' => quote = Some(character),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(offset);
                }
            }
            _ => {}
        }
    }
    None
}

/// What one helper stands for, as an object of Extended JSON.
fn helper_value(helper: &str, key: &str, inside: &str) -> Result<String, String> {
    let argument = if inside.is_empty() {
        None
    } else {
        Some(am_value::json5::parse(inside).map_err(|_| format!("{helper}({inside}) takes a text or a number."))?)
    };
    let text = match (helper, argument) {
        // `new Date()` and `ISODate()` are the moment the script is read.
        ("Date" | "ISODate", None) => {
            let now =
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_millis());
            now.to_string()
        }
        (_, None) => return Err(format!("{helper}() needs its value.")),
        (_, Some(Bson::String(text))) => text,
        (_, Some(number @ (Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_)))) => {
            am_value::js::value::to_text(&number)
        }
        (_, Some(_)) => return Err(format!("{helper}({inside}) takes a text or a number.")),
    };
    Ok(format!("{{{}: {}}}", string(key), string(&text)))
}

/// The objects of Extended JSON in a value, as the values they stand for : `{ "$oid": "…" }` is an ObjectId.
fn extended(value: Bson) -> Result<Bson, String> {
    match value {
        Bson::Document(object) => {
            if object.len() == 1
                && let Some((key, inner)) = object.iter().next()
                && let Some(made) = special(key, inner)
            {
                return made;
            }
            let mut converted = Document::new();
            for (key, inner) in object {
                converted.insert(key, extended(inner)?);
            }
            Ok(Bson::Document(converted))
        }
        Bson::Array(items) => Ok(Bson::Array(items.into_iter().map(extended).collect::<Result<_, _>>()?)),
        other => Ok(other),
    }
}

/// The value one key of Extended JSON stands for, `None` for a key which is none of them.
fn special(key: &str, inner: &Bson) -> Option<Result<Bson, String>> {
    let text = match inner {
        Bson::String(text) => text.clone(),
        Bson::Int32(_) | Bson::Int64(_) | Bson::Double(_) => am_value::js::value::to_text(inner),
        _ => return None,
    };
    Some(match key {
        "$oid" => {
            bson::oid::ObjectId::parse_str(&text).map(Bson::ObjectId).map_err(|_| format!("'{text}' is no ObjectId."))
        }
        "$date" => {
            let millis = text.parse::<i64>().ok().or_else(|| am_value::js::date::parse(&text));
            millis
                .map(|millis| Bson::DateTime(bson::DateTime::from_millis(millis)))
                .ok_or_else(|| format!("'{text}' is no date."))
        }
        "$numberLong" => text.parse::<i64>().map(Bson::Int64).map_err(|_| format!("'{text}' is no whole number.")),
        "$numberInt" => text.parse::<i32>().map(Bson::Int32).map_err(|_| format!("'{text}' is no number of 32 bits.")),
        "$numberDecimal" => {
            text.parse::<bson::Decimal128>().map(Bson::Decimal128).map_err(|_| format!("'{text}' is no decimal."))
        }
        "$uuid" => bson::Uuid::parse_str(&text)
            .map(|uuid| Bson::Binary(bson::Binary::from_uuid(uuid)))
            .map_err(|_| format!("'{text}' is no UUID.")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design;

    fn commands_of(design: &Document) -> Vec<Document> {
        let (table, mut issues) = design::read(Kind::MongoDb, design);
        issues.extend(design::check(Kind::MongoDb, &table));
        assert!(!crate::has_errors(&issues), "{issues:?}");
        commands(&table)
    }

    fn users() -> Document {
        doc! {
            "name": "users", "comment": "People who sign in",
            "columns": [
                { "name": "email", "type": "string", "nullable": false, "length": 254, "minLength": 3, "pattern": "^.+@.+$", "comment": "Where mail goes" },
                { "name": "age", "type": "int", "minimum": 0, "maximum": 150 },
                { "name": "role", "type": "string", "nullable": false, "values": ["admin", "user"] },
                { "name": "score", "type": "double", "values": ["1.5", "2"] },
                { "name": "tags", "type": "array", "items": "string" },
                { "name": "at", "type": "date", "nullable": false },
            ],
            "indexes": [
                { "columns": [{ "name": "email" }], "unique": true },
                { "name": "by_at", "columns": [{ "name": "at", "order": "DESC" }, { "name": "role" }] },
                { "columns": [{ "name": "email" }], "method": "text" },
            ],
            "options": { "validationLevel": "strict", "validationAction": "error", "strict": true, "locale": "en", "strength": 2 },
        }
    }

    #[test]
    fn a_design_makes_a_collection_which_checks_its_fields_and_its_indexes() {
        let made = commands_of(&users());
        assert_eq!(made.len(), 4);
        assert_eq!(
            made[0],
            doc! {
                "create": "users",
                "collation": { "locale": "en", "strength": 2 },
                "validator": { "$jsonSchema": {
                    "bsonType": "object",
                    "description": "People who sign in",
                    "required": ["email", "role", "at"],
                    "properties": {
                        "_id": {},
                        "email": { "bsonType": "string", "description": "Where mail goes", "minLength": 3, "maxLength": 254, "pattern": "^.+@.+$" },
                        "age": { "bsonType": ["int", "null"], "minimum": 0, "maximum": 150 },
                        "role": { "bsonType": "string", "enum": ["admin", "user"] },
                        "score": { "bsonType": ["double", "null"], "enum": [1.5, 2, Bson::Null] },
                        "tags": { "bsonType": ["array", "null"], "items": { "bsonType": "string" } },
                        "at": { "bsonType": "date" },
                    },
                    "additionalProperties": false,
                } },
                "validationLevel": "strict",
                "validationAction": "error",
            }
        );
        assert_eq!(
            made[1],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "email": 1 }, "name": "email_1", "unique": true }] }
        );
        assert_eq!(
            made[2],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "at": -1, "role": 1 }, "name": "by_at" }] }
        );
        assert_eq!(
            made[3],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "email": "text" }, "name": "email_text" }] }
        );

        // A unique field is the key of a unique index, made once.
        let mut design = users();
        let fields = vec![
            doc! { "name": "email", "type": "string", "unique": true },
            doc! { "name": "code", "type": "string", "unique": true },
        ];
        design.insert("columns", fields);
        let made = commands_of(&design);
        let unique: Vec<&Document> = made.iter().filter(|command| command.contains_key("createIndexes")).collect();
        assert_eq!(unique.len(), 4, "the three indexes of the design, and one for code : email has its own");
        assert_eq!(
            *unique[3],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "code": 1 }, "name": "code_1", "unique": true }] }
        );
    }

    #[test]
    fn the_options_make_capped_time_series_and_clustered_collections() {
        let made = commands_of(
            &doc! { "name": "logs", "options": { "capped": true, "size": 4_294_967_296_i64, "max": 1000 } },
        );
        assert_eq!(made, [doc! { "create": "logs", "capped": true, "size": 4_294_967_296_i64, "max": 1000 }]);
        let series = doc! { "name": "weather", "columns": [{ "name": "at", "type": "date", "nullable": false }],
        "options": { "timeField": "at", "metaField": "sensor", "granularity": "hours", "expireAfterSeconds": 86400 } };
        let made = commands_of(&series);
        assert_eq!(
            made[0].get_document("timeseries").ok(),
            Some(&doc! { "timeField": "at", "metaField": "sensor", "granularity": "hours" })
        );
        assert_eq!(made[0].get_i32("expireAfterSeconds").ok(), Some(86400));
        let made = commands_of(&doc! { "name": "c", "options": { "clustered": true, "expireAfterSeconds": 60 } });
        assert_eq!(
            made,
            [
                doc! { "create": "c", "clusteredIndex": { "key": { "_id": 1 }, "unique": true }, "expireAfterSeconds": 60 }
            ]
        );
        // Without fields and without a comment there is nothing to check.
        assert_eq!(commands_of(&doc! { "name": "plain" }), [doc! { "create": "plain" }]);
    }

    #[test]
    fn commands_are_written_the_way_the_shell_writes_them() {
        assert_eq!(shell(&doc! { "create": "plain" }), "db.createCollection(\"plain\");");
        assert_eq!(
            shell(&doc! { "create": "logs", "capped": true, "size": 1024 }),
            "db.createCollection(\"logs\", { \"capped\": true, \"size\": 1024 });"
        );
        assert_eq!(
            shell(
                &doc! { "createIndexes": "my users", "indexes": [{ "key": { "a": 1, "b": -1 }, "name": "a_1_b_-1", "unique": true }] }
            ),
            "db.getCollection(\"my users\").createIndex({ \"a\": 1, \"b\": -1 }, { \"name\": \"a_1_b_-1\", \"unique\": true });"
        );
        assert_eq!(
            shell(&doc! { "collMod": "x", "validationLevel": "off" }),
            "db.runCommand({ \"collMod\": \"x\", \"validationLevel\": \"off\" });"
        );
        let view = doc! { "create": "v", "viewOn": "users", "pipeline": [] };
        assert!(shell(&view).starts_with("db.runCommand({"));
        let written = shell(&commands_of(&users())[0]);
        assert!(written.starts_with("db.createCollection(\"users\", {\n  \"collation\": { \"locale\": \"en\", \"strength\": 2 },\n  \"validator\": {\n    \"$jsonSchema\": {\n"), "{written}");
        assert_eq!(json(&Bson::Double(1.5), 0), "1.5");
        assert_eq!(json(&Bson::Double(2.0), 0), "2");
        assert_eq!(json(&Bson::Array(vec![]), 0), "[]");
        assert_eq!(json(&Bson::Int64(5), 0), "5");
        assert_eq!(json(&Bson::Int64(4_294_967_296), 0), "NumberLong(\"4294967296\")");
        assert_eq!(json(&Bson::DateTime(bson::DateTime::from_millis(0)), 0), "ISODate(\"1970-01-01T00:00:00.000Z\")");
        let id = bson::oid::ObjectId::parse_str("65a000000000000000000001").expect("an id");
        assert_eq!(json(&Bson::ObjectId(id), 0), "ObjectId(\"65a000000000000000000001\")");
        // What the shell writes, it reads back as it was.
        let values = doc! { "big": 4_294_967_296_i64, "at": bson::DateTime::from_millis(1_767_323_045_000), "id": id, "d": "1.10".parse::<bson::Decimal128>().expect("a decimal") };
        let read = parse(&shell(&values)).expect("a command");
        assert_eq!(read[0].command, values);
    }

    #[test]
    fn a_script_the_designer_writes_reads_back_as_its_commands() {
        let big = doc! { "name": "logs", "options": { "capped": true, "size": 4_294_967_296_i64, "max": 10 } };
        for design in [users(), doc! { "name": "plain" }, big] {
            let made = commands_of(&design);
            let read: Vec<Document> = parse(&script(&made))
                .expect("a script of the designer")
                .into_iter()
                .map(|statement| statement.command)
                .collect();
            // The order of the fields of a `$jsonSchema` and the numbers stay as they were.
            assert_eq!(read, made);
        }
    }

    #[test]
    fn a_script_of_the_shell_is_read_into_commands_with_their_lines() {
        let script = r#"
// The collections of the shop.
db.createCollection("users", { validator: { $jsonSchema: { required: ["email"] } }, });
db.users.createIndex({ email: 1 }, { unique: true });
db.getCollection('order items').createIndex({ at: -1, 'total': 1 }, { name: "recent" })
db["logs"].insertOne({ _id: ObjectId("65a000000000000000000001"), at: ISODate("2026-01-02T03:04:05Z"), n: NumberLong("9007199254740993"), d: NumberDecimal("1.10"), i: NumberInt(5), u: UUID("01234567-89ab-cdef-0123-456789abcdef"), when: new Date(0), text: "ISODate(\"x\") stays a text" });
/* Two at once */ db.logs.insertMany([{ a: 1 }, { a: 2 }]); db.system.views.drop();
db.runCommand({ collMod: "users", validationLevel: "moderate" });
{ "create": "raw", "capped": true, "size": 4096 }
[{ create: "a" }, { create: "b" }]
db.createView("adults", "users", [{ $match: { age: { $gte: 18 } } }])
db.users.createIndexes([{ a: 1 }, { b: "hashed" }], { sparse: true })
db.users.dropIndex("email_1")
"#;
        let read = parse(script).expect("a script");
        let lines: Vec<usize> = read.iter().map(|statement| statement.line).collect();
        assert_eq!(lines, [3, 4, 5, 6, 7, 7, 8, 9, 10, 10, 11, 12, 13]);
        let commands: Vec<&Document> = read.iter().map(|statement| &statement.command).collect();
        assert_eq!(*commands[0], doc! { "create": "users", "validator": { "$jsonSchema": { "required": ["email"] } } });
        assert_eq!(
            *commands[1],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "email": 1 }, "name": "email_1", "unique": true }] }
        );
        assert_eq!(
            *commands[2],
            doc! { "createIndexes": "order items", "indexes": [{ "key": { "at": -1, "total": 1 }, "name": "recent" }] }
        );
        let inserted =
            commands[3].get_array("documents").expect("documents")[0].as_document().expect("a document").clone();
        assert_eq!(
            inserted.get_object_id("_id").map(|id| id.to_hex()).ok().as_deref(),
            Some("65a000000000000000000001")
        );
        assert_eq!(inserted.get_datetime("at").map(|at| at.timestamp_millis()).ok(), Some(1_767_323_045_000));
        assert_eq!(inserted.get_i64("n").ok(), Some(9_007_199_254_740_993));
        assert_eq!(inserted.get("d").map(ToString::to_string).as_deref(), Some("1.10"));
        assert_eq!(inserted.get_i32("i").ok(), Some(5));
        assert!(matches!(inserted.get("u"), Some(Bson::Binary(binary)) if binary.bytes.len() == 16));
        assert_eq!(inserted.get_datetime("when").map(|at| at.timestamp_millis()).ok(), Some(0));
        assert_eq!(inserted.get_str("text").ok(), Some("ISODate(\"x\") stays a text"));
        assert_eq!(*commands[4], doc! { "insert": "logs", "documents": [{ "a": 1 }, { "a": 2 }] });
        assert_eq!(*commands[5], doc! { "drop": "system.views" });
        assert_eq!(*commands[6], doc! { "collMod": "users", "validationLevel": "moderate" });
        assert_eq!(*commands[7], doc! { "create": "raw", "capped": true, "size": 4096 });
        assert_eq!((commands[8].get_str("create").ok(), commands[9].get_str("create").ok()), (Some("a"), Some("b")));
        assert_eq!(commands[10].get_str("viewOn").ok(), Some("users"));
        assert_eq!(
            *commands[11],
            doc! { "createIndexes": "users", "indexes": [{ "key": { "a": 1 }, "name": "a_1", "sparse": true }, { "key": { "b": "hashed" }, "name": "b_hashed", "sparse": true }] }
        );
        assert_eq!(*commands[12], doc! { "dropIndexes": "users", "index": "email_1" });
        assert_eq!(read[1].text, "db.users.createIndex({ email: 1 }, { unique: true });");
        assert_eq!(read[7].text, "{ \"create\": \"raw\", \"capped\": true, \"size\": 4096 }");
    }

    #[test]
    fn a_script_which_can_not_be_read_says_where_and_runs_nothing() {
        let problem = |script: &str| parse(script).err().map(|problem| (problem.line, problem.message));
        assert_eq!(problem("").map(|found| found.0), None);
        assert_eq!(parse("  // only a comment\n;;").map(|read| read.len()), Ok(0));
        let wrong = [
            ("db.users.find({})", 1, "db.users.find() is not run"),
            ("\n\ndb.users.createIndex({})", 3, "An index needs its keys."),
            ("db.createCollection(5)", 1, "The name of the collection is a text."),
            ("db.createCollection(\"a\"", 1, "A bracket is not closed."),
            ("select 1", 1, "A statement starts with db."),
            ("dbx.users.drop()", 1, "A statement starts with db."),
            ("db.users", 1, "A statement of db names a method"),
            ("db.users.insertOne({ a: ObjectId('nope') })", 1, "'nope' is no ObjectId."),
            ("db.users.insertOne({ a: NumberLong(1.5) })", 1, "'1.5' is no whole number."),
            ("db.users.insertOne({ a: ISODate(\"never\") })", 1, "'never' is no date."),
            ("db.users.insertOne({ a: })", 1, "The value can not be read"),
            ("{ \"create\": \"a\" } 5", 1, "A statement starts with db."),
            ("[1]", 1, "A list of commands holds objects only."),
            ("{}", 1, "A command can not be an empty object."),
            ("/* open", 1, "A comment /* is not closed."),
            ("db.getCollection(1).drop()", 1, "db.getCollection() takes the name of a collection."),
            ("db.foo()", 1, "db.foo() is not run"),
            ("db.users.insertMany({ a: 1 })", 1, "db.collection.insertMany() takes a list of documents."),
            (
                "\nuse shop\ndb.users.drop()",
                2,
                "use shop is not needed : the script runs in the database chosen for it.",
            ),
            ("users.drop()", 1, "A statement starts with db."),
            ("useful.drop()", 1, "A statement starts with db."),
            ("use", 1, "A statement starts with db."),
        ];
        for (script, line, said) in wrong {
            let Some((found_line, message)) = problem(script) else { panic!("{script} was read") };
            assert_eq!(found_line, line, "{script}");
            assert!(message.contains(said), "{script} : {message}");
        }
    }

    #[test]
    fn a_script_which_runs_in_a_database_may_say_use_of_that_one_only() {
        // The script of a database removed, as the drop of the page of databases writes it.
        let script = "use shop\ndb.runCommand({ \"dropDatabase\": 1 });\n";
        let read = parse_in(script, "shop").expect("the script of shop");
        assert_eq!(read.len(), 1, "{read:?}");
        assert_eq!(read[0].command, doc! { "dropDatabase": 1 });
        assert_eq!((read[0].line, read[0].text.as_str()), (2, "db.runCommand({ \"dropDatabase\": 1 });"));
        // A `;` after it, a tab, a comment, the same `use` twice, a name of MongoDB with a `-` : none is a command.
        let read = parse_in("use\tmy-shop;  // the shop\nuse my-shop\ndb.users.drop()", "my-shop").expect("read");
        assert_eq!(read.iter().map(|statement| statement.line).collect::<Vec<_>>(), [3]);
        assert_eq!(parse_in("// nothing but\nuse shop", "shop").map(|read| read.len()), Ok(0));
        // What runs in a database never runs in another : a `use` of another one is refused, the whole script with it.
        let problem = |script: &str| parse_in(script, "shop").err().map(|problem| (problem.line, problem.message));
        assert_eq!(
            problem("db.users.drop()\nuse other\ndb.users.drop()"),
            Some((2, "The script runs in the database shop : use other names another one.".to_owned()))
        );
        assert_eq!(
            problem("use Shop"),
            Some((1, "The script runs in the database shop : use Shop names another one.".to_owned()))
        );
        assert_eq!(
            problem("use shopping"),
            Some((1, "The script runs in the database shop : use shopping names another one.".to_owned()))
        );
        assert_eq!(problem("use \ndb.users.drop()"), Some((1, "use names a database : use shop.".to_owned())));
        assert_eq!(problem("select 1").map(|found| found.0), Some(1));
        // Without a database, the same script is refused at its `use`.
        assert_eq!(
            parse(script).err().map(|problem| (problem.line, problem.message)),
            Some((1, "use shop is not needed : the script runs in the database chosen for it.".to_owned()))
        );
        // A script without `use` reads the same either way.
        let plain = "db.createCollection(\"a\");\ndb.a.createIndex({ b: 1 })";
        assert_eq!(parse_in(plain, "shop"), parse(plain));
    }

    #[test]
    fn the_name_of_an_index_is_the_one_mongodb_gives() {
        assert_eq!(default_index_name(&doc! { "a": 1, "b.c": -1, "t": "text" }), "a_1_b.c_-1_t_text");
    }
}
