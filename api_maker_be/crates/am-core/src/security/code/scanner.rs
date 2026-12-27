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

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use am_sandbox::Family;

use super::flow;
use super::lexer::{Kind, Token};
use super::library::Names;
use super::reader::{Assignment, Call, Chain, Entry, Source, Tail, norm};
use crate::security::fix_templates;
use follow::{Part, Ran, Seen};

mod caller_check;
#[cfg(test)]
mod caller_check_tests;
mod follow;
mod sent;

pub use caller_check::{CallerCheck, Checked};
pub use follow::Follow;

/// What the code is : what it is called by, and what it can give back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// What the account calls it : `Razorpay Order Status`.
    pub name: &'a str,
    /// Its code.
    pub code: &'a str,
    /// Its language.
    pub family: Family,
    /// What it is.
    pub role: Role,
    /// Whether it answers without any token (a custom API whose `apiAccessType` is `IS_PUBLIC`).
    pub public: bool,
    /// Whether only test cases run it (a class which helps them) : no request reaches it.
    pub tests_only: bool,
    /// Whether a hook which runs before it decides something by who the person is.
    pub checked: bool,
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
    /// The names of what the account has : its tables and their columns, its secrets and their keys, its groups, its
    /// custom APIs. A text which is one of them names something, and is no secret.
    pub names: HashSet<String>,
    /// Whether persons sign in to the account : it has an auth provider.
    pub has_persons: bool,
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
    /// Where the mistake itself is, when it is in a utility class the code calls.
    pub there: Option<There>,
    /// The secret the code holds : never told, compared with the others.
    pub secret: Option<SecretAt>,
}

/// A secret written in a piece of code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecretAt {
    /// Its value.
    pub value: String,
    /// Where its literal starts, in bytes of the code.
    pub start: usize,
    /// Where it ends.
    pub end: usize,
    /// The key of the secret of the account it moves to : `common.stripeSecretKey`.
    pub key: String,
}

/// A place in a utility class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct There {
    /// The class, by its place in the [`Library`](super::library::Library).
    pub class: usize,
    /// The line (from 1).
    pub line: usize,
    /// The column (from 1).
    pub column: usize,
}

/// What a scan of a piece of code gives.
#[derive(Debug, Clone, Default)]
pub struct Scanned {
    /// What the rules found.
    pub issues: Vec<Issue>,
    /// The methods of utility classes which get what the caller sent and could not be read (`Wallets.give`).
    pub not_followed: Vec<String>,
    /// Whether the code decides something by who the person is.
    pub checks_person: bool,
    /// The utility classes the code speaks of, by their places in the library.
    pub speaks_of: Vec<usize>,
    /// How a custom API which asks for no token checks who calls it.
    pub caller_check: CallerCheck,
}

/// What of a call of the database the caller writes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Written {
    /// All of it.
    Query,
    /// Its filter.
    Filter,
    /// Stages of its pipeline.
    Stages,
}

/// The kinds of findings of the code, for the report and the page.
pub const RULES: [&str; 21] = [
    "CODE_HARDCODED_SECRET",
    "CODE_SECRET_RETURNED",
    "CODE_TOKEN_ECHOED",
    "CODE_SENSITIVE_LOGGED",
    "CODE_USERS_TABLE_UNSELECTED",
    "CODE_CALLER_CONTROLS_FILTER",
    "CODE_OWNED_ROWS_UNSCOPED",
    "CODE_ID_FROM_REQUEST",
    "CODE_OWNER_FROM_REQUEST",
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
const REQUEST_INPUTS: [&str; 6] = ["body", "query", "params", "headers", "files", "rawbody"];
/// What stands for a value which is made of what the caller sent : `g.req.*made`.
const MADE: &str = "*made";
/// What stands for a value which depends on what the caller sent, and holds no text of it : a number, one of the values
/// the code has.
const CHOSEN: &str = "*chosen";
/// The endings of `g.sys.db` : its APIs without schema, and the ones which give their whole answer.
const PARTS_OF_DB: [&str; 2] = ["gen", "full"];
/// Names which say whose a row is, as [`norm`] has them. The owner columns of the account come on top.
const OWNER_NAMES: [&str; 15] = [
    "userid",
    "ownerid",
    "owner",
    "customerid",
    "accountid",
    "memberid",
    "clientid",
    "authorid",
    "employeeid",
    "sellerid",
    "buyerid",
    "tenantid",
    "createdbyid",
    "personid",
    "uid",
];
/// The words which ask something : what follows decides which way the code goes on.
const ASKS: [&str; 9] = ["if", "elif", "elseif", "unless", "guard", "when", "switch", "match", "while"];
/// The functions which stop the code when what they are given does not hold.
const DEMANDS: [&str; 6] = ["require", "check", "assert", "ensure", "abortunless", "assertthat"];
/// The operators which compare two values.
const COMPARES: [&str; 8] = ["===", "!==", "==", "!=", "<", ">", "<=", ">="];
/// The methods which compare a value, or look for it.
const COMPARING: [&str; 17] = [
    "equals",
    "equalsignorecase",
    "includes",
    "contains",
    "containskey",
    "containsany",
    "some",
    "any",
    "every",
    "indexof",
    "has",
    "inarray",
    "in",
    "eq",
    "ne",
    "matches",
    "startswith",
];
/// Words of the names which say what a person may do.
const RIGHTS: [&str; 9] = ["admin", "role", "group", "permission", "staff", "super", "scope", "access", "manager"];
/// What stands for nothing.
const NOTHING: [&str; 7] = ["null", "undefined", "None", "nil", "NULL", "Null", "\"\""];
/// Why an issue weighs less.
const CHECKS_THE_PERSON: &str = "The code decides something by who the person is (g.req.auth) : look whether it refuses everybody else before this call.";
/// Why an issue weighs less.
const READS_THE_PERSON: &str = "The code reads who the person is (g.req.auth), but never compares it with this value.";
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
/// What can stand after the word which says that a name holds a secret : `API_KEY_PROD`, `password2`, `tokenValue`.
const AFTER_A_SECRET_WORD: [&str; 32] = [
    "production",
    "prod",
    "live",
    "development",
    "dev",
    "testing",
    "test",
    "staging",
    "stage",
    "sandbox",
    "local",
    "demo",
    "uat",
    "qa",
    "default",
    "value",
    "string",
    "str",
    "text",
    "plain",
    "raw",
    "hex",
    "base64",
    "b64",
    "encoded",
    "old",
    "new",
    "current",
    "primary",
    "secondary",
    "backup",
    "v",
];
/// Words a setting of a library takes where a name says « token », « key » or « credentials » : how something works, no
/// secret. A password can be any of them.
const SAYS_HOW: [&str; 34] = [
    "access_token",
    "accesstoken",
    "apikey",
    "api_key",
    "authorization",
    "authorization_code",
    "basic",
    "bearer",
    "boolean",
    "client_credentials",
    "client_secret_basic",
    "client_secret_post",
    "cookie",
    "digest",
    "disabled",
    "enabled",
    "header",
    "id_token",
    "include",
    "internal",
    "number",
    "object",
    "objectid",
    "optional",
    "private",
    "public",
    "refresh_token",
    "required",
    "same-origin",
    "session",
    "string",
    "undefined",
    "varchar",
    "x-api-key",
];
/// The functions of `child_process` which run a program of the machine.
const RUNS_A_PROGRAM: [&str; 7] = ["exec", "execsync", "spawn", "spawnsync", "execfile", "execfilesync", "fork"];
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

/// The issues of a piece of code, read alone. The code of an account is read with its utility classes ([`Follow::scan`]).
#[must_use]
pub fn scan(unit: &Unit<'_>, context: &Context) -> Vec<Issue> {
    scan_all(unit, context, None, None).issues
}

impl Follow<'_> {
    /// The issues of a piece of code of the account, the ones in the utility classes it calls too.
    #[must_use]
    pub fn scan(&self, unit: &Unit<'_>) -> Scanned {
        scan_all(unit, self.context(), Some(self), None)
    }

    /// The issues of the code of a utility class itself.
    #[must_use]
    pub fn scan_class(&self, class: usize, tests_only: bool) -> Scanned {
        let of = &self.library().classes[class];
        let unit = Unit {
            name: of.name,
            code: of.source.code,
            family: of.source.family,
            role: Role::Internal,
            public: false,
            tests_only,
            checked: false,
        };
        scan_all(&unit, self.context(), Some(self), Some(class))
    }
}

fn scan_all(unit: &Unit<'_>, context: &Context, follow: Option<&Follow<'_>>, class: Option<usize>) -> Scanned {
    let library = follow.map(Follow::library);
    let source = match (library, class) {
        (Some(library), Some(class)) => library.classes[class].source.clone(),
        _ => Source::read(unit.code, unit.family),
    };
    let names = match (library, class) {
        (Some(library), Some(class)) => library.names_of_class(class).clone(),
        (Some(library), None) => library.names_of(&source, None),
        _ => Names::default(),
    };
    let speaks_of = library.map(|library| library.spoken_of(&source)).unwrap_or_default();
    let within = 0..source.tokens.len();
    let constants = source.constants();
    let seen = Seen { source, constants, input_names: Vec::new(), person_names: Vec::new() };
    let part = Part {
        within,
        class,
        place: None,
        names: &names,
        follow,
        levels: 0,
        answers: matches!(unit.role, Role::CustomApi | Role::PostHook),
        made_with: &[],
        is_value: false,
    };
    let read = follow::read(unit, context, seen, &part, |scanning| {
        scanning.secrets();
        scanning.returned();
        scanning.logs();
        scanning.of_the_request();
        scanning.tls();
        scanning.weak_crypto();
        scanning.hooks();
        scanning.told_at_the_calls();
        (std::mem::take(&mut scanning.issues), scanning.not_followed())
    });
    let (mut issues, not_followed) = read.result;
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
    if unit.tests_only {
        for issue in &mut issues {
            issue.severity = "INFO";
            issue.evidence.push(("Runs".to_owned(), "In test cases only : no request reaches this code.".to_owned()));
        }
    }
    let caller_check = read.gives.caller_check;
    Scanned { issues, not_followed, checks_person: read.gives.checks_person, speaks_of, caller_check }
}

/// A part of a code being read : all of a piece of code, or a method of a utility class as the code which calls it.
struct Scanning<'s> {
    unit: &'s Unit<'s>,
    context: &'s Context,
    source: &'s Source<'s>,
    part: &'s Part<'s>,
    seen: &'s Seen<'s>,
    /// The values the part gives to names and to paths.
    assignments: Vec<Assignment>,
    calls: Vec<Call>,
    /// The calls of methods of utility classes, followed.
    ran: Vec<Ran>,
    /// The names which hold something of what the caller sent.
    tainted: Vec<String>,
    /// The names which hold what the caller sent as it is, read from a text : `find = JSON.parse(g.req.query.find)`.
    as_it_is: Vec<String>,
    /// The names which hold the person, or an object with the person in it.
    person: Vec<String>,
    /// The parts of the request the code puts the person into : `g.req.query.find.owner_id`.
    scoped: Vec<Vec<String>>,
    /// Whether the code reads who the person is, and whether it decides something by it.
    reads_person: bool,
    checks_person: bool,
    programs: Programs,
    /// Where the code holds secrets, and what a report shows in their place.
    hidden: OnceCell<Vec<(Range<usize>, String)>>,
    /// The names given a text which never changes (`USERS = 'erp_users'`), with that text.
    constants: &'s HashMap<String, String>,
    issues: Vec<Issue>,
}

impl Issue {
    /// Takes one step off its severity, and says why.
    fn weighs_less(&mut self, why: &str) {
        self.severity = match self.severity {
            "CRITICAL" => "HIGH",
            "HIGH" => "MEDIUM",
            "MEDIUM" => "LOW",
            other => other,
        };
        self.evidence.push(("Weighs less".to_owned(), why.to_owned()));
    }
}

impl<'s> Scanning<'s> {
    fn of(unit: &'s Unit<'s>, context: &'s Context, seen: &'s Seen<'s>, part: &'s Part<'s>) -> Self {
        let source = &seen.source;
        let mut scanning = Self {
            unit,
            context,
            source,
            part,
            seen,
            assignments: {
                let mut assignments = source.assignments_in(&part.within);
                assignments.extend(source.handed_on_in(&part.within));
                assignments
            },
            calls: source.calls_in(&part.within),
            ran: Vec::new(),
            tainted: Vec::new(),
            as_it_is: Vec::new(),
            person: Vec::new(),
            scoped: Vec::new(),
            reads_person: false,
            checks_person: false,
            programs: Programs::of(source),
            hidden: OnceCell::new(),
            constants: &seen.constants,
            issues: Vec::new(),
        };
        scanning.know_the_names();
        scanning
    }

    /// Works out what the names of the code hold. Again once the calls of utility classes are followed : what they give
    /// counts.
    fn know_the_names(&mut self) {
        self.tainted = self.tainted_names();
        self.as_it_is = self.names_as_it_is();
        (self.person, self.scoped) = self.person_names();
    }

    /// Gets the code ready for its rules, once its calls are followed.
    fn prepare(&mut self) {
        if !self.ran.is_empty() {
            self.know_the_names();
        }
        self.checks_person = self.unit.checked || self.decides_by_the_person();
        self.reads_person = self.checks_person
            || !self.person.is_empty()
            || self.ran.iter().any(|ran| ran.followed.gives.reads_person)
            || self.source.mentions(&self.part.within, &[self.root(), "req", "auth"]);
    }

    /// The rules which ask what becomes of the request : in a code, and in the methods of utility classes it calls.
    fn of_the_request(&mut self) {
        self.users_tables();
        self.caller_filters();
        self.owned_rows();
        self.mass_assignment();
        self.injection();
        self.commands_and_eval();
        self.outside_reach();
        self.owner_from_request();
    }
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
        let is_input = |path: &[String]| {
            path.len() >= 3
                && path[0] == root
                && path[1] == "req"
                && ([MADE, CHOSEN].contains(&path[2].as_str()) || REQUEST_INPUTS.contains(&path[2].as_str()))
        };
        self.source.chains_in(range).iter().any(|chain| is_input(&chain.path))
            || self.source.chains_in_strings(range).iter().any(|path| is_input(path))
            || self.source.names_any(range, names)
            || self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && ran.gives_input())
    }

    /// Whether a range reads what the caller sent.
    fn tainted(&self, range: &Range<usize>) -> bool {
        self.reads_input(range, &self.tainted)
    }

    /// The names which hold what the caller sent, through assignments, loops and the parameters of functions.
    fn tainted_names(&self) -> Vec<String> {
        let mut names = self.seen.input_names.clone();
        for _ in 0..3 {
            let before = names.len();
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if given.iter().any(|name| !names.contains(name)) && self.reads_input(&assignment.value, &names) {
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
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
            if names.len() == before {
                break;
            }
        }
        names
    }

    /// The names which hold what the caller sent as it is, after it was read from a text or copied.
    fn names_as_it_is(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..2 {
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if let [name] = given.as_slice()
                    && !names.contains(name)
                    && self.is_as_it_is(&assignment.value, &names)
                {
                    names.push(name.clone());
                }
            }
        }
        names
    }

    /// The texts a range names : its literals, and the constants it names, the ones of the utility classes too.
    fn texts_in(&self, range: &Range<usize>) -> Vec<String> {
        let library = self.part.follow.map(Follow::library);
        let mut texts = Vec::new();
        for at in range.clone() {
            let token = &self.source.tokens[at];
            if token.is_literal() {
                texts.push(token.value.clone());
                continue;
            }
            if token.kind != Kind::Ident {
                continue;
            }
            // `Tables.WALLETS`, or `WALLETS` alone.
            let holder = at
                .checked_sub(2)
                .filter(|_| super::reader::is_link(&self.source.tokens[at - 1]))
                .map(|before| self.source.tokens[before].text.as_str());
            let of_class = library.and_then(|library| library.constant(self.part.names, holder, &token.text));
            if let Some(text) = of_class.or_else(|| self.constants.get(&norm(&token.text)).map(String::as_str)) {
                texts.push(text.to_owned());
            }
        }
        texts
    }

    /// The text of the line of the code a token starts on, cut to a length a page can show : as it is written, and as it
    /// is shown, every secret in it masked. A value which is written with escapes (`'it\'s'`) is masked where it stands.
    fn line_texts(&self, at: usize) -> (String, String) {
        let token = &self.source.tokens[at.min(self.source.tokens.len().saturating_sub(1))];
        let line = self.source.lines.line(token.start);
        let start = self.source.lines.start_of(line).unwrap_or(0);
        let end = self.source.code[start..].find('\n').map_or(self.source.code.len(), |end| start + end);
        let cut = |text: &str| {
            let text = text.trim();
            if text.chars().count() > 200 {
                format!("{}…", text.chars().take(200).collect::<String>())
            } else {
                text.to_owned()
            }
        };
        let written = &self.source.code[start..end];
        let mut shown = String::with_capacity(written.len());
        let mut at = start;
        for (secret, masked) in self.hidden.get_or_init(|| self.secrets_in_the_code()) {
            if secret.end <= at || secret.start >= end {
                continue;
            }
            shown.push_str(&self.source.code[at..secret.start.max(at)]);
            shown.push_str(masked);
            at = secret.end.min(end);
        }
        shown.push_str(&self.source.code[at..end]);
        (cut(written), cut(&shown))
    }

    /// Where the code holds secrets, in the order of the code, each with what is shown in its place.
    fn secrets_in_the_code(&self) -> Vec<(Range<usize>, String)> {
        let mut places: Vec<usize> = Vec::new();
        for Literal { at, named, kind, .. } in self.literals() {
            if kind == PRIVATE_KEY {
                places.extend(self.key_data(at));
            } else if self.is_a_secret(at, named.as_deref(), kind) {
                places.push(at);
            }
        }
        places.sort_unstable();
        places.dedup();
        places
            .into_iter()
            .map(|at| {
                let token = &self.source.tokens[at];
                let text = &self.source.code[token.start..token.end];
                let is_quote = |letter: char| matches!(letter, '"' | '\'' | '`');
                // From its first quote to its last one.
                let open = text.find(is_quote).map_or(0, |at| at + 1);
                let close = text.rfind(is_quote).filter(|close| *close >= open).unwrap_or(text.len());
                (token.start + open..token.start + close, mask(&token.value))
            })
            .collect()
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
        let (written, snippet) = self.line_texts(at);
        let normalized: String = written.split_whitespace().collect();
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
            there: None,
            secret: None,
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

    /// The calls of the APIs of the tables, by the name of the API : the one with schema for `getAllGen` too.
    fn calls_of_db(&self) -> impl Iterator<Item = (&Call, &str)> {
        self.calls.iter().filter_map(|call| {
            let last = call.path.iter().rev().find(|part| !PARTS_OF_DB.contains(&part.as_str()))?;
            (last == "db").then(|| (call, call.method.strip_suffix("gen").unwrap_or(&call.method)))
        })
    }

    // ------------------------------------------------------------------------------------------------ secrets

    /// Secrets written in the code : keys of a cloud, tokens, private keys, connection strings with their password,
    /// and texts given to names which hold secrets.
    fn secrets(&mut self) {
        for Literal { at, token, named, kind, severity } in self.literals() {
            if !self.is_a_secret(at, named.as_deref(), kind) {
                continue;
            }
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
            issue.evidence.push(("Value".to_owned(), masked));
            issue.evidence.push(("Kind".to_owned(), kind.to_owned()));
            // A key of several lines is moved by hand.
            if kind != PRIVATE_KEY {
                issue.secret =
                    Some(SecretAt { value: token.value.clone(), start: token.start, end: token.end, key: path });
            }
            issue.suggested = Some(format!("// {language} : the value from the secret, never from the code\n{lookup}"));
        }
    }

    /// The literals which can hold a secret.
    fn literals(&self) -> Vec<Literal> {
        literals_of(&self.source.tokens, &self.calls)
    }

    /// Whether the literal at `at`, which can hold a secret, holds one. What hides secrets from others ([`hard_coded`])
    /// takes every one which can ; a report which calls the name of a table a secret is not read a second time.
    fn is_a_secret(&self, at: usize, named: Option<&str>, kind: &str) -> bool {
        let token = &self.source.tokens[at];
        if kind == PRIVATE_KEY {
            // A regular expression which takes private keys out of a text holds none, nor does a header alone.
            return !self.key_data(at).is_empty();
        }
        let Some(name) = named.filter(|_| kind == A_SECRET) else { return true };
        let text = token.value.as_str();
        if self.is_regex(token) || self.context.names.contains(text) || self.is_name_of_a_secret(name, text) {
            return false;
        }
        if ends_as_a_password(name) {
            return true;
        }
        if ends_as_a_secret(name) {
            return !SAYS_HOW.contains(&text.to_lowercase().as_str());
        }
        looks_random(text)
    }

    /// Whether a token is a regular expression of TypeScript.
    fn is_regex(&self, token: &Token) -> bool {
        token.text.starts_with('/')
    }

    /// Whether a text which is given to a name is the name of a secret of the account : what `getSecret` is asked with.
    fn is_name_of_a_secret(&self, name: &str, text: &str) -> bool {
        let name = norm(name);
        self.constants.get(&name).is_some_and(|constant| constant == text)
            && self.calls.iter().any(|call| {
                call.method == "getsecret" && self.source.names_any(&call.all_args(), std::slice::from_ref(&name))
            })
    }

    /// The texts which hold the key whose header is at `at` : the one with the header, or the ones which are put together
    /// with it, a line in each. None for a header alone, and in a regular expression.
    fn key_data(&self, at: usize) -> Vec<usize> {
        let tokens = &self.source.tokens;
        if self.is_regex(&tokens[at]) {
            return Vec::new();
        }
        let own = tokens[at].value.split_once(KEY_HEADER).map_or("", |(_, after)| after);
        if longest_run_of_base64(own) >= LEAST_KEY_DATA {
            return vec![at];
        }
        let lines: Vec<usize> = (at + 1..tokens.len())
            .take_while(|at| {
                let token = &tokens[*at];
                token.kind != Kind::Ident && token.kind != Kind::Num && !["=", ":", ";"].iter().any(|end| token.is(end))
            })
            .filter(|at| tokens[*at].kind == Kind::Str)
            .collect();
        let has_key = lines.iter().take(2).any(|at| longest_run_of_base64(&tokens[*at].value) >= LEAST_KEY_DATA);
        if !has_key {
            return Vec::new();
        }
        lines.into_iter().filter(|at| longest_run_of_base64(&tokens[*at].value) > 0).collect()
    }

    // ------------------------------------------------------------------------------------------------ what is returned

    /// What the code gives back to its caller : a secret, the tokens of the request, the details of an error.
    fn returned(&mut self) {
        if !matches!(self.unit.role, Role::CustomApi | Role::PostHook) {
            return;
        }
        let secret_names = self.secret_names();
        let root = self.root().to_owned();
        for range in self.returned_values() {
            if self.holds_a_secret(&range, &secret_names) {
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

    /// The names which hold a secret of the account, or a part of it : `key = await g.sys.system.getSecret(…)`, `token =
    /// key.token`. A client which was built with it holds none.
    fn secret_names(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            let before = names.len();
            for assignment in &self.assignments {
                // `const { bucket, secretAccessKey } = await g.sys.system.getSecret('s3')`
                let keys = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
                let is_of_a_setting =
                    |name: &String| keys.iter().any(|(key, local)| norm(local) == *name && is_a_setting(key));
                let mut given = self.source.names_given(assignment);
                given.retain(|name| !is_of_a_setting(name));
                if given.iter().any(|name| !names.contains(name)) && self.holds_a_secret(&assignment.value, &names) {
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
            if names.len() == before {
                break;
            }
        }
        names
    }

    /// Whether a value holds a secret of the account : one the code asks for, or one a method of a utility class gives.
    fn holds_a_secret(&self, range: &Range<usize>, names: &[String]) -> bool {
        let is_origin = |chain: &Chain| {
            let of_a_setting = match &chain.tail {
                Tail::Call { args, .. } => args
                    .first()
                    .and_then(|path| self.source.literal(path))
                    .is_some_and(|path| is_a_setting(last_key(path))),
                _ => false,
            };
            (gives_a_secret(chain) && !of_a_setting)
                || self.ran.iter().any(|ran| ran.tokens.start == chain.tokens.start && ran.followed.gives.secret)
        };
        flow::holds(self.source, range, names, &is_origin, &is_a_setting)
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
        for (call, _) in self.calls_of_db().filter(|(_, method)| READS.contains(method)) {
            // In a method of a utility class : only when the rows are the answer of the API which calls it. The class
            // itself is told once, by its own scan.
            if self.part.place.is_some() && !(self.part.answers && self.is_given_back(call.tokens.start)) {
                continue;
            }
            let Some(users) = self.names_table(call, &self.context.users_tables, |users| &users.table) else {
                continue;
            };
            let range = self.call_with_builders(call);
            let select = self.selected(&range);
            let leaks = match &select {
                None => true,
                Some(listed) => listed.split([',', ' ']).any(|column| column.trim() == users.password_column),
            };
            if leaks && !self.takes_out(&users.password_column) {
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

    /// Whether the code takes a column out of the rows it read : `delete user.password`, `unset($user['password'])`,
    /// `user.pop('password')`, `const { password, ...safe } = user`, `user.password = undefined`.
    fn takes_out(&self, column: &str) -> bool {
        const TAKES_OUT: [&str; 5] = ["unset", "pop", "remove", "delete", "omit"];
        let column = norm(column);
        let names_it = |range: &Range<usize>| {
            range.clone().any(|at| {
                let token = &self.source.tokens[at];
                (token.kind == Kind::Ident && norm(&token.text) == column)
                    || (token.is_literal() && norm(&token.value) == column)
            })
        };
        let tokens = &self.source.tokens;
        // The pattern of a declaration or of a parameter, with the rest under a name of its own :
        // `const { password, ...safe } = user`, `users.map(({ password, ...user }) => user)`.
        let leaves_it_out_of_the_rest = |rest: usize| {
            let Some(open) = (0..rest).rev().find(|at| tokens[*at].depth < tokens[rest].depth) else { return false };
            let after = self.source.significant(self.source.closing(open) + 1);
            let is_a_pattern = self.source.at(after).is_some_and(|token| {
                token.is("=")
                    || (token.is(")") && self.source.at(after + 1).is_some_and(|next| next.is("=>") || next.is(":")))
            });
            is_a_pattern && tokens[open].is("{") && names_it(&(open + 1..rest))
        };
        let is_nothing = |value: &Range<usize>| {
            let value = self.source.skip_casts(value);
            value.len() == 1 && ["undefined", "null"].iter().any(|word| tokens[value.start].is_name(word))
        };
        self.calls.iter().any(|call| TAKES_OUT.contains(&call.method.as_str()) && names_it(&call.all_args()))
            || self.part.within.clone().any(|at| {
                (tokens[at].is_name("delete") && names_it(&(at + 1..self.source.statement_end(at))))
                    || (tokens[at].is("...") && leaves_it_out_of_the_rest(at))
            })
            || self.assignments.iter().any(|assignment| {
                let path = assignment.chain.as_ref().map(|chain| chain.path.as_slice()).unwrap_or_default();
                path.len() > 1 && path.last() == Some(&column) && is_nothing(&assignment.value)
            })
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

    /// The filter of a call of `g.sys.db` written by the caller : `find: g.req.body.find`, `g.sys.db.query(g.req.body)`,
    /// and the pipeline of an aggregate, or a stage of it.
    fn caller_filters(&mut self) {
        let root = self.root().to_owned();
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db() {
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
            // Stages of the caller read any table : the person the code puts into a stage of its own does not hold them.
            if method == "aggregate" && (whole || self.caller_writes_stages(&range)) {
                found.push((call.clone(), Written::Stages));
                continue;
            }
            // `find: g.req.body.find`, `queryParams: g.req.query` : the filter (or all of the query) as the caller wrote it.
            let filter = ["find", "queryparams"]
                .iter()
                .filter_map(|key| self.value_of_key(&range, key))
                .chain(self.matched_in(&range))
                .any(|value| self.is_request_value(&value));
            // What the code put the person into is no filter of the caller alone : `g.req.query.find.owner_id = me`.
            if (whole || filter) && !self.is_about_the_person(&range) {
                found.push((call.clone(), if whole { Written::Query } else { Written::Filter }));
            }
        }
        for (call, written) in found {
            if written == Written::Stages {
                self.caller_writes_a_pipeline(&call);
                continue;
            }
            let whole = written == Written::Query;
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

    /// The pipeline of an aggregate of `g.sys.db` comes from the caller.
    fn caller_writes_a_pipeline(&mut self, call: &Call) {
        let severity = self.worse_when_public("CRITICAL");
        let issue = self.found(
            "CODE_CALLER_CONTROLS_FILTER",
            severity,
            call.tokens.start,
            call.tokens.end,
            "The caller writes the pipeline of the database".to_owned(),
            "Stages of this aggregate come from the request as they are, and code reaches every table and every row : with $lookup, $unionWith and $graphLookup the caller reads any table of the database, and with $merge and $out it changes and replaces them.".to_owned(),
            "Write every stage in the code. Take only the values a caller may choose from the request (a status, a range of dates), check that each is a text, a number or a date, and put it where the pipeline compares with it.".to_owned(),
        );
        issue.attack = Some("# the rows of a table the code never names :\ncurl -X POST \"$BASE/api/custom-api/$ADMIN/<path>\" -H \"x-am-authorization: $APP_TOKEN\" -H \"content-type: application/json\" -d '{\"pipeline\": [{\"$limit\": 1}, {\"$unionWith\": \"users\"}]}'".to_owned());
    }

    /// Whether the caller writes stages of the pipeline of a call : all of them (`aggregateQuery: g.req.body.stages`), or some
    /// (`[{ $match: … }, ...g.req.body.stages]`).
    fn caller_writes_stages(&self, range: &Range<usize>) -> bool {
        let tokens = &self.source.tokens;
        let Some(value) = self.value_of_key(range, "aggregatequery") else { return false };
        if self.is_request_value(&value) {
            return true;
        }
        value.into_iter().find(|at| tokens[*at].is("[")).is_some_and(|open| {
            self.source.arguments(open).into_iter().any(|stage| {
                let is_spread = tokens[stage.start].is("...");
                self.is_request_value(&(stage.start + usize::from(is_spread)..stage.end))
            })
        })
    }

    /// What the stages `$match` of a pipeline compare with : `$match: …`, `'$match': …`.
    fn matched_in(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let tokens = &self.source.tokens;
        let is_match = |token: &Token| {
            (token.kind == Kind::Ident && token.text == "$match") || (token.is_literal() && token.value == "$match")
        };
        range
            .clone()
            .filter(|at| is_match(&tokens[*at]) && self.source.at(at + 1).is_some_and(|next| next.is(":")))
            .map(|at| self.source.value_after(at + 1))
            .collect()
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
            // `{ find, select }` : the value has the name of its key.
            let is_short = token.kind == Kind::Ident
                && (next.is(",") || next.is("}") || next.kind == Kind::Newline)
                && self.is_in_braces(at);
            if is_short {
                return Some(at..at + 1);
            }
        }
        None
    }

    /// Whether the name at `at` stands alone between the commas of an object.
    fn is_in_braces(&self, at: usize) -> bool {
        let tokens = &self.source.tokens;
        let before = self.source.significant_before(at).map(|before| &tokens[before]);
        let after = self.source.at(self.source.significant(at + 1));
        let depth = tokens[at].depth;
        let opener = (0..at).rev().find(|index| tokens[*index].depth < depth).map(|index| &tokens[index]);
        before.is_some_and(|before| before.is("{") || before.is(","))
            && after.is_some_and(|after| after.is("}") || after.is(","))
            && opener.is_some_and(|opener| opener.is("{"))
    }

    /// Whether a value is a part of the request as it is, or the text of one read as JSON (`JSON.parse(g.req.query.find)`).
    fn is_request_value(&self, value: &Range<usize>) -> bool {
        self.is_as_it_is(value, &self.as_it_is)
    }

    /// Whether a value is what the caller sent as it is, by the names which hold that.
    fn is_as_it_is(&self, value: &Range<usize>, names: &[String]) -> bool {
        let root = self.root();
        let value = self.source.skip_casts(value);
        // `{ ...g.req.body.find }` : a copy.
        if let Some([Entry { key: None, value }]) = self.source.entries(&value).as_deref() {
            return self.is_as_it_is(value, names);
        }
        // What a method of a utility class gives : `find: Filters.of(g)`.
        let is_given = |ran: &Ran| ran.tokens.start == value.start && ran.tokens.end >= value.end;
        if self.ran.iter().any(|ran| is_given(ran) && ran.gives_a_part_of_the_request()) {
            return true;
        }
        let Some(chain) = self.source.chain_at(value.start) else { return false };
        let of_request = |path: &[String]| {
            path.len() >= 3 && path[0] == root && path[1] == "req" && REQUEST_INPUTS.contains(&path[2].as_str())
        };
        match &chain.tail {
            // A name alone, whole : one row out of it, or a text of it, is something else.
            Tail::Path => of_request(&chain.path) || (chain.path.len() == 1 && names.contains(&chain.path[0])),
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
        let reads_person = self.reads_person;
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db() {
            if !(READS.contains(&method) || WRITES.contains(&method)) {
                continue;
            }
            let range = self.call_with_builders(call);
            let person_filter = self.is_about_the_person(&range);
            if let Some(owned) = self.names_table(call, &self.context.owned_tables, |owned| &owned.table)
                && !person_filter
            {
                found.push((call.clone(), WRITES.contains(&method), Some(owned.clone())));
                continue;
            }
            // An id the caller sends, and nothing in the code knows who the caller is.
            let id_from_request = BY_ID.contains(&method)
                && self
                    .value_of_key(&range, "id")
                    .map_or_else(|| self.tainted(&call.all_args()), |id| self.tainted(&id));
            if id_from_request && !reads_person {
                found.push((call.clone(), WRITES.contains(&method), None));
            }
        }
        for (call, writes, owned) in found {
            match owned {
                Some(owned) => {
                    let severity = self.worse_when_public("HIGH");
                    let checks_person = self.checks_person;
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
                    if checks_person {
                        issue.weighs_less(CHECKS_THE_PERSON);
                    }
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

    /// The names which hold the person, or an object with the person in it (`me = g.req.auth.authAMDB._id`, `find = {
    /// user_id: me }`, `find.user_id = me`), and the parts of the request the code puts the person into.
    fn person_names(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let root = self.root();
        let mut names = self.seen.person_names.clone();
        let mut scoped: Vec<Vec<String>> = Vec::new();
        for _ in 0..3 {
            let before = names.len();
            for assignment in &self.assignments {
                if !self.is_about(&assignment.value, &names, &scoped) {
                    continue;
                }
                let mut given = self.source.names_given(assignment);
                if let Some(chain) = assignment.chain.as_ref().filter(|chain| given.is_empty() && chain.path.len() > 1)
                {
                    if chain.path[0] == root {
                        scoped.push(chain.path.clone());
                    }
                    // `find.user_id = me` : the object holds the person now.
                    given.extend(chain.written.first().map(|name| norm(name)).filter(|name| name != root));
                }
                names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
            }
            if names.len() == before {
                break;
            }
        }
        (names, scoped)
    }

    /// Whether a range holds the person : a part of `g.req.auth`, a name or an object which holds one, what a method of
    /// a utility class gives.
    fn is_about_the_person(&self, range: &Range<usize>) -> bool {
        self.is_about(range, &self.person, &self.scoped)
    }

    fn is_about(&self, range: &Range<usize>, names: &[String], scoped: &[Vec<String>]) -> bool {
        self.source.mentions(range, &[self.root(), "req", "auth"])
            || self.source.names_any(range, names)
            || self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && ran.gives_person())
            || (!scoped.is_empty()
                && self
                    .source
                    .chains_in(range)
                    .iter()
                    .any(|chain| chain.path.len() > 2 && scoped.iter().any(|path| path.starts_with(&chain.path))))
    }

    /// Whether the code decides something by who the person is : a condition which compares a value of `g.req.auth`, or
    /// asks for its role. Only whether there is a person (`if (!me)`) decides nothing about whose rows are reached.
    fn decides_by_the_person(&self) -> bool {
        self.ran.iter().any(|ran| ran.followed.gives.checks_person)
            || self.part.within.clone().any(|at| {
                ASKS.iter().any(|word| self.source.tokens[at].is_name(word))
                    && self.source.condition_after(at).is_some_and(|condition| self.asks_for_the_person(&condition))
            })
            || self.calls.iter().any(|call| {
                call.path.is_empty()
                    && DEMANDS.contains(&call.method.as_str())
                    && self.asks_for_the_person(&call.all_args())
            })
    }

    /// Whether a condition asks who the person is, and not only whether there is one.
    fn asks_for_the_person(&self, condition: &Range<usize>) -> bool {
        // `if (!AccessUtils.isAdmin(g))`
        let asks_a_class =
            self.ran.iter().any(|ran| condition.contains(&ran.tokens.start) && ran.followed.gives.reads_person);
        if asks_a_class {
            return true;
        }
        if !self.is_about_the_person(condition) {
            return false;
        }
        condition.clone().any(|at| {
            let token = &self.source.tokens[at];
            if token.kind == Kind::Ident {
                let name = norm(&token.text);
                return COMPARING.contains(&name.as_str()) || RIGHTS.iter().any(|word| name.contains(word));
            }
            let is_nothing = |at: usize| {
                self.source.at(at).is_some_and(|token| {
                    NOTHING.contains(&token.text.as_str()) || (token.is_literal() && token.value.is_empty())
                })
            };
            token.kind == Kind::Punct
                && COMPARES.contains(&token.text.as_str())
                && !is_nothing(at + 1)
                && !at.checked_sub(1).is_some_and(is_nothing)
        })
    }

    /// Whose the rows are, chosen by the caller : `find: { userId: g.req.body.userId }`, and nothing in the code compares
    /// it with the person of the token.
    fn owner_from_request(&mut self) {
        if self.unit.role != Role::CustomApi || !self.context.has_persons || self.checks_person {
            return;
        }
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db() {
            let writes = WRITES.contains(&method);
            if !(writes || READS.contains(&method)) {
                continue;
            }
            // Another rule tells the same at the same call : one fix.
            let line = self.source.line_of(call.tokens.start);
            let is_told = self.issues.iter().any(|issue| {
                issue.line == line
                    && ["CODE_OWNED_ROWS_UNSCOPED", "CODE_CALLER_CONTROLS_FILTER", "CODE_ID_FROM_REQUEST"]
                        .contains(&issue.rule)
            });
            let range = self.call_with_builders(call);
            if is_told || self.is_about_the_person(&range) {
                continue;
            }
            if let Some(name) = self.owner_of_the_request(&range) {
                found.push((call.tokens.clone(), writes, name));
            }
        }
        for (tokens, writes, name) in found {
            let severity = self.worse_when_public(if writes { "HIGH" } else { "MEDIUM" });
            let reads_person = self.reads_person;
            let issue = self.found(
                "CODE_OWNER_FROM_REQUEST",
                severity,
                tokens.start,
                tokens.end,
                format!("The caller says whose rows the code {}", if writes { "writes" } else { "reads" }),
                format!(
                    "\"{name}\" says whose a row is, and its value comes from the request. Nothing in the code compares it with the person of the token (g.req.auth) : a caller sends the id of somebody else, and {} in their name.",
                    if writes { "writes" } else { "reads" }
                ),
                format!(
                    "Take the person from the token (g.req.auth.<identity>.<id>), never from the request. When some persons may act for others, compare \"{name}\" with the person or with its role first, and refuse everybody else."
                ),
            );
            issue.evidence.push(("Owner".to_owned(), name));
            if reads_person {
                issue.weighs_less(READS_THE_PERSON);
            }
        }
    }

    /// The name of an owner a range takes from the request, as written : `userId` of `userId: g.req.body.id`, of `id:
    /// g.req.body.userId`, of `{ userId }`.
    fn owner_of_the_request(&self, range: &Range<usize>) -> Option<String> {
        let root = self.root();
        let is_owner = |name: &str| {
            let name = norm(name);
            OWNER_NAMES.contains(&name.as_str())
                || self.context.owned_tables.iter().any(|owned| norm(&owned.owner_column) == name)
        };
        // A part of the request with such a name, wherever it goes.
        let of_request = self.source.chains_in(range).into_iter().find_map(|chain| {
            let is_input = chain.path.len() >= 4
                && chain.path[0] == root
                && chain.path[1] == "req"
                && ["body", "query", "params"].contains(&chain.path[2].as_str());
            let last = chain.path.last().filter(|last| is_input && is_owner(last))?;
            Some(chain.written.last().filter(|written| norm(written) == *last).unwrap_or(last).clone())
        });
        of_request.or_else(|| {
            range.clone().find_map(|at| {
                let token = &self.source.tokens[at];
                let name = match token.kind {
                    Kind::Ident => &token.text,
                    Kind::Str if token.is_literal() => &token.value,
                    _ => return None,
                };
                if !is_owner(name) {
                    return None;
                }
                let next = self.source.at(at + 1)?;
                let is_key = [":", "="].iter().any(|sign| next.is(sign));
                let value = if is_key {
                    self.source.value_after(at + 1)
                } else if self.is_in_braces(at) {
                    at..at + 1
                } else {
                    return None;
                };
                self.tainted(&value).then(|| name.clone())
            })
        })
    }

    /// The body of the request written as it is : every column the caller names is written.
    fn mass_assignment(&mut self) {
        if self.unit.role != Role::CustomApi {
            return;
        }
        let root = self.root().to_owned();
        let mut found = Vec::new();
        for (call, _) in self.calls_of_db().filter(|(_, method)| {
            ["savesingleormultiple", "mastersave", "updatebyid", "replacebyid", "updatemany"].contains(method)
        }) {
            let range = self.call_with_builders(call);
            let is_body = |path: &[String]| path.len() == 3 && path[0] == root && path[1] == "req" && path[2] == "body";
            // A method given `{ ...g.req.body, at: … }` : its parameter holds every column of the body.
            let is_copy = |path: &[String]| {
                let of = |at: &[String]| at.split_last().is_some_and(|(last, before)| last == "*" && before == path);
                self.source.given.iter().any(|(at, given)| of(at) && is_body(given))
            };
            let whole_body = |value: &Range<usize>| {
                let value = self.source.skip_casts(value);
                self.source.chain_at(value.start).is_some_and(|chain| {
                    chain.tail == Tail::Path
                        && (is_body(&chain.path) || is_copy(&chain.path))
                        && chain.tokens.end >= value.end
                })
            };
            // `{ ...g.req.body, status: 'new' }` : the other columns are still the ones the caller names.
            let holds_body = |value: &Range<usize>| {
                whole_body(value)
                    || self.source.entries(value).is_some_and(|entries| {
                        entries.iter().any(|entry| entry.key.is_none() && whole_body(&entry.value))
                    })
            };
            let keyed = ["savedata", "updatedata", "data", "body", "rows"]
                .iter()
                .any(|key| self.value_of_key(&range, key).is_some_and(|value| holds_body(&value)))
                // A row of the body is a row the caller writes as well : `saveData: g.req.body.order`.
                || ["savedata", "updatedata"]
                    .iter()
                    .any(|key| self.value_of_key(&range, key).is_some_and(|value| self.is_request_value(&value)));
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
        for at in self.part.within.clone() {
            let token = &tokens[at];
            if token.kind != Kind::Str || !looks_like_sql(&token.value) {
                continue;
            }
            // `SELECT … ${id}`, f"… {id}", $"… {id}", "… $id" : the request inside the text.
            let in_holes = token.holes.iter().any(|hole| self.sends_a_text_into(hole, &[]));
            let statement = self.enclosing_statement(at);
            // `"SELECT … " + id`, `"…" . $id`, `"… %s" % id`, `format(…)`, `.format(…)`, `Sprintf(…)`.
            let text = self.text_around(at);
            let built = text.len() > 1 && self.sends_a_text(&text, &[]);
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
            let command = self.programs.is_command(call, self.unit.family);
            let eval = is_eval(call, self.source);
            if !(command || eval) || self.programs.is_own(call) {
                continue;
            }
            let statement = self.enclosing_statement(call.tokens.start);
            let cleans = if command { flow::CLEANS_A_COMMAND } else { &[] };
            let tainted = self.sends_a_text(&call.all_args(), cleans) || self.sends_a_text(&statement, cleans);
            found.push((call.tokens.start, call.tokens.end, command, tainted));
        }
        // `require('child_process').exec(…)`
        for (start, call) in self.programs.called_on_their_module(self.source, &self.calls) {
            let statement = self.enclosing_statement(start);
            let tainted = self.sends_a_text(&call.all_args(), flow::CLEANS_A_COMMAND)
                || self.sends_a_text(&statement, flow::CLEANS_A_COMMAND);
            found.push((start, call.tokens.end, true, tainted));
        }
        // What a method runs whatever it is given is told by the scan of its class.
        let of_a_method = self.part.place.is_some();
        for (start, end, command, tainted) in found.into_iter().filter(|(.., tainted)| *tainted || !of_a_method) {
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
            let file = is_file_call(call, self.unit.family) || self.programs.is_of_a_file(call);
            if !(url || file) {
                continue;
            }
            let target = if call.method == "callexternalapi" {
                self.value_of_key(&self.call_with_builders(call), "url").unwrap_or_else(|| call.all_args())
            } else {
                call.args.first().cloned().unwrap_or_else(|| call.all_args())
            };
            let is_open = if url {
                self.sends_a_text(&target, flow::CLEANS_AN_ADDRESS) && !self.has_a_host_of_the_code(&target)
            } else {
                self.sends_a_text(&target, flow::CLEANS_A_PATH)
            };
            if is_open {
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
            .assignments
            .iter()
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
            && self.assignments.iter().any(|assignment| {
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
            let Some(condition) = self.source.condition_after(at) else { continue };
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
            if caller_chosen && self.source.returns_early(condition.end) {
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
            RUNS_A_PROGRAM.contains(&method)
                && (call.path.is_empty() || on(&["childprocess"]) || on(&["cp"]) || on(&["child"]))
        }
    }
}

/// How a piece of code names what runs programs of the machine.
#[derive(Debug, Default)]
struct Programs {
    /// The names which stand for a module with such functions (`import * as shell from 'child_process'`).
    modules: Vec<String>,
    /// The names of such functions themselves : taken from their module, also under another name, or made of one
    /// (`run = promisify(exec)`).
    functions: Vec<String>,
    /// The names of functions the code has of its own : declared in it, given to it, or taken from another module.
    own: Vec<String>,
    /// The functions which open, write or remove a file, taken from their module by their names :
    /// `import { readFile } from 'fs/promises'`.
    files: Vec<String>,
}

impl Programs {
    fn of(source: &Source<'_>) -> Self {
        let mut programs = Self::default();
        for import in source.imports() {
            let module = import.module.trim_start_matches("node:");
            let is_of_programs = module == "child_process";
            let local = norm(&import.local);
            let is_of_files = ["fs", "fs/promises"].contains(&module);
            if let Some(name) = import.name.as_ref().filter(|_| is_of_files)
                && FILE_FUNCTIONS.contains(&norm(name).as_str())
            {
                programs.files.push(local);
                continue;
            }
            match &import.name {
                None if is_of_programs => programs.modules.push(local),
                Some(name) if is_of_programs && RUNS_A_PROGRAM.contains(&norm(name).as_str()) => {
                    programs.functions.push(local);
                }
                _ => programs.own.push(local),
            }
        }
        // `const run = promisify(exec)` : a function made of one.
        for assignment in source.assignments() {
            let value = source.skip_casts(&assignment.value);
            let made = source.chain_at(value.start).is_some_and(|chain| match &chain.tail {
                Tail::Call { method, args, .. } if method == "promisify" => {
                    args.first().is_some_and(|function| programs.names_a_function(source, function))
                }
                _ => false,
            });
            if made {
                programs.functions.extend(source.names_given(&assignment));
            }
        }
        programs.own.extend(source.functions.keys().cloned());
        programs.own.extend(source.functions.values().flatten().cloned());
        programs.own.retain(|name| !programs.functions.contains(name));
        programs
    }

    /// Whether a call opens, writes or removes a file by a function taken from its module : `readFile(path)`.
    fn is_of_a_file(&self, call: &Call) -> bool {
        call.path.is_empty() && self.files.contains(&call.method)
    }

    /// Whether a range is the name of a function which runs programs : `exec`, `child_process.exec`.
    fn names_a_function(&self, source: &Source<'_>, range: &Range<usize>) -> bool {
        source.chain_at(range.start).is_some_and(|chain| match chain.path.as_slice() {
            [name] => {
                self.functions.contains(name) || (RUNS_A_PROGRAM.contains(&name.as_str()) && !self.own.contains(name))
            }
            [module, name] => {
                RUNS_A_PROGRAM.contains(&name.as_str()) && (self.modules.contains(module) || module == "childprocess")
            }
            _ => false,
        })
    }

    /// The calls of functions which run programs on the module itself, each with where it starts :
    /// `require('child_process').exec(…)`.
    fn called_on_their_module(&self, source: &Source<'_>, calls: &[Call]) -> Vec<(usize, Call)> {
        calls
            .iter()
            .filter(|call| {
                call.path.is_empty()
                    && call.method == "require"
                    && call
                        .args
                        .first()
                        .and_then(|module| source.literal(module))
                        .is_some_and(|module| module.trim_start_matches("node:") == "child_process")
            })
            .filter_map(|call| Some((call.tokens.start, source.call_after(call.tokens.end)?)))
            .filter(|(_, call)| RUNS_A_PROGRAM.contains(&call.method.as_str()))
            .collect()
    }

    /// Whether a call is one of a function the code has of its own.
    fn is_own(&self, call: &Call) -> bool {
        call.path.is_empty() && self.own.contains(&call.method)
    }

    /// Whether a call runs a program of the machine, by the names the code has for that too.
    fn is_command(&self, call: &Call, family: Family) -> bool {
        match call.path.as_slice() {
            [] if self.functions.contains(&call.method) => true,
            [module] if self.modules.contains(module) => RUNS_A_PROGRAM.contains(&call.method.as_str()),
            _ => is_command(call, family),
        }
    }
}

/// Whether a chain is a call which gives a secret of the account.
fn gives_a_secret(chain: &Chain) -> bool {
    matches!(&chain.tail, Tail::Call { method, .. } if method == "getsecret")
}

/// The last key of the path of a secret : `demo.supportEmail` → `supportEmail`.
fn last_key(path: &str) -> &str {
    path.rsplit('.').next().unwrap_or(path)
}

/// Whether a part of a secret is a setting which stands beside it, and no secret : `s3.bucket`, `mail.host`,
/// `demo.supportEmail`. The last word of its name says so.
fn is_a_setting(part: &str) -> bool {
    const LAST_WORDS: [&str; 25] = [
        "bucket",
        "country",
        "currency",
        "database",
        "domain",
        "email",
        "enabled",
        "endpoint",
        "environment",
        "folder",
        "host",
        "hostname",
        "language",
        "locale",
        "mode",
        "model",
        "path",
        "port",
        "prefix",
        "region",
        "sender",
        "timeout",
        "timezone",
        "version",
        "zone",
    ];
    const NAMES: [&str; 19] = [
        "accountid",
        "apiurl",
        "appid",
        "appurl",
        "baseurl",
        "bucketname",
        "clientid",
        "companyname",
        "databasename",
        "dbname",
        "displayname",
        "merchantid",
        "name",
        "projectid",
        "publickey",
        "publishablekey",
        "siteurl",
        "storeid",
        "tenantid",
    ];
    // The last word : `filePath` → `path`, `S3_BUCKET` → `bucket`, `passport` stays whole.
    let letters: Vec<char> = part.chars().collect();
    let starts_a_word = |at: &usize| {
        *at == 0
            || !letters[*at - 1].is_alphanumeric()
            || (letters[*at].is_uppercase() && letters[*at - 1].is_lowercase())
    };
    let start = (0..letters.len()).rev().find(starts_a_word).unwrap_or(0);
    let last: String = letters[start..].iter().collect::<String>().to_lowercase();
    LAST_WORDS.contains(&last.as_str()) || NAMES.contains(&norm(part).as_str())
}

/// Whether a call runs code made from a text.
fn is_eval(call: &Call, source: &Source<'_>) -> bool {
    let method = call.method.as_str();
    match source.family {
        // `Function(text)` makes code of a text, `function (text) {` is a function : compared as they are written.
        Family::JavaScript => {
            let is_global = match call.path.as_slice() {
                [] => true,
                [of] => ["globalthis", "global", "window"].contains(&of.as_str()),
                _ => false,
            };
            (is_global && ["eval", "Function"].contains(&call.written.as_str()))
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

/// The functions of `fs` of Node.js whose first argument is the path of a file they open, write or remove.
const FILE_FUNCTIONS: [&str; 16] = [
    "appendfile",
    "appendfilesync",
    "createreadstream",
    "createwritestream",
    "open",
    "opensync",
    "readdir",
    "readdirsync",
    "readfile",
    "readfilesync",
    "rm",
    "rmsync",
    "unlink",
    "unlinksync",
    "writefile",
    "writefilesync",
];

/// Whether a call opens, writes or removes a file : the first argument is its path.
fn is_file_call(call: &Call, family: Family) -> bool {
    let method = call.method.as_str();
    let on = |end: &[&str]| call.on(end);
    match family {
        Family::JavaScript => {
            (on(&["fs"]) || on(&["promises"]) || on(&["fspromises"])) && FILE_FUNCTIONS.contains(&method)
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

/// What [`secret_kind`] calls a private key, and what a text is called whose name says that it is a secret.
const PRIVATE_KEY: &str = "a private key";
const A_SECRET: &str = "a secret";
/// How the header of a private key ends.
const KEY_HEADER: &str = "PRIVATE KEY-----";
/// How many letters of Base64 a private key has in a row at least.
const LEAST_KEY_DATA: usize = 40;

/// The most letters of Base64 a text has in a row, its line breaks left out (`\n` written as two letters too).
fn longest_run_of_base64(text: &str) -> usize {
    let text = text.replace("\\n", "").replace("\\r", "");
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '+' | '/' | '=');
    text.split(|letter: char| !(is_part(letter) || letter.is_whitespace()))
        .flat_map(|part| part.split(' '))
        .map(|part| part.chars().filter(|letter| is_part(*letter)).count())
        .max()
        .unwrap_or_default()
}

/// The literals which can hold a secret : by their shape, else by the name they are given.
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
                    Some(name) if names_a_secret(name) && looks_like_a_secret(&token.value) => (A_SECRET, "HIGH"),
                    _ => return None,
                },
            };
            Some(Literal { at, token: token.clone(), named, kind, severity })
        })
        .collect()
}

/// The name a literal is given, as it is written : `x = '…'`, `x: '…'`, `'x' => '…'`, `"x" to "…"`, `put("x", "…")`.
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
        return (opener.is("(") && name.is_literal()).then(|| name.value.clone());
    }
    match name.kind {
        Kind::Ident => Some(name.text.trim_start_matches('$').to_owned()),
        Kind::Str if name.is_literal() => Some(name.value.clone()),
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
    if text.contains(KEY_HEADER) {
        return Some((PRIVATE_KEY, "CRITICAL"));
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

/// A name without what can stand after the word which says what it holds : `API_KEY_PROD` is `apikey`.
fn without_its_end(name: &str) -> String {
    let mut name = norm(name);
    loop {
        let shorter = name.trim_end_matches(|letter: char| !letter.is_alphabetic());
        let shorter = AFTER_A_SECRET_WORD.iter().find_map(|word| shorter.strip_suffix(word)).unwrap_or(shorter);
        if shorter.is_empty() || shorter.len() == name.len() {
            return name;
        }
        name.truncate(shorter.len());
    }
}

/// Whether a name ends with a word for a secret : `password`, `apiToken` and `STRIPE_SECRET_KEY` hold one,
/// `password_encryption`, `tokenType` and `environmentSecrets` (a place for secrets) do not.
fn ends_as_a_secret(name: &str) -> bool {
    let ends = |name: &str| SECRET_WORDS.iter().any(|word| name.ends_with(word));
    ends(&norm(name)) || ends(&without_its_end(name))
}

/// Whether a name ends with a word for a password : any text can be one, also a word which looks like a name.
fn ends_as_a_password(name: &str) -> bool {
    let ends = |name: &str| ["password", "passwd", "passphrase", "dbpass"].iter().any(|word| name.ends_with(word));
    ends(&norm(name)) || ends(&without_its_end(name))
}

/// Whether a text is a key which was drawn, and no name : sixteen letters and digits in a row, at least four of each.
fn looks_random(text: &str) -> bool {
    text.split(|letter: char| !letter.is_ascii_alphanumeric()).any(|part| {
        let digits = part.chars().filter(char::is_ascii_digit).count();
        part.len() >= 16 && digits >= 4 && part.len() - digits >= 4
    })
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
pub(in crate::security) fn mask(text: &str) -> String {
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

/// The name of the key of the secret a value moves to : `STRIPE_SECRET_KEY` → `stripeSecretKey`, `apiToken` →
/// `apiToken`, `APIToken` → `apiToken`.
fn secret_key_name(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (at, letter) in letters.iter().enumerate().filter(|(_, letter)| letter.is_alphanumeric()) {
        let before = at.checked_sub(1).map(|index| letters[index]);
        // A word starts after a sign, at a capital after a small letter, and at the last capital of `APIToken`.
        let starts = before.is_none_or(|before| {
            !before.is_alphanumeric()
                || (letter.is_uppercase()
                    && (!before.is_uppercase() || letters.get(at + 1).is_some_and(|after| after.is_lowercase())))
        });
        if starts && !out.is_empty() {
            out.extend(letter.to_uppercase());
        } else {
            out.extend(letter.to_lowercase());
        }
    }
    // The name of a key is a word a program can write : it starts with a letter.
    if out.starts_with(char::is_alphabetic) { out } else { "secretKey".to_owned() }
}

fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|first| first.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

#[cfg(test)]
#[path = "scanner_tests.rs"]
mod tests;
