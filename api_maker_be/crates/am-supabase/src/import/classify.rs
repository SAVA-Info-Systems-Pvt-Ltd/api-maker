//! What each statement of a Supabase migration is, and what it becomes in API Maker.
//!
//! The engine answers Supabase's APIs on the database itself (policies enforced by PostgreSQL : `[policies] mode =
//! "native"`), so the SQL is applied as it is : what a statement becomes is mostly where its effect is served. The
//! report names it ; what the engine can not serve is "needs a look", with why.

use serde::{Deserialize, Serialize};

use super::sql::{Statement, name_of, text_of, words};

/// What a statement is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Object {
    /// `create schema`.
    Schema {
        /// Its name.
        name: String,
    },
    /// `create table`.
    Table {
        /// `schema.table`.
        name: String,
    },
    /// `alter table` (but row level security).
    AlterTable {
        /// `schema.table`.
        name: String,
    },
    /// `create index`.
    Index {
        /// Its name (empty : PostgreSQL names it).
        name: String,
        /// `schema.table`.
        table: String,
    },
    /// `create type`, `create domain`.
    Type {
        /// `schema.type`.
        name: String,
    },
    /// `create view`.
    View {
        /// `schema.view`.
        name: String,
    },
    /// `create function`, `create procedure`.
    Function {
        /// `schema.function`.
        name: String,
        /// It calls a URL (pg_net, `supabase_functions.http_request`) : the function of a database webhook.
        webhook: bool,
    },
    /// `create trigger`.
    Trigger {
        /// Its name.
        name: String,
        /// `schema.table`.
        table: String,
        /// The function it runs.
        function: String,
        /// It is a database webhook.
        webhook: bool,
    },
    /// `create extension`.
    Extension {
        /// Its name.
        name: String,
    },
    /// `alter table … enable / disable / force row level security`.
    RowLevelSecurity {
        /// `schema.table`.
        table: String,
        /// On or off.
        enabled: bool,
    },
    /// `create policy`.
    Policy {
        /// Its name.
        name: String,
        /// `schema.table`.
        table: String,
        /// `all`, `select`, `insert`, `update`, `delete`.
        command: String,
        /// The roles it is for (`public` : every role).
        roles: Vec<String>,
        /// `as restrictive`.
        restrictive: bool,
        /// Its `using` condition.
        using: Option<String>,
        /// Its `with check` condition.
        check: Option<String>,
    },
    /// `grant`, `revoke`.
    Grant {
        /// The statement.
        text: String,
    },
    /// `alter default privileges`.
    DefaultPrivileges,
    /// `create publication`, `alter publication … add table`.
    Publication {
        /// Its name (`supabase_realtime`).
        name: String,
        /// The tables it names.
        tables: Vec<String>,
    },
    /// `select cron.schedule(…)`.
    Cron {
        /// The name of the job (empty : none).
        job: String,
        /// The cron line.
        schedule: String,
        /// The SQL it runs.
        command: String,
    },
    /// `select vault.create_secret(…)` : its name only, never its value.
    VaultSecret {
        /// Its name.
        name: String,
    },
    /// `insert into storage.buckets` : one or more buckets.
    Bucket {
        /// The ids of the buckets.
        ids: Vec<String>,
    },
    /// `comment on`.
    Comment {
        /// What the comment is on (`table`, `column`…).
        on: String,
    },
    /// `insert`, `update`, `delete`, `truncate`.
    Data {
        /// The verb.
        verb: String,
        /// `schema.table`.
        table: String,
    },
    /// `create role`, `alter role`.
    Role {
        /// Its name.
        name: String,
        /// The setting it is given (`alter role anon set statement_timeout = …`).
        #[serde(skip_serializing_if = "Option::is_none")]
        setting: Option<String>,
    },
    /// Anything else.
    Other {
        /// Its first words.
        begins: String,
    },
}

/// What an object becomes, in the words of the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Applied as SQL, in the order of the migrations : it works as on Supabase.
    Kept,
    /// Served by the engine (REST, auth, storage, realtime) : it works as on Supabase.
    Served,
    /// A person should look : why is said.
    NeedsLook,
}

/// A statement read : where it is, what it is, what it becomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Classified {
    /// The file it is in.
    pub file: String,
    /// The line it starts on.
    pub line: usize,
    /// What it is.
    pub object: Object,
    /// Whether it works as on Supabase.
    pub outcome: Outcome,
    /// What it became, in words.
    pub became: String,
}

/// The name of a relation from its words at `at` : `schema.name`, `"Schema"."Name"`, or `name` (in `public`).
fn relation(all: &[String], at: usize) -> (String, usize) {
    let Some(first) = all.get(at) else { return (String::new(), at) };
    if all.get(at + 1).map(String::as_str) == Some(".")
        && let Some(second) = all.get(at + 2)
    {
        return (format!("{}.{}", name_of(first), name_of(second)), at + 3);
    }
    (format!("public.{}", name_of(first)), at + 1)
}

/// The words after `create [or replace] [temporary|unlogged|…]`.
fn after_create(all: &[String]) -> usize {
    let mut at = 1;
    if all.get(at).map(String::as_str) == Some("or") && all.get(at + 1).map(String::as_str) == Some("replace") {
        at += 2;
    }
    while matches!(
        all.get(at).map(String::as_str),
        Some(
            "temporary"
                | "temp"
                | "unlogged"
                | "unique"
                | "materialized"
                | "recursive"
                | "constraint"
                | "trusted"
                | "procedural"
        )
    ) {
        at += 1;
    }
    at
}

/// Skips `if not exists` / `if exists`.
fn skip_if(all: &[String], mut at: usize) -> usize {
    if all.get(at).map(String::as_str) == Some("if") {
        at += 1;
        if all.get(at).map(String::as_str) == Some("not") {
            at += 1;
        }
        if all.get(at).map(String::as_str) == Some("exists") {
            at += 1;
        }
    }
    at
}

/// The text of the parenthesized expression which starts at `at` (`(`), and the place after it.
fn parenthesized(all: &[String], at: usize) -> Option<(String, usize)> {
    if all.get(at).map(String::as_str) != Some("(") {
        return None;
    }
    let mut depth = 0;
    let mut end = at;
    for (place, word) in all.iter().enumerate().skip(at) {
        match word.as_str() {
            "(" => depth += 1,
            ")" => {
                depth -= 1;
                if depth == 0 {
                    end = place;
                    break;
                }
            }
            _ => {}
        }
    }
    Some((joined(&all[at + 1..end]), end + 1))
}

/// Words written back as SQL, with spaces where they belong.
fn joined(all: &[String]) -> String {
    let mut text = String::new();
    for (place, word) in all.iter().enumerate() {
        let glued = place == 0
            || matches!(word.as_str(), "." | ")" | "," | "::")
            || matches!(all[place - 1].as_str(), "." | "(" | "::")
            || (word == "("
                && all[place - 1]
                    .chars()
                    .last()
                    .is_some_and(|letter| letter.is_alphanumeric() || letter == '_' || letter == '"'));
        if !glued {
            text.push(' ');
        }
        text.push_str(word);
    }
    text
}

/// Whether a text of SQL calls a URL from the database : pg_net, or Supabase's database webhooks.
#[must_use]
pub fn calls_url(text: &str) -> bool {
    let lower = text.to_lowercase();
    ["net.http_post", "net.http_get", "net.http_delete", "supabase_functions.http_request"]
        .iter()
        .any(|call| lower.contains(call))
}

/// What a statement is. `webhooks` : the functions seen so far which call a URL (their triggers are webhooks).
#[must_use]
pub fn object_of(statement: &Statement, webhooks: &[String]) -> Object {
    let all = words(&statement.text);
    let word = |at: usize| all.get(at).map_or("", String::as_str);
    match (word(0), word(1)) {
        ("create", _) => {
            let at = after_create(&all);
            match word(at) {
                "schema" => Object::Schema { name: name_of(word(skip_if(&all, at + 1))) },
                "table" => Object::Table { name: relation(&all, skip_if(&all, at + 1)).0 },
                "index" => {
                    let mut place = skip_if(&all, at + 1);
                    if word(place) == "concurrently" {
                        place += 1;
                    }
                    let name = if word(place) == "on" { String::new() } else { name_of(word(place)) };
                    let on = all.iter().position(|found| found == "on").map_or(String::new(), |on| {
                        let start = if word(on + 1) == "only" { on + 2 } else { on + 1 };
                        relation(&all, start).0
                    });
                    Object::Index { name, table: on }
                }
                "type" | "domain" => Object::Type { name: relation(&all, skip_if(&all, at + 1)).0 },
                "view" => Object::View { name: relation(&all, skip_if(&all, at + 1)).0 },
                "function" | "procedure" => {
                    let name = relation(&all, at + 1).0;
                    Object::Function { webhook: calls_url(&statement.text), name }
                }
                "trigger" => {
                    let name = name_of(word(at + 1));
                    let table =
                        all.iter().position(|found| found == "on").map_or(String::new(), |on| relation(&all, on + 1).0);
                    let function = all
                        .iter()
                        .position(|found| found == "execute")
                        .map(|execute| execute + 2)
                        .map_or(String::new(), |start| relation(&all, start).0);
                    let webhook =
                        function == HTTP_REQUEST || webhooks.contains(&function) || calls_url(&statement.text);
                    Object::Trigger { name, table, function, webhook }
                }
                "extension" => Object::Extension { name: name_of(word(skip_if(&all, at + 1))) },
                "policy" => policy(&all, at),
                "publication" => Object::Publication { name: name_of(word(at + 1)), tables: published(&all) },
                "role" | "user" => Object::Role { name: name_of(word(skip_if(&all, at + 1))), setting: None },
                other => Object::Other { begins: format!("create {other}") },
            }
        }
        ("alter", "table") => {
            let mut at = skip_if(&all, 2);
            if word(at) == "only" {
                at += 1;
            }
            let (name, after) = relation(&all, at);
            match (word(after), word(after + 1), word(after + 2)) {
                ("enable", "row", "level") => Object::RowLevelSecurity { table: name, enabled: true },
                ("disable", "row", "level") => Object::RowLevelSecurity { table: name, enabled: false },
                ("force", "row", "level") => Object::RowLevelSecurity { table: name, enabled: true },
                _ => Object::AlterTable { name },
            }
        }
        ("alter", "publication") => Object::Publication { name: name_of(word(2)), tables: published(&all) },
        ("alter", "default") => Object::DefaultPrivileges,
        ("alter", "role" | "user") => {
            let setting = all.iter().position(|found| found == "set" || found == "reset").map(|set| {
                let parts = all[set + 1..].iter().take_while(|part| !matches!(part.as_str(), "=" | "to"));
                parts.map(|part| name_of(part)).collect::<String>()
            });
            Object::Role { name: name_of(word(2)), setting }
        }
        ("grant" | "revoke", _) => Object::Grant { text: joined(&all) },
        ("comment", "on") => Object::Comment { on: word(2).to_owned() },
        ("select", "cron") if word(2) == "." && word(3) == "schedule" => cron(&all),
        ("select", "vault") if word(2) == "." && word(3) == "create_secret" => {
            // vault.create_secret(value, name, description) : the value is never repeated.
            let strings: Vec<String> = all.iter().filter_map(|found| text_of(found)).collect();
            Object::VaultSecret { name: strings.get(1).cloned().unwrap_or_default() }
        }
        ("insert", "into") => {
            let (table, after) = relation(&all, 2);
            if table == "storage.buckets" {
                return bucket(&all, after);
            }
            Object::Data { verb: "insert".to_owned(), table }
        }
        ("update", _) => {
            Object::Data { verb: "update".to_owned(), table: relation(&all, if word(1) == "only" { 2 } else { 1 }).0 }
        }
        ("delete", "from") => Object::Data { verb: "delete".to_owned(), table: relation(&all, 2).0 },
        ("truncate", _) => Object::Data {
            verb: "truncate".to_owned(),
            table: relation(&all, if word(1) == "table" { 2 } else { 1 }).0,
        },
        (first, second) => Object::Other { begins: format!("{first} {second}").trim().to_owned() },
    }
}

/// `create policy <name> on <table> [as permissive|restrictive] [for <command>] [to <roles>] [using (…)] [with check (…)]`.
fn policy(all: &[String], at: usize) -> Object {
    let word = |place: usize| all.get(place).map_or("", String::as_str);
    let name = name_of(word(at + 1));
    let (table, mut place) = relation(all, at + 3);
    let mut restrictive = false;
    let mut command = "all".to_owned();
    let mut roles = Vec::new();
    let (mut using, mut check) = (None, None);
    while place < all.len() {
        match word(place) {
            "as" => {
                restrictive = word(place + 1) == "restrictive";
                place += 2;
            }
            "for" => {
                command = word(place + 1).to_owned();
                place += 2;
            }
            "to" => {
                place += 1;
                while place < all.len() && !matches!(word(place), "using" | "with") {
                    if word(place) != "," {
                        roles.push(name_of(word(place)));
                    }
                    place += 1;
                }
            }
            "using" => match parenthesized(all, place + 1) {
                Some((text, after)) => {
                    using = Some(text);
                    place = after;
                }
                None => place += 1,
            },
            "with" if word(place + 1) == "check" => match parenthesized(all, place + 2) {
                Some((text, after)) => {
                    check = Some(text);
                    place = after;
                }
                None => place += 2,
            },
            _ => place += 1,
        }
    }
    if roles.is_empty() {
        roles.push("public".to_owned());
    }
    Object::Policy { name, table, command, roles, restrictive, using, check }
}

/// The tables a publication names : `for table a, b`, `add table a`.
fn published(all: &[String]) -> Vec<String> {
    let Some(start) = all.iter().position(|found| found == "table") else { return Vec::new() };
    let mut tables = Vec::new();
    let mut place = start + 1;
    while place < all.len() {
        if all[place] == "," {
            place += 1;
            continue;
        }
        if all[place] == "only" {
            place += 1;
        }
        let (name, after) = relation(all, place);
        if name.is_empty() {
            break;
        }
        tables.push(name);
        place = after;
        // A list of columns, or a condition (`where (…)`), ends the name.
        while place < all.len() && all[place] != "," {
            place += 1;
        }
    }
    tables
}

/// `select cron.schedule('name', 'cron line', $$command$$)` (or without a name).
fn cron(all: &[String]) -> Object {
    let given: Vec<String> = all
        .iter()
        .skip(5)
        .filter(|found| found.starts_with('\'') || found.starts_with('$'))
        .map(|found| literal(found))
        .collect();
    let (job, schedule, command) = match given.as_slice() {
        [] => (String::new(), String::new(), String::new()),
        [schedule] => (String::new(), schedule.clone(), String::new()),
        [schedule, command] => (String::new(), schedule.clone(), command.clone()),
        [job, schedule, command, ..] => (job.clone(), schedule.clone(), command.clone()),
    };
    Object::Cron { job, schedule, command }
}

/// The text of a string literal (`'a''b'`) or of a dollar-quoted body (`$$ … $$`, `$tag$ … $tag$`).
fn literal(word: &str) -> String {
    if let Some(text) = text_of(word) {
        return text;
    }
    let Some(close) = word[1..].find('$') else { return word.to_owned() };
    let tag = &word[..close + 2];
    word.strip_prefix(tag).and_then(|inner| inner.strip_suffix(tag)).unwrap_or(word).trim().to_owned()
}

/// `insert into storage.buckets (id, name, public…) values ('avatars', …), ('files', …)`.
fn bucket(all: &[String], after: usize) -> Object {
    let columns: Vec<String> = parenthesized(all, after)
        .map(|(text, _)| text.split(',').map(|column| name_of(column.trim())).collect())
        .unwrap_or_default();
    let place = columns.iter().position(|column| column == "id").unwrap_or(0);
    let mut ids = Vec::new();
    let mut at = all.iter().position(|found| found == "values").map_or(all.len(), |at| at + 1);
    while let Some((text, next)) = parenthesized(all, at) {
        let values: Vec<String> = words(&text).into_iter().filter(|found| found != ",").collect();
        if let Some(id) = values.get(place).and_then(|found| text_of(found)) {
            ids.push(id);
        }
        at = if all.get(next).map(String::as_str) == Some(",") { next + 1 } else { break };
    }
    Object::Bucket { ids }
}

/// What an object becomes : with the policies enforced by PostgreSQL, and webhooks kept as triggers when
/// `webhooks_in_database`.
#[must_use]
pub fn outcome_of(object: &Object, webhooks_in_database: bool) -> (Outcome, String) {
    let kept = |what: &str| (Outcome::Kept, what.to_owned());
    match object {
        Object::Extension { name } if name == "pg_graphql" => {
            (Outcome::Served, "GraphQL : /graphql/v1 answers with pg_graphql, as the caller's role".to_owned())
        }
        Object::Extension { name } if name == "pgmq" => (
            Outcome::Served,
            "Queues : pgmq ; apps reach them through the functions of pgmq_public ([api] schemas exposes it)"
                .to_owned(),
        ),
        Object::Schema { .. }
        | Object::Type { .. }
        | Object::Index { .. }
        | Object::Extension { .. }
        | Object::Comment { .. } => kept("kept as SQL, applied in the order of the migrations"),
        Object::Table { name } | Object::AlterTable { name } | Object::View { name }
            if name.starts_with("public.") || !is_supabase_schema(name) =>
        {
            (Outcome::Served, "kept as SQL ; served by /rest/v1 (PostgREST's grammar)".to_owned())
        }
        Object::Table { .. } | Object::AlterTable { .. } | Object::View { .. } => kept("kept as SQL"),
        Object::Function { webhook: true, .. } => kept("kept as SQL : the function a database webhook runs"),
        Object::Function { name, .. } => {
            if name.starts_with("public.") || !is_supabase_schema(name) {
                (Outcome::Served, "kept as SQL ; callable by /rest/v1/rpc".to_owned())
            } else {
                kept("kept as SQL")
            }
        }
        Object::Trigger { webhook: true, .. } if webhooks_in_database => {
            kept("a database webhook : kept as a trigger, pg_net calls its URL ([webhooks] mode = \"database\")")
        }
        Object::Trigger { webhook: true, function, name, .. } if function == HTTP_REQUEST => (
            Outcome::Served,
            format!(
                "a database webhook : the WebSocket event supabase/webhooks/{name}, delivered by the engine (webhooks/{name}.json) ; its trigger is disabled"
            ),
        ),
        Object::Trigger { webhook: true, .. } => kept(
            "a database webhook written by hand : kept as a trigger, its function runs in PostgreSQL and pg_net calls its URL",
        ),
        Object::Trigger { .. } => kept("kept as SQL : the trigger runs in PostgreSQL"),
        Object::RowLevelSecurity { .. } => {
            (Outcome::Served, "row level security : enforced by PostgreSQL for every role".to_owned())
        }
        Object::Policy { table, .. } => {
            let place = match table.as_str() {
                "storage.objects" | "storage.buckets" => "a policy of Storage : enforced by PostgreSQL on /storage/v1",
                "realtime.messages" => "a policy of Realtime : decides who joins and sends on private channels",
                _ => "a policy : enforced by PostgreSQL ([policies] mode = \"native\"), as PostgREST does",
            };
            (Outcome::Served, place.to_owned())
        }
        Object::Grant { .. } | Object::DefaultPrivileges => {
            (Outcome::Served, "rights of the roles : the engine runs each request as its role".to_owned())
        }
        Object::Publication { .. } => {
            (Outcome::Served, "realtime : the changes of these tables reach postgres_changes subscribers".to_owned())
        }
        Object::Cron { .. } => kept("kept in PostgreSQL : pg_cron runs the job"),
        Object::VaultSecret { .. } => kept("kept in Vault : the value stays in the database"),
        Object::Bucket { .. } => (Outcome::Served, "a bucket : served by /storage/v1".to_owned()),
        Object::Data { .. } => kept("kept as SQL (data)"),
        Object::Role { setting: Some(setting), .. } => role_setting(setting),
        Object::Role { name, .. } => (
            Outcome::NeedsLook,
            format!("the role {name} : made in this database only ; another database needs it made the same way"),
        ),
        Object::Other { begins } => kept(&format!("kept as SQL ({begins})")),
    }
}

/// What becomes of a setting of a role : the ones of PostgREST are read from the database as PostgREST reads them, the time
/// limits hold for the requests of the role, PostgreSQL applies the others.
fn role_setting(setting: &str) -> (Outcome, String) {
    match setting {
        "pgrst.db_aggregates_enabled" | "pgrst.db_max_rows" | "pgrst.db_pre_request" => {
            (Outcome::Served, format!("the setting {setting} : read from the database by /rest/v1"))
        }
        "statement_timeout" | "lock_timeout" => {
            (Outcome::Served, format!("the setting {setting} : holds for the requests of the role on /rest/v1"))
        }
        other if other.starts_with("pgrst.") => {
            (Outcome::NeedsLook, format!("the setting {other} : /rest/v1 takes it from [api] of the settings"))
        }
        other => (Outcome::Kept, format!("kept as SQL : the setting {other} of the role")),
    }
}

/// Whether a qualified name is in a schema of Supabase itself (`auth`, `storage`…).
fn is_supabase_schema(name: &str) -> bool {
    let schema = name.split('.').next().unwrap_or_default();
    [
        "auth",
        "storage",
        "realtime",
        "extensions",
        "vault",
        "cron",
        "net",
        "supabase_functions",
        "graphql",
        "graphql_public",
        "pgmq",
        "pgsodium",
    ]
    .contains(&schema)
}

/// The function the webhooks of Supabase's Dashboard run.
pub const HTTP_REQUEST: &str = "supabase_functions.http_request";

/// A database webhook of Supabase's Dashboard : a trigger which runs `supabase_functions.http_request(url, method,
/// headers, params, timeout)`. The engine delivers it from the changes of its table ([`dashboard_webhook`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardWebhook {
    /// The name of the trigger.
    pub name: String,
    /// `schema.table`.
    pub table: String,
    /// `INSERT`, `UPDATE`, `DELETE`.
    pub events: Vec<String>,
    /// Where it sends.
    pub url: String,
    /// `POST` or `GET`.
    pub method: String,
    /// Its headers.
    pub headers: serde_json::Map<String, serde_json::Value>,
    /// The parameters of its query.
    pub params: serde_json::Map<String, serde_json::Value>,
    /// How long it waits, in milliseconds.
    pub timeout_ms: u64,
}

/// The webhook of Supabase's Dashboard a statement makes, when it makes one : `create trigger … after insert or update
/// … on t for each row execute function supabase_functions.http_request('url', 'POST', '{headers}', '{params}',
/// 'timeout')`. A trigger for each statement, or of other arguments, is none.
#[must_use]
pub fn dashboard_webhook(statement: &Statement) -> Option<DashboardWebhook> {
    let all = words(&statement.text);
    let word = |at: usize| all.get(at).map_or("", String::as_str);
    if word(0) != "create" {
        return None;
    }
    let at = after_create(&all);
    if word(at) != "trigger" {
        return None;
    }
    let name = name_of(word(at + 1));
    let on = all.iter().position(|found| found == "on")?;
    let table = relation(&all, on + 1).0;
    let execute = all.iter().position(|found| found == "execute")?;
    let (function, after) = relation(&all, execute + 2);
    if function != HTTP_REQUEST || all[..execute].iter().any(|found| found == "statement") {
        return None;
    }
    let mut events: Vec<String> = Vec::new();
    for found in &all[at + 2..on] {
        let event = match found.as_str() {
            "insert" => "INSERT",
            "update" => "UPDATE",
            "delete" => "DELETE",
            _ => continue,
        };
        if !events.iter().any(|known| known == event) {
            events.push(event.to_owned());
        }
    }
    let arguments: Vec<String> = all[after..].iter().filter_map(|found| text_of(found)).collect();
    let [url, method, headers, params, timeout] = arguments.as_slice() else { return None };
    let object = |text: &str| match serde_json::from_str::<serde_json::Value>(text) {
        Ok(serde_json::Value::Object(map)) => Some(map),
        _ => None,
    };
    Some(DashboardWebhook {
        name,
        table,
        events,
        url: url.clone(),
        method: method.to_uppercase(),
        headers: object(headers)?,
        params: object(params)?,
        timeout_ms: timeout.trim().parse().ok()?,
    })
}

/// Every statement of a file read : the functions which call a URL are known before the triggers which run them.
#[must_use]
pub fn classify(
    file: &str,
    statements: &[Statement],
    webhooks: &mut Vec<String>,
    webhooks_in_database: bool,
) -> Vec<Classified> {
    statements
        .iter()
        .map(|statement| {
            let object = object_of(statement, webhooks);
            if let Object::Function { name, webhook: true } = &object {
                webhooks.push(name.clone());
            }
            let (outcome, became) = outcome_of(&object, webhooks_in_database);
            Classified { file: file.to_owned(), line: statement.line, object, outcome, became }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::sql::split;
    use super::*;

    fn one(sql: &str) -> Object {
        object_of(&split(sql).remove(0), &[])
    }

    #[test]
    fn the_settings_of_roles_say_who_reads_them() {
        let became = |sql: &str| {
            let found = classify("m.sql", &split(sql), &mut Vec::new(), false).remove(0);
            (found.object, found.outcome)
        };
        let setting =
            |role: &str, setting: &str| Object::Role { name: role.to_owned(), setting: Some(setting.to_owned()) };
        for (sql, object, outcome) in [
            (
                "alter role authenticator set pgrst.db_aggregates_enabled = 'true'",
                setting("authenticator", "pgrst.db_aggregates_enabled"),
                Outcome::Served,
            ),
            (
                "ALTER ROLE \"authenticator\" SET pgrst.db_schemas TO 'public, api'",
                setting("authenticator", "pgrst.db_schemas"),
                Outcome::NeedsLook,
            ),
            ("alter role anon set statement_timeout = '3s'", setting("anon", "statement_timeout"), Outcome::Served),
            (
                "alter role postgres in database postgres set search_path to public",
                setting("postgres", "search_path"),
                Outcome::Kept,
            ),
            ("create role reporter", Object::Role { name: "reporter".to_owned(), setting: None }, Outcome::NeedsLook),
            (
                "alter role reporter with nologin",
                Object::Role { name: "reporter".to_owned(), setting: None },
                Outcome::NeedsLook,
            ),
        ] {
            assert_eq!(became(sql), (object, outcome), "{sql}");
        }
    }

    #[test]
    fn webhooks_of_the_dashboard_are_read_whole() {
        let sql = r#"create trigger "notify_tasks" after insert or update or delete
on "public"."tasks" for each row
execute function "supabase_functions"."http_request"(
  'http://host.docker.internal:54321/functions/v1/on-task',
  'POST',
  '{"Content-Type":"application/json","x-secret":"it''s"}',
  '{"a":"1"}',
  '5000'
);"#;
        let statement = split(sql).remove(0);
        let found = dashboard_webhook(&statement).unwrap();
        assert_eq!(found.name, "notify_tasks");
        assert_eq!(found.table, "public.tasks");
        assert_eq!(found.events, ["INSERT", "UPDATE", "DELETE"]);
        assert_eq!(found.url, "http://host.docker.internal:54321/functions/v1/on-task");
        assert_eq!(found.method, "POST");
        assert_eq!(found.headers["x-secret"], "it's");
        assert_eq!(found.params["a"], "1");
        assert_eq!(found.timeout_ms, 5000);
        // As a trigger, it is a webhook which the engine delivers.
        let object = object_of(&statement, &[]);
        assert!(
            matches!(&object, Object::Trigger { webhook: true, function, .. } if function == HTTP_REQUEST),
            "{object:?}"
        );
        let (outcome, became) = outcome_of(&object, false);
        assert_eq!(outcome, Outcome::Served, "{became}");
        assert!(became.contains("supabase/webhooks/notify_tasks"), "{became}");
        // Kept as a trigger when the settings say so.
        assert_eq!(outcome_of(&object, true).0, Outcome::Kept);
        // Not a webhook of the Dashboard : for each statement, another function, arguments missing.
        for other in [
            sql.replace("for each row", "for each statement"),
            sql.replace("\"http_request\"", "\"other\""),
            sql.replace("  '5000'\n", "").replace("'{\"a\":\"1\"}',", "'{\"a\":\"1\"}'"),
            "create table t (id int)".to_owned(),
        ] {
            assert!(dashboard_webhook(&split(&other).remove(0)).is_none(), "{other}");
        }
    }

    #[test]
    fn graphql_and_queues_are_served() {
        let graphql = one("create extension if not exists pg_graphql;");
        assert_eq!(graphql, Object::Extension { name: "pg_graphql".to_owned() });
        let (outcome, became) = outcome_of(&graphql, false);
        assert_eq!(outcome, Outcome::Served, "{became}");
        assert!(became.contains("/graphql/v1"), "{became}");
        let (outcome, became) = outcome_of(&one("create extension pgmq"), false);
        assert_eq!(outcome, Outcome::Served, "{became}");
        assert!(became.contains("pgmq_public"), "{became}");
        // The tables of a queue are pgmq's own : not served by /rest/v1. Its functions of pgmq_public are.
        let (outcome, _) = outcome_of(&one("alter table pgmq.q_task_jobs enable row level security"), false);
        assert_ne!(outcome, Outcome::NeedsLook);
        assert_eq!(outcome_of(&Object::AlterTable { name: "pgmq.q_jobs".to_owned() }, false).0, Outcome::Kept);
        assert_eq!(
            outcome_of(&Object::Function { name: "pgmq_public.send".to_owned(), webhook: false }, false).0,
            Outcome::Served
        );
        // Another extension stays as it is.
        assert_eq!(outcome_of(&one("create extension pg_cron"), false).0, Outcome::Kept);
    }

    #[test]
    fn a_webhook_written_by_hand_stays_a_trigger() {
        let mut webhooks = vec!["public.notify_comment_webhook".to_owned()];
        let found = classify(
            "m.sql",
            &split(
                "create trigger t after insert on public.comments for each row execute function public.notify_comment_webhook();",
            ),
            &mut webhooks,
            false,
        );
        assert_eq!(found[0].outcome, Outcome::Kept, "{}", found[0].became);
        assert!(found[0].became.contains("written by hand"));
    }

    #[test]
    fn statements_are_named() {
        assert_eq!(
            one("create table if not exists public.tasks (id bigint)"),
            Object::Table { name: "public.tasks".to_owned() }
        );
        assert_eq!(one("CREATE TABLE \"Teams\" (id int)"), Object::Table { name: "public.Teams".to_owned() });
        assert_eq!(
            one("create unique index tasks_team_idx on public.tasks (team_id)"),
            Object::Index { name: "tasks_team_idx".to_owned(), table: "public.tasks".to_owned() }
        );
        assert_eq!(
            one("create type public.task_status as enum ('todo')"),
            Object::Type { name: "public.task_status".to_owned() }
        );
        assert_eq!(
            one("create or replace view reporting.team_stats as select 1"),
            Object::View { name: "reporting.team_stats".to_owned() }
        );
        assert_eq!(
            one("alter table public.tasks enable row level security"),
            Object::RowLevelSecurity { table: "public.tasks".to_owned(), enabled: true }
        );
        assert_eq!(
            one("alter table only public.tasks add column x int"),
            Object::AlterTable { name: "public.tasks".to_owned() }
        );
        assert_eq!(
            one("alter publication supabase_realtime add table public.tasks, public.comments"),
            Object::Publication {
                name: "supabase_realtime".to_owned(),
                tables: vec!["public.tasks".to_owned(), "public.comments".to_owned()]
            }
        );
        assert_eq!(one("create extension if not exists pg_cron"), Object::Extension { name: "pg_cron".to_owned() });
        assert_eq!(
            one(
                "insert into storage.buckets (id, name, public) values ('avatars', 'avatars', true), ('files', 'files', false) on conflict do nothing"
            ),
            Object::Bucket { ids: vec!["avatars".to_owned(), "files".to_owned()] }
        );
        assert_eq!(
            one("select vault.create_secret('not-to-be-repeated', 'project_url', 'd')"),
            Object::VaultSecret { name: "project_url".to_owned() }
        );
        assert_eq!(
            one("insert into public.teams (name) values ('x')"),
            Object::Data { verb: "insert".to_owned(), table: "public.teams".to_owned() }
        );
        assert!(matches!(one("grant select on public.tasks to anon"), Object::Grant { .. }));
    }

    #[test]
    fn policies_are_read_whole() {
        let policy = one(
            "create policy \"Members read tasks\" on public.tasks as restrictive for select to authenticated, anon using ((select auth.uid()) = created_by or is_team_member(team_id)) with check (true)",
        );
        assert_eq!(
            policy,
            Object::Policy {
                name: "Members read tasks".to_owned(),
                table: "public.tasks".to_owned(),
                command: "select".to_owned(),
                roles: vec!["authenticated".to_owned(), "anon".to_owned()],
                restrictive: true,
                using: Some("(select auth.uid()) = created_by or is_team_member(team_id)".to_owned()),
                check: Some("true".to_owned()),
            }
        );
        let plain = one("create policy p on tasks using (true)");
        assert!(
            matches!(plain, Object::Policy { ref command, ref roles, restrictive: false, .. } if command == "all" && roles == &["public".to_owned()])
        );
    }

    #[test]
    fn cron_jobs_and_webhooks_are_found() {
        assert_eq!(
            one(
                "select cron.schedule('teamboard-heartbeat', '* * * * *', $$insert into public.cron_heartbeat default values$$)"
            ),
            Object::Cron {
                job: "teamboard-heartbeat".to_owned(),
                schedule: "* * * * *".to_owned(),
                command: "insert into public.cron_heartbeat default values".to_owned()
            }
        );
        let statements = split(
            "create function public.notify() returns trigger language plpgsql as $$ begin perform net.http_post(url := 'x'); return new; end $$;\n\
             create trigger notify_it after insert on public.comments for each row execute function public.notify();\n\
             create trigger other after insert on public.comments for each row execute function public.touch()",
        );
        let mut webhooks = Vec::new();
        let read = classify("m.sql", &statements, &mut webhooks, true);
        assert_eq!(webhooks, ["public.notify"]);
        assert!(
            matches!(read[1].object, Object::Trigger { webhook: true, ref table, .. } if table == "public.comments")
        );
        assert!(matches!(read[2].object, Object::Trigger { webhook: false, .. }));
        assert_eq!(read[1].outcome, Outcome::Kept);
        // With WebSocket events asked, a webhook written by hand stays a trigger all the same : its function runs in
        // PostgreSQL (only the webhooks of the Dashboard become events).
        let mut again = Vec::new();
        let read = classify("m.sql", &statements, &mut again, false);
        assert_eq!(read[1].outcome, Outcome::Kept, "{}", read[1].became);
    }
}
