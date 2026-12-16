//! The leaks a piece of code makes on its own : what the report finds by reading the code of the custom APIs, the
//! hooks, the schedulers, the events, the utility classes ... of an account.
//!
//! Each rule reads the tokens of the code ([`super::reader`]) : a secret written in the code, a secret given back to
//! the caller or written to the logs, the rows of a users table read with their password hashes, a filter the caller
//! writes, the rows of persons read without the filter of the person (the row scoping hooks do not run for the calls
//! of `g.sys.db`, `skipHookRunning` is true by default there), SQL put together from the request, a command or code
//! run from it, a URL or a file it names, the checks of TLS turned off, a weak hash of a password, a guessable token,
//! a hook which changes who the caller is or lets the caller turn the scoping off. What comes from the request is
//! followed through the names it is given (`id = g.req.body.id`).
//!
//! What a rule finds is an [`Issue`] : where it is (line, column, the line itself with any secret masked), why it
//! matters, how to fix it, and, where the fix is one small change of the code, that change ([`Fix`]).

use std::collections::HashMap;
use std::ops::Range;

use am_sandbox::Family;

use super::lexer::{Kind, Token};
use super::reader::{Call, Source, Tail, norm};
use crate::security::fix_templates;

/// What the code is : what it is called by, and what it can give back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A custom API : called by API users and persons, what it returns is the answer.
    CustomApi,
    /// A hook which runs before an API : it shapes the request.
    PreHook,
    /// A hook which runs after an API : what it returns is the answer.
    PostHook,
    /// Code which runs on its own (a scheduler, a listener of an event, a migration, a process initializer) or which
    /// other code calls (a utility class, a function of an auth provider).
    Internal,
}

/// A piece of code to scan.
#[derive(Debug, Clone)]
pub struct Unit<'a> {
    /// Its code.
    pub code: &'a str,
    /// Its language.
    pub family: Family,
    /// What it is.
    pub role: Role,
    /// Whether it answers without any token (a custom API whose `apiAccessType` is `IS_PUBLIC`).
    pub public: bool,
}

/// A users table of a DB token generator : its rows are the accounts of the persons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsersTable {
    /// The table, as the provider names it (`public.users`).
    pub table: String,
    /// The column of the passwords.
    pub password_column: String,
}

/// A table whose rows belong to persons : the row scoping applies to the generated APIs, not to `g.sys.db`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedTable {
    /// The table (`orders`, `public.orders`).
    pub table: String,
    /// The column which says whose a row is.
    pub owner_column: String,
}

/// What the account tells the rules about the tables the code reaches.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The users tables of the auth providers.
    pub users_tables: Vec<UsersTable>,
    /// The tables whose rows belong to persons.
    pub owned_tables: Vec<OwnedTable>,
}

/// A change of the code which fixes an issue : `replacement` in the place of the bytes `start..end`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    /// What the change does, as a button says it.
    pub label: String,
    /// What the change does, in a sentence.
    pub description: String,
    /// Where the change starts, in bytes of the code.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The text which takes their place.
    pub replacement: String,
}

/// What a rule found in a piece of code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// The kind of finding : `CODE_HARDCODED_SECRET` ...
    pub rule: &'static str,
    /// `CRITICAL` ... `INFO`.
    pub severity: &'static str,
    /// The title.
    pub title: String,
    /// Why it matters.
    pub description: String,
    /// What to do.
    pub remediation: String,
    /// The line (from 1) and the column (from 1) where it starts.
    pub line: usize,
    /// The column.
    pub column: usize,
    /// The line it ends on.
    pub end_line: usize,
    /// The line of the code, any secret in it masked.
    pub snippet: String,
    /// The proof, as labels and values.
    pub evidence: Vec<(String, String)>,
    /// A request which shows the problem.
    pub attack: Option<String>,
    /// Code which does it right, in the language of the code.
    pub suggested: Option<String>,
    /// The change of the code which fixes it, when it is one small change.
    pub fix: Option<Fix>,
    /// Stable across edits which do not touch it : the rule and the line it is on, without its blanks.
    pub fingerprint: String,
}

/// The kinds of findings of the code, for the report and the page.
pub const RULES: [&str; 20] = [
    "CODE_HARDCODED_SECRET",
    "CODE_SECRET_RETURNED",
    "CODE_TOKEN_ECHOED",
    "CODE_SENSITIVE_LOGGED",
    "CODE_USERS_TABLE_UNSELECTED",
    "CODE_CALLER_CONTROLS_FILTER",
    "CODE_OWNED_ROWS_UNSCOPED",
    "CODE_ID_FROM_REQUEST",
    "CODE_MASS_ASSIGNMENT",
    "CODE_ERROR_DETAILS_RETURNED",
    "CODE_SQL_INJECTION",
    "CODE_COMMAND_EXECUTION",
    "CODE_DYNAMIC_EVAL",
    "CODE_SSRF",
    "CODE_PATH_TRAVERSAL",
    "CODE_TLS_VERIFY_DISABLED",
    "CODE_WEAK_PASSWORD_HASH",
    "CODE_INSECURE_RANDOM",
    "CODE_HOOK_FORGES_IDENTITY",
    "CODE_HOOK_CALLER_BYPASS",
];

/// The parts of the request whose values the caller chooses.
const REQUEST_INPUTS: [&str; 5] = ["body", "query", "params", "headers", "files"];
/// The methods of `g.sys.db` which read rows.
const READS: [&str; 9] = [
    "getall",
    "getallbystream",
    "getbyid",
    "query",
    "querybystream",
    "count",
    "distinct",
    "distinctquery",
    "aggregate",
];
/// The methods of `g.sys.db` which change or remove rows.
const WRITES: [&str; 9] = [
    "savesingleormultiple",
    "mastersave",
    "updatebyid",
    "replacebyid",
    "updatemany",
    "removebyid",
    "removebyquery",
    "arrayoperations",
    "deletebyid",
];
/// The methods which reach one row by its id.
const BY_ID: [&str; 5] = ["getbyid", "updatebyid", "replacebyid", "removebyid", "deletebyid"];
/// Words of names which hold a secret.
const SECRET_WORDS: [&str; 22] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "apikey",
    "apisecret",
    "accesskey",
    "secretkey",
    "privatekey",
    "clientsecret",
    "authtoken",
    "accesstoken",
    "refreshtoken",
    "bearertoken",
    "apitoken",
    "credentials",
    "signingkey",
    "encryptionkey",
    "jwtsecret",
    "webhooksecret",
    "dbpass",
    "token",
];
/// Words of names which hold no secret although they name one : `passwordColumn`, `tokenUrl`.
const NOT_A_SECRET: [&str; 18] = [
    "column",
    "field",
    "url",
    "uri",
    "path",
    "name",
    "length",
    "type",
    "label",
    "hint",
    "placeholder",
    "regex",
    "pattern",
    "policy",
    "header",
    "expires",
    "minlength",
    "maxlength",
];
/// Words which say a value is a security one : the random number or the hash of it matters.
const SECURITY_WORDS: [&str; 14] = [
    "token",
    "otp",
    "password",
    "secret",
    "salt",
    "nonce",
    "session",
    "reset",
    "verification",
    "verify",
    "apikey",
    "csrf",
    "pin",
    "passcode",
];

/// The issues of a piece of code.
#[must_use]
pub fn scan(unit: &Unit<'_>, context: &Context) -> Vec<Issue> {
    let source = Source::read(unit.code, unit.family);
    let calls = source.calls();
    let mut scanning = Scanning {
        unit,
        context,
        source: &source,
        tainted: Vec::new(),
        calls,
        constants: HashMap::new(),
        issues: Vec::new(),
    };
    scanning.tainted = scanning.tainted_names();
    scanning.constants = scanning.constants();
    scanning.secrets();
    scanning.returned();
    scanning.logs();
    scanning.users_tables();
    scanning.caller_filters();
    scanning.owned_rows();
    scanning.mass_assignment();
    scanning.injection();
    scanning.commands_and_eval();
    scanning.outside_reach();
    scanning.tls();
    scanning.weak_crypto();
    scanning.hooks();
    let mut issues = scanning.issues;
    // One issue per rule and line : the same mistake twice on a line is one fix.
    let mut seen: Vec<(&str, usize)> = Vec::new();
    issues.retain(|issue| {
        let key = (issue.rule, issue.line);
        if seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    // The same line twice in the code : the fingerprints say which one.
    let mut counted: HashMap<String, usize> = HashMap::new();
    for issue in &mut issues {
        let count = counted.entry(issue.fingerprint.clone()).or_default();
        *count += 1;
        if *count > 1 {
            issue.fingerprint = format!("{}-{count}", issue.fingerprint);
        }
    }
    issues.sort_by_key(|issue| (issue.line, issue.column));
    issues
}

struct Scanning<'s> {
    unit: &'s Unit<'s>,
    context: &'s Context,
    source: &'s Source<'s>,
    /// The names which hold what the caller sent.
    tainted: Vec<String>,
    calls: Vec<Call>,
    /// The names given a text which never changes (`USERS = 'erp_users'`), with that text.
    constants: HashMap<String, String>,
    issues: Vec<Issue>,
}

impl Scanning<'_> {
    fn root(&self) -> &str {
        &self.source.root
    }

    fn language(&self) -> &'static str {
        self.unit.family.label()
    }

    /// Whether a range reads what the caller sent : a part of the request, or a name which holds one.
    fn reads_input(&self, range: &Range<usize>, names: &[String]) -> bool {
        let root = self.root();
        REQUEST_INPUTS.iter().any(|input| self.source.mentions(range, &[root, "req", input]))
            || self.source.names_any(range, names)
    }

    /// Whether a range reads what the caller sent.
    fn tainted(&self, range: &Range<usize>) -> bool {
        self.reads_input(range, &self.tainted)
    }

    /// The names which hold what the caller sent, through assignments, loops and the parameters of functions.
    fn tainted_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            for assignment in self.source.assignments() {
                let name = assignment.name.clone().or_else(|| {
                    assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
                });
                if let Some(name) = name
                    && !names.contains(&name)
                    && self.reads_input(&assignment.value, &names)
                {
                    names.push(name);
                }
            }
            for call in &self.calls {
                if !call.path.is_empty() {
                    continue;
                }
                let Some(parameters) = self.source.functions.get(&call.method) else { continue };
                for (arg, parameter) in call.args.iter().zip(parameters) {
                    if !names.contains(parameter) && self.reads_input(arg, &names) {
                        names.push(parameter.clone());
                    }
                }
            }
        }
        names
    }

    /// The names given a literal text and nothing else : the constants of the code.
    fn constants(&self) -> HashMap<String, String> {
        let mut found = HashMap::new();
        for assignment in self.source.assignments() {
            let name = assignment.name.clone().or_else(|| {
                assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
            });
            if let (Some(name), Some(text)) = (name, self.source.literal(&assignment.value)) {
                found.insert(name, text.to_owned());
            }
        }
        found
    }

    /// The texts a range names : its literals, and the constants it names.
    fn texts_in(&self, range: &Range<usize>) -> Vec<String> {
        let mut texts = Vec::new();
        for at in range.clone() {
            let token = &self.source.tokens[at];
            if token.is_literal() {
                texts.push(token.value.clone());
            } else if token.kind == Kind::Ident
                && let Some(text) = self.constants.get(&norm(&token.text))
            {
                texts.push(text.clone());
            }
        }
        texts
    }

    /// The text of the line of the code a token starts on, cut to a length a page can show.
    fn line_text(&self, at: usize) -> String {
        let token = &self.source.tokens[at.min(self.source.tokens.len().saturating_sub(1))];
        let line = self.source.lines.line(token.start);
        let start = self.source.lines.start_of(line).unwrap_or(0);
        let end = self.source.code[start..].find('\n').map_or(self.source.code.len(), |end| start + end);
        let text = self.source.code[start..end].trim();
        if text.chars().count() > 200 {
            format!("{}…", text.chars().take(200).collect::<String>())
        } else {
            text.to_owned()
        }
    }

    /// An issue at the token at `at`.
    #[expect(clippy::too_many_arguments, reason = "the parts every issue has")]
    fn found(
        &mut self,
        rule: &'static str,
        severity: &'static str,
        at: usize,
        end: usize,
        title: String,
        description: String,
        remediation: String,
    ) -> &mut Issue {
        let token = &self.source.tokens[at];
        let (line, column) = self.source.lines.place(self.source.code, token.start);
        let end_token = &self.source.tokens[end.saturating_sub(1).max(at).min(self.source.tokens.len() - 1)];
        let end_line = self.source.lines.line(end_token.end.saturating_sub(1).max(token.start));
        let snippet = self.line_text(at);
        let normalized: String = snippet.split_whitespace().collect();
        let fingerprint =
            am_crypto::hash::sha1_hex(format!("{rule}|{normalized}").as_bytes()).chars().take(12).collect();
        self.issues.push(Issue {
            rule,
            severity,
            title,
            description,
            remediation,
            line,
            column,
            end_line,
            snippet,
            evidence: vec![("Language".to_owned(), self.language().to_owned())],
            attack: None,
            suggested: None,
            fix: None,
            fingerprint,
        });
        let last = self.issues.len() - 1;
        &mut self.issues[last]
    }

    /// A severity made one step worse when the code answers without a token.
    fn worse_when_public(&self, severity: &'static str) -> &'static str {
        if !self.unit.public {
            return severity;
        }
        match severity {
            "HIGH" | "CRITICAL" => "CRITICAL",
            "MEDIUM" => "HIGH",
            _ => "MEDIUM",
        }
    }

    fn calls_of_db(&self) -> impl Iterator<Item = &Call> {
        self.calls.iter().filter(|call| call.on(&["sys", "db"]) || call.on(&["sys", "db", "gen"]) || call.on(&["db"]))
    }

    // ------------------------------------------------------------------------------------------------ secrets

    /// Secrets written in the code : keys of a cloud, tokens, private keys, connection strings with their password,
    /// and texts given to names which hold secrets.
    fn secrets(&mut self) {
        for Literal { at, token, named, kind, severity } in self.literals() {
            let masked = mask(&token.value);
            let path = format!("common.{}", named.as_deref().map_or_else(|| "secretKey".to_owned(), secret_key_name));
            let lookup = fix_templates::secret_lookup(self.unit.family, &path);
            let language = self.language();
            let issue = self.found(
                "CODE_HARDCODED_SECRET",
                severity,
                at,
                at + 1,
                format!("The code holds {kind}"),
                format!(
                    "{} is written in the code. Everyone who reads the code reads it : the developers, the repository in git and every clone of it, the backups, an AI assistant working on the project. A secret in code can not be rotated without a deploy.",
                    capitalized(kind)
                ),
                format!(
                    "Move the value into a secret of the account (Secret Management) and read it with {lookup}. Then rotate it : the value has been in the code, in git and in every copy of it."
                ),
            );
            issue.snippet = issue.snippet.replace(&token.value, &masked);
            issue.evidence.push(("Value".to_owned(), masked));
            issue.evidence.push(("Kind".to_owned(), kind.to_owned()));
            issue.suggested = Some(format!("// {language} : the value from the secret, never from the code\n{lookup}"));
        }
    }

    /// The literals which hold a secret.
    fn literals(&self) -> Vec<Literal> {
        literals_of(&self.source.tokens, &self.calls)
    }

    // ------------------------------------------------------------------------------------------------ what is returned

    /// What the code gives back to its caller : a secret, the tokens of the request, the details of an error.
    fn returned(&mut self) {
        if !matches!(self.unit.role, Role::CustomApi | Role::PostHook) {
            return;
        }
        // The names given what a secret holds : `key = await g.sys.system.getSecret(…)`.
        let mut secret_names: Vec<String> = Vec::new();
        for assignment in self.source.assignments() {
            let holds_secret = self
                .calls
                .iter()
                .any(|call| call.method == "getsecret" && assignment.value.contains(&call.tokens.start));
            let name = assignment.name.clone().or_else(|| {
                assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
            });
            if let (true, Some(name)) = (holds_secret, name) {
                secret_names.push(name);
            }
        }
        let root = self.root().to_owned();
        for range in self.source.returned() {
            let gives_secret =
                self.calls.iter().any(|call| call.method == "getsecret" && range.contains(&call.tokens.start))
                    || self.source.names_any(&range, &secret_names);
            if gives_secret {
                self.found(
                    "CODE_SECRET_RETURNED",
                    "CRITICAL",
                    range.start,
                    range.end,
                    "The code gives a secret of the account back to its caller".to_owned(),
                    "What a secret of the account holds (a key of a payment provider, a password of a database, an API key) is part of what this code returns. Every caller reads it, and with it reaches what the secret protects.".to_owned(),
                    "Use the secret inside the code (to call the service it is for) and return only the result. Rotate the secret : it has been answered to callers.".to_owned(),
                );
                continue;
            }
            // The tokens of the request, as a whole : the caller's own, but logged, cached and shown by whoever holds
            // the answer.
            let echoed = self.source.chains_in(&range).into_iter().any(|chain| {
                chain.tail == Tail::Path
                    && chain.path.len() == 3
                    && chain.path[0] == root
                    && chain.path[1] == "req"
                    && (chain.path[2] == "auth" || chain.path[2] == "headers")
            });
            if echoed {
                self.found(
                    "CODE_TOKEN_ECHOED",
                    "LOW",
                    range.start,
                    range.end,
                    "The code returns the tokens of the request".to_owned(),
                    "g.req.auth (what the tokens of the person and of the API user hold) or g.req.headers (the tokens themselves) is part of the answer. Proxies, caches, browser extensions and logs of the client keep answers : the tokens travel further than they should.".to_owned(),
                    "Return only the fields the client needs (an id, a name), never the opened tokens or the headers.".to_owned(),
                );
            }
            let leaks_errors = range.clone().any(|at| {
                let token = &self.source.tokens[at];
                token.kind == Kind::Ident
                    && [
                        "stack",
                        "stacktrace",
                        "getstacktrace",
                        "formatexc",
                        "gettraceasstring",
                        "gettrace",
                        "backtrace",
                        "stacktracetostring",
                    ]
                    .contains(&norm(&token.text).as_str())
                    && at > range.start
            });
            if leaks_errors {
                self.found(
                    "CODE_ERROR_DETAILS_RETURNED",
                    "LOW",
                    range.start,
                    range.end,
                    "The code returns the stack of an error".to_owned(),
                    "A stack trace names the files, the libraries and their versions, sometimes the queries and their values : a map of the server for whoever reads the answer.".to_owned(),
                    "Return a message of your own and a code ; write the stack to the logs (g.logger) where only the developers read it.".to_owned(),
                );
            }
        }
    }

    /// Secrets, tokens and passwords written to the logs.
    fn logs(&mut self) {
        let root = self.root().to_owned();
        let secret_words: Vec<String> = SECRET_WORDS.iter().map(|word| (*word).to_owned()).collect();
        let found: Vec<(usize, usize, &'static str)> = self
            .calls
            .iter()
            .filter(|call| is_log(call))
            .filter_map(|call| {
                let args = call.all_args();
                let tokens = self.source.mentions(&args, &[&root, "req", "headers"])
                    || self.source.mentions(&args, &[&root, "req", "auth"]);
                let secrets = args.clone().any(|at| {
                    let token = &self.source.tokens[at];
                    token.kind == Kind::Ident && {
                        let name = norm(&token.text);
                        secret_words.iter().any(|word| name.contains(word.as_str()))
                            && !NOT_A_SECRET.iter().any(|word| name.contains(word))
                    }
                }) || self
                    .calls
                    .iter()
                    .any(|inner| inner.method == "getsecret" && args.contains(&inner.tokens.start));
                if tokens {
                    Some((call.tokens.start, call.tokens.end, "the tokens of the request"))
                } else if secrets {
                    Some((call.tokens.start, call.tokens.end, "a secret or a password"))
                } else {
                    None
                }
            })
            .collect();
        for (start, end, what) in found {
            self.found(
                "CODE_SENSITIVE_LOGGED",
                "MEDIUM",
                start,
                end,
                format!("The code writes {what} to the logs"),
                format!("The logs keep {what} in clear text, for as long as they are kept, for everyone who reads them : the panel, the log server, the backups. A token in a log is a session anyone can take over."),
                "Log an id or a short fingerprint of what you need to follow, never the value of a token, a password or a secret.".to_owned(),
            );
        }
    }

    // ------------------------------------------------------------------------------------------------ the tables

    /// The tables a call of `g.sys.db` names, among `tables`.
    fn names_table<'t, T>(&self, call: &Call, tables: &'t [T], table_of: impl Fn(&T) -> &str) -> Option<&'t T> {
        let texts = self.texts_in(&call.all_args());
        tables.iter().find(|table| {
            let name = table_of(table);
            texts.iter().any(|text| crate::security::rules::same_collection(text, name))
        })
    }

    /// The rows of a users table read with every column : the password hashes go wherever the rows go.
    fn users_tables(&mut self) {
        if self.context.users_tables.is_empty() {
            return;
        }
        let mut found = Vec::new();
        for call in self.calls_of_db().filter(|call| READS.contains(&call.method.as_str())) {
            let Some(users) = self.names_table(call, &self.context.users_tables, |users| &users.table) else {
                continue;
            };
            let range = self.call_with_builders(call);
            let select = self.selected(&range);
            let leaks = match &select {
                None => true,
                Some(listed) => listed.split([',', ' ']).any(|column| column.trim() == users.password_column),
            };
            if leaks {
                found.push((call.clone(), users.clone(), select.is_some()));
            }
        }
        for (call, users, selects_it) in found {
            let severity = self.worse_when_public(if matches!(self.unit.role, Role::CustomApi | Role::PostHook) {
                "HIGH"
            } else {
                "MEDIUM"
            });
            let fix = if selects_it { None } else { self.select_fix(&call, &users.password_column) };
            let password = users.password_column.clone();
            let issue = self.found(
                "CODE_USERS_TABLE_UNSELECTED",
                severity,
                call.tokens.start,
                call.tokens.end,
                format!("The code reads the users table \"{}\" with the password column", users.table),
                format!(
                    "\"{}\" is the users table of an auth provider. Read without a select, or with one which names \"{password}\", every row comes with the password hash : into the answer, a log line or an error, wherever the rows go.",
                    users.table
                ),
                format!("Select the columns the code needs, or at least leave the password out : select \"-{password}\"."),
            );
            issue.evidence.push(("Users table".to_owned(), users.table));
            issue.evidence.push(("Password column".to_owned(), password));
            issue.fix = fix;
        }
    }

    /// The tokens of a call with what is chained on it : up to the end of its statement.
    fn call_with_builders(&self, call: &Call) -> Range<usize> {
        call.tokens.start..self.source.statement_end(call.tokens.start).max(call.tokens.end)
    }

    /// The text of the `select` of a call : `None` when it has none, the text (or `*` when it is no text) when it has.
    fn selected(&self, range: &Range<usize>) -> Option<String> {
        let tokens = &self.source.tokens;
        for at in range.clone() {
            let token = &tokens[at];
            let is_select = (token.kind == Kind::Ident && norm(&token.text) == "select")
                || (token.is_literal() && token.value == "select");
            if !is_select {
                continue;
            }
            let next = self.source.at(at + 1)?;
            if !(next.is(":") || next.is("=") || next.is("=>") || next.is("(") || next.is(",")) {
                continue;
            }
            let value =
                if next.is("(") { at + 2..self.source.closing(at + 1) } else { self.source.value_after(at + 1) };
            return Some(self.texts_in(&value).join(","));
        }
        None
    }

    /// The change which adds `select: '-password'` to a call, in the words of its language.
    fn select_fix(&self, call: &Call, password: &str) -> Option<Fix> {
        let tokens = &self.source.tokens;
        let family = self.unit.family;
        let excluded = format!("-{password}");
        let first = call.args.first()?;
        let (at, replacement) = match family {
            Family::JavaScript => {
                let open = (first.start..first.end).find(|index| tokens[*index].is("{"))?;
                // getAll and query keep their filter in `queryParams`.
                let params = (open..first.end).find(|index| {
                    tokens[*index].kind == Kind::Ident
                        && tokens[*index].text == "queryParams"
                        && self.source.at(index + 2).is_some_and(|brace| brace.is("{"))
                });
                match params {
                    Some(params) => (tokens[params + 2].end, format!(" select: '{excluded}',")),
                    None if call.method == "getbyid" => (tokens[open].end, format!(" select: '{excluded}',")),
                    None => (tokens[open].end, format!(" queryParams: {{ select: '{excluded}' }},")),
                }
            }
        };
        Some(Fix {
            label: format!("Leave \"{password}\" out of the rows"),
            description: format!(
                "Adds a select which leaves the password column out of the rows this call reads ({excluded})."
            ),
            start: at,
            end: at,
            replacement,
        })
    }

    /// The filter of a call of `g.sys.db` written by the caller : `find: g.req.body.find`, `g.sys.db.query(g.req.body)`.
    fn caller_filters(&mut self) {
        let root = self.root().to_owned();
        let mut found = Vec::new();
        for call in self.calls_of_db() {
            let range = self.call_with_builders(call);
            // The whole query from the request.
            let whole = call.args.first().is_some_and(|first| {
                let first = self.source.skip_casts(first);
                self.source.chain_at(first.start).is_some_and(|chain| {
                    chain.tail == Tail::Path
                        && chain.path.len() <= 4
                        && chain.path.len() >= 3
                        && chain.path[0] == root
                        && chain.path[1] == "req"
                        && REQUEST_INPUTS.contains(&chain.path[2].as_str())
                        && chain.tokens.end >= first.end
                })
            });
            // `find: g.req.body.find`, `queryParams: g.req.query` : the filter (or all of the query) as the caller wrote it.
            let filter = ["find", "queryparams"]
                .iter()
                .find_map(|key| self.value_of_key(&range, key).filter(|value| self.is_request_value(value)));
            if whole || filter.is_some() {
                found.push((call.clone(), whole));
            }
        }
        for (call, whole) in found {
            let severity = self.worse_when_public("HIGH");
            let issue = self.found(
                "CODE_CALLER_CONTROLS_FILTER",
                severity,
                call.tokens.start,
                call.tokens.end,
                if whole { "The caller writes the whole query of the database".to_owned() } else { "The caller writes the filter of the database".to_owned() },
                "The filter of this call comes from the request as it is : the caller sends {} (every row), {\"$ne\": null} or a filter on columns it should not see, and reads the whole table. A filter of the caller must be ANDed with the conditions of the code, never used alone.".to_owned(),
                "Build the filter in the code from the values the request may choose (an id, a status), and AND it with the conditions which must always hold (the owner of the rows).".to_owned(),
            );
            issue.attack = Some("curl -X POST \"$BASE/api/custom-api/$ADMIN/<path>\" -H \"x-am-authorization: $APP_TOKEN\" -H \"content-type: application/json\" -d '{\"find\": {}}'".to_owned());
        }
    }

    /// The value of a key of a call : `find: …`, `find=…`, `Find = …`, `Find: …`, `.find(…)`, `"find" => …`.
    fn value_of_key(&self, range: &Range<usize>, key: &str) -> Option<Range<usize>> {
        let tokens = &self.source.tokens;
        for at in range.clone() {
            let token = &tokens[at];
            let named = (token.kind == Kind::Ident && norm(&token.text) == key)
                || (token.is_literal() && norm(&token.value) == key);
            if !named {
                continue;
            }
            let next = self.source.at(at + 1)?;
            if next.is("(") {
                let close = self.source.closing(at + 1);
                return Some(at + 2..close);
            }
            if next.is(":") || next.is("=") || next.is("=>") {
                return Some(self.source.value_after(at + 1));
            }
        }
        None
    }

    /// Whether a value is a part of the request as it is, or the text of one read as JSON (`JSON.parse(g.req.query.find)`).
    fn is_request_value(&self, value: &Range<usize>) -> bool {
        let root = self.root();
        let value = self.source.skip_casts(value);
        let Some(chain) = self.source.chain_at(value.start) else { return false };
        let of_request = |path: &[String]| {
            path.len() >= 3 && path[0] == root && path[1] == "req" && REQUEST_INPUTS.contains(&path[2].as_str())
        };
        match &chain.tail {
            Tail::Path => {
                of_request(&chain.path)
                    || self.tainted.contains(chain.path.first().unwrap_or(&String::new())) && chain.path.len() == 1
            }
            Tail::Call { method, args, .. } => {
                ["parse", "loads", "jsondecode", "decode", "deserialize", "unmarshal", "fromjson", "readtree"]
                    .contains(&method.as_str())
                    && args.first().is_some_and(|arg| self.tainted(arg))
            }
            _ => false,
        }
    }

    /// Rows of persons read or changed by `g.sys.db` without the filter of the person : the row scoping hooks do not
    /// run for these calls, and an id from the request reaches any row.
    fn owned_rows(&mut self) {
        if self.unit.role != Role::CustomApi {
            return;
        }
        let root = self.root().to_owned();
        let reads_person = self.source.mentions(&(0..self.source.tokens.len()), &[&root, "req", "auth"]);
        let mut found = Vec::new();
        for call in self.calls_of_db() {
            let method = call.method.as_str();
            if !(READS.contains(&method) || WRITES.contains(&method)) {
                continue;
            }
            let range = self.call_with_builders(call);
            let person_filter = self.source.mentions(&range, &[&root, "req", "auth"])
                || self.source.names_any(&range, &self.person_names());
            if let Some(owned) = self.names_table(call, &self.context.owned_tables, |owned| &owned.table)
                && !person_filter
            {
                found.push((call.clone(), Some(owned.clone())));
                continue;
            }
            // An id the caller sends, and nothing in the code knows who the caller is.
            let id_from_request = BY_ID.contains(&method)
                && self
                    .value_of_key(&range, "id")
                    .map_or_else(|| self.tainted(&call.all_args()), |id| self.tainted(&id));
            if id_from_request && !reads_person {
                found.push((call.clone(), None));
            }
        }
        for (call, owned) in found {
            let writes = WRITES.contains(&call.method.as_str());
            match owned {
                Some(owned) => {
                    let severity = self.worse_when_public("HIGH");
                    let issue = self.found(
                        "CODE_OWNED_ROWS_UNSCOPED",
                        severity,
                        call.tokens.start,
                        call.tokens.end,
                        format!(
                            "The code {} the rows of \"{}\" of every person",
                            if writes { "changes" } else { "reads" },
                            owned.table
                        ),
                        format!(
                            "The rows of \"{}\" belong to persons (\"{}\" says whose a row is), but the row scoping pre-hooks do not run for the calls of g.sys.db (skipHookRunning is true by default), and this call does not filter by the person itself. Any caller of the API {} the rows of every other person.",
                            owned.table,
                            owned.owner_column,
                            if writes { "changes" } else { "reads" }
                        ),
                        format!(
                            "Put the person into the filter of the call : find: {{ {}: g.req.auth.<identity>.<id> }}, ANDed with what the request asks.",
                            owned.owner_column
                        ),
                    );
                    issue.evidence.push(("Table".to_owned(), owned.table.clone()));
                    issue.evidence.push(("Owner column".to_owned(), owned.owner_column));
                }
                None => {
                    let severity = self.worse_when_public(if writes { "HIGH" } else { "MEDIUM" });
                    self.found(
                        "CODE_ID_FROM_REQUEST",
                        severity,
                        call.tokens.start,
                        call.tokens.end,
                        format!("The code {} any row by an id the caller sends", if writes { "changes" } else { "reads" }),
                        "The id comes from the request and nothing in the code knows who the caller is (g.req.auth is never read) : a caller walks the ids and reaches the rows of everybody (an insecure direct reference to an object).".to_owned(),
                        "Check that the row belongs to the caller : put the owner into the filter (find: { owner_id: g.req.auth.<identity>.<id> }), which is ANDed onto the id.".to_owned(),
                    );
                }
            }
        }
    }

    /// The names which hold the person : `me = g.req.auth.authAMDB._id`.
    fn person_names(&self) -> Vec<String> {
        let root = self.root();
        self.source
            .assignments()
            .into_iter()
            .filter(|assignment| self.source.mentions(&assignment.value, &[root, "req", "auth"]))
            .filter_map(|assignment| {
                assignment.name.or_else(|| {
                    assignment.chain.filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
                })
            })
            .collect()
    }

    /// The body of the request written as it is : every column the caller names is written.
    fn mass_assignment(&mut self) {
        if self.unit.role != Role::CustomApi {
            return;
        }
        let root = self.root().to_owned();
        let mut found = Vec::new();
        for call in self.calls_of_db().filter(|call| {
            ["savesingleormultiple", "mastersave", "updatebyid", "replacebyid", "updatemany"]
                .contains(&call.method.as_str())
        }) {
            let range = self.call_with_builders(call);
            let whole_body = |value: &Range<usize>| {
                let value = self.source.skip_casts(value);
                self.source.chain_at(value.start).is_some_and(|chain| {
                    chain.tail == Tail::Path
                        && chain.path.len() == 3
                        && chain.path[0] == root
                        && chain.path[1] == "req"
                        && chain.path[2] == "body"
                        && chain.tokens.end >= value.end
                })
            };
            let keyed = ["savedata", "updatedata", "data", "body", "rows"]
                .iter()
                .any(|key| self.value_of_key(&range, key).is_some_and(|value| whole_body(&value)));
            let positional = call.args.iter().any(whole_body);
            if keyed || positional {
                found.push(call.clone());
            }
        }
        for call in found {
            self.found(
                "CODE_MASS_ASSIGNMENT",
                "MEDIUM",
                call.tokens.start,
                call.tokens.end,
                "The code writes the body of the request as it is".to_owned(),
                "Every column the caller puts into the body is written : the owner of the row, a role, a price, a status the API should decide itself.".to_owned(),
                "Copy the fields the API accepts into a new object (an allow-list) and set the others (owner, status, dates) in the code.".to_owned(),
            );
        }
    }

    // ------------------------------------------------------------------------------------------------ injection

    /// SQL put together from what the caller sent.
    fn injection(&mut self) {
        let mut statements: Vec<Range<usize>> = Vec::new();
        let tokens = &self.source.tokens;
        for at in 0..tokens.len() {
            let token = &tokens[at];
            if token.kind != Kind::Str || !looks_like_sql(&token.value) {
                continue;
            }
            // `SELECT … ${id}`, f"… {id}", $"… {id}", "… $id" : the request inside the text.
            let in_holes = token.holes.iter().any(|hole| hole_reads_input(self.source, hole, &self.tainted));
            let statement = self.enclosing_statement(at);
            // `"SELECT … " + id`, `"…" . $id`, `"… %s" % id`, `format(…)`, `.format(…)`, `Sprintf(…)`.
            let built = statement.clone().any(|index| {
                let other = &tokens[index];
                other.is("+")
                    || other.is("%")
                    || (other.kind == Kind::Ident
                        && ["format", "sprintf", "Sprintf", "Format", "printf"].contains(&other.text.as_str()))
            }) && self.tainted(&statement);
            if (in_holes || built) && !statements.iter().any(|known| known.contains(&at)) {
                statements.push(statement);
            }
        }
        for statement in statements {
            let severity = self.worse_when_public("CRITICAL");
            // The parameter of the query the statement reads, as written : the one the attacker sets.
            let parameter = self.query_parameter_of(&statement).unwrap_or_else(|| "id".to_owned());
            let issue = self.found(
                "CODE_SQL_INJECTION",
                severity,
                statement.start,
                statement.end,
                "SQL is put together from what the caller sends".to_owned(),
                "A value of the request is pasted into the text of a statement : the caller ends the value and writes SQL of its own (' OR 1=1 --, a UNION over the users table, a DROP). The statement runs with the credentials of the instance.".to_owned(),
                "Never put a value of the request into the text of SQL. Read and write with g.sys.db and a find (every value is bound), or check the value strictly first (a number, an id from an allow-list).".to_owned(),
            );
            issue.attack = Some(format!(
                "# the value ends the text and adds SQL of its own : x' OR '1'='1\ncurl \"$BASE/api/custom-api/$ADMIN/<path>?{parameter}=x%27%20OR%20%271%27%3D%271\" -H \"x-am-authorization: $APP_TOKEN\""
            ));
        }
    }

    /// The parameter of the query of the request a range reads, as written (`since` of `g.req.query.since`).
    fn query_parameter_of(&self, range: &Range<usize>) -> Option<String> {
        let root = self.root();
        self.source.chains_in(range).into_iter().find_map(|chain| {
            let of_query =
                chain.path.len() >= 4 && chain.path[0] == root && chain.path[1] == "req" && chain.path[2] == "query";
            of_query.then(|| chain.written.get(3).cloned()).flatten().filter(|name| !name.is_empty())
        })
    }

    /// The whole statement a token is part of, out of the brackets of the calls it is inside : the string of
    /// `fmt.Sprintf("SELECT …", id)` is in the statement which calls `Sprintf`.
    fn enclosing_statement(&self, at: usize) -> Range<usize> {
        let tokens = &self.source.tokens;
        let mut start = self.source.statement_start(at);
        while start > 0 && (tokens[start - 1].is("(") || tokens[start - 1].is("[")) {
            start = self.source.statement_start(start - 1);
        }
        start..self.source.statement_end(start)
    }

    /// Commands of the machine and code run from what the code is given.
    fn commands_and_eval(&mut self) {
        let mut found: Vec<(usize, usize, bool, bool)> = Vec::new();
        for call in &self.calls {
            let command = is_command(call, self.unit.family);
            let eval = is_eval(call, self.unit.family);
            if !(command || eval) {
                continue;
            }
            let statement = self.enclosing_statement(call.tokens.start);
            let tainted = self.tainted(&call.all_args()) || self.tainted(&statement);
            found.push((call.tokens.start, call.tokens.end, command, tainted));
        }
        for (start, end, command, tainted) in found {
            let severity = if tainted { self.worse_when_public("CRITICAL") } else { "MEDIUM" };
            if command {
                self.found(
                    "CODE_COMMAND_EXECUTION",
                    severity,
                    start,
                    end,
                    if tainted { "A command of the machine is run with what the caller sends".to_owned() } else { "The code runs a command of the machine".to_owned() },
                    if tainted {
                        "A value of the request is part of a command : the caller adds ; or && and runs what it wants inside the sandbox, with its network, its files and its secrets.".to_owned()
                    } else {
                        "Running programs of the machine is rarely what an API needs, and any value which reaches the command later becomes a way in.".to_owned()
                    },
                    "Do the work with a library of the language instead of a command. If a command is needed, give its arguments as a list (never one text for a shell) and only values from an allow-list.".to_owned(),
                );
            } else {
                self.found(
                    "CODE_DYNAMIC_EVAL",
                    severity,
                    start,
                    end,
                    if tainted { "Code is run from what the caller sends".to_owned() } else { "The code runs code made at run time".to_owned() },
                    if tainted {
                        "A value of the request reaches eval (or a function made from a text) : the caller writes the code the server runs.".to_owned()
                    } else {
                        "eval and functions made from texts run whatever the text holds ; one value from a request later and the caller writes the code.".to_owned()
                    },
                    "Replace eval with code which does the one thing needed (JSON.parse for data, a table of functions for a choice).".to_owned(),
                );
            }
        }
    }

    /// Addresses and files the caller chooses.
    fn outside_reach(&mut self) {
        let mut found: Vec<(usize, usize, bool)> = Vec::new();
        for call in &self.calls {
            let url = is_url_call(call, self.unit.family);
            let file = is_file_call(call, self.unit.family);
            if !(url || file) {
                continue;
            }
            let target = if call.method == "callexternalapi" {
                self.value_of_key(&self.call_with_builders(call), "url").unwrap_or_else(|| call.all_args())
            } else {
                call.args.first().cloned().unwrap_or_else(|| call.all_args())
            };
            if self.tainted(&target) {
                found.push((call.tokens.start, call.tokens.end, url));
            }
        }
        for (start, end, url) in found {
            if url {
                let severity = self.worse_when_public("HIGH");
                let issue = self.found(
                    "CODE_SSRF",
                    severity,
                    start,
                    end,
                    "The code calls an address the caller chooses".to_owned(),
                    "The address of an outgoing call comes from the request : the caller makes the server reach what only the server reaches, the metadata of the cloud (169.254.169.254), the databases, the admin panel, the other services of the network.".to_owned(),
                    "Keep the addresses in the code or in a secret ; let the request choose only among them (a key of an allow-list), never the address itself.".to_owned(),
                );
                issue.attack = Some("curl \"$BASE/api/custom-api/$ADMIN/<path>?url=http://169.254.169.254/latest/meta-data/\" -H \"x-am-authorization: $APP_TOKEN\"".to_owned());
            } else {
                let severity = self.worse_when_public("HIGH");
                self.found(
                    "CODE_PATH_TRAVERSAL",
                    severity,
                    start,
                    end,
                    "The code opens a file the caller names".to_owned(),
                    "A path of the request reaches a file of the machine : ../../ walks out of the folder meant, to the configuration, the secrets, the code.".to_owned(),
                    "Let the request name a file only by a key of an allow-list, or keep the base name of what it sends (no / and no ..) and check the result stays in the folder.".to_owned(),
                );
            }
        }
    }

    /// The checks of TLS turned off.
    fn tls(&mut self) {
        let tokens = &self.source.tokens;
        let mut found: Vec<(usize, Option<(usize, &'static str)>)> = Vec::new();
        for (at, token) in tokens.iter().enumerate() {
            if token.kind != Kind::Ident {
                continue;
            }
            let next = |ahead: usize| tokens.get(at + ahead);
            let value_after = |separators: &[&str]| {
                next(1)
                    .filter(|separator| separators.iter().any(|wanted| separator.is(wanted)))
                    .and_then(|_| next(2).map(|value| (at + 2, value)))
            };
            let is_false = |value: &Token| {
                value.is_name("false")
                    || (value.kind == Kind::Num && value.text == "0")
                    || (value.is_literal() && value.value == "0")
            };
            match token.text.as_str() {
                "rejectUnauthorized" | "strictSSL" => {
                    if let Some((value_at, value)) = value_after(&[":", "="])
                        && is_false(value)
                    {
                        found.push((at, Some((value_at, "true"))));
                    }
                }
                "NODE_TLS_REJECT_UNAUTHORIZED" => {
                    let mut statement = self.source.statement_of(at);
                    if statement.any(|index| tokens[index].is_literal() && tokens[index].value == "0") {
                        found.push((at, None));
                    }
                }
                _ => {}
            }
        }
        for (at, flip) in found {
            let fix = flip.map(|(value_at, replacement)| {
                let value = &self.source.tokens[value_at];
                Fix {
                    label: "Turn the checks of TLS back on".to_owned(),
                    description: format!("Writes {replacement} in the place of {} : the certificate of the server called is checked again.", value.text),
                    start: value.start,
                    end: value.end,
                    replacement: replacement.to_owned(),
                }
            });
            let issue = self.found(
                "CODE_TLS_VERIFY_DISABLED",
                "HIGH",
                at,
                at + 1,
                "The code turns the checks of TLS off".to_owned(),
                "The certificate of the server called is not checked : anyone on the way (a Wi-Fi, a proxy, a compromised router of the network) answers in its place, reads the data and the tokens sent, and changes what comes back.".to_owned(),
                "Keep the checks on. For a server with a certificate of its own, give its authority (ca) to the client instead of turning the checks off.".to_owned(),
            );
            issue.fix = fix;
        }
    }

    /// Hashes too weak for passwords, random numbers too guessable for tokens.
    fn weak_crypto(&mut self) {
        let mut hashes: Vec<(usize, usize)> = Vec::new();
        let mut randoms: Vec<(usize, usize)> = Vec::new();
        for call in &self.calls {
            let statement = self.enclosing_statement(call.tokens.start);
            let security = self.speaks_of_security(&statement);
            if is_weak_hash(call, self.source) && (security || self.speaks_of_passwords(&statement)) {
                hashes.push((call.tokens.start, call.tokens.end));
            }
            if is_weak_random(call, self.unit.family) && security {
                randoms.push((call.tokens.start, call.tokens.end));
            }
        }
        for (start, end) in hashes {
            self.found(
                "CODE_WEAK_PASSWORD_HASH",
                "MEDIUM",
                start,
                end,
                "A password is hashed with MD5 or SHA-1".to_owned(),
                "MD5 and SHA-1 are made to be fast : a graphics card tries billions of passwords a second against a leaked hash, and tables of known hashes answer at once without a salt.".to_owned(),
                "Hash passwords with a slow function made for them (bcrypt, scrypt, Argon2, PBKDF2 with many rounds), or hash them with conversions.hashing on the password column of the schema.".to_owned(),
            );
        }
        for (start, end) in randoms {
            self.found(
                "CODE_INSECURE_RANDOM",
                "MEDIUM",
                start,
                end,
                "A token or a code is made with a random number which can be guessed".to_owned(),
                "Math.random, random.random, rand, new Random() and math/rand are made for games and samples : from a few values seen, the next ones can be worked out. A reset token, a code sent by mail or a session made with them can be guessed.".to_owned(),
                "Use the random of cryptography of the language (crypto.randomBytes / randomUUID, secrets, random_bytes, RandomNumberGenerator, crypto/rand, SecureRandom).".to_owned(),
            );
        }
    }

    /// Whether a range speaks of a security value : a name or a text with token, password, otp ...
    fn speaks_of_security(&self, range: &Range<usize>) -> bool {
        range.clone().any(|at| {
            let token = &self.source.tokens[at];
            let text = match token.kind {
                Kind::Ident => norm(&token.text),
                Kind::Str if token.is_literal() => norm(&token.value),
                _ => return false,
            };
            SECURITY_WORDS.iter().any(|word| text.contains(word))
        })
    }

    fn speaks_of_passwords(&self, range: &Range<usize>) -> bool {
        range.clone().any(|at| {
            let token = &self.source.tokens[at];
            token.kind == Kind::Ident
                && ["password", "passwd", "pwd", "pass"].iter().any(|word| norm(&token.text).contains(word))
        })
    }

    // ------------------------------------------------------------------------------------------------ hooks

    /// What a hook does to who the caller is : a new person, or a value the caller sends which turns the scoping
    /// off.
    fn hooks(&mut self) {
        if !matches!(self.unit.role, Role::PreHook | Role::CustomApi) {
            return;
        }
        let root = self.root().to_owned();
        let forged: Vec<(usize, usize)> = self
            .source
            .assignments()
            .into_iter()
            .filter_map(|assignment| {
                let chain = assignment.chain.as_ref()?;
                let path = &chain.path;
                let identity = path.len() >= 3
                    && path[0] == root
                    && path[1] == "req"
                    && (path[2] == "auth" || path[2] == "isapirequestfromuser");
                identity.then_some((assignment.target.start, assignment.value.end))
            })
            .collect();
        for (start, end) in forged {
            self.found(
                "CODE_HOOK_FORGES_IDENTITY",
                "CRITICAL",
                start,
                end,
                "The code changes who the caller is".to_owned(),
                "g.req.auth (the person of the token) or g.req.isApiRequestFromUser is written : every hook which runs after this one, the row scoping included, scopes the rows to a person this code chose, or takes the request for an internal call and scopes nothing.".to_owned(),
                "Never write g.req.auth or g.req.isApiRequestFromUser. Pass what the next code needs in g.res.shared.".to_owned(),
            );
        }
        if self.unit.role != Role::PreHook {
            return;
        }
        // A hook which scopes the rows of the person, and returns early when the caller sends something.
        let scopes = self.source.mentions(&(0..self.source.tokens.len()), &[&root, "req", "auth"])
            && self.source.assignments().iter().any(|assignment| {
                assignment.chain.as_ref().is_some_and(|chain| {
                    chain.path.len() >= 4
                        && chain.path[0] == root
                        && chain.path[1] == "req"
                        && (chain.path[2] == "query" || chain.path[2] == "body")
                        && chain.path[3] == "find"
                })
            });
        if !scopes {
            return;
        }
        let mut bypasses: Vec<(usize, usize)> = Vec::new();
        for (at, token) in self.source.tokens.iter().enumerate() {
            if !token.is_name("if") {
                continue;
            }
            let Some(condition) = self.condition_of(at) else { continue };
            let caller_chosen = self.source.chains_in(&condition).into_iter().any(|chain| {
                let path = &chain.path;
                path.len() >= 3
                    && path[0] == root
                    && path[1] == "req"
                    && match path[2].as_str() {
                        "headers" => true,
                        "query" | "body" => path.get(3).is_none_or(|key| key != "find"),
                        "params" => path.get(3).is_none_or(|key| key != "collection"),
                        _ => false,
                    }
            });
            if caller_chosen && self.branch_returns_early(condition.end) {
                bypasses.push((at, condition.end));
            }
        }
        for (start, end) in bypasses {
            let issue = self.found(
                "CODE_HOOK_CALLER_BYPASS",
                "HIGH",
                start,
                end,
                "A value the caller sends turns the row scoping off".to_owned(),
                "The hook returns before it scopes the rows when the request holds a header, a query parameter or a field of the body : the caller sends it, from Postman or a browser, and reads the rows of everybody.".to_owned(),
                "Decide who sees every row from what the caller can not choose : the groups of the person in its token (g.req.auth), never a header or a parameter of the request.".to_owned(),
            );
            issue.attack = Some("# the value which turns the scoping off :\ncurl \"$BASE/api/schema/$ADMIN/<instance>/<database>/<table>\" -H \"x-am-authorization: $APP_TOKEN\" -H \"x-am-user-authorization: $PERSON_TOKEN\" -H \"<the header the hook reads>: <its value>\"".to_owned());
        }
    }

    /// The tokens of the condition of the `if` at `at`.
    fn condition_of(&self, at: usize) -> Option<Range<usize>> {
        let tokens = &self.source.tokens;
        if tokens.get(at + 1).is_some_and(|open| open.is("(")) && !false {
            return Some(at + 2..self.source.closing(at + 1));
        }
        let depth = tokens[at].depth;
        let end = (at + 1..tokens.len())
            .find(|index| tokens[*index].depth == depth && (tokens[*index].is("{") || tokens[*index].is(":")))?;
        Some(at + 1..end)
    }

    /// Whether the branch after a condition (which ends before `after`) returns at once, with nothing : `return;`,
    /// `return null`, `return nil, nil`, `return Ok(Value::Null)`.
    fn branch_returns_early(&self, after: usize) -> bool {
        let tokens = &self.source.tokens;
        let mut at = after;
        // `)` of the condition, `{`, `:`, a line break.
        while tokens
            .get(at)
            .is_some_and(|token| token.is(")") || token.is("{") || token.is(":") || token.kind == Kind::Newline)
        {
            at += 1;
        }
        let Some(first) = tokens.get(at) else { return false };
        if !first.is_name("return") {
            return false;
        }
        let end = self.source.statement_end(at);
        tokens[at + 1..end.max(at + 1)].iter().all(|token| {
            token.is(";")
                || token.is(",")
                || token.is("(")
                || token.is(")")
                || token.is("::")
                || ["null", "None", "nil", "Ok", "Value", "Null", "undefined"].contains(&token.text.as_str())
        })
    }
}

/// Whether the code of a string reads what the caller sent.
fn hole_reads_input(source: &Source<'_>, hole: &[Token], tainted: &[String]) -> bool {
    let inner = Source {
        family: source.family,
        code: source.code,
        tokens: hole.to_vec(),
        error: None,
        lines: source.lines.clone(),
        root: source.root.clone(),
        aliases: source.aliases.clone(),
        functions: HashMap::new(),
    };
    let all = 0..inner.tokens.len();
    REQUEST_INPUTS.iter().any(|input| inner.mentions(&all, &[source.root.as_str(), "req", input]))
        || inner.names_any(&all, tainted)
}

/// Whether a text reads as SQL : a statement with its keywords.
fn looks_like_sql(text: &str) -> bool {
    let lower = text.to_lowercase();
    let has = |word: &str| lower.contains(word);
    (has("select ") && has(" from "))
        || has("insert into")
        || (has("update ") && has(" set "))
        || has("delete from")
        || has(" where ")
}

/// Whether a call writes to the logs.
fn is_log(call: &Call) -> bool {
    let last = call.path.last().map(String::as_str);
    let method = call.method.as_str();
    match last {
        Some("console" | "logger" | "logging" | "log" | "out" | "err" | "debug" | "trace" | "systemout") => true,
        Some("fmt") => method.starts_with("print") || method.starts_with("fprint"),
        None => [
            "print",
            "println",
            "printf",
            "errorlog",
            "vardump",
            "printr",
            "varexport",
            "dbg",
            "eprintln",
            "eprint",
            "dump",
            "debug",
            "info",
            "warn",
            "error",
        ]
        .contains(&method),
        _ => false,
    }
}

/// Whether a call runs a command of the machine.
fn is_command(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    let on = |end: &[&str]| call.on(end);
    match family {
        Family::JavaScript => {
            ["exec", "execsync", "spawn", "spawnsync", "execfile", "execfilesync"].contains(&method)
                && (call.path.is_empty() || on(&["childprocess"]) || on(&["cp"]) || on(&["child"]))
        }
    }
}

/// Whether a call runs code made from a text.
fn is_eval(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    match family {
        Family::JavaScript => {
            (call.path.is_empty() && (method == "eval" || method == "function"))
                || (call.on(&["vm"]) && method.starts_with("runin"))
        }
    }
}

/// Whether a call reaches an address : the first argument (or `url`) is where it goes.
fn is_url_call(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    let on = |end: &[&str]| call.on(end);
    if method == "callexternalapi" {
        return true;
    }
    match family {
        Family::JavaScript => {
            (call.path.is_empty() && ["fetch", "axios", "got", "request"].contains(&method))
                || (on(&["axios"]) && ["get", "post", "put", "delete", "patch", "request", "head"].contains(&method))
                || ((on(&["http"]) || on(&["https"])) && ["get", "request"].contains(&method))
        }
    }
}

/// Whether a call opens, writes or removes a file : the first argument is its path.
fn is_file_call(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    let on = |end: &[&str]| call.on(end);
    match family {
        Family::JavaScript => {
            (on(&["fs"]) || on(&["promises"]) || on(&["fspromises"]))
                && [
                    "readfile",
                    "readfilesync",
                    "writefile",
                    "writefilesync",
                    "createreadstream",
                    "createwritestream",
                    "unlink",
                    "unlinksync",
                    "readdir",
                    "readdirsync",
                    "appendfile",
                    "appendfilesync",
                    "rm",
                    "rmsync",
                    "open",
                    "opensync",
                ]
                .contains(&method)
        }
    }
}

/// Whether a call hashes with MD5 or SHA-1.
fn is_weak_hash(call: &Call, source: &Source<'_>) -> bool {
    let method = call.method.as_str();
    let weak = |text: &str| matches!(text.to_lowercase().replace(['-', '_'], "").as_str(), "md5" | "sha1");
    let first_text = call.args.first().and_then(|arg| source.literal(arg));
    // createHash('md5'), hash('md5', …) of `crypto`.
    if ["createhash", "hash"].contains(&method) && first_text.is_some_and(weak) {
        return true;
    }
    // md5(…) and sha1(…) of the packages of npm of those names.
    call.path.is_empty() && ["md5", "sha1"].contains(&method)
}

/// Whether a call makes a random number which is no cryptography's.
fn is_weak_random(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    let on = |end: &[&str]| call.on(end);
    match family {
        Family::JavaScript => on(&["math"]) && method == "random",
    }
}

/// A literal of the code which holds a secret.
struct Literal {
    /// Its place among the tokens.
    at: usize,
    token: Token,
    /// The name it is given.
    named: Option<String>,
    /// What it is, and how bad it is to have it in the code.
    kind: &'static str,
    severity: &'static str,
}

/// The literals which hold a secret : by their shape, else by the name they are given.
fn literals_of(tokens: &[Token], calls: &[Call]) -> Vec<Literal> {
    let getsecret_args: Vec<Range<usize>> =
        calls.iter().filter(|call| call.method == "getsecret").map(Call::all_args).collect();
    tokens
        .iter()
        .enumerate()
        .filter(|(at, token)| token.is_literal() && !getsecret_args.iter().any(|args| args.contains(at)))
        .filter_map(|(at, token)| {
            let named = name_before(tokens, at);
            let (kind, severity) = match secret_kind(&token.value) {
                Some(found) => found,
                None => match named.as_deref() {
                    Some(name) if names_a_secret(name) && looks_like_a_secret(&token.value) => ("a secret", "HIGH"),
                    _ => return None,
                },
            };
            Some(Literal { at, token: token.clone(), named, kind, severity })
        })
        .collect()
}

/// The name a literal is given : `x = '…'`, `x: '…'`, `'x' => '…'`, `"x" to "…"`, `put("x", "…")`.
fn name_before(tokens: &[Token], at: usize) -> Option<String> {
    let before = at.checked_sub(1).and_then(|index| tokens.get(index))?;
    let name_at = at.checked_sub(2)?;
    let name = tokens.get(name_at)?;
    let joins = before.is("=")
        || before.is(":")
        || before.is(":=")
        || before.is("=>")
        || before.is_name("to")
        || before.is(",");
    if !joins {
        return None;
    }
    // `put("password", "…")` : the key is the first argument of the call.
    if before.is(",") {
        let opener = name_at.checked_sub(1).and_then(|index| tokens.get(index))?;
        return (opener.is("(") && name.is_literal()).then(|| norm(&name.value));
    }
    match name.kind {
        Kind::Ident => Some(norm(&name.text)),
        Kind::Str if name.is_literal() => Some(norm(&name.value)),
        _ => None,
    }
}

/// A secret which is written in code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HardCoded {
    /// Where its literal starts and ends in the code, in bytes, the quotes included.
    pub place: Range<usize>,
    /// What the literal says.
    pub value: String,
    /// The line it is on, from 1.
    pub line: usize,
    /// What it is (`an AWS access key`, `a secret`).
    pub kind: &'static str,
}

/// The secrets which are written in a piece of code, as [`RULES`] `CODE_HARDCODED_SECRET` finds them.
#[must_use]
pub fn hard_coded(code: &str, family: Family) -> Vec<HardCoded> {
    let source = Source::read(code, family);
    let calls = source.calls();
    let lines = super::lexer::Lines::of(code);
    literals_of(&source.tokens, &calls)
        .into_iter()
        .map(|literal| HardCoded {
            place: literal.token.start..literal.token.end,
            line: lines.line(literal.token.start),
            value: literal.token.value,
            kind: literal.kind,
        })
        .collect()
}

/// What kind of secret a text is, by its shape, with how bad it is to have it in the code.
pub(crate) fn secret_kind(text: &str) -> Option<(&'static str, &'static str)> {
    let alnum = |text: &str| text.chars().all(|letter| letter.is_ascii_alphanumeric());
    let token_chars =
        |text: &str| text.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-');
    if text.contains("PRIVATE KEY-----") {
        return Some(("a private key", "CRITICAL"));
    }
    if text.len() == 20
        && ["AKIA", "ASIA", "AGPA", "AIDA", "AROA", "ANPA", "ANVA", "AIPA"]
            .iter()
            .any(|prefix| text.starts_with(prefix))
        && text.chars().all(|letter| letter.is_ascii_uppercase() || letter.is_ascii_digit())
    {
        return Some(("an AWS access key", "CRITICAL"));
    }
    for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
        if let Some(rest) = text.strip_prefix(prefix)
            && rest.len() >= 30
            && alnum(rest)
        {
            return Some(("a GitHub token", "HIGH"));
        }
    }
    if text.strip_prefix("github_pat_").is_some_and(|rest| rest.len() >= 20 && token_chars(rest)) {
        return Some(("a GitHub token", "HIGH"));
    }
    if ["xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-"].iter().any(|prefix| text.starts_with(prefix)) && text.len() >= 15 {
        return Some(("a Slack token", "HIGH"));
    }
    for prefix in ["sk_live_", "rk_live_"] {
        if text.strip_prefix(prefix).is_some_and(|rest| rest.len() >= 16 && alnum(rest)) {
            return Some(("a live key of Stripe", "CRITICAL"));
        }
    }
    if text.strip_prefix("sk_test_").is_some_and(|rest| rest.len() >= 16 && alnum(rest)) {
        return Some(("a test key of Stripe", "MEDIUM"));
    }
    if text.strip_prefix("AIza").is_some_and(|rest| rest.len() == 35 && token_chars(rest)) {
        return Some(("a Google API key", "HIGH"));
    }
    if text.starts_with("SG.") && text.matches('.').count() == 2 && text.len() >= 60 {
        return Some(("a SendGrid key", "HIGH"));
    }
    if text.strip_prefix("sk-ant-").is_some_and(|rest| rest.len() >= 20 && token_chars(rest)) {
        return Some(("an Anthropic API key", "HIGH"));
    }
    if text.strip_prefix("sk-").is_some_and(|rest| rest.len() >= 32 && token_chars(rest)) {
        return Some(("an OpenAI API key", "HIGH"));
    }
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() == 3
        && parts[0].starts_with("eyJ")
        && parts[1].starts_with("eyJ")
        && parts.iter().all(|part| part.len() >= 4 && token_chars(part))
    {
        return Some(("a signed token (JWT)", "HIGH"));
    }
    if let Some(rest) = text.strip_prefix("Bearer ").or_else(|| text.strip_prefix("bearer "))
        && rest.len() >= 16
        && token_chars(&rest.replace('.', ""))
    {
        return Some(("a bearer token", "HIGH"));
    }
    if let Some((scheme, rest)) = text.split_once("://") {
        let schemes = [
            "mongodb",
            "mongodb+srv",
            "postgres",
            "postgresql",
            "mysql",
            "mariadb",
            "redis",
            "rediss",
            "amqp",
            "amqps",
            "mssql",
            "sqlserver",
            "oracle",
            "ftp",
            "sftp",
            "smtp",
            "smtps",
        ];
        if schemes.contains(&scheme.to_lowercase().as_str())
            && let Some((credentials, _)) = rest.split_once('@')
            && let Some((user, password)) = credentials.split_once(':')
            && !user.is_empty()
            && looks_like_a_secret(password)
        {
            return Some(("a connection string with its password", "HIGH"));
        }
    }
    None
}

/// Whether a name holds a secret : `password`, `stripeSecretKey`, `API_TOKEN`, not `passwordColumn`.
pub(crate) fn names_a_secret(name: &str) -> bool {
    let name = norm(name);
    SECRET_WORDS.iter().any(|word| name.contains(word)) && !NOT_A_SECRET.iter().any(|word| name.contains(word))
}

/// Whether a text looks like the value of a secret rather than a word, a placeholder or a path.
pub(crate) fn looks_like_a_secret(text: &str) -> bool {
    let lower = text.to_lowercase();
    let placeholder = [
        "xxx",
        "***",
        "changeme",
        "change_me",
        "change-me",
        "your",
        "example",
        "placeholder",
        "<",
        ">",
        "${",
        "{{",
        "todo",
        "dummy",
        "secret here",
        "enter ",
        "redacted",
    ]
    .iter()
    .any(|word| lower.contains(word));
    let one_letter = text.chars().all(|letter| text.starts_with(letter));
    // `common.apiUserPasswords.app` : the path of a key of a secret ; `STRIPE_KEY` : the name of a variable.
    let path = text.contains('.')
        && text
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_'));
    let variable = text.chars().all(|letter| letter.is_ascii_uppercase() || letter == '_' || letter.is_ascii_digit());
    let words = text.matches(' ').count() >= 2;
    text.chars().count() >= 6 && !placeholder && !one_letter && !path && !variable && !words
}

/// A secret as it can be shown : its first letters, its last two, nothing between.
fn mask(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    if letters.len() <= 8 {
        return "•".repeat(letters.len().min(8));
    }
    let shown = if letters.len() > 16 { 4 } else { 2 };
    format!(
        "{}…{}",
        letters[..shown].iter().collect::<String>(),
        letters[letters.len() - 2..].iter().collect::<String>()
    )
}

/// The name of the key of the secret a value moves to : `STRIPE_SECRET_KEY` → `stripeSecretKey`.
fn secret_key_name(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for letter in name.chars() {
        if letter == '_' || letter == '-' {
            upper = !out.is_empty();
            continue;
        }
        if upper {
            out.extend(letter.to_uppercase());
            upper = false;
        } else {
            out.extend(letter.to_lowercase());
        }
    }
    if out.is_empty() { "secretKey".to_owned() } else { out }
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

#[cfg(test)]
#[path = "scanner_tests.rs"]
mod tests;
