//! What a piece of code says about the request, read from its tokens ([`super::lexer`]) the same way in every
//! language : `g.req.query.find` is one path whether it is written `g.req.query.find` (TypeScript, Python),
//! `$g->req->query->find` (PHP), `g.Req.Query["find"]` (C#), `g.Req.Query().Map("find")` (Go),
//! `g.req.query_mut()["find"]` (Rust), `g.req.getQuery().get("find")` (Java) or `g.req.query["find"]` (Kotlin).
//!
//! A path is made of names as the reader compares them ([`norm`]) : in small letters, without `_` and without the
//! `$` of PHP, so `reqInfo`, `req_info` and `ReqInfo` are one name. A getter called without arguments (`Query()`,
//! `getQuery()`, `query_mut()`) is the part it gets ; a method which reads a key of an object (`get("find")`,
//! `GetObject("authAMDB")`, `Map("authAMDB")`) is that key ; a method which writes one (`put("find", x)`,
//! `SetStatusCode(403)`) is a write of it. A name given a path (`person = g.req.auth.authAMDB`) stands for it.
//! Nothing is run, nothing is typed : what the reader does not follow is not seen, which the rules take as not done.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use am_sandbox::Family;

use super::apart::plain;
use super::lexer::{self, Kind, Lexed, Lines, Token};
use super::methods::Method;
use super::scanner::Programs;

/// A name as the reader compares it : without the `$` of PHP, in small letters, without `_`.
#[must_use]
pub fn norm(name: &str) -> String {
    let name = name.trim_start_matches('$');
    if name.is_ascii() {
        // (Nearly every name, and this is asked of each of them many times.)
        let mut found = String::with_capacity(name.len());
        found.extend(
            name.bytes().filter(|letter| *letter != b'_').map(|letter| char::from(letter.to_ascii_lowercase())),
        );
        return found;
    }
    name.chars().filter(|letter| *letter != '_').flat_map(char::to_lowercase).collect()
}

/// Puts the brackets at the end of a code which nobody closed there : each has its end then, and what a bracket holds ends
/// with the code. A code somebody still writes is scanned as well.
fn close_what_is_open(tokens: &mut Vec<Token>, end: usize) {
    let mut open: Vec<(&'static str, u32)> = Vec::new();
    for token in tokens.iter().filter(|token| token.kind == Kind::Punct) {
        match token.text.as_str() {
            "(" => open.push((")", token.depth)),
            "[" => open.push(("]", token.depth)),
            "{" => open.push(("}", token.depth)),
            ")" | "]" | "}" => {
                open.pop();
            }
            _ => {}
        }
    }
    tokens.extend(open.into_iter().rev().map(|(close, depth)| Token {
        kind: Kind::Punct,
        text: close.to_owned(),
        value: String::new(),
        holes: Vec::new(),
        start: end,
        end,
        depth,
    }));
}

/// Whether [`norm`] makes `normed` of a name, without making it.
pub(super) fn is_the_norm_of(normed: &str, name: &str) -> bool {
    let name = name.trim_start_matches('$');
    if !name.is_ascii() {
        return norm(name) == normed;
    }
    let mut letters = name.bytes().filter(|letter| *letter != b'_').map(|letter| letter.to_ascii_lowercase());
    normed.bytes().all(|letter| letters.next() == Some(letter)) && letters.next().is_none()
}

/// Methods which give back what they are called on, or a copy of it : a path goes through them.
pub(super) const TRANSPARENT: [&str; 26] = [
    "clone",
    "toowned",
    "tostring",
    "unwrap",
    "unwrapor",
    "unwrapordefault",
    "unwraporelse",
    "expect",
    "asstr",
    "asobject",
    "asobjectmut",
    "asarray",
    "asarraymut",
    "asi64",
    "asu64",
    "asf64",
    "asbool",
    "asmap",
    "deepclone",
    "copy",
    "orelse",
    "orempty",
    "tomutablemap",
    "tomap",
    "all",
    "toarray",
];

/// Methods which read the key they are given : `get("find")`, `GetObject("authAMDB")`, `Map("authAMDB")` ; also the
/// ones which put a default there first : `setdefault('find', {})`, `getOrPut("find") { … }`, `computeIfAbsent(…)`.
pub(super) const ACCESSORS: [&str; 37] = [
    "get",
    "setdefault",
    "getorput",
    "computeifabsent",
    "getobject",
    "getstring",
    "getbool",
    "getboolean",
    "getint",
    "getinteger",
    "getint32",
    "getint64",
    "getlong",
    "getdouble",
    "getfloat",
    "getnumber",
    "getarray",
    "getlist",
    "getmap",
    "getvalue",
    "getjsonobject",
    "getjsonarray",
    "getobjects",
    "getstrings",
    "getordefault",
    "getornull",
    "getorelse",
    "objectat",
    "opt",
    "optstring",
    "map",
    "string",
    "bool",
    "int",
    "float",
    "list",
    "value",
];

/// Methods which write the key they are given : `put("find", x)`, `Set("find", x)`, `insert("find", x)`.
const WRITERS: [&str; 6] = ["put", "set", "insert", "add", "setitem", "offsetset"];

/// The operators which give a name a value.
const ASSIGNMENTS: [&str; 5] = ["=", ":=", "??=", "||=", "&&="];

/// Methods which call a function with each value of a list.
const FOR_EACH: [&str; 11] = [
    "every",
    "filter",
    "find",
    "findindex",
    "findlast",
    "findlastindex",
    "flatmap",
    "foreach",
    "groupby",
    "map",
    "some",
];
/// The ones which hand the value over as the second one, after what they gathered.
const AS_THE_SECOND: [&str; 2] = ["reduce", "reduceright"];
/// The words which declare a name : `let x = …`, `val x = …`.
const DECLARATIONS: [&str; 9] = ["let", "const", "var", "val", "auto", "final", "mut", "readonly", "static"];

/// The words before the name of a method of a class of TypeScript.
const MODIFIERS: [&str; 10] =
    ["public", "private", "protected", "static", "async", "abstract", "override", "get", "set", "declare"];

/// The bodies of the functions of a code, by their names.
type Bodies = Vec<(String, Range<usize>)>;

/// How a chain of accesses ends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tail {
    /// The path itself, read or given a value.
    Path,
    /// A method of the path called with arguments which are not a key : `g.sys.db.getAll({ ... })`.
    Call {
        /// The method, as [`norm`] has it.
        method: String,
        /// The method as written.
        written: String,
        /// The tokens of each argument.
        args: Vec<Range<usize>>,
    },
    /// A key of the path given a value by a method : `query.put("find", x)`.
    Put {
        /// The tokens of the value.
        value: Range<usize>,
    },
    /// A property of the path given a value by a setter : `res.setStatusCode(403)`.
    Set {
        /// The tokens of the value.
        value: Range<usize>,
    },
}

/// A chain of accesses : `g.req.query.find`, `$g->req->auth->authAMDB`, `g.sys.db.getAll(...)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    /// The tokens it is made of.
    pub tokens: Range<usize>,
    /// Its parts as [`norm`] has them, through the names which stand for a path.
    pub path: Vec<String>,
    /// Its parts as written, the keys of `["…"]` with their letters (an owner column keeps its case).
    pub written: Vec<String>,
    /// How it ends.
    pub tail: Tail,
    /// The methods called without arguments on the way, read as the parts they get (`Query()`, `Math.random()`) :
    /// how many parts of the path come before each, and the token of its name.
    pub bare_calls: Vec<(usize, usize)>,
}

impl Chain {
    /// The path as one text : `g.req.query.find`.
    #[must_use]
    pub fn dotted(&self) -> String {
        self.path.join(".")
    }

    /// Whether the path is `wanted`, or something below it.
    #[must_use]
    pub fn is_at_or_below(&self, wanted: &[&str]) -> bool {
        self.path.len() >= wanted.len() && self.path.iter().zip(wanted).all(|(part, wanted)| part == wanted)
    }

    /// Whether the path is `wanted`.
    #[must_use]
    pub fn is(&self, wanted: &[&str]) -> bool {
        self.path.len() == wanted.len() && self.is_at_or_below(wanted)
    }
}

/// A name of a parameter, with the key it takes out of what it is given.
#[derive(Debug, Clone)]
struct Named {
    name: String,
    key: Option<String>,
}

/// An object which says where a table is : `{ instance: 'sql', database: 'shop', collection: 'orders' }`.
#[derive(Debug, Clone)]
struct PlaceOfATable {
    value: Range<usize>,
    /// Whether it is one of the file or of the class, and not a variable of one of their functions.
    is_shared: bool,
}

/// A value given to a name or to a path : `x = …`, `g.req.query.find = …`, `query.put("find", …)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    /// The token of the operator, `None` for a write by a method.
    pub operator: Option<usize>,
    /// The tokens before the operator, from the start of the statement.
    pub target: Range<usize>,
    /// The tokens of the value.
    pub value: Range<usize>,
    /// What is given a value : a path, when the target reads as one.
    pub chain: Option<Arc<Chain>>,
    /// The name declared (`let x`, `JsonObject x`, `x :=`), when one is.
    pub name: Option<String>,
    /// The key of the value the name is given, for a parameter which takes it apart : `license` of `({ license }) => …`.
    pub key: Option<String>,
    /// Whether the value goes into the list the name holds : `rows.push(row)`.
    pub is_put_into: bool,
    /// Whether the name gets one after the other of what the value holds : `row` of `for (const row of rows)`.
    pub is_of_each: bool,
}

/// A call : a method of a path, a function called by its name (`eval(…)`, `new ProcessBuilder(…)`), a macro of Rust
/// (`println!(…)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// The path of what the method is called on (`g.sys.db`), nothing for a function called by its name.
    pub path: Vec<String>,
    /// The method or the function, as [`norm`] has it.
    pub method: String,
    /// The method or the function as written.
    pub written: String,
    /// The tokens of each argument.
    pub args: Vec<Range<usize>>,
    /// The tokens of the whole call.
    pub tokens: Range<usize>,
    /// The name it is called on, as written : `Wallets` of `Wallets.give(…)`, `wallets` of `this.wallets.give(…)`.
    pub holder: Option<String>,
}

impl Call {
    /// Whether the path the method is called on ends with these names (`["sys", "db"]`).
    #[must_use]
    pub fn on(&self, end: &[&str]) -> bool {
        self.path.len() >= end.len()
            && self.path[self.path.len() - end.len()..].iter().zip(end).all(|(part, wanted)| part == wanted)
    }

    /// The tokens of all its arguments.
    #[must_use]
    pub fn all_args(&self) -> Range<usize> {
        match (self.args.first(), self.args.last()) {
            (Some(first), Some(last)) => first.start..last.end,
            _ => self.tokens.end..self.tokens.end,
        }
    }
}

/// A name the code takes from a module : `import { exec as run } from 'child_process'`, `const { exec } =
/// require('child_process')`, `import * as cp from 'child_process'`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    /// The name in the code, as written.
    pub local: String,
    /// What it is in the module, `None` for the module itself.
    pub name: Option<String>,
    /// The module, as written.
    pub module: String,
}

/// Whether a method calls the function it is given with each value of a list.
fn is_for_each(method: &str) -> bool {
    FOR_EACH.contains(&method) || AS_THE_SECOND.contains(&method)
}

/// A piece of code, read.
#[derive(Debug, Clone)]
pub struct Source<'c> {
    /// Its language.
    pub family: Family,
    /// The code itself.
    pub code: &'c str,
    /// Its tokens, the ones of the code inside its strings apart ([`Source::all_tokens`]).
    pub tokens: Arc<Vec<Token>>,
    /// What did not lex.
    pub error: Option<String>,
    /// Where its lines start.
    pub lines: Arc<Lines>,
    /// The name `g` has in it : the first parameter of `main`, as [`norm`] has it.
    pub root: String,
    /// The names which stand for a path : `person` → `g.req.auth.authamdb`.
    pub aliases: HashMap<String, Vec<String>>,
    /// The functions of the code by their names ([`norm`]), with the names of their parameters.
    pub functions: Arc<HashMap<String, Vec<String>>>,
    /// Its functions and methods, once somebody asked for them : the tokens are the same in every copy of this.
    pub(super) known_methods: Arc<OnceLock<Vec<Method>>>,
    /// The bodies of its functions, once somebody asked for them.
    known_bodies: Arc<OnceLock<Bodies>>,
    /// How it names what runs programs, once a rule asked for it.
    pub(super) known_programs: Arc<OnceLock<Programs>>,
    /// The objects which say where a table is, once somebody asked for them.
    known_places: Arc<OnceLock<HashMap<String, Vec<PlaceOfATable>>>>,
    /// The paths of two names and more which stand for another one, as the caller of a method says what is in an object it
    /// hands over : `options.find` → `g.req.body.find`, `this.userid` → `g.req.auth.authamdb.id`.
    pub given: Vec<(Vec<String>, Vec<String>)>,
    /// The chains which were read since the names were last given something else, for the part of the code which is read.
    known_chains: Option<Arc<KnownChains>>,
}

/// The chains of a part of a code by where they start, each once somebody asked for it.
#[derive(Debug)]
struct KnownChains {
    within: Range<usize>,
    chains: Vec<OnceLock<Option<Arc<Chain>>>>,
    /// The paths in the code of a string, by the token of it.
    in_strings: Vec<OnceLock<Vec<Vec<String>>>>,
}

/// A key of an object with the value it is given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The key, as [`norm`] has it. `None` for an object which is put in whole : `...filter`.
    pub key: Option<String>,
    /// The tokens of the value.
    pub value: Range<usize>,
}

impl<'c> Source<'c> {
    /// Reads a piece of code of a language.
    #[must_use]
    pub fn read(code: &'c str, family: Family) -> Self {
        let Lexed { mut tokens, error } = lexer::lex(code, family);
        close_what_is_open(&mut tokens, code.len());
        Self::of_tokens(code, family, tokens, error)
    }

    /// A piece of code whose tokens are read already.
    pub(super) fn of_tokens(code: &'c str, family: Family, tokens: Vec<Token>, error: Option<String>) -> Self {
        let mut source = Self {
            family,
            code,
            tokens: Arc::new(tokens),
            error,
            lines: Arc::new(Lines::of(code)),
            root: "g".to_owned(),
            aliases: HashMap::new(),
            functions: Arc::default(),
            known_methods: Arc::default(),
            known_bodies: Arc::default(),
            known_programs: Arc::default(),
            known_places: Arc::default(),
            given: Vec::new(),
            known_chains: None,
        };
        if let Some(root) = source.main_parameter() {
            source.root = root;
        }
        source.collect_aliases();
        source.collect_functions();
        source
    }

    /// The same code for a method of it : nothing is known of its names yet.
    #[must_use]
    pub(super) fn of_a_method(&self) -> Self {
        Self {
            family: self.family,
            code: self.code,
            tokens: Arc::clone(&self.tokens),
            error: self.error.clone(),
            lines: Arc::clone(&self.lines),
            root: self.root.clone(),
            aliases: HashMap::new(),
            functions: Arc::clone(&self.functions),
            known_methods: Arc::clone(&self.known_methods),
            known_bodies: Arc::clone(&self.known_bodies),
            known_programs: Arc::clone(&self.known_programs),
            known_places: Arc::clone(&self.known_places),
            given: Vec::new(),
            known_chains: None,
        }
    }

    /// The token at an index.
    #[must_use]
    pub fn at(&self, index: usize) -> Option<&Token> {
        self.tokens.get(index)
    }

    /// The index of the next token from `index` on which is no line break.
    #[must_use]
    pub fn significant(&self, index: usize) -> usize {
        let mut at = index;
        while self.tokens.get(at).is_some_and(|token| token.kind == Kind::Newline) {
            at += 1;
        }
        at
    }

    /// The index of the last token before `index` which is no line break.
    #[must_use]
    pub fn significant_before(&self, index: usize) -> Option<usize> {
        (0..index.min(self.tokens.len())).rev().find(|at| self.tokens[*at].kind != Kind::Newline)
    }

    /// Whether the token at `index` is this operator.
    pub(super) fn is_punct(&self, index: usize, punct: &str) -> bool {
        self.tokens.get(index).is_some_and(|token| token.is(punct))
    }

    /// The index of the bracket which closes the one at `open`, or the end.
    #[must_use]
    pub fn closing(&self, open: usize) -> usize {
        let Some(opener) = self.tokens.get(open) else { return self.tokens.len() };
        let depth = opener.depth;
        let close = match opener.text.as_str() {
            "(" => ")",
            "[" => "]",
            _ => "}",
        };
        (open + 1..self.tokens.len())
            .find(|at| self.tokens[*at].depth == depth && self.tokens[*at].is(close))
            .unwrap_or(self.tokens.len())
    }

    /// The arguments between the bracket at `open` and the one which closes it, split at their commas.
    #[must_use]
    pub fn arguments(&self, open: usize) -> Vec<Range<usize>> {
        let close = self.closing(open);
        let depth = self.tokens.get(open).map_or(0, |token| token.depth) + 1;
        let mut args = Vec::new();
        let mut start = open + 1;
        let mut angles = 0_usize;
        for at in open + 1..close {
            let token = &self.tokens[at];
            if token.depth == depth {
                angles = self.angles_after(at, angles);
            }
            if token.depth == depth && token.is(",") && angles == 0 {
                if start < at {
                    args.push(start..at);
                }
                start = at + 1;
            }
        }
        if start < close {
            args.push(start..close);
        }
        args.into_iter().map(|range| self.trimmed(range)).filter(|range| !range.is_empty()).collect()
    }

    /// A range without the line breaks at its ends.
    pub(super) fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        // (A bracket nobody closes ends behind the code.)
        let mut end = range.end.min(self.tokens.len());
        let mut start = range.start.min(end);
        while start < end && self.tokens[start].kind == Kind::Newline {
            start += 1;
        }
        while end > start && self.tokens[end - 1].kind == Kind::Newline {
            end -= 1;
        }
        start..end
    }

    /// The text a string literal says, when a range is one string literal and nothing else.
    #[must_use]
    pub fn literal(&self, range: &Range<usize>) -> Option<&str> {
        let range = self.trimmed(range.clone());
        // `"find".into()`, `"find".to_owned()`, `@"find"` : still the text.
        let first = self.tokens.get(range.start)?;
        if !first.is_literal() {
            return None;
        }
        let rest_is_conversion = (range.start + 1..range.end).all(|at| {
            let token = &self.tokens[at];
            matches!(token.kind, Kind::Punct | Kind::Ident)
                && (token.is(".")
                    || token.is("(")
                    || token.is(")")
                    || ["into", "to_owned", "to_string"].contains(&token.text.as_str()))
        });
        rest_is_conversion.then_some(first.value.as_str())
    }

    /// Whether the token at `index` starts a chain : a name which follows no access operator.
    fn starts_a_chain(&self, index: usize) -> bool {
        let Some(token) = self.tokens.get(index) else { return false };
        if token.kind != Kind::Ident {
            return false;
        }
        let before = (0..index).rev().find(|at| self.tokens[*at].kind != Kind::Newline);
        before.is_none_or(|before| !is_link(&self.tokens[before]))
    }

    /// The `(` of a call whose name ends before `at` : there, or after the types it is given (`getAll<Order[]>(…)`). `None`
    /// for a name which is not called, `a < b` compares.
    #[must_use]
    pub fn open_of_call(&self, at: usize) -> Option<usize> {
        /// How long the types of a call are at most.
        const MOST: usize = 200;
        if self.is_punct(at, "(") {
            return Some(at);
        }
        let start = at;
        let depth = self.tokens.get(start).filter(|token| token.is("<"))?.depth;
        let mut open = 0_usize;
        let mut at = start;
        while let Some(token) = self.tokens.get(at).filter(|token| token.depth == depth && at < start + MOST) {
            match token.text.as_str() {
                _ if token.kind != Kind::Punct => {}
                "<" => open += 1,
                ">" | ">>" | ">>>" => {
                    open = open.saturating_sub(token.text.len());
                    if open == 0 {
                        return self.is_punct(at + 1, "(").then_some(at + 1);
                    }
                }
                // A type written there : `{ id: number }`, `[string, number]`, `(row: Row) => boolean`.
                "{" | "[" | "(" => at = self.closing(at),
                "," | "." | "|" | "&" | "?" | "=>" => {}
                _ => return None,
            }
            at += 1;
        }
        None
    }

    /// The chain which starts at a name, its first name read through the names which stand for a path.
    #[must_use]
    pub fn chain_at(&self, start: usize) -> Option<Arc<Chain>> {
        let read = || self.read_chain(start, true).map(Arc::new);
        match self.known_chains.as_ref().filter(|known| known.within.contains(&start)) {
            Some(known) => known.chains[start - known.within.start].get_or_init(read).clone(),
            None => read(),
        }
    }

    /// Keeps the chains of a part of the code once they are read. To be called again when the names are given something else.
    pub(super) fn keep_the_chains_of(&mut self, within: &Range<usize>) {
        let within = within.start..within.end.min(self.tokens.len()).max(within.start);
        let chains = within.clone().map(|_| OnceLock::new()).collect();
        let in_strings = within.clone().map(|_| OnceLock::new()).collect();
        self.known_chains = Some(Arc::new(KnownChains { within, chains, in_strings }));
    }

    /// The chain which starts at a name ; `resolve` reads its first name through the names which stand for a path.
    fn read_chain(&self, start: usize, resolve: bool) -> Option<Chain> {
        let first = self.tokens.get(start)?;
        if first.kind != Kind::Ident {
            return None;
        }
        let mut path = vec![norm(&first.text)];
        let mut written = vec![first.text.trim_start_matches('$').to_owned()];
        let mut at = start + 1;
        let mut tail = Tail::Path;
        let mut bare_calls: Vec<(usize, usize)> = Vec::new();
        // `eval(…)`, `exec(…)` : a function called by its name.
        if let Some(open) = self.open_of_call(at) {
            let close = self.closing(open);
            let args = self.arguments(open);
            let method = path.remove(0);
            let written_method = written.remove(0);
            return Some(Chain {
                // (A bracket nobody closed goes to the end of the code.)
                tokens: start..(close + 1).min(self.tokens.len()),
                path,
                written,
                tail: Tail::Call { method, written: written_method, args },
                bare_calls: Vec::new(),
            });
        }
        // Where the chain starts, or the bracket it stands in alone.
        let mut from = start;
        loop {
            // `a!.b` of TypeScript, `a!!.b` of Kotlin, `a?.b` of Rust : the value itself.
            let mut next = at;
            if self.tokens.get(next).is_some_and(|token| token.is("!") || token.is("!!") || token.is("?"))
                && self.tokens.get(next + 1).is_some_and(is_link_or_index)
            {
                next += 1;
            }
            // A chain which goes on on the next line : `.select(…)`.
            let on = self.significant(next);
            if on != next && !self.tokens.get(on).is_some_and(is_link) {
                break;
            }
            let Some(token) = self.tokens.get(on) else { break };
            if token.is("[") {
                let close = self.closing(on);
                let key = self.literal(&(on + 1..close)).map(str::to_owned);
                path.push(key.as_deref().map_or_else(|| "*".to_owned(), norm));
                written.push(key.unwrap_or_else(|| "*".to_owned()));
                at = close + 1;
                continue;
            }
            if !is_link(token) {
                // `(about as any).shopId`, `(about || {}).shopId`
                let Some((open, close)) = self.bracket_of(from, on) else { break };
                (from, at) = (open, close + 1);
                continue;
            }
            let name_at = on + 1;
            let Some(name) = self.tokens.get(name_at) else { break };
            if token.is("->") && name.is("{") {
                // `$row->{$column}` of PHP.
                let close = self.closing(name_at);
                let key = self.literal(&(name_at + 1..close)).map(str::to_owned);
                path.push(key.as_deref().map_or_else(|| "*".to_owned(), norm));
                written.push(key.unwrap_or_else(|| "*".to_owned()));
                at = close + 1;
                continue;
            }
            if name.kind != Kind::Ident {
                break;
            }
            at = name_at + 1;
            let Some(open) = self.open_of_call(at) else {
                path.push(norm(&name.text));
                written.push(name.text.trim_start_matches('$').to_owned());
                continue;
            };
            // A method.
            let close = self.closing(open);
            let args = self.arguments(open);
            let method = norm(&name.text);
            at = close + 1;
            // `Orders.all(g, find)` is a method of the code : what gives a value back whole is asked for nothing.
            let is_of_the_code = !args.is_empty() && ["all", "copy", "clone", "deepclone"].contains(&method.as_str());
            if TRANSPARENT.contains(&method.as_str()) && !is_of_the_code {
                continue;
            }
            if args.is_empty() {
                bare_calls.push((path.len(), name_at));
                let part = getter(&name.text);
                path.push(norm(&part));
                written.push(part);
                continue;
            }
            let key = args.first().and_then(|first| self.literal(first)).map(str::to_owned);
            if ACCESSORS.contains(&method.as_str()) && args.len() <= 2 && key.is_some() {
                let key = key.unwrap_or_default();
                path.push(norm(&key));
                written.push(key);
                continue;
            }
            if WRITERS.contains(&method.as_str()) && args.len() == 2 && key.is_some() {
                let key = key.unwrap_or_default();
                path.push(norm(&key));
                written.push(key);
                tail = Tail::Put { value: args[1].clone() };
                break;
            }
            if let Some(property) = setter(&name.text)
                && args.len() == 1
            {
                path.push(norm(&property));
                written.push(property);
                tail = Tail::Set { value: args[0].clone() };
                break;
            }
            tail = Tail::Call { method, written: name.text.clone(), args };
            break;
        }
        let mut chain = Chain { tokens: start..at.min(self.tokens.len()), path, written, tail, bare_calls };
        // `this.g.req` is `g.req`.
        if chain.path.len() > 1 && chain.path[1] == self.root && chain.path[0] == "this" {
            chain.path.remove(0);
            for (before, _) in &mut chain.bare_calls {
                *before = before.saturating_sub(1);
            }
        }
        if resolve && let Some((alias, parts)) = self.alias_of(&chain.path) {
            let mut resolved = alias.clone();
            resolved.extend(chain.path.drain(parts..));
            for (before, _) in &mut chain.bare_calls {
                *before = (*before + alias.len()).saturating_sub(parts);
            }
            chain.path = resolved;
        }
        Some(chain)
    }

    /// The bracket which holds nothing but the value at `from..to`, with a type or with something empty for when there is none, and
    /// which something is read of : `(about as any).shopId`, `(<any>about)["shopId"]`, `(about || {}).shopId`.
    fn bracket_of(&self, from: usize, to: usize) -> Option<(usize, usize)> {
        /// What may stand before such a bracket. Any other name is called with it.
        const BEFORE_A_VALUE: [&str; 10] =
            ["await", "case", "delete", "else", "in", "of", "return", "throw", "typeof", "yield"];
        let after = self.tokens.get(to)?;
        let has_a_default = after.is("||") || after.is("??");
        if !(after.is(")") || after.is_name("as") || has_a_default) {
            return None;
        }
        let depth = self.tokens[from].depth;
        let open = (0..from).rev().find(|at| self.tokens[*at].depth < depth).filter(|at| self.is_punct(*at, "("))?;
        let close = self.closing(open);
        if !self.tokens.get(close + 1).is_some_and(is_link_or_index) {
            return None;
        }
        // `load(about).shopId` is something of what the call gives. (`if (isNew) (about as any).shopId = …`)
        let is_called = open.checked_sub(1).is_some_and(|before| {
            let token = &self.tokens[before];
            (token.is(")") && !self.ends_a_condition(before))
                || token.is("]")
                || token.is(">")
                || (token.kind == Kind::Ident && !BEFORE_A_VALUE.iter().any(|word| token.is_name(word)))
        });
        // `<any>`
        let first = self.significant(open + 1);
        let is_first = first == from || self.after_a_type_cast(first, from + 1) == Some(from);
        // `as { shopId: string }`, `|| {}`
        let is_of_a_type = |token: &Token| {
            matches!(token.kind, Kind::Ident | Kind::Newline)
                || token.is_literal()
                || ["<", ">", ">>", ".", ",", "|", "&", "?", ":", ";", "[", "]", "{", "}"]
                    .iter()
                    .any(|punct| token.is(punct))
        };
        let more = self.trimmed(to..close);
        let is_the_value = more.is_empty()
            || (after.is_name("as") && self.tokens[more].iter().all(is_of_a_type))
            || (has_a_default && self.is_empty_value(&self.trimmed(to + 1..close)));
        (!is_called && is_first && is_the_value).then_some((open, close))
    }

    /// Whether the bracket which closes at `close` holds what an `if` or a loop asks.
    fn ends_a_condition(&self, close: usize) -> bool {
        let depth = self.tokens[close].depth;
        let open = (0..close).rev().find(|at| self.tokens[*at].depth == depth && self.is_punct(*at, "("));
        let asks = open.and_then(|open| self.significant_before(open)).and_then(|word| self.tokens.get(word));
        asks.is_some_and(|word| ["for", "foreach", "if", "while"].iter().any(|name| word.is_name(name)))
    }

    /// Whether a value is an object or a list with nothing in it : `{}`, `[]`.
    fn is_empty_value(&self, value: &Range<usize>) -> bool {
        (self.is_punct(value.start, "{") || self.is_punct(value.start, "["))
            && self.closing(value.start) + 1 == value.end
            && self.significant(value.start + 1) + 1 == value.end
    }

    /// Whether a name is the one of what a method is called on.
    #[must_use]
    pub fn is_itself(&self, name: &str) -> bool {
        name == "this" || name == "self"
    }

    /// The path the first parts of a path stand for, and how many they are : one name (`person`), or a name and its keys
    /// (`options.find`) where the caller of a method says what is in what it hands over. What is known of the rows of a list is
    /// known of each (`lines[0].id`).
    fn alias_of(&self, path: &[String]) -> Option<(&Vec<String>, usize)> {
        let of_a_name = || {
            // How many parts of the path a name takes, the places of a list (`*`) left out.
            let parts_of = |name: &[String]| {
                let mut parts = 0;
                for part in name {
                    parts += path[parts..].iter().take_while(|one| *one == "*" && part != "*").count();
                    if path.get(parts) != Some(part) {
                        return None;
                    }
                    parts += 1;
                }
                Some(parts)
            };
            self.given
                .iter()
                .filter_map(|(name, stands_for)| Some((name.len(), stands_for, parts_of(name)?)))
                .max_by_key(|(length, ..)| *length)
                .map(|(_, stands_for, parts)| (stands_for, parts))
        };
        let of_the_given = if self.given.is_empty() { None } else { of_a_name() };
        of_the_given.or_else(|| Some((self.aliases.get(path.first()?)?, 1)))
    }

    /// The object a value makes, key by key : `{ a: x, b, ...c }`. `None` for a value which makes none.
    #[must_use]
    pub fn entries(&self, value: &Range<usize>) -> Option<Vec<Entry>> {
        let value = self.skip_casts(value);
        self.tokens.get(value.start).filter(|open| !value.is_empty() && open.is("{"))?;
        Some(self.arguments(value.start).into_iter().filter_map(|part| self.entry(part)).collect())
    }

    /// A key and its value between the commas of an object.
    fn entry(&self, part: Range<usize>) -> Option<Entry> {
        let first = self.tokens.get(part.start)?;
        if first.is("...") {
            return Some(Entry { key: None, value: self.trimmed(part.start + 1..part.end) });
        }
        let (key, after) = if first.is("[") {
            let close = self.closing(part.start);
            (self.literal(&(part.start + 1..close)).map(norm)?, close + 1)
        } else if first.is_literal() {
            (norm(&first.value), part.start + 1)
        } else if first.kind == Kind::Ident {
            (norm(plain(&first.text)), part.start + 1)
        } else {
            return None;
        };
        let after = self.significant(after);
        if self.is_punct(after, ":") && after < part.end {
            return Some(Entry { key: Some(key), value: self.trimmed(after + 1..part.end) });
        }
        // `{ find }` : the key is the name of its value.
        let is_short = part.len() == 1 && first.kind == Kind::Ident;
        is_short.then_some(Entry { key: Some(key), value: part })
    }

    /// Every chain of the code, the ones of the code inside its strings too, each once : from the start of each
    /// chain, in the order of the code.
    #[must_use]
    pub fn chains(&self) -> Vec<Arc<Chain>> {
        (0..self.tokens.len()).filter(|at| self.starts_a_chain(*at)).filter_map(|at| self.chain_at(at)).collect()
    }

    /// A range which may go on behind the end of the code : a bracket nobody closed goes that far.
    fn up_to_the_end(&self, range: &Range<usize>) -> Range<usize> {
        range.start.min(self.tokens.len())..range.end.min(self.tokens.len())
    }

    /// Every chain of a range of the tokens.
    #[must_use]
    pub fn chains_in(&self, range: &Range<usize>) -> Vec<Arc<Chain>> {
        self.up_to_the_end(range)
            .filter(|at| self.starts_a_chain(*at) && !self.is_a_key(*at))
            .filter_map(|at| self.chain_at(at))
            .collect()
    }

    /// Whether the name at `at` is the key of an object or of an argument : `{ userId: g.req.body.id }`, `find(user_id=…)`.
    pub(super) fn is_a_key(&self, at: usize) -> bool {
        let before = self.significant_before(at);
        let is_first = before.is_none_or(|before| ["{", ",", "("].iter().any(|open| self.tokens[before].is(open)));
        is_first && self.at(self.significant(at + 1)).is_some_and(|after| after.is(":") || after.is("="))
    }

    /// The code inside a string (`${g.req.body.id}`), as code of its own.
    #[must_use]
    pub fn of_hole(&self, hole: &[Token]) -> Self {
        Source {
            family: self.family,
            code: self.code,
            tokens: Arc::new(hole.to_vec()),
            error: None,
            lines: Arc::clone(&self.lines),
            root: self.root.clone(),
            aliases: self.aliases.clone(),
            functions: Arc::default(),
            known_methods: Arc::default(),
            known_bodies: Arc::default(),
            known_programs: Arc::default(),
            known_places: Arc::default(),
            given: self.given.clone(),
            known_chains: None,
        }
    }

    /// The chains of the code inside the strings of a range (`${g.req.body.id}`), read as code of their own.
    #[must_use]
    pub fn chains_in_strings(&self, range: &Range<usize>) -> Vec<Vec<String>> {
        let mut found = Vec::new();
        for at in self.up_to_the_end(range).filter(|at| !self.tokens[*at].holes.is_empty()) {
            match self.known_chains.as_ref().filter(|known| known.within.contains(&at)) {
                Some(known) => {
                    let paths = known.in_strings[at - known.within.start].get_or_init(|| self.paths_in_a_string(at));
                    found.extend(paths.iter().cloned());
                }
                None => found.extend(self.paths_in_a_string(at)),
            }
        }
        found
    }

    fn paths_in_a_string(&self, at: usize) -> Vec<Vec<String>> {
        let mut found = Vec::new();
        for hole in &self.tokens[at].holes {
            let inner = self.of_hole(hole);
            let all = 0..inner.tokens.len();
            found.extend(inner.chains_in(&all).into_iter().map(|chain| chain.path.clone()));
            found.extend(inner.chains_in_strings(&all));
        }
        found
    }

    /// Whether a range of the tokens reads a path at or below `wanted`, in its code or in the code of its strings.
    #[must_use]
    pub fn mentions(&self, range: &Range<usize>, wanted: &[&str]) -> bool {
        let below = |path: &[String]| path.len() >= wanted.len() && path.iter().zip(wanted).all(|(part, w)| part == w);
        self.chains_in(range).iter().any(|chain| below(&chain.path))
            || self.chains_in_strings(range).iter().any(|path| below(path))
    }

    /// Whether a range of the tokens names one of `names` ([`norm`]), in its code or in the code of its strings.
    #[must_use]
    pub fn names_any(&self, range: &Range<usize>, names: &[String]) -> bool {
        if names.is_empty() {
            return false;
        }
        let named_in = |hole: &[Token]| {
            hole.iter().enumerate().any(|(at, _)| {
                self.is_one_of(hole, at, names) && !at.checked_sub(1).is_some_and(|before| is_link(&hole[before]))
            })
        };
        self.up_to_the_end(range).any(|at| {
            (self.is_one_of(&self.tokens, at, names) && self.stands_for_a_value(at))
                || self.tokens[at].holes.iter().any(|hole| named_in(hole))
        })
    }

    /// Whether a range speaks of one of `names` ([`norm`]) at all, as a value or as anything else, in its strings too : what does
    /// not needs no closer look.
    #[must_use]
    pub fn mentions_any(&self, range: &Range<usize>, names: &[String]) -> bool {
        !names.is_empty()
            && self.up_to_the_end(range).any(|at| {
                self.is_one_of(&self.tokens, at, names)
                    || self.tokens[at]
                        .holes
                        .iter()
                        .any(|hole| (0..hole.len()).any(|at| self.is_one_of(hole, at, names)))
            })
    }

    /// Whether the code in a string speaks of the request, or of a name which stands for a part of it.
    #[must_use]
    pub fn speaks_of_the_request(&self, hole: &[Token]) -> bool {
        let is_one = |name: &String, token: &Token| is_the_norm_of(name, &token.text);
        hole.iter().filter(|token| token.kind == Kind::Ident).any(|token| {
            is_one(&self.root, token)
                || self.aliases.keys().any(|name| is_one(name, token))
                || self.given.iter().any(|(at, _)| at.first().is_some_and(|name| is_one(name, token)))
        })
    }

    /// Whether the name at `at` is one of `names` ([`norm`]) : the name itself, or one row of the list it stands for, which is
    /// another one than the rest of them (`rows[0]`, [`Source::element_at`]). One with a `(` behind it is a function, and meant where
    /// that is called : `filter(g)`, and not a variable `filter`.
    #[must_use]
    pub fn is_one_of(&self, tokens: &[Token], at: usize, names: &[String]) -> bool {
        let token = &tokens[at];
        if token.kind != Kind::Ident {
            return false;
        }
        let is_called = || tokens.get(at + 1).is_some_and(|next| next.is("("));
        let is_it = |name: &String| match name.strip_suffix('(') {
            Some(function) => is_the_norm_of(function, &token.text) && is_called(),
            None => is_the_norm_of(name, &token.text),
        };
        names.iter().any(is_it)
            || (names.iter().any(|name| name.ends_with(']'))
                && self.element_in(tokens, at).is_some_and(|one| names.contains(&one)))
    }

    /// One row of a list by the place it has, when the chain which starts at `at` takes it : `rows[0]` of `rows[0].userId`, of
    /// `rows.first()` and of `rows.at(0)`, `result.rows[0]` of `result.rows[0]`.
    #[must_use]
    pub fn element_at(&self, at: usize) -> Option<String> {
        self.element_in(&self.tokens, at)
    }

    fn element_in(&self, tokens: &[Token], at: usize) -> Option<String> {
        const THE_FIRST: [&str; 5] = ["first", "firstordefault", "firstornull", "getfirst", "head"];
        const BY_PLACE: [&str; 5] = ["at", "elementat", "elementatordefault", "get", "getornull"];
        let is = |at: usize, punct: &str| tokens.get(at).is_some_and(|token| token.is(punct));
        let place = |at: usize| tokens.get(at).filter(|token| token.kind == Kind::Num).map(|token| token.text.clone());
        let mut name = norm(&tokens.get(at).filter(|token| token.kind == Kind::Ident)?.text);
        let mut at = at + 1;
        loop {
            // `rows![0]`, `rows!![0]`, `rows?[0]`
            while is(at, "!") || is(at, "!!") || is(at, "?") {
                at += 1;
            }
            // (`rows?.[0]`)
            let open = if is(at, "?.") && is(at + 1, "[") { at + 1 } else { at };
            if is(open, "[") {
                let place = place(open + 1).filter(|_| is(open + 2, "]"))?;
                return Some(format!("{name}[{place}]"));
            }
            if !tokens.get(at).is_some_and(is_link) {
                return None;
            }
            let part = norm(&tokens.get(at + 1).filter(|part| part.kind == Kind::Ident)?.text);
            if is(at + 2, "(") {
                let is_the_first = THE_FIRST.contains(&part.as_str()) && is(at + 3, ")");
                if is_the_first {
                    return Some(format!("{name}[0]"));
                }
                let place = place(at + 3).filter(|_| BY_PLACE.contains(&part.as_str()) && is(at + 4, ")"))?;
                return Some(format!("{name}[{place}]"));
            }
            name = format!("{name}.{part}");
            at += 2;
        }
    }

    /// Whether the name at `at` stands for the value it was given. The property of something else does not (`row.userId`), nor
    /// does the key of an object or of an argument (`{ userId: g.req.body.id }`, `find(user_id=…)`) : a variable which is
    /// called the same says nothing of them.
    pub(super) fn stands_for_a_value(&self, at: usize) -> bool {
        let before = self.significant_before(at);
        if let Some(link) = before.filter(|before| is_link(&self.tokens[*before])) {
            // (`this.userId` : a field of the instance is known by its name.)
            return link.checked_sub(1).is_some_and(|of| self.is_itself(&norm(&self.tokens[of].text)));
        }
        !self.is_a_key(at)
    }

    /// The names which are given a text and nothing else, by their names ([`norm`]), and the keys of an object of texts :
    /// `USERS = 'erp_users'`, `TABLES = { users: 'erp_users' }`.
    #[must_use]
    pub fn constants(&self) -> HashMap<String, String> {
        self.constants_of(self.assignments())
    }

    /// The names the code gives a text outside some bodies : the constants of a file and of its classes, not the variables of
    /// their methods.
    #[must_use]
    pub fn constants_outside(&self, bodies: &[Range<usize>]) -> HashMap<String, String> {
        let is_outside = |assignment: &Assignment| !bodies.iter().any(|body| body.contains(&assignment.value.start));
        self.constants_of(self.assignments().into_iter().filter(is_outside).collect())
    }

    fn constants_of(&self, assignments: Vec<Assignment>) -> HashMap<String, String> {
        let mut found = HashMap::new();
        let mut keys = Vec::new();
        for assignment in assignments {
            let name = assignment.name.clone().or_else(|| {
                assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
            });
            let Some(name) = name else { continue };
            if let Some(text) = self.literal(&assignment.value) {
                found.insert(name, text.to_owned());
                continue;
            }
            // An object with nothing but texts names things ; one with other values is a row or the query of a call.
            let texts: Option<Vec<(String, String)>> =
                self.entries(&assignment.value).filter(|entries| !entries.is_empty()).and_then(|entries| {
                    entries
                        .into_iter()
                        .map(|entry| Some((entry.key?, self.literal(&entry.value)?.to_owned())))
                        .collect()
                });
            keys.extend(texts.into_iter().flatten());
        }
        for (key, text) in keys {
            found.entry(key).or_insert(text);
        }
        found.retain(|name, _| !self.is_added_to(name, &(0..self.tokens.len())));
        found
    }

    /// The object a name holds which says where a table is : `place = { ...Constants.shop, collection: Constants.tables.orders }`.
    /// Such a one goes into the calls of `g.sys.db` as a whole (`query({ ...this.place, find })`). The one of the function which
    /// is read (`within`), else the one of the file or of the class.
    #[must_use]
    pub fn place_of_a_table(&self, name: &str, within: &Range<usize>) -> Option<&Range<usize>> {
        let known = self.places_of_tables().get(name)?;
        let of_the_function = known.iter().find(|place| within.contains(&place.value.start));
        of_the_function.or_else(|| known.iter().find(|place| place.is_shared)).map(|place| &place.value)
    }

    fn places_of_tables(&self) -> &HashMap<String, Vec<PlaceOfATable>> {
        self.known_places.get_or_init(|| {
            let mut found: HashMap<String, Vec<PlaceOfATable>> = HashMap::new();
            for assignment in self.assignments() {
                // `this.place = …` : one of the class, wherever it is written.
                let field = assignment.chain.as_ref().filter(|chain| chain.written.len() == 2);
                let field = field.filter(|chain| self.is_itself(&norm(&chain.written[0])));
                let field = field.and_then(|chain| chain.written.last()).map(|last| norm(last));
                let is_field = field.is_some();
                let Some(name) = field.or_else(|| assignment.name.clone()) else { continue };
                let entries = self.entries(&assignment.value).unwrap_or_default();
                if entries.iter().any(|entry| entry.key.as_deref() == Some("collection")) {
                    let at = assignment.value.start;
                    let is_shared = is_field || !self.methods().iter().any(|method| method.body.contains(&at));
                    found.entry(name).or_default().push(PlaceOfATable { value: assignment.value, is_shared });
                }
            }
            found
        })
    }

    /// The names of the parameters of functions which are handed to somebody else, each with what the call is given beside the
    /// function, and what it is made on : `shop` with `id` of `Shops.withLock(g, id, async (shop) => …)`, `user` with
    /// `Users.get(g, id)` of `Users.get(g, id).then((user) => …)`. What they get is made of that, whatever it is. Not the ones
    /// which are called for each value of a list : these are known ([`Self::handed_on_in`]).
    #[must_use]
    pub fn handed_to_others_in(&self, range: &Range<usize>) -> Vec<(String, Range<usize>)> {
        let mut found = Vec::new();
        for chain in self.chains_in(range) {
            let Tail::Call { method, args, .. } = &chain.tail else { continue };
            if is_for_each(method) {
                continue;
            }
            let mut names: Vec<String> = Vec::new();
            let mut functions: Vec<usize> = Vec::new();
            for (at, argument) in args.iter().enumerate() {
                let by_name = argument.len() == 1
                    && self.tokens[argument.start].kind == Kind::Ident
                    && self.functions.contains_key(&norm(&self.tokens[argument.start].text));
                if let Some(parameters) = self.parameters_of_a_function(argument) {
                    names.extend(parameters.into_iter().flatten().map(|parameter| parameter.name));
                } else if by_name {
                    names.extend(self.functions[&norm(&self.tokens[argument.start].text)].iter().cloned());
                } else {
                    continue;
                }
                functions.push(at);
            }
            if names.is_empty() {
                continue;
            }
            let first = args.first().map_or(chain.tokens.end, |first| first.start);
            let beside =
                args.iter().enumerate().filter(|(at, _)| !functions.contains(at)).map(|(_, value)| value.clone());
            let given: Vec<Range<usize>> = beside.chain(std::iter::once(chain.tokens.start..first)).collect();
            found.extend(names.iter().flat_map(|name| given.iter().map(|value| (name.clone(), value.clone()))));
        }
        found
    }

    /// The names the functions a call is handed give what they get first : `shop` of `Shops.withLock(g, id, async (shop) => …)`. Of
    /// one which takes it apart (`async ({ userId }) => …`) each with its key.
    #[must_use]
    pub fn first_names_in(&self, call: &Call) -> Vec<(String, Option<String>)> {
        let functions = call.args.iter().filter_map(|argument| self.parameters_of_a_function(argument));
        let first = functions.filter_map(|parameters| parameters.into_iter().next());
        first.flatten().map(|parameter| (parameter.name, parameter.key)).collect()
    }

    /// Whether a part of the code adds to a name, or takes from it : `key += letter`. What it was given first is not what it
    /// holds.
    #[must_use]
    pub fn is_added_to(&self, name: &str, within: &Range<usize>) -> bool {
        const CHANGES: [&str; 14] =
            ["+=", "-=", "*=", "/=", "%=", ".=", "??=", "||=", "&&=", "|=", "&=", "^=", "++", "--"];
        within.clone().any(|at| {
            let token = &self.tokens[at];
            token.kind == Kind::Ident
                && CHANGES.iter().any(|sign| self.is_punct(at + 1, sign))
                && norm(&token.text) == name
        })
    }

    /// The path a root of a request starts with : `g.req`.
    #[must_use]
    pub fn request(&self) -> [&str; 2] {
        [self.root.as_str(), "req"]
    }

    /// Every value given to a name or to a path, in the order of the code.
    #[must_use]
    pub fn assignments(&self) -> Vec<Assignment> {
        self.assignments_in(&(0..self.tokens.len()))
    }

    /// Every value given to a name or to a path in a range of the tokens.
    #[must_use]
    pub fn assignments_in(&self, range: &Range<usize>) -> Vec<Assignment> {
        let mut found = Vec::new();
        for at in range.clone() {
            let token = &self.tokens[at];
            if token.kind == Kind::Punct && ASSIGNMENTS.contains(&token.text.as_str()) {
                match self.taken_apart(at) {
                    Some(each) => found.extend(each),
                    None => found.push(self.assignment_at(at)),
                }
            }
        }
        // The writes by a method : `query.put("find", …)`, `res.setStatusCode(403)`.
        for chain in self.chains_in(range) {
            if let Tail::Put { value } | Tail::Set { value } = &chain.tail {
                let value = value.clone();
                found.push(Assignment {
                    operator: None,
                    target: chain.tokens.start..value.start,
                    value,
                    chain: Some(chain),
                    name: None,
                    key: None,
                    is_put_into: false,
                    is_of_each: false,
                });
            }
        }
        found.sort_by_key(|assignment| assignment.target.start);
        found
    }

    /// The names which get the values of a list one after the other : the one of a loop (`for (const row of rows)`), and the
    /// parameter of a function which is called for each of them (`rows.map((row) => …)`). And what gets more of a value : a list
    /// (`rows.push(row)`), a text (`sql += …`).
    #[must_use]
    pub fn handed_on_in(&self, range: &Range<usize>) -> Vec<Assignment> {
        let mut found = Vec::new();
        for at in range.clone() {
            let token = &self.tokens[at];
            if token.is_name("for") {
                self.loop_at(at, &mut found);
            }
            if token.is("+=") {
                found.push(Assignment { is_put_into: true, ..self.assignment_at(at) });
            }
        }
        for chain in self.chains_in(range) {
            self.callback_of(&chain, &mut found);
            self.put_into_a_list(&chain, &mut found);
        }
        found
    }

    /// `rows.push(row)`, `ids.append(id)`, `seen.add(id)`, `array_push($rows, $row)`.
    fn put_into_a_list(&self, chain: &Chain, found: &mut Vec<Assignment>) {
        const PUTS: [&str; 9] =
            ["add", "addall", "addrange", "append", "extend", "prepend", "push", "pushback", "unshift"];
        let Tail::Call { method, args, .. } = &chain.tail else { return };
        let first = &self.tokens[chain.tokens.start];
        let (name, values) = if chain.path.is_empty() && method == "arraypush" {
            let Some((list, values)) = args.split_first() else { return };
            let is_a_name = list.len() == 1 && self.tokens[list.start].kind == Kind::Ident;
            (is_a_name.then(|| norm(&self.tokens[list.start].text)), values)
        } else {
            let is_a_list =
                PUTS.contains(&method.as_str()) && self.is_of_one_name(chain) && !self.is_itself(&norm(&first.text));
            (is_a_list.then(|| norm(&first.text)), args.as_slice())
        };
        let Some(name) = name.filter(|name| *name != self.root) else { return };
        for value in values {
            found.push(Assignment {
                operator: None,
                target: chain.tokens.start..chain.tokens.start,
                value: value.clone(),
                chain: None,
                name: Some(name.clone()),
                key: None,
                is_put_into: true,
                is_of_each: false,
            });
        }
    }

    /// Whether a method is called on one name alone : `rows.push(…)`, not `order.rows.push(…)`.
    fn is_of_one_name(&self, chain: &Chain) -> bool {
        let link = self.at(chain.tokens.start + 1).is_some_and(is_link);
        link && self.open_of_call(chain.tokens.start + 3).is_some()
    }

    fn loop_at(&self, at: usize, found: &mut Vec<Assignment>) {
        let tokens = &self.tokens;
        let mut open = self.significant(at + 1);
        if tokens.get(open).is_some_and(|token| token.is_name("await")) {
            open = self.significant(open + 1);
        }
        if !self.is_punct(open, "(") {
            return;
        }
        let (depth, end) = (tokens[open].depth + 1, self.closing(open));
        let parts = |index: &usize| {
            let token = &tokens[*index];
            token.depth == depth && (token.is_name("of") || token.is_name("in"))
        };
        let Some(middle) = (open + 1..end).find(parts) else { return };
        let target = open + 1..middle;
        // `for (const { id, license: one } of rows)` : `license` is a key alone.
        let is_a_pattern = target.clone().any(|index| self.is_punct(index, "{"));
        let is_a_key = |index: usize| is_a_pattern && self.is_punct(index + 1, ":");
        let is_a_name = |index: &usize| {
            let token = &tokens[*index];
            token.kind == Kind::Ident && token.text != "_" && !DECLARATIONS.contains(&token.text.as_str())
        };
        for at in target.clone().filter(|index| is_a_name(index) && !is_a_key(*index)) {
            let key = at.checked_sub(2).filter(|key| target.contains(key) && is_a_key(*key)).unwrap_or(at);
            found.push(Assignment {
                operator: None,
                target: target.clone(),
                value: middle + 1..end,
                chain: None,
                name: Some(norm(&tokens[at].text)),
                key: is_a_pattern.then(|| norm(plain(&tokens[key].text))),
                is_put_into: false,
                is_of_each: true,
            });
        }
    }

    fn callback_of(&self, chain: &Chain, found: &mut Vec<Assignment>) {
        let mut give = |method: &str, parameters: &[Vec<Named>], value: Range<usize>| {
            let at = usize::from(AS_THE_SECOND.contains(&method));
            for Named { name, key } in parameters.get(at).into_iter().flatten() {
                found.push(Assignment {
                    operator: None,
                    target: value.end..value.end,
                    value: value.clone(),
                    chain: None,
                    name: Some(name.clone()),
                    key: key.clone(),
                    is_put_into: false,
                    is_of_each: true,
                });
            }
        };
        let Tail::Call { method, args, .. } = &chain.tail else { return };
        // `Object.keys(body).forEach((key) => …)`, `rows.filter(isOpen).map((row) => …)` : the methods behind it, each called on what
        // the ones before it give.
        let mut next = self.significant(chain.tokens.end);
        while self.tokens.get(next).is_some_and(is_link) {
            let Some(name) = self.tokens.get(next + 1).filter(|name| name.kind == Kind::Ident) else { break };
            let Some(open) = self.open_of_call(next + 2) else { break };
            let method = norm(&name.text);
            let of_a_function = |arg: &Range<usize>| self.parameters_of_a_function(arg);
            if is_for_each(&method)
                && let Some(parameters) = self.arguments(open).iter().find_map(of_a_function)
            {
                give(&method, &parameters, chain.tokens.start..next);
            }
            next = self.significant(self.closing(open) + 1);
        }
        if chain.path.is_empty() || !is_for_each(method) {
            return;
        }
        let Some(parameters) = args.iter().find_map(|arg| self.parameters_of_a_function(arg)) else { return };
        // Up to the link before the name of the method.
        let first = args.first().map_or(chain.tokens.end, |first| first.start);
        let name = (chain.tokens.start..first)
            .rev()
            .find(|at| self.tokens[*at].kind == Kind::Ident && norm(&self.tokens[*at].text) == *method);
        let end = name.and_then(|name| self.significant_before(name)).unwrap_or(first);
        give(method, &parameters, chain.tokens.start..end);
    }

    /// The names of the parameters of a function written as a value : `(row) => …`, `row => …`, `function (row) { … }`.
    fn parameters_of_a_function(&self, value: &Range<usize>) -> Option<Vec<Vec<Named>>> {
        let mut start = self.significant(value.start);
        if self.tokens.get(start).is_some_and(|token| token.is_name("async")) {
            start = self.significant(start + 1);
        }
        let first = self.tokens.get(start).filter(|_| start < value.end)?;
        let is_arrow = |at: usize| self.is_punct(at, "=>");
        if first.is_name("function") {
            let open = (start + 1..value.end.min(start + 3)).find(|at| self.is_punct(*at, "("))?;
            return Some(self.names_of_parameters(open + 1..self.closing(open)));
        }
        if first.kind == Kind::Ident && is_arrow(self.significant(start + 1)) {
            return Some(vec![vec![Named { name: norm(&first.text), key: None }]]);
        }
        let close = first.is("(").then(|| self.closing(start))?;
        // `(row: Row): string => …`
        let has_an_arrow = (close + 1..value.end.min(close + 12)).any(is_arrow);
        has_an_arrow.then(|| self.names_of_parameters(start + 1..close))
    }

    /// What a function written as a value gives back : its body, and whether that is the value itself (`(row) => row.id`).
    #[must_use]
    pub(super) fn body_of_a_function(&self, value: &Range<usize>) -> Option<(Range<usize>, bool)> {
        self.parameters_of_a_function(value)?;
        let depth = self.tokens[self.significant(value.start)].depth;
        let is_arrow =
            |at: &usize| self.tokens[*at].depth == depth && (self.is_punct(*at, "=>") || self.is_punct(*at, "->"));
        let start = self.significant(value.clone().find(is_arrow)? + 1);
        if self.is_punct(start, "{") {
            return Some((start + 1..self.closing(start), false));
        }
        (start < value.end).then_some((start..value.end, true))
    }

    /// The names between the brackets of parameters, for each of them : more than one for an object or a pair which is taken
    /// apart (`({ id, name }) => …`).
    fn names_of_parameters(&self, between: Range<usize>) -> Vec<Vec<Named>> {
        let Some(depth) = self.tokens[between.clone()].iter().map(|token| token.depth).min() else { return Vec::new() };
        self.tokens[between]
            .split(|token| token.depth == depth && token.is(","))
            .map(|part| {
                // Without its type and its default : `row: Row`, `row = {}`.
                let end = part.iter().position(|token| token.depth == depth && (token.is(":") || token.is("=")));
                let part = &part[..end.unwrap_or(part.len())];
                // `{ license, months: m }` : `m` is the value of the key `months`.
                let is_a_pattern =
                    part.iter().find(|token| token.kind != Kind::Newline).is_some_and(|token| token.is("{"));
                let key_of = |at: usize| {
                    let is_it = |at: usize| part.get(at).is_some_and(|token| token.kind == Kind::Ident);
                    let is_named_anew = at > 1 && part[at - 1].is(":") && is_it(at - 2);
                    let is_a_key = part.get(at + 1).is_some_and(|next| next.is(":"));
                    let key = if is_named_anew { at - 2 } else { at };
                    (is_a_pattern && !is_a_key).then(|| norm(plain(&part[key].text)))
                };
                let names = part.iter().enumerate().filter(|(_, token)| token.kind == Kind::Ident);
                let names: Vec<Named> =
                    names.map(|(at, token)| Named { name: norm(&token.text), key: key_of(at) }).collect();
                names
            })
            .collect()
    }

    /// The value given by the operator at `at`.
    pub(super) fn assignment_at(&self, at: usize) -> Assignment {
        let depth = self.tokens[at].depth;
        // The statement starts after the last boundary of its level.
        let mut start = at;
        while start > 0 {
            let token = &self.tokens[start - 1];
            // `$row->{$column} = …` of PHP : the braces of a property are no block.
            if token.depth == depth
                && token.is("}")
                && let Some(open) =
                    (0..start - 1).rev().find(|index| self.tokens[*index].depth == depth && self.is_punct(*index, "{"))
                && open > 0
                && self.is_punct(open - 1, "->")
            {
                start = open - 1;
                continue;
            }
            // `const put = (key, value) => about[key] = value;` : what the function does begins behind its arrow.
            if token.depth < depth || (token.depth == depth && (is_boundary(token) || token.is("=>"))) {
                break;
            }
            start -= 1;
        }
        let target = start..at;
        let value = self.value_after(at);
        // `let x`, `val x: T`, `JsonObject x`, `x :=` : the name declared.
        let target_tokens: Vec<&Token> =
            self.tokens[target.clone()].iter().filter(|token| token.depth == depth).collect();
        let declared = target_tokens.first().is_some_and(|first| DECLARATIONS.contains(&first.text.as_str()));
        let typed_first = false;
        let name = if declared {
            let mut names = target_tokens
                .iter()
                .filter(|token| token.kind == Kind::Ident && !DECLARATIONS.contains(&token.text.as_str()));
            // `final Set<String> READS` of Java and C# : the type, then the name ; `val reads: Set<String>` : the name first.
            let named = if typed_first { names.next_back() } else { names.next() };
            named.map(|token| norm(&token.text))
        } else {
            match target_tokens.as_slice() {
                [only] if only.kind == Kind::Ident => Some(norm(&only.text)),
                [.., before, last]
                    if last.kind == Kind::Ident
                        && (before.kind == Kind::Ident || before.is(">") || before.is("]") || before.is("?")) =>
                {
                    Some(norm(&last.text))
                }
                _ => None,
            }
        };
        // The path given a value : the chain which ends at the operator. A name alone is a variable of the code,
        // whatever it stood for before : `body = {}` changes no request.
        let chain = (target.start..at)
            .filter(|index| self.starts_a_chain(*index))
            .filter_map(|index| self.chain_at(index))
            .find(|chain| chain.tokens.end == at && chain.tail == Tail::Path)
            .map(|chain| {
                let alone = if chain.tokens.len() == 1 { self.read_chain(chain.tokens.start, false) } else { None };
                alone.map(Arc::new).unwrap_or(chain)
            });
        Assignment { operator: Some(at), target, value, chain, name, key: None, is_put_into: false, is_of_each: false }
    }

    /// The names a value is given : `x = …`, `const { a, b: c } = …`, `const [a, b] = …`, `val (a, b) = …`.
    #[must_use]
    pub fn names_given(&self, assignment: &Assignment) -> Vec<String> {
        let one = assignment.name.clone().or_else(|| {
            assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
        });
        if let Some(one) = one {
            return vec![one];
        }
        assignment
            .operator
            .map(|at| self.destructured(at).into_iter().map(|(_, name)| norm(&name)).collect())
            .unwrap_or_default()
    }

    /// The bracket which ends the pattern before the operator at `at`, whatever type it has : `]` of `const [card, user] = …`, and
    /// the first one of `const [card, user]: [ICard, any] = …`.
    pub(super) fn end_of_a_pattern(&self, at: usize) -> Option<usize> {
        let depth = self.tokens.get(at).map_or(0, |sign| sign.depth);
        // Back to the word which declares it, over the brackets of the type.
        let word = (0..at)
            .rev()
            .take_while(|before| {
                let token = &self.tokens[*before];
                token.depth > depth || (token.depth == depth && token.kind != Kind::Newline && !token.is(";"))
            })
            .find(|before| {
                let token = &self.tokens[*before];
                token.depth == depth && DECLARATIONS.contains(&token.text.as_str())
            });
        let open = word.map(|word| word + 1).filter(|open| self.is_punct(*open, "{") || self.is_punct(*open, "["));
        let close = open.map(|open| self.closing(open)).filter(|close| self.is_punct(close + 1, ":"));
        if let Some(close) = close.filter(|close| close + 1 < at) {
            return Some(close);
        }
        at.checked_sub(1).filter(|close| ["}", "]", ")"].iter().any(|end| self.is_punct(*close, end)))
    }

    /// The names the pattern before the operator at `at` declares, each with the key it takes, as written : `{ auth,
    /// query: q }` gives `auth` and `query` as `q`. Nothing when no name is declared.
    pub(super) fn destructured(&self, at: usize) -> Vec<(String, String)> {
        let Some(close) = self.end_of_a_pattern(at) else { return Vec::new() };
        let depth = self.tokens[close].depth;
        let opener = |index: &usize| {
            self.tokens[*index].depth == depth && ["{", "[", "("].iter().any(|start| self.is_punct(*index, start))
        };
        let Some(open) = (0..close).rev().find(opener) else { return Vec::new() };
        let is_declared = open
            .checked_sub(1)
            .and_then(|index| self.tokens.get(index))
            .is_some_and(|token| DECLARATIONS.contains(&token.text.as_str()));
        if !is_declared {
            return Vec::new();
        }
        let is_name = |token: &&Token| token.kind == Kind::Ident && !DECLARATIONS.contains(&token.text.as_str());
        self.arguments(open)
            .into_iter()
            .filter(|part| !self.is_punct(part.start, "..."))
            .filter_map(|part| {
                let key = self.tokens[part.clone()].iter().position(|token| is_name(&token))? + part.start;
                let local = if self.is_punct(key + 1, ":") {
                    self.tokens[key + 2..part.end.max(key + 2)].iter().find(is_name)?
                } else {
                    &self.tokens[key]
                };
                Some((plain(&self.tokens[key].text).to_owned(), local.text.clone()))
            })
            .collect()
    }

    /// The tokens of a value, after the operator at `at` : up to the end of its statement.
    #[must_use]
    pub fn value_after(&self, at: usize) -> Range<usize> {
        let depth = self.tokens.get(at).map_or(0, |token| token.depth);
        let mut end = at + 1;
        let mut angles = 0_usize;
        while end < self.tokens.len() {
            let token = &self.tokens[end];
            if token.depth == depth {
                angles = self.angles_after(end, angles);
            }
            if token.depth < depth || (token.depth == depth && (token.is(";") || (token.is(",") && angles == 0))) {
                break;
            }
            if token.depth == depth && token.kind == Kind::Newline && !self.goes_on(end) {
                break;
            }
            end += 1;
        }
        self.trimmed(at + 1..end)
    }

    /// How many brackets of a type are open after the token at `at` (`Map<String, Object>`, `List<?>`), from how
    /// many were open before it : the commas inside them part no arguments.
    fn angles_after(&self, at: usize, open: usize) -> usize {
        let token = &self.tokens[at];
        if token.is("<") {
            let names_a_type = at.checked_sub(1).and_then(|before| self.tokens.get(before)).is_some_and(|before| {
                before.kind == Kind::Ident && before.text.chars().next().is_some_and(char::is_uppercase)
            });
            return if names_a_type || open > 0 { open + 1 } else { open };
        }
        if open > 0 && token.is(">") {
            return open - 1;
        }
        if open > 0 && token.is(">>") {
            return open.saturating_sub(2);
        }
        // What can not be inside a type ends it : a type was no type.
        if open > 0 && (token.is(";") || token.is("=") || token.is("&&") || token.is("||") || token.is("(")) {
            return 0;
        }
        open
    }

    /// Whether the statement goes on after the line break at `at` : the line ends with an operator, or the next one
    /// starts with one.
    fn goes_on(&self, at: usize) -> bool {
        let before = at.checked_sub(1).and_then(|index| self.tokens.get(index));
        let after = self.tokens.get(at + 1);
        let continues_after = |token: &Token| {
            token.kind == Kind::Punct
                && [
                    "=", "+", "-", "*", "/", "?", ":", ",", "(", "[", "{", "&&", "||", "??", "?:", "=>", "->", ".",
                    "|", "&",
                ]
                .contains(&token.text.as_str())
        };
        let continues_before = |token: &Token| {
            token.kind == Kind::Punct
                && [".", "?.", "->", "?->", "?", ":", "+", "-", "*", "/", "&&", "||", "??", "?:", "|", "&", "!!."]
                    .contains(&token.text.as_str())
        };
        before.is_some_and(continues_after) || after.is_some_and(continues_before)
    }

    /// The first parameter of `main` : the name `g` has.
    fn main_parameter(&self) -> Option<String> {
        let open = self.main_parameters()?;
        let first = self.arguments(open).into_iter().next()?;
        let names: Vec<&Token> = self.tokens[first].iter().filter(|token| token.kind == Kind::Ident).collect();
        // `g: G`, `g` : the name comes first.
        let name = names.first()?;
        Some(norm(&name.text))
    }

    /// The index of the `(` of the parameters of `main`.
    #[must_use]
    pub fn main_parameters(&self) -> Option<usize> {
        (0..self.tokens.len())
            .find(|at| {
                let token = &self.tokens[*at];
                token.kind == Kind::Ident
                    && norm(&token.text) == "main"
                    && token.depth <= 1
                    && self.is_punct(at + 1, "(")
                    && {
                        // A definition, not a call : a keyword before it, a type, or `=` (`const main = async (g) =>`).
                        let before = at.checked_sub(1).and_then(|index| self.tokens.get(index));
                        before.is_some_and(|before| {
                            ["function", "def", "fn", "fun", "func"].contains(&before.text.as_str())
                                || (before.kind == Kind::Ident && !["return", "await"].contains(&before.text.as_str()))
                                || before.is(">")
                                || before.is("?")
                                || before.is("]")
                        })
                    }
            })
            .map(|at| at + 1)
            .or_else(|| {
                // `const main = async (g) => { … }`
                (0..self.tokens.len())
                    .find(|at| {
                        self.tokens[*at].kind == Kind::Ident
                            && norm(&self.tokens[*at].text) == "main"
                            && self.is_punct(at + 1, "=")
                    })
                    .and_then(|at| (at + 2..self.tokens.len().min(at + 6)).find(|index| self.is_punct(*index, "(")))
            })
    }

    /// The tokens of the body of `main` : inside its braces, or the lines below `def main` in Python.
    #[must_use]
    pub fn main_body(&self) -> Option<Range<usize>> {
        let open = self.main_parameters()?;
        let close = self.closing(open);
        let brace = (close + 1..self.tokens.len()).find(|at| self.is_punct(*at, "{") || self.is_punct(*at, ";"))?;
        if !self.is_punct(brace, "{") {
            return None;
        }
        Some(brace + 1..self.closing(brace))
    }

    /// Whether the token at `at` is the first of its line.
    #[must_use]
    pub fn starts_line(&self, at: usize) -> bool {
        let Some(token) = self.tokens.get(at) else { return false };
        let line_start = self.lines.start_of(self.lines.line(token.start)).unwrap_or(0);
        self.code.get(line_start..token.start).is_some_and(|before| before.trim().is_empty())
    }

    /// How far the line of the token at `at` is indented, in letters (a tab is 8).
    #[must_use]
    pub fn indent_of(&self, at: usize) -> usize {
        let Some(token) = self.tokens.get(at) else { return 0 };
        let line_start = self.lines.start_of(self.lines.line(token.start)).unwrap_or(0);
        self.code
            .get(line_start..)
            .unwrap_or_default()
            .chars()
            .take_while(|letter| *letter == ' ' || *letter == '\t')
            .map(|letter| if letter == '\t' { 8 } else { 1 })
            .sum()
    }

    /// The line (from 1) of the token at `at`.
    #[must_use]
    pub fn line_of(&self, at: usize) -> usize {
        self.tokens.get(at).map_or(1, |token| self.lines.line(token.start))
    }

    /// The names the code takes from modules.
    #[must_use]
    pub fn imports(&self) -> Vec<Import> {
        self.imports_of_typescript()
    }

    fn imports_of_typescript(&self) -> Vec<Import> {
        let mut found = Vec::new();
        for (at, token) in self.tokens.iter().enumerate() {
            if !token.is_name("import") {
                continue;
            }
            // `import a, { b as c } from 'm'` : names and brackets up to the module.
            let depth = token.depth;
            let is_part = |token: &Token| {
                token.kind == Kind::Ident
                    || token.kind == Kind::Newline
                    || ["{", "}", ",", "*"].iter().any(|punct| token.is(punct))
            };
            let Some(end) = (at + 1..self.tokens.len()).find(|index| !is_part(&self.tokens[*index])) else { continue };
            if self.tokens[end].kind != Kind::Str || self.tokens[end].depth != depth {
                continue;
            }
            let module = self.tokens[end].value.clone();
            let mut add = |local: &Token, name: Option<&Token>| {
                found.push(Import {
                    local: local.text.clone(),
                    name: name.map(|name| name.text.clone()),
                    module: module.clone(),
                });
            };
            for index in at + 1..end {
                let token = &self.tokens[index];
                if token.is("{") {
                    for part in self.arguments(index) {
                        let names: Vec<&Token> = self.tokens[part]
                            .iter()
                            .filter(|token| token.kind == Kind::Ident && !token.is_name("type"))
                            .collect();
                        match names.as_slice() {
                            [name] => add(name, Some(name)),
                            [name, .., local] => add(local, Some(name)),
                            [] => {}
                        }
                    }
                } else if token.kind == Kind::Ident
                    && token.depth == depth
                    && !["type", "from", "as"].contains(&token.text.as_str())
                {
                    add(token, None);
                }
            }
        }
        for mut assignment in self.assignments() {
            let value = self.skip_casts(&assignment.value);
            let Some(chain) = self.chain_at(value.start) else { continue };
            let Tail::Call { method, args, .. } = &chain.tail else { continue };
            if !chain.path.is_empty() || !["require", "import"].contains(&method.as_str()) {
                continue;
            }
            let Some(module) = args.first().and_then(|module| self.literal(module)).map(str::to_owned) else {
                continue;
            };
            // `require('child_process').exec`
            let after = chain.tokens.end;
            let of = self.tokens.get(after).filter(|token| is_link(token));
            let of = of.and_then(|_| self.tokens.get(after + 1)).map(|name| name.text.clone());
            let names = assignment.operator.map(|at| self.destructured(at)).unwrap_or_default();
            if names.is_empty() {
                // `const shell = …` : the name as it is written before the operator.
                let given = self.names_given(&assignment);
                let local = assignment
                    .target
                    .find(|at| self.tokens[*at].kind == Kind::Ident && given.contains(&norm(&self.tokens[*at].text)));
                found.extend(local.map(|local| Import { local: self.tokens[local].text.clone(), name: of, module }));
            } else {
                found.extend(names.into_iter().map(|(name, local)| Import {
                    local,
                    name: Some(name),
                    module: module.clone(),
                }));
            }
        }
        found
    }

    /// Whether the name at `at`, followed by `(`, is the one a method of a class, of an interface or of an object of
    /// TypeScript is declared with : `exec(command: string): Promise<string> {`, `exec(command: string): void;`.
    pub(super) fn declares_method(&self, at: usize) -> bool {
        // `if (…) {` : a word of the language is no name of a method.
        const WORDS: [&str; 8] = ["if", "for", "while", "switch", "catch", "with", "function", "return"];
        let is_word = |token: &Token| WORDS.contains(&token.text.as_str());
        let open = self.after_type_parameters(at + 1);
        if !self.is_punct(open, "(") || self.tokens.get(at).is_none_or(is_word) {
            return false;
        }
        let close = self.closing(open);
        // A block, or a type.
        if !(self.is_punct(self.significant(close + 1), "{") || self.is_punct(close + 1, ":")) {
            return false;
        }
        // At the start of its statement, or after a word such as `static` : what follows a `?` is a value.
        let Some(before) = self.significant_before(at) else { return true };
        let token = &self.tokens[before];
        let starts = ["{", "}", ";", ","].iter().any(|punct| token.is(punct));
        let is_new_line = before + 1 < at && !self.goes_on(before + 1);
        let is_modified = token.is("*") || (token.kind == Kind::Ident && MODIFIERS.contains(&token.text.as_str()));
        starts || is_new_line || is_modified
    }

    /// Whether the name at `at` is the one of a function or a method the code declares there, and no call of one.
    #[must_use]
    pub fn declares(&self, at: usize) -> bool {
        self.parameters_of_declared(at).is_some()
    }

    /// Every call of the code, the ones of the code inside its strings too : the methods and functions called with
    /// arguments. What the code declares is no call.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        self.calls_in(&(0..self.tokens.len()))
    }

    /// Every call of a range of the tokens.
    #[must_use]
    pub fn calls_in(&self, range: &Range<usize>) -> Vec<Call> {
        let mut found: Vec<Call> = Vec::new();
        for chain in self.chains_in(range) {
            if self.declares(chain.tokens.start) {
                continue;
            }
            // The name before the one of the method at `name_at`.
            let holder_before = |name_at: usize| {
                let link = self.significant_before(name_at).filter(|link| is_link(&self.tokens[*link]))?;
                let before = self.significant_before(link)?;
                (self.tokens[before].kind == Kind::Ident)
                    .then(|| self.tokens[before].text.trim_start_matches('$').to_owned())
            };
            // `Math.random()`, `MD5.Create()` : the calls without arguments the path went through.
            for (before, name_at) in &chain.bare_calls {
                let name = &self.tokens[*name_at];
                found.push(Call {
                    path: chain.path[..(*before).min(chain.path.len())].to_vec(),
                    method: norm(&name.text),
                    written: name.text.clone(),
                    args: Vec::new(),
                    tokens: chain.tokens.start
                        ..(self.closing(self.open_of_call(name_at + 1).unwrap_or(name_at + 1)) + 1)
                            .min(self.tokens.len()),
                    holder: holder_before(*name_at),
                });
            }
            if let Tail::Call { method, written, args } = chain.tail.clone() {
                // The `(` of the call is the one which is closed where the chain ends.
                let depth = self.tokens[chain.tokens.end - 1].depth;
                let open =
                    (chain.tokens.clone()).rev().find(|at| self.tokens[*at].depth == depth && self.is_punct(*at, "("));
                let name = open.and_then(|open| {
                    let is_its_name =
                        |at: &usize| self.tokens[*at].kind == Kind::Ident && self.open_of_call(*at + 1) == Some(open);
                    (chain.tokens.start..open).rev().find(is_its_name)
                });
                let holder = name.and_then(holder_before);
                found.push(Call {
                    path: chain.path.clone(),
                    method,
                    written,
                    args,
                    tokens: chain.tokens.clone(),
                    holder,
                });
            }
        }
        found.sort_by_key(|call| call.tokens.start);
        found
    }

    /// The method called on what the tokens before `at` give : `require('child_process').exec(…)`, `new Orders(g).pay(…)`.
    #[must_use]
    pub fn call_after(&self, at: usize) -> Option<Call> {
        let link = self.significant(at);
        let name_at = link + 1;
        let name = self.tokens.get(link).filter(|token| is_link(token)).and(self.tokens.get(name_at))?;
        let open = self.open_of_call(name_at + 1).filter(|_| name.kind == Kind::Ident)?;
        Some(Call {
            path: Vec::new(),
            method: norm(&name.text),
            written: name.text.clone(),
            args: self.arguments(open),
            tokens: name_at..(self.closing(open) + 1).min(self.tokens.len()),
            holder: None,
        })
    }

    /// Where the statement of the token at `at` starts : after the last line break, `;` or brace of its level.
    #[must_use]
    pub fn statement_start(&self, at: usize) -> usize {
        let depth = self.tokens.get(at).map_or(0, |token| token.depth);
        let mut start = at.min(self.tokens.len());
        while start > 0 {
            let token = &self.tokens[start - 1];
            if token.depth < depth
                || (token.depth == depth
                    && (token.kind == Kind::Newline || token.is(";") || token.is("{") || token.is("}")))
            {
                break;
            }
            start -= 1;
        }
        start
    }

    /// The tokens of the condition of the `if` at `at`.
    #[must_use]
    pub fn condition_after(&self, at: usize) -> Option<Range<usize>> {
        let tokens = &self.tokens;
        if tokens.get(at + 1).is_some_and(|open| open.is("(")) {
            return Some(at + 2..self.closing(at + 1));
        }
        let depth = tokens[at].depth;
        let end = (at + 1..tokens.len())
            .find(|index| tokens[*index].depth == depth && (tokens[*index].is("{") || tokens[*index].is(":")))?;
        Some(at + 1..end)
    }

    /// Whether the branch after a condition (which ends before `after`) returns at once, with nothing : `return;`,
    /// `return null`, `return nil, nil`, `return Ok(Value::Null)`.
    #[must_use]
    pub fn returns_early(&self, after: usize) -> bool {
        let tokens = &self.tokens;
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
        let end = self.statement_end(at);
        tokens[at + 1..end.max(at + 1)].iter().all(|token| {
            token.is(";")
                || token.is(",")
                || token.is("(")
                || token.is(")")
                || token.is("::")
                || ["null", "None", "nil", "Ok", "Value", "Null", "undefined"].contains(&token.text.as_str())
        })
    }

    /// Where the statement of the token at `at` ends (the index after its last token).
    #[must_use]
    pub fn statement_end(&self, at: usize) -> usize {
        let start = self.statement_start(at);
        let depth = self.tokens.get(start).map_or(0, |token| token.depth);
        let mut end = at;
        while end < self.tokens.len() {
            let token = &self.tokens[end];
            if token.depth < depth || (token.depth == depth && token.is(";")) {
                break;
            }
            if token.depth == depth && token.kind == Kind::Newline && !self.goes_on(end) {
                break;
            }
            end += 1;
        }
        end
    }

    /// The statement of the token at `at`.
    #[must_use]
    pub fn statement_of(&self, at: usize) -> Range<usize> {
        self.statement_start(at)..self.statement_end(at)
    }

    /// What the code gives back : the values of its `return` statements, of `Ok(…)` of Rust, and what it puts into
    /// `g.res.output`.
    #[must_use]
    pub fn returned(&self) -> Vec<Range<usize>> {
        self.returned_in(&(0..self.tokens.len()))
    }

    /// What the code of a range of the tokens gives back.
    #[must_use]
    pub fn returned_in(&self, range: &Range<usize>) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        for at in range.clone() {
            let token = &self.tokens[at];
            if token.is_name("return") {
                let end = self.statement_end(at);
                if at + 1 < end {
                    found.push(at + 1..end);
                }
            }
        }
        for assignment in self.assignments_in(range) {
            let output = assignment.chain.as_ref().is_some_and(|chain| {
                chain.path.len() == 3
                    && chain.path[0] == self.root
                    && chain.path[1] == "res"
                    && chain.path[2] == "output"
            });
            if output {
                found.push(assignment.value);
            }
        }
        found
    }

    /// The names which stand for a path : `person = g.req.auth.authAMDB`, `query := g.Req.Query()`. Twice, so a name
    /// given another name is followed whichever comes first.
    fn collect_aliases(&mut self) {
        self.add_aliases_of(&(0..self.tokens.len()));
    }

    /// Adds the names which stand for a path in a range of the tokens.
    pub(super) fn add_aliases_of(&mut self, range: &Range<usize>) {
        // (The chains which are kept go by the names known before.)
        self.known_chains = None;
        for _ in 0..2 {
            let mut found: HashMap<String, Vec<String>> = self.aliases.clone();
            for assignment in self.assignments_in(range) {
                let Some(name) = assignment.name.clone().or_else(|| {
                    assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
                }) else {
                    continue;
                };
                let value = self.skip_casts(&assignment.value);
                let Some(chain) = self.chain_at(value.start) else { continue };
                // The value is the path itself, or the path cast or given a default : `x as T`, `x ?? {}`.
                let whole = chain.tokens.end >= value.end
                    || self.tokens.get(chain.tokens.end).is_some_and(|after| {
                        after.is_name("as")
                            || after.is("??")
                            || after.is("?:")
                            || after.is_name("or")
                            || after.is("||")
                            || after.is(";")
                    });
                if whole && chain.tail == Tail::Path && chain.path.first() == Some(&self.root) && name != self.root {
                    found.insert(name, chain.path.clone());
                }
            }
            // `const { auth, query: q } = g.req` of TypeScript : each name stands for its key.
            for at in range.clone() {
                if !self.is_punct(at, "=") || !at.checked_sub(1).is_some_and(|before| self.is_punct(before, "}")) {
                    continue;
                }
                let value = self.skip_casts(&self.value_after(at));
                let Some(chain) = self
                    .chain_at(value.start)
                    .filter(|chain| chain.tail == Tail::Path && chain.path.first() == Some(&self.root))
                else {
                    continue;
                };
                for (key, local) in self.destructured(at) {
                    let mut path = chain.path.clone();
                    path.push(norm(&key));
                    found.insert(norm(&local), path);
                }
            }
            // (Nothing new : the second look says the same.)
            if found == self.aliases {
                break;
            }
            self.aliases = found;
        }
    }

    /// The functions of the code, each with the names of its parameters : `def stamp(row)`, `function stamp($row)`,
    /// `static void stamp(Map row)`, `const stamp = (row) => …`, `stamp := func(row am.M)`, `let stamp = |row| …`.
    fn collect_functions(&mut self) {
        let mut found: HashMap<String, Vec<String>> = HashMap::new();
        let tokens = &self.tokens;
        for (at, token) in tokens.iter().enumerate() {
            if let Some(open) = self.parameters_of_function(at) {
                found.insert(norm(&token.text), self.parameters(open));
            }
        }
        // A function given to a name : `const stamp = (row) => …`, `$stamp = fn ($row) => …`, `stamp := func(row am.M)`,
        // `let stamp = |row: &mut Value| …`, `stamp = lambda row: …`.
        for assignment in self.assignments() {
            let Some(name) = assignment.name.clone().or_else(|| {
                assignment.chain.as_ref().filter(|chain| chain.path.len() == 1).map(|chain| chain.path[0].clone())
            }) else {
                continue;
            };
            let value = assignment.value;
            let mut start = value.start;
            while tokens.get(start).is_some_and(|token| token.is_name("async") || token.is_name("static")) {
                start += 1;
            }
            let Some(first) = tokens.get(start) else { continue };
            let parameters = if first.is("(") && self.lambda_after(self.closing(start)) {
                Some(self.parameters(start))
            } else if (first.is_name("function") || first.is_name("fn") || first.is_name("func"))
                && self.is_punct(start + 1, "(")
            {
                Some(self.parameters(start + 1))
            } else if first.is("|") {
                let close = (start + 1..value.end).find(|index| self.is_punct(*index, "|"));
                close.map(|close| {
                    self.tokens[start + 1..close]
                        .iter()
                        .filter(|token| token.kind == Kind::Ident)
                        .take(1)
                        .map(|token| norm(&token.text))
                        .collect()
                })
            } else if first.is_name("lambda") {
                let colon = (start + 1..value.end).find(|index| self.is_punct(*index, ":"));
                colon.map(|colon| {
                    self.tokens[start + 1..colon]
                        .iter()
                        .filter(|token| token.kind == Kind::Ident)
                        .map(|token| norm(&token.text))
                        .collect()
                })
            } else if first.kind == Kind::Ident && self.is_punct(start + 1, "=>") {
                Some(vec![norm(&first.text)])
            } else {
                None
            };
            if let Some(parameters) = parameters {
                found.insert(name, parameters);
            }
        }
        self.functions = Arc::new(found);
    }

    /// The `(` of the parameters when the name at `at` is the one a function is declared with : after `function`.
    pub(super) fn parameters_of_function(&self, at: usize) -> Option<usize> {
        let open = self.after_type_parameters(at + 1);
        let is_declared = self.tokens.get(at)?.kind == Kind::Ident
            && at
                .checked_sub(1)
                .and_then(|before| self.tokens.get(before))
                .is_some_and(|before| before.is_name("function"));
        (is_declared && self.is_punct(open, "(")).then_some(open)
    }

    /// The functions the code declares by a name (`def merge(…):`, `function merge(…) {`, `fun merge(…) = …`,
    /// `JsonNode Merge(…) => …`), each with the tokens of its body : what a body reads is what a call of its function
    /// reads. The functions given to a name (`const merge = (…) => …`) are values of their assignments.
    #[must_use]
    pub fn function_bodies(&self) -> &[(String, Range<usize>)] {
        self.known_bodies.get_or_init(|| {
            (0..self.tokens.len())
                .filter_map(|at| {
                    let (body, _) = self.body_after(at, self.parameters_of_function(at)?)?;
                    Some((norm(&self.tokens[at].text), body))
                })
                .collect()
        })
    }

    /// Whether the token after the `)` at `close` makes what came before the parameters of a lambda.
    fn lambda_after(&self, close: usize) -> bool {
        let mut after = close + 1;
        // `(row: any): void =>` : a type of what it gives.
        if self.is_punct(after, ":") {
            while after < self.tokens.len()
                && !self.is_punct(after, "=>")
                && !self.is_punct(after, "{")
                && self.tokens[after].kind != Kind::Newline
            {
                after += 1;
            }
        }
        self.is_punct(after, "=>") || self.is_punct(after, "->")
    }

    /// The names of the parameters between the `(` at `open` and its `)`.
    fn parameters(&self, open: usize) -> Vec<String> {
        self.arguments(open)
            .into_iter()
            .filter_map(|parameter| {
                let names: Vec<&Token> =
                    self.tokens[parameter].iter().filter(|token| token.kind == Kind::Ident).collect();
                // `row: any`, `row` : the name comes first.
                let name = names.iter().find(|token| !["mut", "ref", "self"].contains(&token.text.as_str()));
                name.map(|token| norm(&token.text))
            })
            .collect()
    }

    /// A value without the casts and brackets before it : `(JsonObject) x`, `(x)`, `await x`, `&mut x`.
    #[must_use]
    pub fn skip_casts(&self, value: &Range<usize>) -> Range<usize> {
        let mut start = value.start;
        while let Some(token) = self.tokens.get(start) {
            if start >= value.end {
                break;
            }
            if token.is("(") && self.is_cast(start) {
                start = self.closing(start) + 1;
            } else if let Some(after) = self.after_a_type_cast(start, value.end) {
                start = after;
            } else if token.is("(")
                || token.is("&")
                || token.is("*")
                || token.is("!")
                || token.is_name("await")
                || token.is_name("mut")
                || token.is_name("new")
                || token.is_name("yield")
                || token.is_name("ref")
                || token.is_name("out")
            {
                start += 1;
            } else {
                break;
            }
        }
        start..value.end
    }

    /// The two values of a choice : `a` and `b` of `test ? a : b`, `None` for a value which is none.
    #[must_use]
    pub fn choice(&self, value: &Range<usize>) -> Option<(Range<usize>, Range<usize>)> {
        let depth = self.tokens.get(value.start)?.depth;
        let sign = |from: usize, sign: &str| {
            (from..value.end).find(|at| self.tokens[*at].depth == depth && self.is_punct(*at, sign))
        };
        let asks = sign(value.start + 1, "?")?;
        let or = sign(asks + 1, ":")?;
        (asks + 1 < or && or + 1 < value.end).then_some((asks + 1..or, or + 1..value.end))
    }

    /// Where the value starts behind a cast of TypeScript at `at` : `<any>value`, `<db.IOrder[]>rows`, `<Map<string, any>>{ … }`.
    /// `None` when there is none.
    fn after_a_type_cast(&self, at: usize, end: usize) -> Option<usize> {
        if !self.is_punct(at, "<") {
            return None;
        }
        let mut open = 0_i32;
        for index in at..end {
            let token = &self.tokens[index];
            match token.text.as_str() {
                "<" => open += 1,
                ">" => open -= 1,
                ">>" => open -= 2,
                ">>>" => open -= 3,
                _ => {}
            }
            if open <= 0 {
                return (index + 1 < end).then_some(index + 1);
            }
            let is_of_a_type = matches!(token.kind, Kind::Ident | Kind::Newline)
                || token.is_literal()
                || ["<", ">", ">>", ">>>", ".", ",", "|", "&", "?", ":", ";", "[", "]", "{", "}", "(", ")", "=>"]
                    .iter()
                    .any(|punct| token.is(punct));
            if !is_of_a_type {
                return None;
            }
        }
        None
    }

    /// Whether the `(` at `open` is a cast of Java or C# : `(Type) value`, `(Map<String, Object>) row`.
    pub(super) fn is_cast(&self, open: usize) -> bool {
        if !false {
            return false;
        }
        let close = self.closing(open);
        let inside = &self.tokens[open + 1..close.min(self.tokens.len())];
        let looks_like_a_type = !inside.is_empty()
            && inside.first().is_some_and(|token| {
                token.kind == Kind::Ident && token.text.chars().next().is_some_and(char::is_uppercase)
            })
            && inside.iter().all(|token| {
                token.kind == Kind::Ident || [".", "<", ">", ",", "?", "[", "]"].iter().any(|punct| token.is(punct))
            });
        looks_like_a_type && self.tokens.get(close + 1).is_some_and(|after| after.kind == Kind::Ident || after.is("("))
    }

    /// Every string literal of the code, the ones inside the code of its strings too.
    #[must_use]
    pub fn literals(&self) -> Vec<String> {
        fn walk(tokens: &[Token], found: &mut Vec<String>) {
            for token in tokens {
                if token.kind == Kind::Str {
                    if token.holes.is_empty() && !found.contains(&token.value) {
                        found.push(token.value.clone());
                    }
                    for hole in &token.holes {
                        walk(hole, found);
                    }
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.tokens, &mut found);
        found
    }
}

/// Whether a token is an operator of access : `.`, `?.`, `!!.`.
pub(super) fn is_link(token: &Token) -> bool {
    token.kind == Kind::Punct && matches!(token.text.as_str(), "." | "?." | "!!.")
}

fn is_link_or_index(token: &Token) -> bool {
    is_link(token) || token.is("[")
}

/// Whether a token ends what comes before it : a statement, a block, a line.
fn is_boundary(token: &Token) -> bool {
    token.kind == Kind::Newline || token.is(";") || token.is("{") || token.is("}") || token.is(",")
}

/// The part a getter gets : `getQuery` → `Query`, `query_mut` → `query`, `Query` → `Query`.
fn getter(name: &str) -> String {
    let name = name.strip_suffix("_mut").unwrap_or(name);
    match name.strip_prefix("get") {
        Some(rest) if rest.chars().next().is_some_and(|letter| letter.is_uppercase() || letter == '_') => {
            rest.trim_start_matches('_').to_owned()
        }
        _ => name.to_owned(),
    }
}

/// The property a setter sets : `setStatusCode` and `SetStatusCode` → `StatusCode`, `set_status_code` →
/// `status_code`. `None` for a method which is no setter.
fn setter(name: &str) -> Option<String> {
    let rest = name.strip_prefix("set").or_else(|| name.strip_prefix("Set"))?;
    let rest = rest.strip_prefix('_').unwrap_or(rest);
    let first = rest.chars().next()?;
    (first.is_alphabetic() && (name.as_bytes().get(3) == Some(&b'_') || first.is_uppercase())).then(|| rest.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(code: &str, family: Family) -> Vec<String> {
        let source = Source::read(code, family);
        source.chains().iter().map(|chain| chain.dotted()).collect()
    }

    fn written(code: &str, family: Family) -> Vec<String> {
        let source = Source::read(code, family);
        source
            .assignments()
            .iter()
            .filter_map(|assignment| assignment.chain.as_ref().map(|chain| chain.dotted()))
            .collect()
    }

    #[test]
    fn names_are_compared_without_their_case_and_underscores() {
        assert_eq!(norm("$req_Info"), "reqinfo");
        assert_eq!(norm("IsApiRequestFromUser"), "isapirequestfromuser");
        assert_eq!(getter("getQuery"), "Query");
        assert_eq!(getter("query_mut"), "query");
        assert_eq!(getter("getaway"), "getaway");
        assert_eq!(setter("setStatusCode").as_deref(), Some("StatusCode"));
        assert_eq!(setter("SetBody").as_deref(), Some("Body"));
        assert_eq!(setter("set_status_code").as_deref(), Some("status_code"));
        assert_eq!(setter("settle"), None);
        assert_eq!(setter("set"), None);
    }

    #[test]
    fn one_path_whatever_the_code_writes() {
        let find = "g.req.query.find";
        assert_eq!(paths("g.req.query.find = x;", Family::JavaScript)[0], find);
        assert_eq!(paths("g.req.query['find'] = x;", Family::JavaScript)[0], find);
        // Over lines.
        let over_lines = paths("const me = g.req\n    .auth\n    .authAMDB._id;", Family::JavaScript);
        assert!(over_lines.contains(&"g.req.auth.authamdb.id".to_owned()), "{over_lines:?}");
        // A call : its receiver, then the method with its arguments.
        let source = Source::read("const rows = await g.sys.db.getAll({ collection: 'users' });", Family::JavaScript);
        let call = source.chains().into_iter().find(|chain| matches!(chain.tail, Tail::Call { .. })).expect("a call");
        assert_eq!(call.dotted(), "g.sys.db");
        let Tail::Call { method, args, .. } = &call.tail else { panic!("a call") };
        assert_eq!((method.as_str(), args.len()), ("getall", 1));
        // A function called by its name.
        let source = Source::read("eval(code)", Family::JavaScript);
        assert!(matches!(&source.chains()[0].tail, Tail::Call { method, .. } if method == "eval"));
    }

    #[test]
    fn writes_by_operators() {
        assert_eq!(written("g.req.query.find = { a: 1 };", Family::JavaScript), ["g.req.query.find"]);
        assert_eq!(written("g.res.statusCode = 403;", Family::JavaScript), ["g.res.statuscode"]);
        // A name which stands for a path : `const query = g.req.query` then `query.find = …`.
        let named = "const query = g.req.query;\nquery.find = merge(query.find);";
        assert_eq!(written(named, Family::JavaScript), ["query", "g.req.query.find"]);
        let person = "const person = g.req.auth.authAMDB;\nconst me = person._id;";
        assert!(paths(person, Family::JavaScript).contains(&"g.req.auth.authamdb.id".to_owned()));
    }

    #[test]
    fn the_root_is_the_first_parameter_of_main() {
        assert_eq!(Source::read("const main = async (r: T.IAMGlobal) => { return r; };", Family::JavaScript).root, "r");
        assert_eq!(Source::read("let x = 1;", Family::JavaScript).root, "g");
        let code = "const main = async (g: T.IAMGlobal) => {\n    if (!g.req.isApiRequestFromUser) return;\n    const x = 1;\n};\nconst y = 2;\n";
        let source = Source::read(code, Family::JavaScript);
        let body = source.main_body().expect("a body");
        let names: Vec<&str> = source.tokens[body]
            .iter()
            .filter(|token| token.kind == Kind::Ident)
            .map(|token| token.text.as_str())
            .collect();
        assert!(names.contains(&"x") && names.contains(&"isApiRequestFromUser") && !names.contains(&"y"), "{names:?}");
    }

    #[test]
    fn mentions_reach_the_code_inside_strings() {
        let source = Source::read("const q = `SELECT * FROM t WHERE id = ${g.req.body.id}`;", Family::JavaScript);
        let all = 0..source.tokens.len();
        assert!(source.mentions(&all, &["g", "req", "body"]));
        assert!(!source.mentions(&all, &["g", "req", "query"]));
        assert_eq!(source.literals(), Vec::<String>::new());
        let source = Source::read("x = 'a' + `b${'c'}`", Family::JavaScript);
        assert_eq!(source.literals(), ["a", "c"]);
    }
}
