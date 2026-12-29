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

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use am_sandbox::Family;

use super::apart::plain;
use super::flow;
use super::lexer::{Kind, Token};
use super::library::Names;
use super::methods::Method;
use super::reader::{Assignment, Call, Chain, Entry, Source, Tail, norm};
use crate::security::fix_templates;
use absent::Settled;
use follow::{Mark, Part, Ran, Seen};
use guards::{Decision, just};
use objects::{Got, Puts, Under, Wanted};
use proofs::{FoundBy, Own};
use sent::KnownTexts;

mod absent;
mod caller_check;
#[cfg(test)]
mod caller_check_tests;
mod follow;
mod guards;
#[cfg(test)]
mod guards_tests;
mod kept;
mod names;
mod objects;
#[cfg(test)]
mod outside_tests;
mod proofs;
#[cfg(test)]
mod rows_tests;
mod sent;
#[cfg(test)]
mod truth_tests;

pub use caller_check::{CallerCheck, Checked, StoredKey, Touched};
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

/// What the account says of the columns of a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// The table (`users`, `public.users`).
    pub table: String,
    /// The columns which hold what only the owner of a row knows, whatever they are called : the ones its schema hashes, the
    /// ones the settings of a public API name.
    pub credentials: Vec<String>,
    /// The column which names a row, as the schema says it.
    pub primary_key: Option<String>,
}

/// What the account tells the rules about the tables the code reaches.
#[derive(Debug, Clone, Default)]
pub struct Context {
    /// The tables with a schema.
    pub tables: Vec<Table>,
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

/// Where a value which a row holds comes from. Who may write that column is for the report to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    /// The table, when the code which uses the value reads the row itself.
    pub table: Option<String>,
    /// The column, when the value was not worked out from several.
    pub column: Option<String>,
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
    /// The call of an address as the class has it, with the change which mends it there.
    pub itself: Option<Box<Issue>>,
    /// The secret the code holds : never told, compared with the others.
    pub secret: Option<SecretAt>,
    /// Whether rows are read and none is changed : a code which asks whose a row is once it has read it does it right.
    only_reads: bool,
    /// Whether the caller says whose rows they are, or which one : `find: { userId: g.req.body.userId }`.
    names_whose: bool,
    /// For a value which stands in a table : it is an issue when persons may write it there.
    pub stored: Option<Stored>,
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

/// Whose rows a call reaches which does not keep to the person.
struct OfWhom {
    owned: OwnedTable,
    /// Whether the person is in the filter, and the caller can take them out of it.
    is_left_out: bool,
    /// Whether the caller says whose rows they are.
    names_whose: bool,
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
/// Stands for the part of `g.req.auth` which is a row of the caller's own, found or compared by a secret they sent.
const OWN: &str = "*own";
/// Something of a row the caller chose : `hook.url` of `Hooks.get(g, g.req.body.id)`. Who wrote the row says what stands there.
const ROW: &str = "*row";
/// Stands for a row the code read or was handed, or for its key, when nothing the caller sent says which one it is.
const KEPT: &str = "*kept";
/// Says of which table a row is, behind [`ROW`], [`KEPT`] or [`OWN`] : `g.req.*kept.*of hooks.url`. Two tables may have a column of
/// one name, and persons write only one of them.
const OF_A_TABLE: &str = "*of ";
/// Stands for the key of a row the code made a moment ago : nobody else's, and it says nothing about who calls.
const NEW: &str = "*new";
/// What stands for a value which depends on what the caller sent, and holds no text of it : a number, one of the values
/// the code has.
const CHOSEN: &str = "*chosen";
/// What stands for an address with a text of the caller in it, behind a host the code gives.
const HOSTED: &str = "*hosted";
/// What stands for a text of the caller which can end no part of an address any more : `encodeURIComponent(text)`.
const QUOTED: &str = "*quoted";
/// What stands for the values the caller chooses, however they were made.
const OF_INPUT: [&str; 4] = [MADE, CHOSEN, HOSTED, QUOTED];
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
/// The calls which give a copy of the object they are given, or the same one under another type.
const COPIES: [&str; 5] = ["assign", "clone", "clonedeep", "deepcopy", "structuredclone"];
/// What stands for nothing.
const NOTHING: [&str; 7] = ["null", "undefined", "None", "nil", "NULL", "Null", "\"\""];
/// Why an issue weighs less.
const CHECKS_THE_PERSON: &str = "The code decides something by who the person is (g.req.auth) : look whether it refuses everybody else before this call.";
/// Why an issue weighs less.
const READS_THE_PERSON: &str = "The code reads who the person is (g.req.auth), but never compares it with this value.";
/// What a filter lacks which has the person in it only as long as the caller wants it.
const LEFT_OUT: &str = "The filter has the person in it, and what the caller sends takes them out again or puts somebody else there. Take whom the request names only behind a check of a right, and the person in every other case.";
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
    scan_all(unit, context, None, None, false).issues
}

impl Follow<'_> {
    /// The issues of a piece of code of the account, the ones in the utility classes it calls too.
    #[must_use]
    pub fn scan(&self, unit: &Unit<'_>) -> Scanned {
        scan_with_tables(|names_tables| scan_all(unit, self.context(), Some(self), None, names_tables))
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
        scan_with_tables(|names_tables| scan_all(&unit, self.context(), Some(self), Some(class), names_tables))
    }
}

/// What a scan finds, read once more with every row named by its table when the code calls an address of one whose table got lost
/// on the way.
fn scan_with_tables(scan: impl Fn(bool) -> Scanned) -> Scanned {
    let found = scan(false);
    let is_lost = |issue: &Issue| issue.stored.as_ref().is_some_and(|stored| stored.table.is_none());
    if found.issues.iter().any(is_lost) { scan(true) } else { found }
}

fn scan_all(
    unit: &Unit<'_>,
    context: &Context,
    follow: Option<&Follow<'_>>,
    class: Option<usize>,
    names_tables: bool,
) -> Scanned {
    let library = follow.map(Follow::library);
    let source = match (library, class) {
        (Some(library), Some(class)) => library.classes[class].source.clone(),
        // (A class is read method by method. The functions of any other code are read in one.)
        _ => Source::read_apart(unit.code, unit.family),
    };
    let names = match (library, class) {
        (Some(library), Some(class)) => library.names_of_class(class).clone(),
        (Some(library), None) => library.names_of(&source, None),
        _ => Names::default(),
    };
    let speaks_of = library.map(|library| library.spoken_of(&source)).unwrap_or_default();
    let methods = match (library, class) {
        (Some(library), Some(class)) => library.classes[class].methods.as_slice(),
        _ => &[],
    };
    let parts = if class.is_some() { parts_of(&source, methods) } else { vec![(0..source.tokens.len(), None)] };
    let seen = Seen {
        // (Of a class : the ones all of its methods see.)
        constants: if class.is_some() {
            source.constants_outside(&methods.iter().map(|method| method.body.clone()).collect::<Vec<_>>())
        } else {
            source.constants()
        },
        source,
        input_names: Vec::new(),
        text_names: Vec::new(),
        person_names: Vec::new(),
        own_names: Vec::new(),
        new_names: Vec::new(),
        checked_names: Vec::new(),
        plain: Vec::new(),
        absent: Vec::new(),
    };
    let part = |within: Range<usize>, is_value: bool| Part {
        within,
        class,
        place: None,
        names: &names,
        follow,
        levels: 0,
        answers: matches!(unit.role, Role::CustomApi | Role::PostHook),
        made_with: &[],
        is_value,
        parameters: &[],
        names_tables,
    };
    // What is written in the code is looked for in all of it at once.
    let whole = part(0..seen.source.tokens.len(), false);
    let mut issues = {
        let mut scanning = Scanning::of(unit, context, &seen, &whole);
        scanning.secrets();
        std::mem::take(&mut scanning.issues)
    };
    let (mut not_followed, mut checks_person, mut caller_check) = (Vec::new(), false, CallerCheck::default());
    for (within, method) in parts {
        let part = part(within, method.is_some_and(|method| method.is_value));
        let seen = if class.is_some() { seen.of_a_part(&part.within) } else { seen.clone() };
        let read = follow::read(unit, context, seen, &part, |scanning| {
            scanning.returned();
            scanning.logs();
            scanning.of_the_request();
            scanning.tls();
            scanning.weak_crypto();
            scanning.hooks();
            scanning.told_at_the_calls();
            scanning.say_what_is_nearly_proven();
            (std::mem::take(&mut scanning.issues), scanning.not_followed())
        });
        issues.extend(read.result.0);
        for name in read.result.1 {
            if !not_followed.contains(&name) {
                not_followed.push(name);
            }
        }
        checks_person |= read.gives.checks_person;
        caller_check = read.gives.caller_check;
    }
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
    Scanned { issues, not_followed, checks_person, speaks_of, caller_check }
}

/// The parts a utility class is read in : its methods, and what stands between them and calls something. A name of one method
/// says nothing about the same name in another one.
fn parts_of<'m>(source: &Source<'_>, methods: &'m [Method]) -> Vec<(Range<usize>, Option<&'m Method>)> {
    let mut methods: Vec<&Method> = methods.iter().collect();
    methods.sort_by_key(|method| method.body.start);
    let mut parts = Vec::new();
    let mut from = 0;
    let between = |range: Range<usize>| (!source.calls_in(&range).is_empty()).then_some((range, None));
    for method in methods {
        if method.body.start < from {
            continue;
        }
        parts.extend(between(from..method.body.start));
        parts.push((method.body.clone(), Some(method)));
        from = method.body.end;
    }
    parts.extend(between(from..source.tokens.len()));
    parts
}

/// The names which hold rows a code reads, each with the table when it is known.
type RowsOfTables = Vec<(String, Option<String>)>;

/// The names which hold rows a code reads, and with them the ones which hold a text of a row.
#[derive(Debug, Default)]
struct NamesOfRows {
    rows: Rc<RowsOfTables>,
    texts: Vec<String>,
}

/// How much was known of a code, and its names of rows by it.
type KnownRows = ((usize, usize), Rc<NamesOfRows>);

/// What the names of a code hold, to tell whether a look at its calls taught something.
#[derive(Debug, PartialEq, Eq)]
struct WhatNamesHold {
    names: Vec<Vec<String>>,
    scoped: Vec<Vec<String>>,
    places: Vec<Vec<Range<usize>>>,
    /// The rows of the person.
    rows: Vec<Own>,
}

/// What is known of the calls of a code : what each of them gives, where the functions of the code itself are called, and what never
/// runs.
type KnownCalls = (Vec<(usize, *const follow::Followed)>, Vec<(Range<usize>, Mark)>, Vec<Range<usize>>);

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
    /// The places which never run for what the code was handed, and whether it never gets to its end.
    idle: Vec<Range<usize>>,
    never_ends: bool,
    /// The parameters of the functions which are handed to somebody else, each with something the call is given beside it.
    handed: Vec<(String, Range<usize>)>,
    /// The calls of methods of utility classes, followed.
    ran: Vec<Ran>,
    /// The names which hold something of what the caller sent.
    tainted: Vec<String>,
    /// The names of rows and of whatever else the code did not make, which hold it under one of their keys alone :
    /// `hook.note = g.req.body.note`.
    sent_in_parts: Vec<String>,
    /// The names which may stand for something the caller chose, handed to a function of the code by somebody else.
    chosen_elsewhere: Vec<String>,
    /// The names which hold a row the code was handed, by nobody's choice but its own : the rows it reads come on top.
    kept_elsewhere: Vec<String>,
    /// The names which hold what the caller sent as it is, read from a text : `find = JSON.parse(g.req.query.find)`.
    as_it_is: Vec<String>,
    /// The names which hold the person, or an object with the person in it.
    person: Vec<String>,
    /// The parts of the request the code puts the person into : `g.req.query.find.owner_id`.
    scoped: Vec<Vec<String>>,
    /// The names which hold rows read from a table.
    rows: Vec<String>,
    /// The calls which find a row by a secret the caller sent, and the ones which make a row.
    proving: Vec<Range<usize>>,
    creating: Vec<Range<usize>>,
    /// The line of a read which would find the caller's own row, and the column of the secret, when what they sent goes into
    /// the filter as it came : a call without it finds a row which has none.
    nearly: Option<(usize, String)>,
    /// The rows which are the caller's own, by a secret they sent, and where that is proven.
    own: Vec<Own>,
    /// Where the code knows who sends the request, whatever row it speaks of : by a password.
    known: Vec<Range<usize>>,
    /// Where it knows it by a signature, or by a secret of the account.
    signed: Vec<Range<usize>>,
    /// Where only persons with a right come.
    guarded: Vec<Range<usize>>,
    /// The names which hold rows of a row the code made a moment ago : the wallet of a new account.
    new_rows: Vec<String>,
    /// The names which hold the person, or somebody a right lets them name.
    let_name: Vec<String>,
    /// What the functions of the code itself give, where they are called.
    local: Vec<(Range<usize>, Mark)>,
    /// What the code decides, with where it goes on.
    decided: OnceCell<Vec<Decision>>,
    /// The names which hold a row the code made a moment ago : its key is the one the database gave it.
    created: Vec<String>,
    /// The calls whose answer holds nothing of what they are given.
    settled: Vec<Range<usize>>,
    /// What was known of the calls when the names were worked out last.
    known_by: Option<KnownCalls>,
    /// Whether the code reads who the person is, and whether it decides something by it.
    reads_person: bool,
    checks_person: bool,
    /// Whether it decides something by a row of the caller's own.
    checks_own: bool,
    /// The calls which ask whether a list has a value or a pattern fits it.
    tests: OnceCell<Vec<Call>>,
    /// The names which hold a text the caller wrote, for what is known of the calls.
    sent_names: RefCell<KnownTexts>,
    /// The names which hold the rows some calls give ([`Scanning::names_of_the_rows_of`]).
    rows_of_calls: RefCell<HashMap<Vec<Range<usize>>, Vec<String>>>,
    /// The names which hold rows this code reads, with their tables, for as many calls which give some.
    rows_of_tables: RefCell<Option<(usize, Rc<RowsOfTables>)>>,
    /// The same with the names of texts of them, for what is known of the calls.
    names_of_rows: RefCell<Option<KnownRows>>,
    /// Where the code holds secrets, and what a report shows in their place.
    hidden: OnceCell<Vec<(Range<usize>, String)>>,
    /// What the names of the code are given, and its loops.
    puts: OnceCell<Puts>,
    loops: OnceCell<Vec<Range<usize>>>,
    /// What stands under the keys of the chains somebody asked for, by where they start.
    known_under: RefCell<HashMap<usize, Option<Rc<Under>>>>,
    known_looks: RefCell<objects::KnownLooks>,
    /// What the conditions say which a missing value decides, and which values are missing.
    settled_by_nothing: RefCell<Settled>,
    /// The other names an object of the code has, and the calls which get it.
    other_names: RefCell<HashMap<String, Rc<Vec<names::OtherName>>>>,
    /// The pairs of names which stand for one object : `b = a;`.
    given_names: OnceCell<names::GivenNames>,
    /// How many names were looked into for the filter which is being judged.
    looks_for_the_person: RefCell<kept::Looks>,
    /// The names which hold an object with another name in it, by where that stands in it.
    keepers: OnceCell<HashMap<usize, String>>,
    known_to_get: RefCell<HashMap<String, Rc<Vec<Got>>>>,
    /// How many questions about names are being asked because of another one.
    questions: RefCell<objects::OpenQuestions>,
    /// The names given a text which never changes (`USERS = 'erp_users'`), with that text.
    constants: &'s HashMap<String, String>,
    issues: Vec<Issue>,
}

impl Issue {
    /// Takes one step off its severity, and says why.
    fn weighs_less(&mut self, why: &str) {
        // One reason counts once, however many methods on the way say it.
        if self.evidence.iter().any(|(label, known)| label == "Weighs less" && known == why) {
            return;
        }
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
            idle: Vec::new(),
            never_ends: false,
            handed: source.handed_to_others_in(&part.within),
            ran: Vec::new(),
            tainted: Vec::new(),
            sent_in_parts: Vec::new(),
            chosen_elsewhere: Vec::new(),
            kept_elsewhere: Vec::new(),
            as_it_is: Vec::new(),
            person: Vec::new(),
            scoped: Vec::new(),
            rows: Vec::new(),
            proving: Vec::new(),
            creating: Vec::new(),
            nearly: None,
            own: Vec::new(),
            known: Vec::new(),
            signed: Vec::new(),
            guarded: Vec::new(),
            new_rows: Vec::new(),
            let_name: Vec::new(),
            local: Vec::new(),
            decided: OnceCell::new(),
            created: Vec::new(),
            settled: Vec::new(),
            known_by: None,
            reads_person: false,
            checks_person: false,
            checks_own: false,
            tests: OnceCell::new(),
            sent_names: RefCell::default(),
            rows_of_calls: RefCell::default(),
            rows_of_tables: RefCell::default(),
            names_of_rows: RefCell::default(),
            hidden: OnceCell::new(),
            puts: OnceCell::new(),
            loops: OnceCell::new(),
            known_under: RefCell::default(),
            known_looks: RefCell::default(),
            settled_by_nothing: RefCell::default(),
            other_names: RefCell::default(),
            given_names: OnceCell::new(),
            looks_for_the_person: RefCell::default(),
            keepers: OnceCell::new(),
            known_to_get: RefCell::default(),
            questions: RefCell::default(),
            constants: &seen.constants,
            issues: Vec::new(),
        };
        scanning.leave_out_what_never_runs();
        scanning.know_the_names();
        scanning
    }

    /// Works out what the names of the code hold. Again once the calls of utility classes are followed : what they give
    /// counts.
    fn know_the_names(&mut self) {
        self.forget_the_texts();
        self.know_the_rows();
        (self.tainted, self.sent_in_parts) = self.tainted_names();
        self.chosen_elsewhere = self.names_chosen_elsewhere();
        self.as_it_is = self.names_as_it_is();
        (self.person, self.scoped) = self.names_about(&self.seen.person_names, &[], Mark::holds_person);
        let mut own = std::mem::take(&mut self.own);
        for row in own.iter_mut().filter(|row| !row.names.is_empty()) {
            self.know_the_names_of(row);
        }
        self.own = own;
        self.new_rows = self.names_of_the_rows_of(&self.reads_for_a_new_row());
        // Whose a row is, by the filter it is read with and by what the code compares it with.
        let mut own = self.rows_read_for_the_person();
        own.extend(self.rows_of_the_person());
        for row in &mut own {
            self.know_the_names_of(row);
        }
        self.proving.extend(self.reads_for_the_person());
        self.own.extend(own);
        self.guarded = self.where_a_right_is_known();
        self.let_name = self.names_of_whom_a_right_lets_name();
        self.kept_elsewhere = Vec::new();
        self.kept_elsewhere = self.names_kept_elsewhere();
        // (Asked for above already, when less was known.)
        self.forget_the_texts();
        self.known_by = Some(self.what_is_known_of_the_calls());
    }

    /// Everything which is known by the names of the code : what a call is given goes by it.
    fn what_the_names_hold(&self) -> WhatNamesHold {
        let names = [
            &self.tainted,
            &self.sent_in_parts,
            &self.as_it_is,
            &self.chosen_elsewhere,
            &self.kept_elsewhere,
            &self.rows,
            &self.created,
            &self.person,
            &self.let_name,
            &self.new_rows,
        ];
        WhatNamesHold {
            names: names.into_iter().cloned().collect(),
            scoped: self.scoped.clone(),
            places: [&self.settled, &self.guarded, &self.proving].into_iter().cloned().collect(),
            rows: self.own.clone(),
        }
    }

    /// What the followed calls give, and what the functions of the code do.
    fn what_is_known_of_the_calls(&self) -> KnownCalls {
        let of_the_calls = self.ran.iter().map(|ran| (ran.tokens.start, Rc::as_ptr(&ran.followed))).collect();
        (of_the_calls, self.local.clone(), self.idle.clone())
    }

    /// Works out which other names hold something of a row of the person.
    fn know_the_names_of(&self, row: &mut Own) {
        // (An object with such a row in it is asked by its keys. The names of the row are it, whichever column is read.)
        let is_the_row = |name: &&String| !self.seen.own_names.contains(name);
        row.wholes = row.names.iter().filter(is_the_row).cloned().collect();
        (row.names, row.scoped) = self.names_about(&row.names, &row.wholes, Mark::is_theirs);
    }

    /// Takes back what was worked out about texts while less was known.
    fn forget_the_texts(&self) {
        *self.sent_names.borrow_mut() = KnownTexts::default();
        *self.rows_of_tables.borrow_mut() = None;
        *self.names_of_rows.borrow_mut() = None;
    }

    fn programs(&self) -> &Programs {
        self.source.known_programs.get_or_init(|| Programs::of(self.source))
    }

    /// Gets the code ready for its rules, once its calls are followed.
    fn prepare(&mut self) {
        // (Not again when the last look at the calls taught nothing.)
        if !self.ran.is_empty() && self.known_by.as_ref() != Some(&self.what_is_known_of_the_calls()) {
            self.know_the_names();
        }
        self.known = self.where_the_sender_is_known();
        self.signed = self.where_the_sender_is_checked();
        self.checks_person = self.unit.checked || self.decides_by_the_person();
        self.checks_own = !self.own.is_empty() && self.asks_somewhere(&|range| self.is_of_an_own_row(range));
        self.reads_person = self.checks_person
            || !self.person.is_empty()
            || self.ran.iter().any(|ran| ran.followed.gives.reads_person)
            || self.what_may_run().iter().any(|part| self.mentions_the_person(part));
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
    /// Works out what the rows are which the code reads and makes.
    ///
    /// - A row found by a secret the caller sent (a key, a token, the hash of one) is the caller's own : who has the secret is
    ///   its owner, as with the token of a person.
    /// - The key of a row the code made is given by the database, not by the caller.
    /// - The rows of any other read hold no text of the request. Which ones they are depends on it all the same.
    fn know_the_rows(&mut self) {
        let mut settled: Vec<Range<usize>> = Vec::new();
        let mut nearly: Option<(usize, String)> = None;
        let mut reading: Vec<Range<usize>> = Vec::new();
        let mut proving: Vec<Range<usize>> = Vec::new();
        let mut creating: Vec<Range<usize>> = Vec::new();
        // Which values come from the request, before it is known which rows do not.
        self.settled = Vec::new();
        self.created = Vec::new();
        self.own = Vec::new();
        (self.tainted, self.sent_in_parts) = self.tainted_names();
        for (call, method) in self.calls_of_db() {
            let range = self.call_with_builders(call);
            if READS.contains(&method) {
                reading.push(call.tokens.clone());
                match self.found_by_a_secret(call, &range) {
                    FoundBy::ASecret(_) => proving.push(call.tokens.clone()),
                    FoundBy::WhatCameAsIs(column) => {
                        let column = self.as_written(&column, &[]);
                        nearly.get_or_insert((self.source.line_of(call.tokens.start), column));
                    }
                    FoundBy::SomethingElse => {}
                }
            }
            if method == "savesingleormultiple" {
                creating.push(call.tokens.clone());
            }
        }
        // `SELECT … WHERE token_hash = $1`, with the values beside the text.
        for call in self.calls.iter().filter(|call| call.method == "executequery" && call.on(&["sys", "system"])) {
            if let Some(columns) = self.columns_a_select_compares(call) {
                reading.push(call.tokens.clone());
                if self.tainted(&call.all_args())
                    && columns.iter().any(|column| self.is_a_credential(None, column, None))
                {
                    proving.push(call.tokens.clone());
                }
            }
        }
        for ran in &self.ran {
            let gives = &ran.followed.gives;
            if gives.is_a_row {
                reading.push(ran.tokens.clone());
            }
            // (A new row with something of the person's own in it is a new one : its other columns hold what was saved.)
            if gives.created {
                creating.push(ran.tokens.clone());
            } else if gives.proven {
                proving.push(ran.tokens.clone());
            }
            if gives.is_read && !gives.mark.holds_input() && !ran.followed.cut_or_unknown() {
                settled.push(ran.tokens.clone());
            }
        }
        settled.extend(proving.iter().cloned());
        settled.extend(self.local.iter().filter(|(_, mark)| !mark.holds_input()).map(|(tokens, _)| tokens.clone()));
        let created = self.names_of_the_rows_of(&creating);
        let rows = self.names_of_the_rows_of(&reading);
        // A function of the code which looks the row up : its calls give it as well.
        let mut own: Vec<Own> = Vec::new();
        for call in &proving {
            let mut names = self.names_of_the_rows_of(std::slice::from_ref(call));
            for more in self.with_the_calls_of_their_functions(vec![call.clone()]) {
                if more != *call {
                    let body = self.function_around(call.start).map_or(0..0, |(_, body)| body);
                    let is_given =
                        self.source.returned_in(&body).iter().any(|value| self.source.names_any(value, &names));
                    names = if is_given { self.names_of_the_rows_of(std::slice::from_ref(&more)) } else { Vec::new() };
                }
                let from = self.source.statement_start(more.start);
                own.push(Own {
                    // (`shop._id` is of their row then, and no more something they sent.)
                    compared: self.names_of_these_rows_alone(&more, &names),
                    names: names.clone(),
                    behind: just(from..self.end_of_function(more.start)),
                    ..Own::default()
                });
            }
        }
        // A method which looks for it, and says no more than that it is there.
        for ran in self.ran.iter().filter(|ran| ran.followed.gives.proves && !ran.followed.gives.proven) {
            own.push(Own { behind: self.behind_a_yes_of(&ran.tokens), ..Own::default() });
        }
        self.rows = rows;
        own.extend(self.rows_compared());
        // What the caller of this method hands over : proven there.
        let mut names = self.seen.own_names.clone();
        names.extend(
            self.source
                .aliases
                .iter()
                .filter(|(_, path)| path.get(3).is_some_and(|part| part == OWN))
                .map(|(name, _)| name.clone()),
        );
        if !names.is_empty() {
            own.push(Own { names, behind: vec![self.part.within.clone()], is_given: true, ..Own::default() });
        }
        self.settled = settled;
        self.created = created;
        self.creating = creating;
        self.proving = proving;
        self.nearly = nearly;
        self.own = own;
    }

    /// The names which hold the rows some calls give, or one of them : not a value of one (`user.name`).
    pub(super) fn names_of_the_rows_of(&self, calls: &[Range<usize>]) -> Vec<String> {
        if calls.is_empty() {
            return Vec::new();
        }
        // (Nothing which is learned of the calls changes them.)
        if let Some(known) = self.rows_of_calls.borrow().get(calls) {
            return known.clone();
        }
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            let before = names.len();
            for assignment in &self.assignments {
                let value = &assignment.value;
                let holds = calls.iter().any(|call| value.start <= call.start && call.end <= value.end + 1);
                let is_an_object =
                    || self.source.at(self.source.skip_casts(value).start).is_some_and(|first| first.is("{"));
                let is_of_one = || {
                    self.source.mentions_any(value, &names)
                        && !is_an_object()
                        && flow::holds(self.source, value, &names, &|_| false, &|part| norm(part) == "id")
                };
                if holds || is_of_one() {
                    let given = self.names_of_row(assignment);
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
            if names.len() == before {
                break;
            }
        }
        self.rows_of_calls.borrow_mut().insert(calls.to_vec(), names.clone());
        names
    }

    /// The names an assignment gives a row to, the rest of a pattern too : `const { password, ...user } = saved`.
    fn names_of_row(&self, assignment: &Assignment) -> Vec<String> {
        let mut names = self.source.names_given(assignment);
        // The rest of a pattern : the reader leaves it out of the names.
        let close = assignment
            .operator
            .and_then(|at| self.source.end_of_a_pattern(at))
            .filter(|close| self.source.tokens[*close].is("}") || self.source.tokens[*close].is("]"));
        if let Some(close) = close {
            let depth = self.source.tokens[close].depth;
            let open = (0..close)
                .rev()
                .find(|at| {
                    self.source.tokens[*at].depth == depth
                        && (self.source.tokens[*at].is("{") || self.source.tokens[*at].is("["))
                })
                .unwrap_or(close);
            names.extend((open..close).filter(|at| self.source.tokens[*at].is("...")).filter_map(|rest| {
                self.source.at(rest + 1).filter(|name| name.kind == Kind::Ident).map(|name| norm(&name.text))
            }));
        }
        names
    }

    fn root(&self) -> &str {
        &self.source.root
    }

    fn language(&self) -> &'static str {
        self.unit.family.label()
    }

    /// Whether a range reads what the caller sent : a part of the request, or a name which holds one.
    fn reads_input(&self, range: &Range<usize>, names: &[String]) -> bool {
        self.reads_input_of(range, names, &self.sent_in_parts)
    }

    /// The same, with the names which hold it under one of their keys alone.
    fn reads_input_of(&self, range: &Range<usize>, names: &[String], in_parts: &[String]) -> bool {
        if self.is_the_key_of_a_new_row(range) {
            return false;
        }
        let root = self.root();
        let is_input = |path: &[String]| {
            path.len() >= 3
                && path[0] == root
                && path[1] == "req"
                && (OF_INPUT.contains(&path[2].as_str()) || REQUEST_INPUTS.contains(&path[2].as_str()))
        };
        self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && ran.gives_input())
            || self.parts_which_count(range).iter().any(|range| {
                self.source.chains_in(range).iter().any(|chain| is_input(&chain.path) && !self.is_a_new_key(chain))
                    || self.source.chains_in_strings(range).iter().any(|path| is_input(path))
                    || self.names_any_but_new_keys(range, names, in_parts)
            })
    }

    /// A range without the calls in it whose answer holds nothing of what they are given.
    fn parts_which_count(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let mut parts = vec![range.clone()];
        for call in &self.settled {
            // What is asked about the arguments themselves is asked inside the call.
            if !(range.start <= call.start && call.end <= range.end) {
                continue;
            }
            parts = parts
                .into_iter()
                .flat_map(|part| {
                    if call.start >= part.end || call.end <= part.start {
                        return vec![part];
                    }
                    vec![part.start..call.start.max(part.start), call.end.min(part.end)..part.end]
                })
                .filter(|part| !part.is_empty())
                .collect();
        }
        parts
    }

    /// Whether a chain is the key of a row the code made a moment ago : `saved._id`, or the primary key of the schema of a
    /// table. One the code gave the row itself (`{ order_no: g.req.body.no }`) is what it was given.
    fn is_a_new_key(&self, chain: &Chain) -> bool {
        if self.created.is_empty() || chain.tokens.len() < 2 {
            return false;
        }
        let holder = norm(&self.source.tokens[chain.tokens.start].text);
        let Some(column) = chain.written.last().map(|last| norm(last)) else { return false };
        let is_a_key = column == "id"
            || self
                .context
                .tables
                .iter()
                .filter_map(|table| table.primary_key.as_deref())
                .any(|key| norm(key) == column);
        is_a_key
            && self.created.contains(&holder)
            && !self
                .source
                .given
                .iter()
                .any(|(at, _)| matches!(at.as_slice(), [of, key] if *of == holder && *key == column))
    }

    /// Whether a value is the key of a row the code made a moment ago, taken out of whatever the database gave :
    /// `String((Array.isArray(saved) ? saved[0] : saved)._id)`.
    fn is_the_key_of_a_new_row(&self, value: &Range<usize>) -> bool {
        if self.created.is_empty() || value.is_empty() {
            return false;
        }
        let tokens = &self.source.tokens;
        let value = self.what_is_made_the_same(value).unwrap_or_else(|| value.clone());
        let open = self.source.significant(value.start);
        if open >= value.end || !tokens[open].is("(") {
            return false;
        }
        let link = self.source.significant(self.source.closing(open) + 1);
        let is_a_key = self
            .source
            .at(link + 1)
            .filter(|key| key.kind == Kind::Ident && super::reader::is_link(&tokens[link]))
            .is_some_and(|key| self.is_the_key_of_a_table(&key.text));
        is_a_key && self.source.significant(link + 2) >= value.end && {
            let rows = open + 1..self.source.closing(open);
            let rows = self.one_of_several(&rows).unwrap_or_else(|| vec![rows]);
            rows.iter().all(|row| {
                let row = self.bare(row);
                self.source.chain_at(row.start).is_some_and(|chain| {
                    self.is_all_of(&chain, &row)
                        && chain.tail == Tail::Path
                        && chain.written.iter().skip(1).all(|key| key == "*")
                        && self.created.contains(&norm(&tokens[row.start].text))
                })
            })
        }
    }

    fn names_any_but_new_keys(&self, range: &Range<usize>, names: &[String], in_parts: &[String]) -> bool {
        if !(self.source.names_any(range, names) || self.source.names_any(range, in_parts)) {
            return false;
        }
        // `order.user._id` of an object whose `user` is the person's, whatever else is in it.
        let is_known_to_be_theirs = |chain: &Chain| {
            chain.tokens.len() > 1
                && chain.path.len() > 3
                && chain.path[0] == self.root()
                && chain.path[1] == "req"
                && chain.path[2] == "auth"
        };
        let chains = self.source.chains_in(range);
        let is_left_out = |chain: &&Arc<Chain>| self.is_a_new_key(chain) || is_known_to_be_theirs(chain);
        let keys: Vec<usize> = chains.iter().filter(is_left_out).map(|chain| chain.tokens.start).collect();
        let holds = |value: &Range<usize>| self.reads_input_of(value, names, in_parts);
        let wanted = |names| Wanted { names, wholes: &[], of: Mark::holds_input, holds: &holds, when_unsure: true };
        let is_one = |at: usize| !keys.contains(&at) && self.speaks_of(&(at..at + 1), &wanted(names));
        // `hook.id` of a row which got it from the caller. The row itself is not theirs to choose.
        let is_a_part_of_one = |chain: &Arc<Chain>| {
            !keys.contains(&chain.tokens.start)
                && self.name_and_keys(chain).is_some_and(|(name, keys)| !keys.is_empty() && in_parts.contains(&name))
                && self
                    .under(chain)
                    .is_some_and(|under| self.has(objects::Holder::At(chain.tokens.start), &under, &wanted(in_parts)))
        };
        range.clone().any(is_one) || (!in_parts.is_empty() && chains.iter().any(is_a_part_of_one))
    }

    /// Whether a range reads what the caller sent.
    fn tainted(&self, range: &Range<usize>) -> bool {
        self.reads_input(range, &self.tainted)
    }

    /// The names which hold what the caller sent, through assignments, loops and the parameters of functions ; and the ones
    /// which hold it under one of their keys alone, for what the code did not make itself : a row.
    fn tainted_names(&self) -> (Vec<String>, Vec<String>) {
        let mut names = self.seen.input_names.clone();
        let mut in_parts: Vec<String> = Vec::new();
        for _ in 0..3 {
            let before = names.len() + in_parts.len();
            for (name, put) in self.puts().in_order() {
                // (What an object gets by one name it has by the others too.)
                let others = if put.is_all() { Rc::default() } else { self.other_names_of(name) };
                let is_known = |name: &String| {
                    names.contains(name) || (!put.keys.is_empty() && in_parts.contains(name)) || name == self.root()
                };
                let all = std::iter::once(name).chain(others.iter().map(|other| &other.name));
                let unknown: Vec<String> = all.filter(|name| !is_known(name)).cloned().collect();
                if unknown.is_empty() {
                    continue;
                }
                let is_sent = {
                    let holds = |value: &Range<usize>| self.reads_input_of(value, &names, &in_parts);
                    let of = Mark::holds_input;
                    self.is_put(put, &Wanted { names: &names, wholes: &[], of, holds: &holds, when_unsure: true })
                };
                if !is_sent {
                    continue;
                }
                for name in unknown {
                    // (A list which gets something more holds it, whatever it was before.)
                    if put.keys.is_empty() || put.is_one_more || self.is_made_here(&name) {
                        names.push(name);
                    } else {
                        in_parts.push(name);
                    }
                }
            }
            for call in &self.calls {
                if !call.path.is_empty() {
                    continue;
                }
                let Some(parameters) = self.source.functions.get(&call.method) else { continue };
                for (arg, parameter) in call.args.iter().zip(parameters) {
                    if !names.contains(parameter) && self.reads_input_of(arg, &names, &in_parts) {
                        names.push(parameter.clone());
                    }
                }
            }
            if names.len() + in_parts.len() == before {
                break;
            }
        }
        (names, in_parts)
    }

    /// The names which may stand for something the caller chose, besides the ones which hold what they sent : what somebody else
    /// hands to a function of the code is made of what they were given (`Users.get(g, g.req.body.id).then((user) => …)`,
    /// `Shops.withLock(g, g.req.body.id, async (shop) => …)`). A row by its look, and no text of the request.
    fn names_chosen_elsewhere(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            let before = names.len();
            let depends = |value: &Range<usize>| self.tainted(value) || self.source.names_any(value, &names);
            let mut found: Vec<String> = Vec::new();
            for (parameter, _) in self.handed.iter().filter(|(_, given)| depends(given)) {
                found.push(parameter.clone());
            }
            if !names.is_empty() {
                let of_them = |assignment: &&Assignment| self.source.names_any(&assignment.value, &names);
                for assignment in self.assignments.iter().filter(of_them) {
                    found.extend(self.source.names_given(assignment));
                }
            }
            for name in found {
                if !names.contains(&name) && !self.tainted.contains(&name) {
                    names.push(name);
                }
            }
            if names.len() == before {
                break;
            }
        }
        names
    }

    /// The names which hold rows the code was handed, and the caller did not choose. The parameters of the functions which are
    /// handed to somebody else together with a row, or with the key of one, are some of them : what they get is that row
    /// (`Shops.withLock(g, shop._id, async (fresh) => …)`). And what is taken out of such a list (`for (const one of run.servers)`).
    fn names_kept_elsewhere(&self) -> Vec<String> {
        let is_known = |path: &[String]| self.is_a_path_of(path, KEPT);
        let of_the_method = self.source.aliases.iter().filter(|(_, path)| is_known(path)).map(|(name, _)| name.clone());
        let of_an_object = self.source.given.iter().filter(|(at, path)| at.len() == 1 && is_known(path));
        let mut names: Vec<String> = of_the_method.chain(of_an_object.map(|(at, _)| at[0].clone())).collect();
        for (parameter, _) in &self.handed {
            let mut given = self.handed.iter().filter(|(name, _)| name == parameter).map(|(_, value)| value);
            if !names.contains(parameter)
                && !self.tainted.contains(parameter)
                && !self.chosen_elsewhere.contains(parameter)
                && given.any(|value| self.is_kept(value) || self.is_of_an_own_row(value) || self.is_of_a_new_row(value))
            {
                names.push(parameter.clone());
            }
        }
        if names.is_empty() && !self.source.given.iter().any(|(_, path)| is_known(path)) {
            return names;
        }
        for _ in 0..2 {
            let before = names.len();
            for assignment in &self.assignments {
                let holds_one = || {
                    let value = self.source.skip_casts(&assignment.value);
                    let is_an_object = self.source.at(value.start).is_some_and(|first| first.is("{"));
                    let is_of_a_known = |chain: &Chain| is_known(&chain.path);
                    !is_an_object
                        && flow::holds(self.source, &assignment.value, &names, &is_of_a_known, &|part| {
                            norm(part) == "id"
                        })
                };
                let mut given = self.names_of_row(assignment);
                given.retain(|name| {
                    !names.contains(name) && !self.tainted.contains(name) && !self.chosen_elsewhere.contains(name)
                });
                if !given.is_empty() && holds_one() {
                    names.extend(given);
                }
            }
            if names.len() == before {
                break;
            }
        }
        names
    }

    /// Whether a value is a row the code read or was handed, or the key of one (its own, or of what it belongs to), and nothing the
    /// caller sent says which one : `shop`, `String(shop._id)`, `order.shopId`. Only where that is known : any other value may have
    /// come a way nobody follows (`fields.get("id")`, `this.current`).
    fn is_kept(&self, value: &Range<usize>) -> bool {
        let Some(value) = self.without_its_brackets(&self.source.skip_casts(value)) else { return false };
        if self.is_chosen_by_the_caller(&value) {
            return false;
        }
        if let Some(given) = self.what_is_made_the_same(&value) {
            return self.is_kept(&given);
        }
        // `row.userId?._id || row.userId`
        for signs in [["||", "or"], ["??", "?:"]] {
            let parts = self.parts_between(&value, signs);
            if parts.len() > 1 {
                return parts.iter().all(|part| self.is_kept(part));
            }
        }
        let is_whole =
            |chain: &Chain| chain.tail == Tail::Path && self.source.significant(chain.tokens.end) >= value.end;
        let Some(chain) = self.source.chain_at(value.start).filter(|chain| is_whole(chain)) else { return false };
        let first = norm(&self.source.tokens[value.start].text);
        let is_of_a_kept_one = self.is_a_path_of(&chain.path, KEPT);
        // (`message.userId` of an object which was handed over with it.)
        let is_all_of_it = chain.tokens.len() == 1
            || (is_of_a_kept_one && chain.path[3..].iter().all(|part| part.starts_with(OF_A_TABLE)));
        let is_a_key =
            || chain.path.last().is_some_and(|last| last.ends_with("id") || self.is_the_key_of_a_table(last));
        (is_of_a_kept_one || self.rows.contains(&first) || self.kept_elsewhere.contains(&first))
            && (is_all_of_it || is_a_key())
    }

    /// Whether a path stands for something the caller sent, or chose.
    fn is_a_path_of_input(&self, path: &[String]) -> bool {
        OF_INPUT.iter().chain(&REQUEST_INPUTS).any(|part| self.is_a_path_of(path, part))
    }

    /// Whether a path stands for something of the request, by the word it has there : `g.req.*kept`.
    fn is_a_path_of(&self, path: &[String], what: &str) -> bool {
        path.len() > 2 && path[0] == self.root() && path[1] == "req" && path[2] == what
    }

    /// Whether a value says which row a call reaches by what the caller sent, as far as the code tells.
    fn is_chosen_by_the_caller(&self, value: &Range<usize>) -> bool {
        self.tainted(value) || self.source.names_any(value, &self.chosen_elsewhere)
    }

    /// The names which hold what the caller sent as it is, after it was read from a text or copied.
    fn names_as_it_is(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for _ in 0..2 {
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if let [name] = given.as_slice()
                    && !names.contains(name)
                    // (`url += id` : a text with it in it is something else.)
                    && !(assignment.is_put_into && assignment.operator.is_some())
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
            // `Tables.WALLETS`, `Constants.tables.wallets` : the class is the first name. `WALLETS` alone has none.
            let mut first = at;
            let mut holder = None;
            while first >= 2
                && super::reader::is_link(&self.source.tokens[first - 1])
                && self.source.tokens[first - 2].kind == Kind::Ident
            {
                first -= 2;
                holder = Some(self.source.tokens[first].text.as_str());
            }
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
            itself: None,
            secret: None,
            only_reads: false,
            names_whose: false,
            stored: None,
        });
        let last = self.issues.len() - 1;
        &mut self.issues[last]
    }

    /// A severity made one step worse when the code answers without a token.
    fn worse_when_public(&self, severity: &'static str, at: usize) -> &'static str {
        if !self.is_open_to_anybody_at(at) {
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
                // `const { setUp } = await this.known(g);` : what a method gives beside the secret.
                let of_a_call = self.ran.iter().find(|ran| {
                    ran.tokens.start == self.source.skip_casts(&assignment.value).start
                        && self.source.significant(ran.tokens.end) >= assignment.value.end
                });
                let secret_keys = of_a_call.and_then(|ran| ran.followed.gives.secret_keys.as_ref());
                let is_beside_it = |name: &String| {
                    let key = keys.iter().find(|(_, local)| norm(local) == *name).map(|(key, _)| norm(key));
                    let key = key.or_else(|| assignment.key.clone());
                    secret_keys.zip(key).is_some_and(|(secrets, key)| !secrets.contains(&key))
                };
                let mut given = self.source.names_given(assignment);
                given.retain(|name| !is_of_a_setting(name) && !is_beside_it(name));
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
                let tokens = self.source.chains_in(&args).iter().any(|chain| is_a_token(&root, &chain.path))
                    || self.source.chains_in_strings(&args).iter().any(|path| is_a_token(&root, path));
                let secrets = args.clone().any(|at| {
                    let token = &self.source.tokens[at];
                    token.kind == Kind::Ident && {
                        let name = norm(&token.text);
                        secret_words.iter().any(|word| name.contains(word.as_str()))
                            && !NOT_A_SECRET.iter().any(|word| name.contains(word))
                            // (`!!secret` : whether there is one.)
                            && !self.is_asked_for_a_yes(&(at..at + 1))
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

    /// The value of a key in the objects which say where a table is and go into a call : the `collection` of `place` for
    /// `query({ ...this.place, find })`, `query(place)`. With their holders, the names which may stand for one of another class :
    /// `query({ ...Tables.orders, find })`.
    fn in_places_of_tables(&self, range: &Range<usize>, key: &str) -> (Option<Range<usize>>, Vec<(&str, &str)>) {
        let tokens = &self.source.tokens;
        let mut of_others = Vec::new();
        for at in range.clone().filter(|at| tokens[*at].kind == Kind::Ident) {
            // (Neither a key nor the value of one : `{ place: 5 }`, `{ find: place }`.)
            let is_below = at > 1 && super::reader::is_link(&tokens[at - 1]);
            let start = if is_below { at - 2 } else { at };
            let is_of_a_key = |sign: usize| [":", "=>"].iter().any(|colon| self.source.is_punct(sign, colon));
            if is_of_a_key(at + 1) || self.source.significant_before(start).is_some_and(is_of_a_key) {
                continue;
            }
            let holder = is_below.then(|| tokens[start].text.as_str());
            if holder.is_none_or(|holder| self.source.is_itself(&norm(holder))) {
                let place = self.source.place_of_a_table(&norm(&tokens[at].text), &self.part.within);
                let entries = place.and_then(|place| self.source.entries(place)).unwrap_or_default();
                if let Some(entry) = entries.into_iter().find(|entry| entry.key.as_deref() == Some(key)) {
                    return (Some(entry.value), Vec::new());
                }
            } else if let Some(holder) = holder {
                of_others.push((holder, tokens[at].text.as_str()));
            }
        }
        (None, of_others)
    }

    /// The texts of a key in these objects, the ones of the utility classes too. None when none of them has it.
    fn texts_in_places_of_tables(&self, range: &Range<usize>, key: &str) -> Option<Vec<String>> {
        let (value, of_others) = self.in_places_of_tables(range, key);
        if let Some(value) = value {
            return Some(self.texts_in(&value));
        }
        let library = self.part.follow.map(Follow::library)?;
        of_others.into_iter().find_map(|(holder, name)| library.texts_of_a_place(self.part.names, holder, name, key))
    }

    /// The tables a call of `g.sys.db` names, among `tables`.
    fn names_table<'t, T>(&self, call: &Call, tables: &'t [T], table_of: impl Fn(&T) -> &str) -> Option<&'t T> {
        let args = call.all_args();
        let mut texts = self.texts_in(&args);
        texts.extend(self.texts_in_places_of_tables(&args, "collection").unwrap_or_default());
        tables.iter().find(|table| {
            let name = table_of(table);
            texts.iter().any(|text| crate::security::rules::same_collection(text, name))
        })
    }

    /// Whether an aggregate gives rows with their column of passwords : not one which counts or groups them, nor one which
    /// names the columns it gives.
    fn gives_whole_rows(&self, range: &Range<usize>, password: &str) -> bool {
        const WORKS_OUT: [&str; 8] =
            ["$group", "$count", "$bucket", "$bucketauto", "$sortbycount", "$collstats", "$indexstats", "$replaceroot"];
        let tokens = &self.source.tokens;
        let word = |at: usize| match tokens[at].kind {
            Kind::Ident => tokens[at].text.to_lowercase(),
            Kind::Str if tokens[at].is_literal() => tokens[at].value.trim_start_matches('\\').to_lowercase(),
            _ => String::new(),
        };
        let mentions = |text: &str| range.clone().any(|at| word(at) == text);
        if mentions("$$root") {
            return true;
        }
        if WORKS_OUT.iter().any(|stage| mentions(stage)) {
            return false;
        }
        let Some(project) = range.clone().find(|at| word(*at) == "$project") else { return true };
        // `{ $project: { password: 0 } }` leaves it out, `{ $project: { name: 1 } }` too, `{ $project: { address: 0 } }` does not.
        let mut stage = self.source.value_after(project + 1);
        let leaves_out = stage.clone().any(|at| {
            ["0", "false", "False"].contains(&tokens[at].text.as_str())
                && at.checked_sub(1).is_some_and(|before| [":", "=>", ","].iter().any(|sign| tokens[before].is(sign)))
        });
        let names_it = stage.any(|at| word(at) == password.to_lowercase());
        names_it != leaves_out
    }

    /// The rows of a users table read with every column : the password hashes go wherever the rows go.
    fn users_tables(&mut self) {
        if self.context.users_tables.is_empty() {
            return;
        }
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db().filter(|(_, method)| READS.contains(method)) {
            // In a method of a utility class : only when the rows are the answer of the API which calls it. The class
            // itself is told once, by its own scan.
            if self.part.place.is_some() && !(self.part.answers && self.is_given_back(call.tokens.start)) {
                continue;
            }
            let Some(users) = self.names_table(call, &self.context.users_tables, |users| &users.table) else {
                continue;
            };
            let range = self.call_with_builders(call);
            if method == "aggregate" && !self.gives_whole_rows(&range, &users.password_column) {
                continue;
            }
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
            let is_an_answer = matches!(self.unit.role, Role::CustomApi | Role::PostHook);
            let severity = self.worse_when_public(if is_an_answer { "HIGH" } else { "MEDIUM" }, call.tokens.start);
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
            let is_select = (token.kind == Kind::Ident && norm(plain(&token.text)) == "select")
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
        // `query({ ...users, find })` with `users = { …, collection: 'users', select: 'name,email' }`
        self.texts_in_places_of_tables(range, "select").map(|texts| texts.join(","))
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
            let severity = self.worse_when_public("HIGH", call.tokens.start);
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
        let severity = self.worse_when_public("CRITICAL", call.tokens.start);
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

    /// The value of a key of a call : `find: …`, `find=…`, `Find = …`, `Find: …`, `.find(…)`, `"find" => …`. The one of the
    /// object which says where the table is, when the call itself has none.
    fn value_of_key(&self, range: &Range<usize>, key: &str) -> Option<Range<usize>> {
        self.value_of_key_in(range, key).or_else(|| self.in_places_of_tables(range, key).0)
    }

    fn value_of_key_in(&self, range: &Range<usize>, key: &str) -> Option<Range<usize>> {
        let tokens = &self.source.tokens;
        for at in range.clone() {
            let token = &tokens[at];
            let named = (token.kind == Kind::Ident && norm(plain(&token.text)) == key)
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
        // (`let find = { ...body.find }; find = { userId: me };`)
        let is_given_anew = self.name_alone(value).filter(|name| self.as_it_is.contains(name)).is_some_and(|name| {
            let puts = self.puts_which_count(&name, value.start);
            let mut whole = puts.iter().filter(|put| put.keys.is_empty() && !put.is_filled).peekable();
            whole.peek().is_some() && !whole.any(|put| self.is_as_it_is(&put.value, &self.as_it_is))
        });
        !is_given_anew && self.is_as_it_is(value, &self.as_it_is)
    }

    /// Whether a value is what the caller sent as it is, by the names which hold that.
    fn is_as_it_is(&self, value: &Range<usize>, names: &[String]) -> bool {
        let root = self.root();
        let value = self.source.skip_casts(value);
        // `{ ...g.req.body.find }` : a copy.
        if let Some([Entry { key: None, value }]) = self.source.entries(&value).as_deref() {
            return self.is_as_it_is(value, names);
        }
        // `typeof find === 'object' ? find : {}` : one of the two.
        if let Some((yes, no)) = self.source.choice(&value) {
            return self.is_as_it_is(&yes, names) || self.is_as_it_is(&no, names);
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
                let reads =
                    ["parse", "loads", "jsondecode", "decode", "deserialize", "unmarshal", "fromjson", "readtree"]
                        .contains(&method.as_str())
                        && args.first().is_some_and(|arg| self.sends_a_text(arg, &[]));
                // `Object.assign({}, find)`, `structuredClone(find)` : the same under another name.
                let is_empty = |arg: &Range<usize>| self.source.entries(arg).is_some_and(|entries| entries.is_empty());
                let mut copied = args.iter().filter(|arg| !is_empty(arg));
                let is_copied = COPIES.contains(&method.as_str())
                    && copied.next().is_some_and(|arg| self.is_as_it_is(arg, names))
                    && copied.next().is_none();
                reads || is_copied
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
        let mut found = Vec::new();
        for (call, method) in self.calls_of_db() {
            if !(READS.contains(&method) || WRITES.contains(&method)) {
                continue;
            }
            let range = self.call_with_builders(call);
            // What the rows are found by. (The person in what is written says who changed a row, not whose it is.)
            let by =
                self.value_of_key(&range, "find").or_else(|| self.value_of_key(&range, "id")).unwrap_or(range.clone());
            let changed = self.filter_changed_in_its_object(call);
            let is_left_out = changed.unwrap_or_else(|| self.is_left_out_by_the_caller(&by));
            let is_about_the_person = changed.is_some() || self.is_about_the_person(&by);
            let person_filter = (is_about_the_person && !is_left_out) || self.is_of_a_new_row(&by);
            if let Some(owned) = self.names_table(call, &self.context.owned_tables, |owned| &owned.table)
                && !person_filter
            {
                let names_whose = self.says_whose(&by, &owned.owner_column);
                // A save makes a row and reaches no other one. Whose the new one is, another rule asks.
                let reaches_others = method != "savesingleormultiple"
                    && !self.opens_every_row_at(call.tokens.start)
                    && !self.is_found_by_its_secret(call, &range)
                    && !self.is_a_row_the_code_chose(&by, &owned.owner_column)
                    && !(READS.contains(&method) && self.is_checked_for_its_owner(&call.tokens))
                    && (names_whose || !self.gives_no_row_away(call, method));
                if reaches_others {
                    let of_whom = OfWhom { owned: owned.clone(), is_left_out, names_whose };
                    found.push((call.clone(), WRITES.contains(&method), Some(of_whom)));
                }
                continue;
            }
            // An id the caller sends, and nothing in the code knows who the caller is.
            let id_from_request = BY_ID.contains(&method)
                && self
                    .value_of_key(&range, "id")
                    .map_or_else(|| self.tainted(&call.all_args()), |id| self.tainted(&id));
            if id_from_request && !self.reads_person_at(call.tokens.start) {
                found.push((call.clone(), WRITES.contains(&method), None));
            }
        }
        for (call, writes, owned) in found {
            match owned {
                Some(OfWhom { owned, is_left_out, names_whose }) => {
                    let severity = self.worse_when_public("HIGH", call.tokens.start);
                    let checks_person = self.checks_person_at(call.tokens.start);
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
                    if is_left_out {
                        issue.evidence.push(("Up to the caller".to_owned(), LEFT_OUT.to_owned()));
                    }
                    issue.only_reads = !writes;
                    issue.names_whose = names_whose;
                    if checks_person {
                        issue.weighs_less(CHECKS_THE_PERSON);
                    }
                }
                None => {
                    let severity = self.worse_when_public(if writes { "HIGH" } else { "MEDIUM" }, call.tokens.start);
                    let by = self.columns_the_row_of_an_id_was_found_by(&call);
                    let (title, description) = if by.is_empty() {
                        (
                            format!("The code {} any row by an id the caller sends", if writes { "changes" } else { "reads" }),
                            "The id comes from the request and nothing in the code knows who the caller is (g.req.auth is never read) : a caller walks the ids and reaches the rows of everybody (an insecure direct reference to an object).".to_owned(),
                        )
                    } else {
                        let by = by.iter().map(|column| format!("\"{column}\"")).collect::<Vec<_>>().join(", ");
                        (
                            format!(
                                "The code {} any row it finds by {by} of the request",
                                if writes { "changes" } else { "reads" }
                            ),
                            format!(
                                "The row is found by {by}, which the caller sends, and nothing in the code knows who the caller is (g.req.auth is never read, no secret of the row is asked for) : whoever knows {by} of somebody else reaches their row."
                            ),
                        )
                    };
                    self.found(
                        "CODE_ID_FROM_REQUEST",
                        severity,
                        call.tokens.start,
                        call.tokens.end,
                        title,
                        description,
                        "Check that the row belongs to the caller : put the owner into the filter (find: { owner_id: g.req.auth.<identity>.<id> }), which is ANDed onto the id.".to_owned(),
                    );
                }
            }
        }
    }

    /// Whether a call keeps to one row the code has, or to what belongs to one, and the caller sent nothing which says which :
    /// `id: row._id` of a row the code read, or was handed, `find: { shopId: shop._id, … }`, `find: { userId: order.userId }`.
    /// Where that one was read is where the rule asks whose it is.
    fn is_a_row_the_code_chose(&self, by: &Range<usize>, owner_column: &str) -> bool {
        let owner = norm(owner_column);
        let refers = |key: &str| {
            !key.starts_with('$') && (key == owner || key.ends_with("id") || self.is_the_key_of_a_table(key))
        };
        let by = self.source.skip_casts(by);
        match self.source.entries(&by) {
            Some(entries) => {
                entries.iter().any(|entry| entry.key.as_deref().is_some_and(refers) && self.is_kept(&entry.value))
            }
            None => {
                // `find` of a method which was handed `{ _id: shop._id }`
                let name = self.source.at(by.start).filter(|name| name.kind == Kind::Ident && by.len() == 1);
                let is_by_its_key = name.map(|name| norm(&name.text)).is_some_and(|name| {
                    self.source.given.iter().any(|(at, path)| {
                        matches!(at.as_slice(), [of, key] if *of == name && refers(key))
                            && self.is_a_path_of(path, KEPT)
                    })
                });
                is_by_its_key || self.is_kept(&by)
            }
        }
    }

    /// Whether a call tells how many rows there are, or whether there is one, and gives none of them to anybody.
    fn gives_no_row_away(&self, call: &Call, method: &str) -> bool {
        method == "count" || (READS.contains(&method) && self.is_only_asked_about(&call.tokens))
    }

    /// Whether the caller says whose rows a call looks at, or which one : `{ userId: g.req.body.userId }`, `{ _id: g.req.body.id }`,
    /// a filter of theirs. A name which nobody may have twice says neither (`{ name: g.req.body.name }`).
    fn says_whose(&self, by: &Range<usize>, owner_column: &str) -> bool {
        let by = self.source.skip_casts(by);
        if !self.tainted(&by) {
            return false;
        }
        let owner = norm(owner_column);
        // (`$or`, as it is written and by its norm.)
        let is_whose = |key: &str| {
            ["and", "expr", "nor", "not", "or", "where"].contains(&key.trim_start_matches('$'))
                || key == owner
                || self.is_the_key_of_a_table(key)
        };
        if let Some(entries) = self.source.entries(&by) {
            return entries.iter().any(|entry| {
                self.tainted(&entry.value)
                    && match entry.key.as_deref() {
                        Some(key) => is_whose(key),
                        None => self.says_whose(&entry.value, owner_column),
                    }
            });
        }
        // What a method is handed : by the keys its caller gave it.
        let name = self.source.at(by.start).filter(|name| name.kind == Kind::Ident && by.len() == 1);
        let Some(name) = name.map(|name| norm(&name.text)) else { return true };
        let is_sent = |path: &[String]| self.is_a_path_of_input(path);
        let keys = self.source.given.iter().filter(|(at, path)| at.len() > 1 && at[0] == name && is_sent(path));
        let keys: Vec<&str> = keys.map(|(at, _)| at[1].as_str()).collect();
        keys.is_empty() || keys.into_iter().any(is_whose)
    }

    /// What the row was found by whose id a call is given, when the caller did not send the id itself : `email` of
    /// `Users.find({ email: g.req.body.email })`. As the code writes it.
    fn columns_the_row_of_an_id_was_found_by(&self, call: &Call) -> Vec<String> {
        let Some(id) = self.value_of_key(&self.call_with_builders(call), "id") else { return Vec::new() };
        let mut found: Vec<String> = Vec::new();
        for (read, _) in self.calls_of_db().filter(|(_, method)| READS.contains(method)) {
            let rows = self.names_of_the_rows_of(std::slice::from_ref(&read.tokens));
            if !self.source.names_any(&id, &rows) {
                continue;
            }
            let find =
                self.value_of_key(&self.call_with_builders(read), "find").map(|find| self.source.skip_casts(&find));
            for entry in find.and_then(|find| self.source.entries(&find)).unwrap_or_default() {
                let Some(key) = entry.key.filter(|_| self.tainted(&entry.value)) else { continue };
                let key = self.as_written(&key, &[]);
                if !found.contains(&key) {
                    found.push(key);
                }
            }
        }
        found
    }

    /// The names which hold the person, or an object with the person in it (`me = g.req.auth.authAMDB._id`, `find = {
    /// user_id: me }`, `find.user_id = me`), and the parts of the request the code puts the person into. From the names which
    /// are known to.
    fn names_about(
        &self,
        known: &[String],
        wholes: &[String],
        of: fn(&Mark) -> bool,
    ) -> (Vec<String>, Vec<Vec<String>>) {
        let root = self.root();
        let functions = self.functions_of_the_code().into_iter();
        let functions = functions.filter_map(|function| self.returned_by(&function).map(|given| (function, given)));
        let functions: Vec<(String, Rc<Vec<Range<usize>>>)> = functions.collect();
        let mut names = known.to_vec();
        let mut scoped: Vec<Vec<String>> = Vec::new();
        for _ in 0..3 {
            let before = names.len();
            for (name, put) in self.puts().in_order() {
                // (A field of the instance is known by its name : `this.me`.)
                let name = objects::name_of_a_field(name);
                let is_a_function = || functions.iter().any(|(function, _)| function == name);
                if put.is_all() && is_a_function() && self.source.body_of_a_function(&put.value).is_some() {
                    continue;
                }
                // (What an object gets by one name it has by the others too.)
                let others = if put.is_all() { Rc::default() } else { self.other_names_of(name) };
                let is_surely_it = |other: &&names::OtherName| {
                    self.other_names_of(&other.name).iter().any(|one| one.name == name && one.is_sure)
                };
                let others = others.iter().filter(is_surely_it).map(|other| other.name.as_str());
                let is_known = |name: &str| name == root || names.iter().any(|known| known == name);
                let unknown: Vec<String> =
                    std::iter::once(name).chain(others).filter(|name| !is_known(name)).map(str::to_owned).collect();
                if unknown.is_empty() {
                    continue;
                }
                // `find.user_id = me` : the object holds the person now.
                let is_theirs = {
                    let holds = |value: &Range<usize>| self.is_about_these(value, &names, wholes, &scoped, of);
                    self.is_put(put, &Wanted { names: &names, wholes, of, holds: &holds, when_unsure: false })
                };
                if is_theirs {
                    names.extend(unknown);
                }
            }
            // `const mine = () => ({ userId: me });` : a function is what it gives, and not whom it speaks of.
            for (function, given) in &functions {
                let called = format!("{function}(");
                let is_theirs = !names.contains(&called)
                    && given.iter().any(|value| self.is_about_these(value, &names, wholes, &scoped, of));
                if is_theirs {
                    names.push(called);
                }
            }
            // The parameter of a function of the code is theirs when every call gives them, or nothing.
            for (name, arguments) in self.puts().parameters() {
                let is_nothing = |value: &Range<usize>| {
                    let value = self.source.skip_casts(value);
                    value.len() == 1 && NOTHING.contains(&self.source.tokens[value.start].text.as_str())
                };
                let mut given = arguments.iter().filter(|value| !is_nothing(value)).peekable();
                let is_theirs = !names.contains(name)
                    && given.peek().is_some()
                    && given.all(|value| self.is_about_these(value, &names, wholes, &scoped, of));
                if is_theirs {
                    names.push(name.clone());
                }
            }
            for assignment in &self.assignments {
                let Some(chain) = assignment.chain.as_ref().filter(|chain| chain.path.len() > 1) else { continue };
                if chain.path[0] == root
                    && !scoped.contains(&chain.path)
                    && self.is_about_these(&assignment.value, &names, wholes, &scoped, of)
                {
                    scoped.push(chain.path.clone());
                }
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
        self.is_about(range, &self.person, &self.scoped) || self.is_of_an_own_row(range)
    }

    /// Whether a range reads the person of a token : `g.req.auth.authAMDB._id`, or a name which stands for it.
    fn mentions_the_person(&self, range: &Range<usize>) -> bool {
        self.reads_a_path(range, |path| path[2] == "auth" && path.get(3).is_none_or(|part| part != OWN && part != NEW))
    }

    /// Whether a range reads a path of the request `is_wanted` is true for, in its code or in the code of its strings.
    fn reads_a_path(&self, range: &Range<usize>, is_wanted: fn(&[String]) -> bool) -> bool {
        let is_one = |path: &[String]| path.len() > 2 && path[0] == self.root() && path[1] == "req" && is_wanted(path);
        self.source.chains_in(range).iter().any(|chain| is_one(&chain.path))
            || self.source.chains_in_strings(range).iter().any(|path| is_one(path))
    }

    /// Whether a range holds something of a row which is the caller's own, where that is proven.
    fn is_of_an_own_row(&self, range: &Range<usize>) -> bool {
        self.reads_a_path(range, |path| path[2] == "auth" && path.get(3).is_some_and(|part| part == OWN))
            || self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && ran.followed.gives.mark.holds_own_row())
            || self.own.iter().any(|row| {
                let is_of_it = self.speaks_of_a_row(range, row)
                    || (!row.scoped.is_empty() && self.is_about(range, &[], &row.scoped))
                    || (!row.ids.is_empty()
                        && self
                            .source
                            .chains_in(range)
                            .iter()
                            .any(|chain| row.ids.iter().any(|id| chain.path.starts_with(id))));
                is_of_it && self.runs_behind(range.start, &row.behind)
            })
    }

    /// Whether a range speaks of a row of the person, or of something the code took out of it.
    fn speaks_of_a_row(&self, range: &Range<usize>, row: &Own) -> bool {
        let holds = |value: &Range<usize>| self.speaks_of_a_row(value, row);
        self.speaks_of(
            range,
            &Wanted {
                names: &row.names,
                wholes: &row.wholes,
                of: Mark::holds_own_row,
                holds: &holds,
                when_unsure: false,
            },
        )
    }

    /// Whether a range holds the key of a row which was made a moment ago.
    fn is_of_a_new_row(&self, range: &Range<usize>) -> bool {
        let holds = |value: &Range<usize>| self.is_of_a_new_row(value);
        let of = Mark::holds_a_new_row;
        let wanted = Wanted { names: &self.seen.new_names, wholes: &[], of, holds: &holds, when_unsure: false };
        self.reads_a_path(range, |path| path[2] == "auth" && path.get(3).is_some_and(|part| part == NEW))
            || self.speaks_of(range, &wanted)
            || self.source.names_any(range, &self.new_rows)
            || (!self.created.is_empty() && self.source.chains_in(range).iter().any(|chain| self.is_a_new_key(chain)))
            || self.is_the_key_of_a_new_row(range)
    }

    /// Whether every row may be reached at a place : only persons with a right come there, or a sender the code checked, who
    /// speaks for all of its customers.
    fn opens_every_row_at(&self, at: usize) -> bool {
        self.runs_behind(at, &self.guarded) || self.runs_behind(at, &self.signed)
    }

    /// Whether a range holds nothing the caller sent but what stands in a row of their own.
    fn is_only_of_an_own_row(&self, range: &Range<usize>) -> bool {
        self.own
            .iter()
            .any(|row| self.holds_only(range, &row.compared, &row.ids) && self.runs_behind(range.start, &row.behind))
    }

    /// Whether a range names one of `names`, or one of the `ids` of the request, and nothing else in it comes from there.
    fn holds_only(&self, range: &Range<usize>, names: &[String], ids: &[Vec<String>]) -> bool {
        let is_one = |at: usize| {
            self.source.names_any(&(at..at + 1), names)
                || (!ids.is_empty()
                    && self.source.chain_at(at).is_some_and(|chain| {
                        chain.tokens.start == at && ids.iter().any(|id| chain.path.starts_with(id))
                    }))
        };
        if !range.clone().any(is_one) {
            return false;
        }
        let others: Vec<String> = self.tainted.iter().filter(|name| !names.contains(name)).cloned().collect();
        // What is left without `user._id` : a name of a row stands for the part of the request it was found by.
        let mut start = range.start;
        let mut is_only = true;
        for at in range.clone().filter(|at| is_one(*at)) {
            if let Some(chain) = self.source.chain_at(at).filter(|_| at >= start) {
                is_only &= !self.reads_input(&(start..at), &others);
                // `user.name.concat(g.req.body.name)`
                if let Tail::Call { args, .. } = &chain.tail {
                    is_only &= !args.iter().any(|arg| self.reads_input(arg, &others));
                }
                start = chain.tokens.end;
            }
        }
        is_only && !self.reads_input(&(start.min(range.end)..range.end), &others)
    }

    /// Whether the code knows at a place who the caller is : by a token anywhere, by what they proved before.
    fn reads_person_at(&self, at: usize) -> bool {
        self.reads_person
            || self.runs_behind(at, &self.known)
            || self.runs_behind(at, &self.signed)
            || self.own.iter().any(|row| self.runs_behind(at, &row.behind))
    }

    /// Whether anybody at all gets to a place of the code : the API asks for no token, and nothing before it checked a signature,
    /// a password or a secret of a row.
    pub(super) fn is_open_to_anybody_at(&self, at: usize) -> bool {
        self.unit.public
            && !self.runs_behind(at, &self.known)
            && !self.runs_behind(at, &self.signed)
            && !self.own.iter().any(|row| self.runs_behind(at, &row.behind))
    }

    /// Whether the code decides something by who the caller is, as far as it is known at a place.
    fn checks_person_at(&self, at: usize) -> bool {
        self.checks_person
            || self.runs_behind(at, &self.known)
            || self.runs_behind(at, &self.signed)
            || (self.checks_own && self.own.iter().any(|row| self.runs_behind(at, &row.behind)))
    }

    fn is_about(&self, range: &Range<usize>, names: &[String], scoped: &[Vec<String>]) -> bool {
        self.is_about_these(range, names, &[], scoped, Mark::holds_person)
    }

    /// Whether a range holds the person, or something of the rows whose names are `wholes`.
    fn is_about_these(
        &self,
        range: &Range<usize>,
        names: &[String],
        wholes: &[String],
        scoped: &[Vec<String>],
        of: fn(&Mark) -> bool,
    ) -> bool {
        let holds = |value: &Range<usize>| self.is_about_these(value, names, wholes, scoped, of);
        self.mentions_the_person(range)
            || self.speaks_of(range, &Wanted { names, wholes, of, holds: &holds, when_unsure: false })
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
            || self.asks_somewhere(&|range| self.is_about(range, &self.person, &self.scoped))
    }

    /// Whether the code decides something by what `is_about` is true for.
    fn asks_somewhere(&self, is_about: &dyn Fn(&Range<usize>) -> bool) -> bool {
        self.what_may_run().into_iter().flatten().any(|at| {
            ASKS.iter().any(|word| self.source.tokens[at].is_name(word))
                && self.source.condition_after(at).is_some_and(|condition| self.asks_for(&condition, is_about))
        }) || self.calls.iter().any(|call| {
            call.path.is_empty() && DEMANDS.contains(&call.method.as_str()) && self.asks_for(&call.all_args(), is_about)
        })
    }

    /// Whether a condition asks who the person is, and not only whether there is one.
    fn asks_for(&self, condition: &Range<usize>, is_about: &dyn Fn(&Range<usize>) -> bool) -> bool {
        // `if (!AccessUtils.isAdmin(g))`
        let asks_a_class =
            self.ran.iter().any(|ran| condition.contains(&ran.tokens.start) && ran.followed.gives.reads_person);
        if asks_a_class {
            return true;
        }
        if !is_about(condition) {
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
            if is_told || self.checks_person_at(call.tokens.start) {
                continue;
            }
            let named = if self.is_about_the_person(&range) { None } else { self.owner_of_the_request(&range) };
            let of_a_new_row = || self.owner_of_a_new_row(&range).filter(|_| writes);
            if let Some(name) = named.or_else(of_a_new_row) {
                found.push((call.tokens.clone(), writes, name));
            }
        }
        for (tokens, writes, name) in found {
            let severity = self.worse_when_public(if writes { "HIGH" } else { "MEDIUM" }, tokens.start);
            // (A secret of a row says whose that row is, and nothing about this one.)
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

    /// Whether a name says whose a row is.
    fn is_an_owner(&self, name: &str) -> bool {
        let name = norm(name);
        OWNER_NAMES.contains(&name.as_str())
            || self.context.owned_tables.iter().any(|owned| norm(&owned.owner_column) == name)
    }

    /// The column which says whose a new row is, when the caller says it : in the object a write is given, under a name or handed
    /// to a method too (`const order = { userId: g.req.body.userId }; await Orders.add(g, order);`), and where the caller can take
    /// the place of the person (`userId: g.req.body.userId || me`).
    fn owner_of_a_new_row(&self, range: &Range<usize>) -> Option<String> {
        let data = self.source.skip_casts(&self.value_of_key(range, "savedata")?);
        let is_theirs_to_say = |value: &Range<usize>| {
            if self.is_whom_a_right_lets_name(value) || self.is_only_of_an_own_row(value) {
                return false;
            }
            if self.is_about_the_person(value) { self.is_left_out_by_the_caller(value) } else { self.tainted(value) }
        };
        let in_an_object = |object: &Range<usize>| {
            let entries = self.source.entries(&self.source.skip_casts(object))?;
            let is_it = |entry: &Entry| {
                entry.key.as_deref().is_some_and(|key| self.is_an_owner(key)) && is_theirs_to_say(&entry.value)
            };
            let key = entries.into_iter().find(is_it)?.key?;
            Some(self.as_written(&key, &[]))
        };
        if let Some(owner) = in_an_object(&data) {
            return Some(owner);
        }
        let name = self.source.at(data.start).filter(|name| name.kind == Kind::Ident && data.len() == 1)?;
        let name = norm(&name.text);
        let handed = self.source.given.iter().find(|(key, path)| {
            matches!(key.as_slice(), [of, column] if *of == name && self.is_an_owner(column))
                && self.is_a_path_of_input(path)
        });
        if let Some((key, _)) = handed {
            return Some(self.as_written(&key[1], &[]));
        }
        let mut made = self.assignments.iter().filter(|one| self.gives_all_to(one, &name));
        made.find_map(|assignment| in_an_object(&assignment.value))
    }

    /// The name of an owner a range takes from the request, as written : `userId` of `userId: g.req.body.id`, of `id:
    /// g.req.body.userId`, of `{ userId }`.
    fn owner_of_the_request(&self, range: &Range<usize>) -> Option<String> {
        let root = self.root();
        let is_owner = |name: &str| self.is_an_owner(name);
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
                    Kind::Ident => plain(&token.text),
                    Kind::Str if token.is_literal() => token.value.as_str(),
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
                self.tainted(&value).then(|| name.to_owned())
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
        for at in self.what_may_run().into_iter().flatten() {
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
        // `let sql = 'SELECT …'; if (name) sql += ` AND name = '${name}'`;` : a text which gets more, piece by piece.
        for (name, put) in self.puts().in_order() {
            let adds =
                put.is_one_more || put.is_filled || self.source.names_any(&put.value, std::slice::from_ref(name));
            if adds
                && self.is_a_name_of_sql(name)
                && !self.never_runs(put.value.start)
                && self.sends_a_text(&put.value, &[])
                && !statements.iter().any(|known| known.contains(&put.value.start))
            {
                statements.push(self.enclosing_statement(put.value.start));
            }
        }
        for statement in statements {
            let severity = self.worse_when_public("CRITICAL", statement.start);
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

    /// Whether a name is given the text of a statement, or a list of such texts : `sql` of `let sql = 'SELECT … FROM …';`.
    fn is_a_name_of_sql(&self, name: &str) -> bool {
        self.puts().of_a_name(name).any(|put| {
            let value = self.source.trimmed(put.value.clone());
            let Some(first) = self.source.at(value.start).filter(|_| !value.is_empty()) else { return false };
            // (Not `rows` of `rows = query('SELECT …')`.)
            let depth = if first.is("[") || first.is("(") { first.depth + 1 } else { first.depth };
            value.clone().any(|at| {
                let token = &self.source.tokens[at];
                token.depth <= depth && token.kind == Kind::Str && looks_like_sql(&token.value)
            })
        })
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
            let command = self.programs().is_command(call, self.unit.family);
            let eval = is_eval(call, self.source);
            if !(command || eval) || self.programs().is_own(call) {
                continue;
            }
            let statement = self.enclosing_statement(call.tokens.start);
            let cleans = if command { flow::CLEANS_A_COMMAND } else { &[] };
            let tainted = self.sends_a_text(&call.all_args(), cleans) || self.sends_a_text(&statement, cleans);
            found.push((call.tokens.start, call.tokens.end, command, tainted));
        }
        // `require('child_process').exec(…)`
        for (start, call) in self.programs().called_on_their_module(self.source, &self.calls) {
            let statement = self.enclosing_statement(start);
            let tainted = self.sends_a_text(&call.all_args(), flow::CLEANS_A_COMMAND)
                || self.sends_a_text(&statement, flow::CLEANS_A_COMMAND);
            found.push((start, call.tokens.end, true, tainted));
        }
        // What a method runs whatever it is given is told by the scan of its class.
        let of_a_method = self.part.place.is_some();
        for (start, end, command, tainted) in found.into_iter().filter(|(.., tainted)| *tainted || !of_a_method) {
            let severity = if tainted { self.worse_when_public("CRITICAL", start) } else { "MEDIUM" };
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
        let mut stored: Vec<(usize, usize, Stored)> = Vec::new();
        for call in &self.calls {
            let url = is_url_call(call, self.unit.family);
            let file = is_file_call(call, self.unit.family) || self.programs().is_of_a_file(call);
            if !(url || file) {
                continue;
            }
            let target = if call.method == "callexternalapi" {
                self.value_of_key(&self.call_with_builders(call), "url").unwrap_or_else(|| call.all_args())
            } else {
                call.args.first().cloned().unwrap_or_else(|| call.all_args())
            };
            // The server looks where the address leads, and refuses its own network.
            let is_held_to_the_internet = url
                && self
                    .value_of_key(&self.call_with_builders(call), "onlypublicaddresses")
                    .is_some_and(|value| self.source.tokens[value].iter().any(|token| token.is_name("true")));
            let is_open = if url {
                !is_held_to_the_internet
                    && self.sends_a_text(&target, flow::CLEANS_AN_ADDRESS)
                    && !self.has_a_host_of_the_code(&target)
            } else {
                self.sends_a_text(&target, flow::CLEANS_A_PATH)
            };
            if is_open {
                found.push((call.tokens.start, call.tokens.end, url));
            } else if url
                && !is_held_to_the_internet
                && let Some(of) = self.stored_address(&target)
            {
                stored.push((call.tokens.start, call.tokens.end, of));
            }
        }
        const REACHES: &str = "the caller makes the server reach what only the server reaches, the metadata of the cloud (169.254.169.254), the databases, the admin panel, the other services of the network.";
        const HELD: &str = "Has somebody to give the address (a webhook, a domain) ? Then call it with g.sys.system.callExternalApi and onlyPublicAddresses : the server refuses what is not on the internet, also when a redirect leads there. Else keep the addresses in the code or in a secret, and let the request choose only among them (a key of an allow-list).";
        for (start, end, of) in stored {
            let fix = self.held_to_the_internet(start, end);
            let suggested = external_call_code(self.unit.family);
            let issue = self.found(
                "CODE_SSRF",
                if of.table.is_some() && of.column.is_some() { "HIGH" } else { "MEDIUM" },
                start,
                end,
                "The code calls an address which stands in a table".to_owned(),
                format!("The host of an outgoing call comes from a row, and persons write such a row : {REACHES}"),
                HELD.to_owned(),
            );
            issue.stored = Some(of);
            issue.fix = fix;
            issue.suggested = Some(suggested);
        }
        for (start, end, url) in found {
            if url {
                let severity = self.worse_when_public("HIGH", start);
                let fix = self.held_to_the_internet(start, end);
                let (attack, suggested) = (self.attack_with(start, end), external_call_code(self.unit.family));
                let issue = self.found(
                    "CODE_SSRF",
                    severity,
                    start,
                    end,
                    "The code calls an address the caller chooses".to_owned(),
                    format!("The address of an outgoing call comes from the request : {REACHES}"),
                    HELD.to_owned(),
                );
                issue.attack = Some(attack);
                issue.fix = fix;
                issue.suggested = Some(suggested);
            } else {
                let severity = self.worse_when_public("HIGH", start);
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

    /// The change which has the server hold an address to the internet : `onlyPublicAddresses: true` in a call of
    /// `callExternalApi`, in the form the language gives it.
    fn held_to_the_internet(&self, start: usize, end: usize) -> Option<Fix> {
        let call = self.calls.iter().find(|call| call.tokens == (start..end) && call.method == "callexternalapi")?;
        let open = call.args.first().map(|first| self.source.skip_casts(first).start)?;
        let at = self.source.at(open).filter(|token| token.is("{"))?.end;
        Some(Fix {
            label: "Refuse private addresses".to_owned(),
            description: "Adds onlyPublicAddresses to the call : the server refuses an address which is not on the internet, and each redirect to one.".to_owned(),
            start: at,
            end: at,
            replacement: " onlyPublicAddresses: true,".to_owned(),
        })
    }

    /// The request of an attacker who chooses an address : with the part of the request the code takes it from.
    pub(super) fn attack_with(&self, start: usize, end: usize) -> String {
        const INSIDE: &str = "http://169.254.169.254/latest/meta-data/";
        let headers = "-H \"x-am-authorization: $APP_TOKEN\"";
        match self.part_of_the_request(&(start..end)) {
            Some((of, key)) if of == "body" => format!(
                "curl -X <method> \"$BASE/api/custom-api/$ADMIN/<path>\" {headers} -H \"content-type: application/json\" -d '{{\"{key}\": \"{INSIDE}\"}}'"
            ),
            Some((of, key)) if of == "headers" => {
                format!("curl \"$BASE/api/custom-api/$ADMIN/<path>\" {headers} -H \"{key}: {INSIDE}\"")
            }
            found => {
                let key = found.map_or_else(|| "url".to_owned(), |(_, key)| key);
                format!("curl \"$BASE/api/custom-api/$ADMIN/<path>?{key}={INSIDE}\" {headers}")
            }
        }
    }

    /// The part of the request a range reads, as the code writes it : `("body", "architecture")` of `g.req.body.architecture`,
    /// and of a name which was given it.
    fn part_of_the_request(&self, range: &Range<usize>) -> Option<(String, String)> {
        let mut looked_at = vec![range.clone()];
        for at in 0..12 {
            let range = looked_at.get(at).cloned()?;
            for chain in self.source.chains_in(&range) {
                let is_a_part = chain.path.len() > 3
                    && chain.path[0] == self.root()
                    && chain.path[1] == "req"
                    && ["body", "query", "params", "headers"].contains(&chain.path[2].as_str());
                if is_a_part {
                    // (As it is written, when the names before it are.)
                    let written = chain.written.iter().find(|part| norm(part) == chain.path[3]);
                    return Some((chain.path[2].clone(), written.unwrap_or(&chain.path[3]).clone()));
                }
                let first = norm(&self.source.tokens[chain.tokens.start].text);
                let given = self.assignments.iter().filter(|given| self.source.names_given(given).contains(&first));
                let more: Vec<Range<usize>> =
                    given.map(|given| given.value.clone()).filter(|value| !looked_at.contains(value)).collect();
                looked_at.extend(more);
            }
        }
        None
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
            if is_weak_hash(call, self.source)
                && (security || self.speaks_of_passwords(&statement))
                && !self.makes_the_key_of_a_cipher(&statement)
            {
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

    /// Whether what a statement works out goes into a cipher, and nowhere else : the key of a format somebody else chose
    /// (`EVP_BytesToKey` of OpenSSL, CryptoJS), made with MD5 and kept by nobody.
    fn makes_the_key_of_a_cipher(&self, statement: &Range<usize>) -> bool {
        const CIPHERS: [&str; 12] = [
            "createcipheriv",
            "createdecipheriv",
            "importkey",
            "secretkeyspec",
            "ivparameterspec",
            "opensslencrypt",
            "openssldecrypt",
            "newcipher",
            "newcbcencrypter",
            "newcbcdecrypter",
            "createencryptor",
            "createdecryptor",
        ];
        let ciphers: Vec<&Range<usize>> =
            self.calls.iter().filter(|call| CIPHERS.contains(&call.method.as_str())).map(|call| &call.tokens).collect();
        if ciphers.is_empty() {
            return false;
        }
        // Where a range names the digest outside the ciphers : what a cipher gives says nothing about its key.
        let names_it = |range: &Range<usize>, names: &[String]| {
            range.clone().any(|at| {
                !ciphers.iter().any(|cipher| cipher.contains(&at)) && self.source.names_any(&(at..at + 1), names)
            })
        };
        let mut names: Vec<String> = Vec::new();
        for _ in 0..3 {
            for assignment in &self.assignments {
                let made_there =
                    statement.contains(&assignment.value.start) || assignment.value.contains(&statement.start);
                if made_there || names_it(&assignment.value, &names) {
                    let given = self.source.names_given(assignment);
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
        }
        let goes_into_one = ciphers.iter().any(|cipher| self.source.names_any(&(cipher.start + 1..cipher.end), &names));
        let is_compared = || {
            self.part.within.clone().any(|at| {
                ["==", "===", "!=", "!=="].iter().any(|sign| self.source.tokens[at].is(sign)) && {
                    let start = self.source.statement_start(at);
                    let sides = self.source.chains_in(&(start..self.source.statement_end(at)));
                    sides.iter().any(|chain| {
                        let is_beside = chain.tokens.end == at || self.source.significant(at + 1) == chain.tokens.start;
                        is_beside
                            && chain.path.last().is_none_or(|last| last != "length")
                            && names_it(&chain.tokens, &names)
                    })
                }
            })
        };
        // Nothing of it is given back, kept or compared as it is.
        goes_into_one
            && !self.calls_of_db().any(|(call, _)| names_it(&call.all_args(), &names))
            && !self.returned_values().iter().any(|value| names_it(value, &names))
            && !is_compared()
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
                    && (path[2] == "auth" || path[2] == "isapirequestfromuser")
                    // A row or an object the code made of the person is its own to change.
                    && path.get(3).is_none_or(|part| ![MADE, OWN, NEW].contains(&part.as_str()));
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

/// Whether a path of the request holds its tokens : the headers or what the tokens hold as a whole, a header which is one,
/// a field whose name says so. The id or the name of the person is none, nor is what the code made of them.
fn is_a_token(root: &str, path: &[String]) -> bool {
    const HEADERS: [&str; 5] =
        ["authorization", "cookie", "proxyauthorization", "xamauthorization", "xamuserauthorization"];
    let [first, req, part, rest @ ..] = path else { return false };
    if first != root || req != "req" {
        return false;
    }
    match (part.as_str(), rest) {
        ("headers" | "auth", []) => true,
        ("headers", [name, ..]) => {
            let name = name.replace('-', "");
            HEADERS.contains(&name.as_str()) || names_a_secret(&name)
        }
        // `g.req.auth.authAMDB` : all the token holds.
        ("auth", [identity]) => ![MADE, CHOSEN, OWN, NEW].contains(&identity.as_str()),
        ("auth", [.., last]) => names_a_secret(last),
        _ => false,
    }
}

/// Whether a call writes to the logs.
fn is_log(call: &Call) -> bool {
    let last = call.path.last().map(String::as_str);
    let method = call.method.as_str();
    match last {
        Some("console" | "logger" | "logging" | "log" | "out" | "err" | "debug" | "trace" | "systemout") => true,
        Some("fmt") => method.starts_with("print") || method.starts_with("fprint"),
        None if call.written.starts_with(char::is_uppercase) => false,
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
pub(super) struct Programs {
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
        Kind::Ident => Some(plain(&name.text).trim_start_matches('$').to_owned()),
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
    let name = norm(plain(name));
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
    let name = plain(name);
    let ends = |name: &str| SECRET_WORDS.iter().any(|word| name.ends_with(word));
    ends(&norm(name)) || ends(&without_its_end(name))
}

/// Whether a name ends with a word for a password : any text can be one, also a word which looks like a name.
fn ends_as_a_password(name: &str) -> bool {
    let name = plain(name);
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
/// A call of an address somebody gave, held to the internet, in the words of a language.
fn external_call_code(family: Family) -> String {
    let why = "The server looks the address up once, and refuses what is not on the internet.";
    match family {
        Family::JavaScript => format!(
            "// {why}\nconst answer = await g.sys.system.callExternalApi({{ url: hook.url, method: 'POST', body: payload, onlyPublicAddresses: true }});"
        ),
    }
}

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
