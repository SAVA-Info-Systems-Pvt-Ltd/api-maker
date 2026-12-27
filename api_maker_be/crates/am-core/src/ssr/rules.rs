//! What `ctx.db` of a page may reach : the tables `site.config.ts` lists (`data.read`, `data.write`), each with the
//! rule of its rows.
//!
//! A call names its table (`instance`, `database`, `table` or `collection`). It is refused unless a rule of its list
//! names that table : a read needs a rule of `read`, a write one of `write`. A new website lists nothing, and reads
//! nothing.
//!
//! A rule can keep the call to some rows : `where` is added to its conditions (`$and`), and what it saves gets `set`
//! (`where` by default). `'$user.<field>'` is a field of the visitor who signed in : `{ customer_id: '$user._id' }`
//! keeps every call to the rows of the visitor, whatever the page asked. A call which reads one row by its id
//! (`getById`), and the writes of one row (`updateById`, `replaceById`, `removeById`), are checked against the row
//! itself first ([`Plan::check_row`]) : a row of another visitor is not found.
//!
//! A rule of `write` can keep a table to some writes : `allow: ['create']` lets a visitor add rows (a sign-up, an order)
//! and never change nor remove one ; `update` and `delete` are the others. All three by default.
//!
//! What would read another table on the way is checked too : `deep` names tables, which need a rule of `read`, and so do the
//! stages of an aggregation which read one (`$lookup`, `$graphLookup`, `$unionWith`). They give the rows and the columns of
//! that rule. A path through a column which refers to another table (`customer_id.email` in `select`, `find` or `sort`, or
//! in the first `$match` of an aggregation) needs a rule for that table which gives the column.

use bson::{Bson, Document, doc};
use serde_json::Value;

use crate::error::Thrown;
use crate::instance::asked::choosing;
use crate::instance::flat;
use crate::instance::pipeline::{self, First, searches_text};
use crate::instance::seen::{Columns, View, Views, keep_joins};

/// The rules of the data of a website : `data` of `site.config.ts`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rules {
    /// The tables `ctx.db` reads.
    pub read: Vec<TableRule>,
    /// The tables `ctx.db` writes.
    pub write: Vec<TableRule>,
}

/// A table, and the rule of its rows.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableRule {
    /// The instance, as the account names it.
    pub instance: String,
    /// The database.
    pub database: String,
    /// The table, `*` for every table of the database.
    pub table: String,
    /// What is added to the conditions of every call.
    pub condition: Option<Document>,
    /// What every saved row gets.
    pub set: Option<Document>,
    /// Only for a visitor who signed in.
    pub require_user: bool,
    /// The columns a read gives, when not all.
    pub fields: Option<Vec<String>>,
    /// The writes a rule of `write` lets through, when not all.
    pub allow: Option<Vec<Write>>,
}

/// A kind of write a rule lets through (`allow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Write {
    /// New rows : `saveSingleOrMultiple`, `masterSave`.
    Create,
    /// Rows changed : `updateById`, `replaceById`, `updateMany`, `arrayOperations`, `masterSave`.
    Update,
    /// Rows removed : `removeById`, `removeByQuery`.
    Delete,
}

impl Write {
    fn of(word: &str) -> Option<Self> {
        match word {
            "create" | "insert" => Some(Self::Create),
            "update" => Some(Self::Update),
            "delete" | "remove" => Some(Self::Delete),
            _ => None,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Delete => "delete",
        }
    }

    /// The writes a method of `ctx.db` does : `masterSave` adds rows and changes the ones it is given with their ids.
    fn of_method(method: &str) -> &'static [Self] {
        match method {
            "saveSingleOrMultiple" => &[Self::Create],
            "masterSave" => &[Self::Create, Self::Update],
            "removeById" | "removeByQuery" => &[Self::Delete],
            _ => &[Self::Update],
        }
    }
}

impl Rules {
    /// The rules `data` of the settings says. What can not be read is told, with where it is.
    ///
    /// # Errors
    ///
    /// A table which is not written `instance/database/table`, a rule which is no object.
    pub fn of(data: Option<&Value>) -> Result<Self, String> {
        let mut rules = Self::default();
        let Some(data) = data else { return Ok(rules) };
        for (list, name) in [(&mut rules.read, "read"), (&mut rules.write, "write")] {
            let Some(items) = data.get(name) else { continue };
            let Some(items) = items.as_array() else { return Err(format!("data.{name} is a list of tables.")) };
            for (index, item) in items.iter().enumerate() {
                let rule = TableRule::of(item).map_err(|said| format!("data.{name}[{index}] : {said}"))?;
                if name == "read" && rule.allow.is_some() {
                    return Err(format!("data.read[{index}] : `allow` is for the rules of data.write."));
                }
                list.push(rule);
            }
        }
        Ok(rules)
    }

    /// Whether any table is listed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.read.is_empty() && self.write.is_empty()
    }
}

impl TableRule {
    fn of(value: &Value) -> Result<Self, String> {
        let (table, rule) = match value {
            Value::String(table) => (table.as_str(), None),
            Value::Object(rule) => match rule.get("table").and_then(Value::as_str) {
                Some(table) => (table, Some(rule)),
                None => return Err("a rule names its `table` : `instance/database/table`.".to_owned()),
            },
            _ => return Err("a table is `instance/database/table`, or a rule `{ table, where }`.".to_owned()),
        };
        let parts: Vec<&str> = table.split('/').collect();
        let [instance, database, name] = parts.as_slice() else {
            return Err(format!("`{table}` : a table is named `instance/database/table` (`mongodb/shop/products`)."));
        };
        if [instance, database, name].iter().any(|part| part.trim().is_empty()) {
            return Err(format!("`{table}` : a table is named `instance/database/table` (`mongodb/shop/products`)."));
        }
        let document = |key: &str| -> Result<Option<Document>, String> {
            match rule.and_then(|rule| rule.get(key)) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::Object(_)) => match am_value::json5::from_json(
                    rule.and_then(|rule| rule.get(key)).cloned().unwrap_or(Value::Null),
                ) {
                    Bson::Document(document) => Ok(Some(document)),
                    _ => Err(format!("`{key}` is an object of columns.")),
                },
                Some(_) => Err(format!("`{key}` is an object of columns.")),
            }
        };
        let condition = document("where")?;
        let set = document("set")?;
        let fields = match rule.and_then(|rule| rule.get("fields")) {
            None | Some(Value::Null) => None,
            Some(Value::Array(fields)) => {
                Some(fields.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>())
            }
            Some(_) => return Err("`fields` is a list of columns.".to_owned()),
        };
        let allow = match rule.and_then(|rule| rule.get("allow")) {
            None | Some(Value::Null) => None,
            Some(Value::Array(words)) => {
                let mut allowed = Vec::new();
                for word in words {
                    let Some(write) = word.as_str().and_then(Write::of) else {
                        return Err(format!("`allow` : {word} is none of 'create', 'update', 'delete'."));
                    };
                    allowed.push(write);
                }
                Some(allowed)
            }
            Some(_) => return Err("`allow` is a list : ['create'], ['create', 'update']...".to_owned()),
        };
        Ok(Self {
            instance: (*instance).to_owned(),
            database: (*database).to_owned(),
            table: (*name).to_owned(),
            condition,
            set,
            require_user: rule.and_then(|rule| rule.get("requireUser")).and_then(Value::as_bool).unwrap_or(false),
            fields,
            allow,
        })
    }

    fn names(&self, table: &Table<'_>) -> bool {
        self.instance == table.instance
            && self.database == table.database
            && (self.table == "*" || self.table == table.name)
    }

    /// The condition of its rows for a visitor, who has to be signed in when the rule asks for it.
    fn rows_of(&self, visitor: Visitor<'_>) -> Result<Option<Document>, Refused> {
        let uses_user = self.require_user
            || self.condition.as_ref().is_some_and(names_user)
            || self.set.as_ref().is_some_and(names_user);
        if uses_user && visitor.is_none() {
            let table = format!("{}/{}/{}", self.instance, self.database, self.table);
            return Err(Refused::new(401, format!("{table} is for signed-in visitors : sign in first.")));
        }
        self.condition.as_ref().map(|condition| with_user(condition, visitor)).transpose()
    }

    /// What every saved row gets : `set`, else the equalities of `where`.
    fn forced(&self) -> Option<Document> {
        self.set.clone().or_else(|| {
            let condition = self.condition.as_ref()?;
            let equalities: Document = condition
                .iter()
                .filter(|(key, value)| !key.starts_with('$') && !matches!(value, Bson::Document(_) | Bson::Array(_)))
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect();
            (!equalities.is_empty()).then_some(equalities)
        })
    }
}

/// A table a call names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Table<'a> {
    /// The instance.
    pub instance: &'a str,
    /// The database.
    pub database: &'a str,
    /// The table.
    pub name: &'a str,
}

/// What a call of `ctx.db` does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Reads rows.
    Read,
    /// Reads one row, by its id.
    ReadOne,
    /// Writes rows it finds by a condition.
    WriteFound,
    /// Writes one row, by its id.
    WriteOne,
    /// Saves new rows.
    Save,
}

/// The kind of a method of `ctx.db` (`query`, `gen.queryGen`), `None` for a method which is none.
#[must_use]
pub fn kind_of(method: &str) -> Option<Kind> {
    let method = method.strip_prefix("gen.").map_or(method, |method| method.strip_suffix("Gen").unwrap_or(method));
    Some(match method {
        "getAll" | "query" | "count" | "distinct" | "distinctQuery" | "aggregate" => Kind::Read,
        "getById" => Kind::ReadOne,
        "updateMany" | "removeByQuery" | "arrayOperations" => Kind::WriteFound,
        "updateById" | "replaceById" | "removeById" => Kind::WriteOne,
        "saveSingleOrMultiple" | "masterSave" => Kind::Save,
        _ => return None,
    })
}

/// Why a call is refused : its status and what the page is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// The HTTP status of the refusal.
    pub status: u16,
    /// What the page is told.
    pub message: String,
}

impl Refused {
    fn new(status: u16, message: impl Into<String>) -> Self {
        Self { status, message: message.into() }
    }
}

/// What the schema of a table says of the tables its columns lead to : for every column which refers to a table
/// (or stands for the rows of one), that table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Links {
    links: Vec<(String, String, String, String)>,
}

impl Links {
    /// The links of a schema (`properties` of its document), in the database of the table unless a column names
    /// another one. Nothing for a table without a schema.
    #[must_use]
    pub fn of(properties: Option<&Document>, instance: &str, database: &str) -> Self {
        let mut links = Vec::new();
        for (column, property) in properties.into_iter().flatten() {
            let Bson::Document(property) = property else { continue };
            let Ok(table) = property.get_str("collection") else { continue };
            let text = |key: &str, or: &str| {
                property.get_str(key).ok().filter(|text| !text.is_empty()).unwrap_or(or).to_owned()
            };
            links.push((column.clone(), text("instance", instance), text("database", database), table.to_owned()));
        }
        Self { links }
    }

    fn table_of(&self, column: &str) -> Option<Table<'_>> {
        self.links.iter().find(|(name, ..)| name == column).map(|(_, instance, database, name)| Table {
            instance,
            database,
            name,
        })
    }
}

/// A call of `ctx.db` let through : its query with the rule of its table in it, and what is checked of the row of
/// a call by id.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    /// The query the call is made with.
    pub query: Document,
    /// The condition the row of a call by id has to meet ([`Plan::check_row`]).
    pub row_condition: Option<Document>,
    /// The columns a read gives, when not all.
    pub fields: Option<Vec<String>>,
}

/// The visitor's fields, for `$user.<field>` : the user JSON the website knows the visitor by.
pub type Visitor<'a> = Option<&'a Value>;

/// Lets a call of `ctx.db` through, or refuses it : the table is listed for what the call does, the visitor is signed
/// in when the rule asks for it, the tables the call reads on the way are listed too, and the rule of the rows is
/// put into the query.
///
/// # Errors
///
/// The call is refused : 403 for a table which is not listed, 401 for a visitor who has to sign in.
pub fn plan(
    rules: &Rules,
    method: &str,
    query: &Document,
    visitor: Visitor<'_>,
    links: &Links,
) -> Result<Plan, Refused> {
    let kind = kind_of(method).ok_or_else(|| Refused::new(400, format!("ctx.db.{method} is no call of ctx.db.")))?;
    let text = |key: &str| query.get_str(key).ok().filter(|text| !text.is_empty());
    let (Some(instance), Some(database)) = (text("instance"), text("database")) else {
        return Err(Refused::new(400, format!("ctx.db.{method} names its `instance`, `database` and `table`.")));
    };
    let Some(name) = text("table").or_else(|| text("collection")) else {
        return Err(Refused::new(400, format!("ctx.db.{method} names its `instance`, `database` and `table`.")));
    };
    let table = Table { instance, database, name };
    let reads = matches!(kind, Kind::Read | Kind::ReadOne);
    let list = if reads { &rules.read } else { &rules.write };
    let Some(rule) = list.iter().find(|rule| rule.names(&table)) else {
        let listed = if reads { "data.read" } else { "data.write" };
        return Err(Refused::new(
            403,
            format!(
                "The website does not {} {instance}/{database}/{name} : add '{instance}/{database}/{name}' to {listed} of site.config.ts.",
                if reads { "read" } else { "write" }
            ),
        ));
    };
    let method_name = method.strip_prefix("gen.").map_or(method, |method| method.strip_suffix("Gen").unwrap_or(method));
    if !reads && let Some(allowed) = &rule.allow {
        let wanted = Write::of_method(method_name);
        if let Some(refused) = wanted.iter().find(|write| !allowed.contains(write)) {
            let words: Vec<&str> = allowed.iter().map(|write| write.word()).collect();
            return Err(Refused::new(
                403,
                format!(
                    "The website may not {} rows of {instance}/{database}/{name} : the rule of data.write allows {}.",
                    refused.word(),
                    if words.is_empty() { "nothing".to_owned() } else { words.join(", ") }
                ),
            ));
        }
    }
    let condition = rule.rows_of(visitor)?;
    let forced = rule.forced().map(|forced| with_user(&forced, visitor)).transpose()?;
    // What the call reads on the way : the tables paths go through, and the tables of `deep`.
    check_joins(rules, query, links)?;

    let mut query = query.clone();
    if let Some(deep) = query.get_mut("deep") {
        keep_deep(rules, deep, &table, visitor)?;
    }
    let mut row_condition = None;
    match kind {
        Kind::Read if method_name == "aggregate" => {
            let mut stages = query.get_array("aggregateQuery").cloned().unwrap_or_default();
            let views = views_of(rules, &stages, &table, visitor)?;
            if condition.is_some() || rule.fields.is_some() {
                stages = keep_stages(stages, condition.as_ref(), rule.fields.as_deref(), &table)?;
            }
            keep_joins(&mut stages, &views).map_err(refused_by)?;
            query.insert("aggregateQuery", stages);
        }
        Kind::Read => {
            if let Some(condition) = &condition {
                match method_name {
                    "getAll" | "distinct" => {
                        // The query string of these is no place for a condition : the rows are found by `find`.
                        let mut params = query.get_document("queryParams").ok().cloned().unwrap_or_default();
                        let asked = params.get("find").cloned().and_then(|find| match find {
                            Bson::String(text) => am_value::json::parse(&text).ok(),
                            other => Some(other),
                        });
                        params.insert("find", am_value::json::to_string(&Bson::Document(and(asked, condition))));
                        query.insert("queryParams", params);
                        query.insert("find", and(query.get("find").cloned(), condition));
                    }
                    _ => {
                        query.insert("find", and(query.get("find").cloned(), condition));
                    }
                }
            }
            if let Some(fields) = &rule.fields {
                keep_to_fields(&mut query, method_name, fields, &table)?;
            }
        }
        Kind::ReadOne => {
            row_condition.clone_from(&condition);
            if let Some(fields) = &rule.fields {
                query.insert("select", select_within(query.get("select"), fields));
            }
        }
        Kind::WriteFound => {
            if let Some(condition) = &condition {
                query.insert("find", and(query.get("find").cloned(), condition));
            }
            if let (Some(forced), Some(Bson::Document(update))) = (&forced, query.get_mut("updateData")) {
                force(update, forced);
            }
        }
        Kind::WriteOne => {
            row_condition.clone_from(&condition);
            if let (Some(forced), Some(Bson::Document(update))) = (&forced, query.get_mut("updateData")) {
                force(update, forced);
            }
        }
        Kind::Save => {
            if let Some(forced) = &forced {
                match query.get_mut("saveData") {
                    Some(Bson::Document(row)) => force(row, forced),
                    Some(Bson::Array(rows)) => {
                        for row in rows.iter_mut().filter_map(Bson::as_document_mut) {
                            force(row, forced);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(Plan { query, row_condition, fields: rule.fields.clone() })
}

impl Plan {
    /// Whether the row a call by id found meets the rule of its table : a row which does not is not found.
    #[must_use]
    pub fn check_row(&self, row: &Bson) -> bool {
        let Some(condition) = &self.row_condition else { return true };
        let Some(row) = row.as_document() else { return false };
        meets(row, condition)
    }
}

/// Whether a row meets a condition of a rule : equalities, `$in`, `$ne`, `$and`, `$or` (what a rule of rows is made
/// of). An operator it does not know does not meet.
fn meets(row: &Document, condition: &Document) -> bool {
    condition.iter().all(|(key, wanted)| match key.as_str() {
        "$and" => wanted
            .as_array()
            .is_some_and(|all| all.iter().all(|one| one.as_document().is_some_and(|one| meets(row, one)))),
        "$or" => wanted
            .as_array()
            .is_some_and(|any| any.iter().any(|one| one.as_document().is_some_and(|one| meets(row, one)))),
        column => {
            let value = get_path(row, column);
            match wanted {
                Bson::Document(operators) if operators.keys().all(|key| key.starts_with('$')) => {
                    operators.iter().all(|(operator, operand)| match operator.as_str() {
                        "$eq" => same(value, operand),
                        "$ne" => !same(value, operand),
                        "$in" => operand.as_array().is_some_and(|list| list.iter().any(|item| same(value, item))),
                        "$nin" => operand.as_array().is_some_and(|list| !list.iter().any(|item| same(value, item))),
                        "$exists" => value.is_some() == am_value::js::value::is_truthy(operand),
                        _ => false,
                    })
                }
                wanted => same(value, wanted),
            }
        }
    })
}

/// Whether a value of a row is the value a rule asks for : the same text, number or id, an id and its text, a
/// number and its text, or a list which holds it.
fn same(value: Option<&Bson>, wanted: &Bson) -> bool {
    let Some(value) = value else { return matches!(wanted, Bson::Null) };
    if let Bson::Array(items) = value {
        return items.iter().any(|item| same(Some(item), wanted));
    }
    let text = |value: &Bson| match value {
        Bson::ObjectId(id) => Some(id.to_hex()),
        Bson::String(text) => Some(text.clone()),
        Bson::Int32(number) => Some(number.to_string()),
        Bson::Int64(number) => Some(number.to_string()),
        Bson::Double(number) if number.fract() == 0.0 && number.is_finite() => Some(format!("{number:.0}")),
        Bson::Double(number) => Some(number.to_string()),
        Bson::Boolean(flag) => Some(flag.to_string()),
        _ => None,
    };
    match (text(value), text(wanted)) {
        (Some(left), Some(right)) => left == right,
        _ => value == wanted,
    }
}

fn get_path<'a>(row: &'a Document, path: &str) -> Option<&'a Bson> {
    let mut parts = path.split('.');
    let mut value = row.get(parts.next()?)?;
    for part in parts {
        value = value.as_document()?.get(part)?;
    }
    Some(value)
}

/// `{ $and: [asked, condition] }`, or the condition alone when nothing was asked.
fn and(asked: Option<Bson>, condition: &Document) -> Document {
    match asked {
        Some(Bson::Document(asked)) if !asked.is_empty() => {
            doc! { "$and": [Bson::Document(asked), Bson::Document(condition.clone())] }
        }
        _ => condition.clone(),
    }
}

/// The values a saved row gets, over what it was given.
fn force(row: &mut Document, forced: &Document) {
    for (key, value) in forced {
        row.insert(key.clone(), value.clone());
    }
}

/// The stages of an aggregation kept to the rule of its table : the rows of the rule are found first, and the stages after that
/// see its columns only. A stage MongoDB takes in the first place only stays there : what is not of the rule is left out right
/// behind it, and a search of text gets the condition beside it. So do the stages which choose among the rows by columns of the
/// rule and order them : MongoDB reads an index for `$sort` only while nothing but a `$match` is in front of it.
fn keep_stages(
    mut stages: Vec<Bson>,
    condition: Option<&Document>,
    fields: Option<&[String]>,
    table: &Table<'_>,
) -> Result<Vec<Bson>, Refused> {
    let first = stages.first_mut().and_then(Bson::as_document_mut);
    let gives = first.as_ref().and_then(|stage| stage.keys().next()).and_then(|stage| First::of(stage));
    let mut place = 0;
    let mut condition = condition;
    match (gives, first) {
        (Some(First::Rows), _) => place = 1,
        // It gives no row, so no column of one.
        (Some(First::Known | First::Counts), _) if condition.is_none() => return Ok(stages),
        (Some(_), Some(stage)) => {
            let (stage, Table { instance, database, name }) = (stage.keys().next().cloned().unwrap_or_default(), table);
            return Err(Refused::new(
                403,
                format!(
                    "{stage} tells of all of {instance}/{database}/{name}, and the website reads a part of it (its rule in data.read of site.config.ts)."
                ),
            ));
        }
        (None, Some(stage)) if searches_text(stage) => {
            if let Some(condition) = condition.take() {
                let asked = stage.get("$match").cloned();
                stage.insert("$match", and(asked, condition));
            }
            place = 1;
        }
        _ => {}
    }
    if let Some(condition) = condition {
        stages.insert(place, Bson::Document(doc! { "$match": condition.clone() }));
        place += 1;
    }
    if let Some(fields) = fields {
        // (Below a column can be another table : `customer_id.email`.)
        let is_given = |path: &str| !path.contains('.') && fields.iter().any(|field| field == path);
        place += choosing(stages.iter().skip(place).map_while(Bson::as_document), is_given);
        let mut project: Document = fields.iter().map(|field| (field.clone(), Bson::Int32(1))).collect();
        if !fields.iter().any(|field| field == "_id") {
            project.insert("_id", 0);
        }
        stages.insert(place, Bson::Document(doc! { "$project": project }));
    }
    Ok(stages)
}

/// A read of many rows kept to the columns of its rule, as each call takes them : `select` of a query, `select` of
/// the query string of `getAll`, the one column of `distinct` among them ; a count gives no column. (An aggregation :
/// [`keep_stages`].)
fn keep_to_fields(query: &mut Document, method: &str, fields: &[String], table: &Table<'_>) -> Result<(), Refused> {
    match method {
        "count" => {}
        "getAll" => {
            let mut params = query.get_document("queryParams").ok().cloned().unwrap_or_default();
            if let Bson::Document(kept) = select_within(params.get("select"), fields) {
                params.insert("select", kept.keys().cloned().collect::<Vec<_>>().join(","));
            }
            query.insert("queryParams", params);
        }
        "distinct" | "distinctQuery" => {
            let asked = query.get_str("distinctField").unwrap_or_default();
            let column = asked.split('.').next().unwrap_or_default();
            if !fields.iter().any(|field| field == column || field.split('.').next() == Some(column)) {
                let Table { instance, database, name } = table;
                return Err(Refused::new(
                    403,
                    format!(
                        "The website reads the columns {} of {instance}/{database}/{name} : `{asked}` is none of them (the fields of its rule in data.read of site.config.ts).",
                        fields.join(", ")
                    ),
                ));
            }
        }
        _ => {
            query.insert("select", select_within(query.get("select"), fields));
        }
    }
    Ok(())
}

/// What a read selects, kept to the columns of a rule : the columns it asked for which are among them, else all of
/// them.
fn select_within(asked: Option<&Bson>, fields: &[String]) -> Bson {
    let asked: Vec<String> = match asked {
        Some(Bson::String(text)) => text.split([' ', ',']).filter(|name| !name.is_empty()).map(str::to_owned).collect(),
        Some(Bson::Document(document)) => {
            document.iter().filter(|(_, on)| am_value::js::value::is_truthy(on)).map(|(name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    };
    let included: Vec<&String> = asked.iter().filter(|name| !name.starts_with('-')).collect();
    let excluded: Vec<&str> = asked.iter().filter_map(|name| name.strip_prefix('-')).collect();
    let kept: Vec<String> = if included.is_empty() {
        fields.iter().filter(|field| !excluded.contains(&field.as_str())).cloned().collect()
    } else {
        included.into_iter().filter(|name| fields.iter().any(|field| field == *name)).cloned().collect()
    };
    let mut select = Document::new();
    for field in kept {
        select.insert(field, 1);
    }
    if select.is_empty() {
        // Nothing asked is allowed : the id alone.
        select.insert("_id", 1);
    }
    Bson::Document(select)
}

/// Whether a part of a rule names a field of the visitor.
fn names_user(document: &Document) -> bool {
    document.values().any(|value| match value {
        Bson::String(text) => text.starts_with("$user"),
        Bson::Document(inner) => names_user(inner),
        Bson::Array(items) => items.iter().any(|item| match item {
            Bson::String(text) => text.starts_with("$user"),
            Bson::Document(inner) => names_user(inner),
            _ => false,
        }),
        _ => false,
    })
}

/// A part of a rule with the fields of the visitor in place of `'$user.<field>'`.
fn with_user(document: &Document, visitor: Visitor<'_>) -> Result<Document, Refused> {
    let mut out = Document::new();
    for (key, value) in document {
        out.insert(key.clone(), value_with_user(value, visitor)?);
    }
    Ok(out)
}

fn value_with_user(value: &Bson, visitor: Visitor<'_>) -> Result<Bson, Refused> {
    Ok(match value {
        Bson::String(text) if text == "$user" || text.starts_with("$user.") => {
            let Some(visitor) = visitor else {
                return Err(Refused::new(401, "Sign in first : the rows of this table are the visitor's own."));
            };
            let path = text.strip_prefix("$user").unwrap_or_default().trim_start_matches('.');
            let mut found = visitor;
            for part in path.split('.').filter(|part| !part.is_empty()) {
                found = found.get(part).unwrap_or(&Value::Null);
            }
            if found.is_null() {
                return Err(Refused::new(
                    403,
                    format!(
                        "The visitor has no `{path}` : the rule of the table names a field the user does not have."
                    ),
                ));
            }
            am_value::json5::from_json(found.clone())
        }
        Bson::Document(inner) => Bson::Document(with_user(inner, visitor)?),
        Bson::Array(items) => {
            Bson::Array(items.iter().map(|item| value_with_user(item, visitor)).collect::<Result<_, _>>()?)
        }
        other => other.clone(),
    })
}

/// The rule of `read` of a table a call reads on the way (`what` : by what), or why there is none.
fn rule_on_the_way<'r>(rules: &'r Rules, table: &Table<'_>, what: &str) -> Result<&'r TableRule, Refused> {
    rules.read.iter().find(|rule| rule.names(table)).ok_or_else(|| {
        let Table { instance, database, name } = table;
        Refused::new(
            403,
            format!("{what} reads {instance}/{database}/{name} : add '{instance}/{database}/{name}' to data.read of site.config.ts."),
        )
    })
}

/// The tables the paths of a call go through have rules of `read` which give the columns it names there.
fn check_joins(rules: &Rules, query: &Document, links: &Links) -> Result<(), Refused> {
    // A condition can be written as a path, and as an object in an object.
    let flat = |asked: Option<&Bson>| flat::flatten(&mut asked?.clone(), false).ok().map(Bson::Document);
    let first = query.get_array("aggregateQuery").ok().and_then(|stages| stages.first()?.as_document()?.get("$match"));
    let (find, first) = (flat(query.get("find")), flat(first));
    for asked in [find.as_ref(), query.get("select"), query.get("sort"), first.as_ref()] {
        let mut paths = Vec::new();
        collect_paths(asked, &mut paths);
        for path in paths {
            let Some((first, column)) = path.trim_start_matches('-').split_once('.') else { continue };
            let Some(other) = links.table_of(first) else { continue };
            let rule = rule_on_the_way(rules, &other, &format!("`{path}`"))?;
            let is_given = |fields: &Vec<String>| {
                fields.iter().any(|field| {
                    column == field || column.strip_prefix(field.as_str()).is_some_and(|rest| rest.starts_with('.'))
                })
            };
            if let Some(fields) = rule.fields.as_ref().filter(|fields| !is_given(fields)) {
                let Table { instance, database, name } = other;
                return Err(Refused::new(
                    403,
                    format!(
                        "`{path}` : the website reads the columns {} of {instance}/{database}/{name} (the fields of its rule in data.read of site.config.ts).",
                        fields.join(", ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// What a page sees of the tables an aggregation reads besides its own : the rows and the columns of their rules of `read`. An
/// aggregation which writes is refused : `ctx.db` saves rows with the calls which do, under the rules of `write`.
fn views_of(rules: &Rules, stages: &[Bson], table: &Table<'_>, visitor: Visitor<'_>) -> Result<Views, Refused> {
    let stages: Vec<Document> = stages.iter().filter_map(Bson::as_document).cloned().collect();
    if let Some(into) = pipeline::written_by(&stages) {
        return Err(Refused::new(
            403,
            format!(
                "ctx.db.aggregate reads, and this one writes {} : save rows with ctx.db.saveSingleOrMultiple (data.write of site.config.ts).",
                into.collection
            ),
        ));
    }
    let mut views = Views::new();
    for other in pipeline::read_by(&stages) {
        let of =
            Table { name: &other.collection, database: other.database.as_deref().unwrap_or(table.database), ..*table };
        let rule = rule_on_the_way(rules, &of, "The aggregation")?;
        let view = View { rows: rule.rows_of(visitor)?, columns: rule.fields.as_deref().map(Columns::only) };
        views.insert(other, view);
    }
    Ok(views)
}

/// Why a stage can not be kept to the rule of the table it reads. (What is said of the groups of a caller is said of the rules of
/// the website.)
fn refused_by(thrown: Thrown) -> Refused {
    let message = match thrown {
        Thrown::Errors(errors) => errors.first().and_then(|error| error.get_str("message").ok()).map(str::to_owned),
        _ => None,
    };
    Refused::new(
        403,
        message.filter(|message| !message.contains("our groups")).unwrap_or_else(|| {
            "The aggregation asks a column of another table which the website does not read (the fields of its rule in data.read of site.config.ts).".to_owned()
        }),
    )
}

/// Keeps the rows `deep` brings to the rules of their tables : each needs one of `read`, whose rows and columns it gives.
fn keep_deep(rules: &Rules, deep: &mut Bson, table: &Table<'_>, visitor: Visitor<'_>) -> Result<(), Refused> {
    let items: Vec<&mut Document> = match deep {
        Bson::Array(items) => items.iter_mut().filter_map(Bson::as_document_mut).collect(),
        Bson::Document(one) => vec![one],
        _ => Vec::new(),
    };
    for item in items {
        let text = |key: &str| item.get_str(key).ok().filter(|text| !text.is_empty()).map(str::to_owned);
        let Some(name) = text("t_col").or_else(|| text("t_table")).or_else(|| text("collection")) else {
            return Err(Refused::new(400, "Every `deep` of ctx.db names its table (`t_col`)."));
        };
        let instance = text("t_instance").unwrap_or_else(|| table.instance.to_owned());
        let database = text("t_db").or_else(|| text("t_database")).unwrap_or_else(|| table.database.to_owned());
        let of = Table { instance: &instance, database: &database, name: &name };
        let rule = rule_on_the_way(rules, &of, "`deep`")?;
        if let Some(condition) = rule.rows_of(visitor)? {
            item.insert("find", and(item.get("find").cloned(), &condition));
        }
        if let Some(fields) = &rule.fields {
            item.insert("select", select_within(item.get("select"), fields));
        }
        if let Some(inner) = item.get_mut("deep") {
            keep_deep(rules, inner, &of, visitor)?;
        }
    }
    Ok(())
}

fn collect_paths(value: Option<&Bson>, paths: &mut Vec<String>) {
    match value {
        Some(Bson::String(text)) => {
            paths.extend(text.split([' ', ',']).filter(|name| !name.is_empty()).map(str::to_owned));
        }
        Some(Bson::Document(document)) => {
            for (key, inner) in document {
                if key.starts_with('$') {
                    if let Bson::Array(items) = inner {
                        for item in items {
                            collect_paths(Some(item), paths);
                        }
                    } else {
                        collect_paths(Some(inner), paths);
                    }
                } else {
                    paths.push(key.clone());
                }
            }
        }
        Some(Bson::Array(items)) => {
            for item in items {
                collect_paths(Some(item), paths);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules(data: &Value) -> Rules {
        Rules::of(Some(data)).expect("rules")
    }

    fn shop() -> Rules {
        rules(&json!({
            "read": [
                "mongodb/shop/products",
                "mongodb/shop/categories",
                { "table": "mongodb/shop/orders", "where": { "customer_id": "$user.customer_id" } },
                { "table": "mongodb/shop/customers", "where": { "customer_id": "$user.customer_id" }, "fields": ["customer_id", "email", "country"] },
            ],
            "write": [
                "mongodb/shop/contact_messages",
                { "table": "mongodb/shop/orders", "where": { "customer_id": "$user.customer_id" } },
            ],
        }))
    }

    fn ann() -> Value {
        json!({ "customer_id": 1001, "email": "ann@example.com", "groups": ["customer"] })
    }

    fn query(table: &str, more: Document) -> Document {
        let mut query = doc! { "instance": "mongodb", "database": "shop", "table": table };
        query.extend(more);
        query
    }

    #[test]
    fn a_table_which_is_not_listed_is_refused() {
        let refused =
            plan(&shop(), "query", &query("payments", doc! {}), Some(&ann()), &Links::default()).expect_err("refused");
        assert_eq!(refused.status, 403);
        assert!(
            refused.message.contains("add 'mongodb/shop/payments' to data.read of site.config.ts"),
            "{}",
            refused.message
        );
        let refused = plan(&shop(), "updateMany", &query("products", doc! {}), Some(&ann()), &Links::default())
            .expect_err("read only");
        assert!(refused.message.contains("data.write"), "{}", refused.message);
        let nothing = Rules::default();
        assert_eq!(
            plan(&nothing, "query", &query("products", doc! {}), None, &Links::default())
                .expect_err("nothing listed")
                .status,
            403
        );
        assert_eq!(
            plan(&shop(), "query", &doc! { "table": "products" }, None, &Links::default()).expect_err("unnamed").status,
            400
        );
        assert_eq!(
            plan(&shop(), "dropEverything", &query("products", doc! {}), None, &Links::default())
                .expect_err("no call")
                .status,
            400
        );
    }

    #[test]
    fn a_listed_table_is_read_as_asked() {
        let asked = query("products", doc! { "find": { "price": { "$gt": 10 } }, "limit": 5 });
        let plan = plan(&shop(), "query", &asked, None, &Links::default()).expect("let through");
        assert_eq!(plan.query, asked);
        let wildcard = rules(&json!({ "read": ["mongodb/shop/*"] }));
        assert!(super::plan(&wildcard, "gen.queryGen", &query("anything", doc! {}), None, &Links::default()).is_ok());
    }

    #[test]
    fn the_rows_of_a_visitor_are_the_only_ones_reached() {
        let asked = query("orders", doc! { "find": { "status": "PAID" } });
        let plan = plan(&shop(), "query", &asked, Some(&ann()), &Links::default()).expect("let through");
        assert_eq!(
            plan.query.get_document("find").expect("find"),
            &doc! { "$and": [{ "status": "PAID" }, { "customer_id": 1001_i32 }] }
        );
        let count =
            super::plan(&shop(), "count", &query("orders", doc! {}), Some(&ann()), &Links::default()).expect("count");
        assert_eq!(count.query.get_document("find").expect("find"), &doc! { "customer_id": 1001_i32 });
        let refused =
            super::plan(&shop(), "query", &query("orders", doc! {}), None, &Links::default()).expect_err("anonymous");
        assert_eq!(refused.status, 401);
        // A condition the page writes can not escape the rule : it stays one side of the `$and`.
        let sneaky = query("orders", doc! { "find": { "$or": [{ "customer_id": 2002 }, { "x": 1 }] } });
        let plan = super::plan(&shop(), "query", &sneaky, Some(&ann()), &Links::default()).expect("let through");
        assert_eq!(
            plan.query.get_document("find").expect("find").get_array("$and").expect("and")[1],
            Bson::Document(doc! { "customer_id": 1001_i32 })
        );
    }

    #[test]
    fn get_all_distinct_and_aggregate_keep_to_the_rows_too() {
        let all = plan(
            &shop(),
            "getAll",
            &query("orders", doc! { "queryParams": { "limit": 5 } }),
            Some(&ann()),
            &Links::default(),
        )
        .expect("getAll");
        let params = all.query.get_document("queryParams").expect("params");
        assert_eq!(params.get_str("find").expect("find"), r#"{"customer_id":1001}"#);
        let aggregate = plan(
            &shop(),
            "aggregate",
            &query("orders", doc! { "aggregateQuery": [{ "$group": { "_id": "$status" } }] }),
            Some(&ann()),
            &Links::default(),
        )
        .expect("aggregate");
        assert_eq!(
            aggregate.query.get_array("aggregateQuery").expect("stages"),
            &vec![
                Bson::Document(doc! { "$match": { "customer_id": 1001_i32 } }),
                Bson::Document(doc! { "$group": { "_id": "$status" } })
            ]
        );
    }

    #[test]
    fn one_row_by_its_id_is_checked_against_the_rule() {
        let plan = plan(&shop(), "getById", &query("orders", doc! { "id": "x" }), Some(&ann()), &Links::default())
            .expect("getById");
        assert!(plan.check_row(&Bson::Document(doc! { "_id": "x", "customer_id": 1001 })));
        assert!(plan.check_row(&Bson::Document(doc! { "_id": "x", "customer_id": "1001" })), "a number and its text");
        assert!(!plan.check_row(&Bson::Document(doc! { "_id": "x", "customer_id": 2002 })));
        assert!(!plan.check_row(&Bson::Document(doc! { "_id": "x" })));
        assert!(!plan.check_row(&Bson::Null));
        let products = super::plan(&shop(), "getById", &query("products", doc! { "id": "p" }), None, &Links::default())
            .expect("no rule");
        assert!(products.check_row(&Bson::Null), "a table without a rule of rows checks nothing");
    }

    #[test]
    fn saved_rows_get_the_fields_of_the_visitor() {
        let one = query("orders", doc! { "saveData": { "customer_id": 2002, "total_cents": 500 } });
        let plan = plan(&shop(), "saveSingleOrMultiple", &one, Some(&ann()), &Links::default()).expect("save");
        assert_eq!(
            plan.query.get_document("saveData").expect("row"),
            &doc! { "customer_id": 1001_i32, "total_cents": 500 }
        );
        let many = query("orders", doc! { "saveData": [{ "total_cents": 1 }, { "total_cents": 2 }] });
        let plan = super::plan(&shop(), "saveSingleOrMultiple", &many, Some(&ann()), &Links::default()).expect("save");
        for row in plan.query.get_array("saveData").expect("rows") {
            assert_eq!(row.as_document().expect("a row").get("customer_id"), Some(&Bson::Int32(1001)));
        }
        let update = query("orders", doc! { "id": "o1", "updateData": { "status": "PAID", "customer_id": 2002 } });
        let plan = super::plan(&shop(), "updateById", &update, Some(&ann()), &Links::default()).expect("update");
        assert_eq!(
            plan.query.get_document("updateData").expect("update"),
            &doc! { "status": "PAID", "customer_id": 1001_i32 }
        );
        assert!(plan.row_condition.is_some());
        let many = query("orders", doc! { "find": {}, "updateData": { "status": "X" } });
        let plan = super::plan(&shop(), "updateMany", &many, Some(&ann()), &Links::default()).expect("update many");
        assert_eq!(plan.query.get_document("find").expect("find"), &doc! { "customer_id": 1001_i32 });
    }

    #[test]
    fn a_read_gives_the_columns_of_its_rule_only() {
        let asked = query("customers", doc! { "select": "email password" });
        let plan = plan(&shop(), "query", &asked, Some(&ann()), &Links::default()).expect("query");
        assert_eq!(plan.query.get("select"), Some(&Bson::Document(doc! { "email": 1 })));
        let all = super::plan(&shop(), "query", &query("customers", doc! {}), Some(&ann()), &Links::default())
            .expect("query");
        assert_eq!(all.query.get("select"), Some(&Bson::Document(doc! { "customer_id": 1, "email": 1, "country": 1 })));
        let without = super::plan(
            &shop(),
            "query",
            &query("customers", doc! { "select": "-email" }),
            Some(&ann()),
            &Links::default(),
        )
        .expect("query");
        assert_eq!(without.query.get("select"), Some(&Bson::Document(doc! { "customer_id": 1, "country": 1 })));
    }

    #[test]
    fn every_read_of_many_rows_keeps_to_the_columns_of_its_rule() {
        let rules = shop();
        let plan = |method: &str, more: Document| {
            super::plan(&rules, method, &query("customers", more), Some(&ann()), &Links::default())
        };
        // A count gives no column : nothing to select (its body takes none).
        let count = plan("count", doc! { "find": {} }).expect("count");
        assert!(count.query.get("select").is_none());
        // getAll : the select of its query string.
        let all = plan("getAll", doc! { "queryParams": { "select": "email,password" } }).expect("getAll");
        assert_eq!(all.query.get_document("queryParams").expect("params").get_str("select").ok(), Some("email"));
        assert!(all.query.get("select").is_none());
        let every = plan("getAll", doc! {}).expect("getAll");
        assert_eq!(
            every.query.get_document("queryParams").expect("params").get_str("select").ok(),
            Some("customer_id,email,country")
        );
        // distinct : a column of the rule, else refused.
        assert!(plan("distinct", doc! { "distinctField": "country" }).is_ok());
        let refused = plan("distinctQuery", doc! { "distinctField": "password", "find": {} }).expect_err("refused");
        assert_eq!(refused.status, 403, "{}", refused.message);
        // aggregate : the stages after the rows are found see the columns of the rule only.
        let grouped = plan(
            "aggregate",
            doc! { "aggregateQuery": [{ "$group": { "_id": null, "top": { "$max": "$password" } } }] },
        )
        .expect("aggregate");
        let stages = grouped.query.get_array("aggregateQuery").expect("stages");
        assert_eq!(stages[0], Bson::Document(doc! { "$match": { "customer_id": 1001_i32 } }));
        assert_eq!(
            stages[1],
            Bson::Document(doc! { "$project": { "customer_id": 1, "email": 1, "country": 1, "_id": 0 } })
        );
        assert!(stages[2].as_document().is_some_and(|stage| stage.contains_key("$group")), "{stages:?}");
    }

    #[test]
    fn a_stage_which_has_to_be_the_first_one_of_an_aggregation_stays_there() {
        let rules = rules(&json!({
            "read": [
                { "table": "mongodb/shop/orders", "where": { "customer_id": "$user.customer_id" } },
                { "table": "mongodb/shop/products", "fields": ["_id", "name"] },
                { "table": "mongodb/shop/customers", "where": { "customer_id": "$user.customer_id" }, "fields": ["_id"] },
                "mongodb/shop/categories",
            ],
        }));
        let stages = |table: &str, asked: &Bson| {
            let asked = query(table, doc! { "aggregateQuery": asked });
            let plan = plan(&rules, "aggregate", &asked, Some(&ann()), &Links::default());
            plan.map(|plan| plan.query.get("aggregateQuery").cloned().unwrap_or(Bson::Null)).map_err(|said| said.status)
        };
        let near = bson::bson!({ "$geoNear": { "near": [1, 2], "distanceField": "far" } });
        let own = bson::bson!({ "$match": { "customer_id": 1001_i32 } });
        let (names, ids) =
            (bson::bson!({ "$project": { "_id": 1, "name": 1 } }), bson::bson!({ "$project": { "_id": 1 } }));
        // The rows a stage finds by itself are the ones of the rule right behind it.
        for (table, wanted) in [
            ("orders", bson::bson!([near.clone(), own.clone(), { "$limit": 5 }])),
            ("products", bson::bson!([near.clone(), { "$limit": 5 }, names.clone()])),
            ("customers", bson::bson!([near.clone(), own, { "$limit": 5 }, ids.clone()])),
            ("categories", bson::bson!([near.clone(), { "$limit": 5 }])),
        ] {
            assert_eq!(stages(table, &bson::bson!([near.clone(), { "$limit": 5 }])), Ok(wanted), "{table}");
        }
        // A search of text is one condition with the rule.
        let text = bson::bson!({ "$match": { "$text": { "$search": "tea" } } });
        let both =
            bson::bson!({ "$match": { "$and": [{ "$text": { "$search": "tea" } }, { "customer_id": 1001_i32 }] } });
        assert_eq!(stages("customers", &bson::bson!([text.clone()])), Ok(bson::bson!([both, ids])));
        assert_eq!(stages("products", &bson::bson!([text.clone()])), Ok(bson::bson!([text, names.clone()])));
        // An index is read for the order of the rows as long as nothing is in front : by columns of the rule it stays there.
        let newest = |by: &str| bson::bson!([{ "$match": { "name": "tea" } }, { "$sort": { by: 1 } }, { "$limit": 5 }]);
        let (Ok(Bson::Array(by_name)), Ok(Bson::Array(by_price))) =
            (stages("products", &newest("name")), stages("products", &newest("price")))
        else {
            panic!("let through")
        };
        assert_eq!((by_name.len(), by_name[3].clone()), (4, names.clone()));
        assert_eq!((by_price.len(), by_price[1].clone()), (4, names), "no column of the rule");
        // What tells of the table tells of all its rows, and has none of its columns.
        for stage in ["$collStats", "$searchMeta", "$planCacheStats", "$changeStream"] {
            let asked = bson::bson!([{ stage: {} }]);
            assert_eq!(stages("orders", &asked), Err(403), "{stage}");
            let gives_no_row = matches!(stage, "$collStats" | "$searchMeta");
            assert_eq!(stages("products", &asked), if gives_no_row { Ok(asked.clone()) } else { Err(403) }, "{stage}");
            assert_eq!(stages("categories", &asked), Ok(asked.clone()), "{stage}");
        }
    }

    #[test]
    fn what_a_call_reads_on_the_way_is_listed_too() {
        let links = Links::of(
            Some(&doc! {
                "customer_id": { "__type": "number", "database": "shop", "collection": "customers" },
                "payment_id": { "__type": "objectId", "collection": "payments" },
                "status": { "__type": "string" },
            }),
            "mongodb",
            "shop",
        );
        let through = query("orders", doc! { "select": "status payment_id.card_number" });
        let refused = plan(&shop(), "query", &through, Some(&ann()), &links).expect_err("payments are not read");
        assert!(refused.message.contains("mongodb/shop/payments"), "{}", refused.message);
        let allowed = query("orders", doc! { "find": { "customer_id.country": "IN" } });
        assert!(plan(&shop(), "query", &allowed, Some(&ann()), &links).is_ok());
        let deep = query("orders", doc! { "deep": [{ "s_key": "payment_id", "t_col": "payments" }] });
        assert_eq!(plan(&shop(), "query", &deep, Some(&ann()), &links).expect_err("deep").status, 403);
        let deep = query(
            "orders",
            doc! { "deep": [{ "s_key": "customer_id", "t_col": "customers", "deep": [{ "s_key": "x", "t_col": "secrets" }] }] },
        );
        assert!(
            plan(&shop(), "query", &deep, Some(&ann()), &links)
                .expect_err("deep inside deep")
                .message
                .contains("secrets")
        );
        // The conditions of the first stage of an aggregation go on in other tables too, however they are written.
        let by_card = |matched: Document| {
            let asked = query("orders", doc! { "aggregateQuery": [{ "$match": matched }, { "$limit": 5 }] });
            plan(&shop(), "aggregate", &asked, Some(&ann()), &links).map_err(|refused| refused.status)
        };
        assert_eq!(by_card(doc! { "payment_id.card_number": "4111" }), Err(403));
        assert_eq!(by_card(doc! { "$or": [{ "payment_id": { "card_number": "4111" } }] }), Err(403));
        assert!(by_card(doc! { "customer_id": { "country": "IN" }, "payment_id": "p1" }).is_ok());
    }

    #[test]
    fn the_rows_of_other_tables_are_kept_to_their_rules() {
        let rules = rules(&json!({ "read": [
            "mongodb/shop/orders",
            { "table": "mongodb/shop/customers", "fields": ["_id", "name", "address.city"] },
            { "table": "mongodb/shop/tickets", "where": { "customer_id": "$user.customer_id" } },
        ] }));
        let ann = json!({ "customer_id": 1001 });
        let mine = bson::bson!({ "$match": { "customer_id": 1001_i32 } });
        let named = bson::bson!({ "$project": { "_id": 1, "address.city": 1, "name": 1 } });
        let aggregate = |stages: Bson, visitor: Visitor<'_>| {
            let plan = plan(
                &rules,
                "aggregate",
                &query("orders", doc! { "aggregateQuery": stages }),
                visitor,
                &Links::default(),
            );
            plan.map(|plan| plan.query.get("aggregateQuery").cloned().unwrap_or(Bson::Null))
                .map_err(|said| (said.status, said.message))
        };
        assert_eq!(
            aggregate(
                bson::bson!([{ "$lookup": { "from": "customers", "localField": "customer_id", "foreignField": "_id", "as": "c" } }, { "$unionWith": "tickets" }]),
                Some(&ann)
            ),
            Ok(bson::bson!([
                { "$lookup": { "from": "customers", "localField": "customer_id", "foreignField": "_id", "as": "c", "pipeline": [named] } },
                { "$unionWith": { "coll": "tickets", "pipeline": [mine] } },
            ]))
        );
        for (stages, status, words) in [
            (bson::bson!([{ "$unionWith": "payments" }]), 403, "mongodb/shop/payments"),
            (
                bson::bson!([{ "$facet": { "a": [{ "$lookup": { "from": "payments", "pipeline": [], "as": "p" } }] } }]),
                403,
                "mongodb/shop/payments",
            ),
            (
                bson::bson!([{ "$lookup": { "from": "customers", "localField": "guess", "foreignField": "password", "as": "c" } }]),
                403,
                "fields of its rule",
            ),
            (
                bson::bson!([{ "$lookup": { "from": "tickets", "pipeline": [{ "$collStats": { "count": {} } }], "as": "c" } }]),
                403,
                "tells of every row",
            ),
            (bson::bson!([{ "$merge": "customers" }]), 403, "ctx.db.aggregate reads"),
            (bson::bson!([{ "$out": "orders" }]), 403, "ctx.db.aggregate reads"),
        ] {
            let (said, message) = aggregate(stages.clone(), Some(&ann)).expect_err("refused");
            assert!(said == status && message.contains(words), "{stages} : {said} {message}");
        }
        let nobody = aggregate(bson::bson!([{ "$unionWith": "tickets" }]), None).expect_err("a visitor has to sign in");
        assert_eq!(nobody.0, 401);

        // `deep` : the same rows and the same columns, whatever it asks for.
        let deep = |items: Bson, visitor: Visitor<'_>| {
            let plan = plan(&rules, "query", &query("orders", doc! { "deep": items }), visitor, &Links::default());
            plan.map(|plan| plan.query.get("deep").cloned().unwrap_or(Bson::Null)).map_err(|said| said.status)
        };
        assert_eq!(
            deep(
                bson::bson!([{ "s_key": "customer_id", "t_col": "customers", "select": "name,password", "deep": [{ "s_key": "x", "t_col": "tickets", "find": { "open": true } }] }]),
                Some(&ann)
            ),
            Ok(bson::bson!([{ "s_key": "customer_id", "t_col": "customers", "select": { "name": 1 }, "deep": [
                { "s_key": "x", "t_col": "tickets", "find": { "$and": [{ "open": true }, { "customer_id": 1001_i32 }] } },
            ] }]))
        );
        assert_eq!(deep(bson::bson!([{ "s_key": "x", "t_col": "tickets" }]), None), Err(401));

        // A path into another table names a column of its rule, however it is written.
        let links = Links::of(
            Some(&doc! { "customer_id": { "__type": "number", "database": "shop", "collection": "customers" } }),
            "mongodb",
            "shop",
        );
        let status = |asks: Document| {
            plan(&rules, "query", &query("orders", asks), Some(&ann), &links)
                .map(|_| 200)
                .unwrap_or_else(|said| said.status)
        };
        assert_eq!(status(doc! { "find": { "customer_id.name": "a" } }), 200);
        assert_eq!(status(doc! { "find": { "customer_id": { "address": { "city": "Pune" } } } }), 200);
        assert_eq!(status(doc! { "find": { "customer_id.password": { "$regex": "^a" } } }), 403);
        assert_eq!(status(doc! { "find": { "customer_id": { "password": { "$regex": "^a" } } } }), 403);
        assert_eq!(status(doc! { "find": { "$or": [{ "status": 1 }, { "customer_id": { "password": "a" } }] } }), 403);
        assert_eq!(status(doc! { "select": "status customer_id.password" }), 403);
        assert_eq!(status(doc! { "sort": { "customer_id.password": 1 } }), 403);
    }

    #[test]
    fn a_visitor_without_the_field_of_a_rule_reaches_nothing() {
        let refused =
            plan(&shop(), "query", &query("orders", doc! {}), Some(&json!({ "email": "x" })), &Links::default())
                .expect_err("no field");
        assert_eq!(refused.status, 403);
    }

    #[test]
    fn a_rule_of_write_keeps_a_table_to_the_writes_it_allows() {
        let rules = rules(&json!({
            "write": [
                { "table": "mongodb/shop/customers", "allow": ["create"] },
                { "table": "mongodb/shop/orders", "where": { "customer_id": "$user.customer_id" }, "allow": ["create", "update"] },
            ],
        }));
        let signup = query("customers", doc! { "saveData": { "email": "new@example.com" } });
        assert!(plan(&rules, "saveSingleOrMultiple", &signup, None, &Links::default()).is_ok(), "a visitor signs up");
        for method in ["updateById", "removeById", "updateMany", "masterSave", "gen.updateByIdGen"] {
            let refused =
                plan(&rules, method, &query("customers", doc! { "id": "x" }), Some(&ann()), &Links::default())
                    .expect_err(method);
            assert_eq!(refused.status, 403, "{method}");
            assert!(refused.message.contains("allows create"), "{method} : {}", refused.message);
        }
        assert!(
            plan(
                &rules,
                "updateById",
                &query("orders", doc! { "id": "x", "updateData": {} }),
                Some(&ann()),
                &Links::default()
            )
            .is_ok()
        );
        let refused = plan(&rules, "removeById", &query("orders", doc! { "id": "x" }), Some(&ann()), &Links::default())
            .expect_err("remove");
        assert!(refused.message.contains("may not delete"), "{}", refused.message);
        assert!(
            Rules::of(Some(&json!({ "read": [{ "table": "a/b/c", "allow": ["create"] }] }))).is_err(),
            "allow is for writes"
        );
        assert!(Rules::of(Some(&json!({ "write": [{ "table": "a/b/c", "allow": ["drop"] }] }))).is_err());
    }

    #[test]
    fn rules_which_can_not_be_read_are_told() {
        for (data, said) in [
            (json!({ "read": "mongodb/shop/products" }), "data.read is a list"),
            (json!({ "read": ["shop/products"] }), "instance/database/table"),
            (json!({ "read": [{ "where": {} }] }), "names its `table`"),
            (json!({ "write": [{ "table": "a/b/c", "where": 5 }] }), "object of columns"),
            (json!({ "read": [5] }), "a table is"),
        ] {
            let error = Rules::of(Some(&data)).expect_err(&data.to_string());
            assert!(error.contains(said), "{data} : {error}");
        }
        assert!(Rules::of(None).expect("nothing").is_empty());
    }
}
