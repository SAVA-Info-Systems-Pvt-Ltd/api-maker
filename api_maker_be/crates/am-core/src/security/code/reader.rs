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

use am_sandbox::Family;

use super::lexer::{self, Kind, Lexed, Lines, Token};

/// A name as the reader compares it : without the `$` of PHP, in small letters, without `_`.
#[must_use]
pub fn norm(name: &str) -> String {
    name.trim_start_matches('$').chars().filter(|letter| *letter != '_').flat_map(char::to_lowercase).collect()
}

/// Methods which give back what they are called on, or a copy of it : a path goes through them.
const TRANSPARENT: [&str; 26] = [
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
const ACCESSORS: [&str; 37] = [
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

/// The words which declare a name : `let x = …`, `val x = …`.
const DECLARATIONS: [&str; 9] = ["let", "const", "var", "val", "auto", "final", "mut", "readonly", "static"];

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
    pub chain: Option<Chain>,
    /// The name declared (`let x`, `JsonObject x`, `x :=`), when one is.
    pub name: Option<String>,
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

/// A piece of code, read.
#[derive(Debug, Clone)]
pub struct Source<'c> {
    /// Its language.
    pub family: Family,
    /// The code itself.
    pub code: &'c str,
    /// Its tokens, the ones of the code inside its strings apart ([`Source::all_tokens`]).
    pub tokens: Vec<Token>,
    /// What did not lex.
    pub error: Option<String>,
    /// Where its lines start.
    pub lines: Lines,
    /// The name `g` has in it : the first parameter of `main`, as [`norm`] has it.
    pub root: String,
    /// The names which stand for a path : `person` → `g.req.auth.authamdb`.
    pub aliases: HashMap<String, Vec<String>>,
    /// The functions of the code by their names ([`norm`]), with the names of their parameters.
    pub functions: HashMap<String, Vec<String>>,
}

impl<'c> Source<'c> {
    /// Reads a piece of code of a language.
    #[must_use]
    pub fn read(code: &'c str, family: Family) -> Self {
        let Lexed { tokens, error } = lexer::lex(code, family);
        let mut source = Self {
            family,
            code,
            tokens,
            error,
            lines: Lines::of(code),
            root: "g".to_owned(),
            aliases: HashMap::new(),
            functions: HashMap::new(),
        };
        if let Some(root) = source.main_parameter() {
            source.root = root;
        }
        source.collect_aliases();
        source.collect_functions();
        source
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

    /// Whether the token at `index` is this operator.
    fn is_punct(&self, index: usize, punct: &str) -> bool {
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
    fn trimmed(&self, range: Range<usize>) -> Range<usize> {
        let mut start = range.start;
        let mut end = range.end;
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

    /// The chain which starts at a name, its first name read through the names which stand for a path.
    #[must_use]
    pub fn chain_at(&self, start: usize) -> Option<Chain> {
        self.read_chain(start, true)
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
        if self.is_punct(at, "(") {
            let close = self.closing(at);
            let args = self.arguments(at);
            let method = path.remove(0);
            let written_method = written.remove(0);
            return Some(Chain {
                tokens: start..close + 1,
                path,
                written,
                tail: Tail::Call { method, written: written_method, args },
                bare_calls: Vec::new(),
            });
        }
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
                break;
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
            if !self.is_punct(at, "(") {
                path.push(norm(&name.text));
                written.push(name.text.trim_start_matches('$').to_owned());
                continue;
            }
            // A method.
            let open = at;
            let close = self.closing(open);
            let args = self.arguments(open);
            let method = norm(&name.text);
            at = close + 1;
            if TRANSPARENT.contains(&method.as_str()) {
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
        if let Some(alias) = chain.path.first().filter(|_| resolve).and_then(|first| self.aliases.get(first)) {
            let mut resolved = alias.clone();
            resolved.extend(chain.path.drain(1..));
            let shift = alias.len().saturating_sub(1);
            for (before, _) in &mut chain.bare_calls {
                *before += shift;
            }
            chain.path = resolved;
        }
        Some(chain)
    }

    /// Every chain of the code, the ones of the code inside its strings too, each once : from the start of each
    /// chain, in the order of the code.
    #[must_use]
    pub fn chains(&self) -> Vec<Chain> {
        (0..self.tokens.len()).filter(|at| self.starts_a_chain(*at)).filter_map(|at| self.chain_at(at)).collect()
    }

    /// Every chain of a range of the tokens.
    #[must_use]
    pub fn chains_in(&self, range: &Range<usize>) -> Vec<Chain> {
        range.clone().filter(|at| self.starts_a_chain(*at)).filter_map(|at| self.chain_at(at)).collect()
    }

    /// The chains of the code inside the strings of a range (`${g.req.body.id}`), read as code of their own.
    #[must_use]
    pub fn chains_in_strings(&self, range: &Range<usize>) -> Vec<Vec<String>> {
        let mut found = Vec::new();
        for at in range.clone() {
            for hole in &self.tokens[at].holes {
                let inner = Source {
                    family: self.family,
                    code: self.code,
                    tokens: hole.clone(),
                    error: None,
                    lines: self.lines.clone(),
                    root: self.root.clone(),
                    aliases: self.aliases.clone(),
                    functions: HashMap::new(),
                };
                let all = 0..inner.tokens.len();
                found.extend(inner.chains_in(&all).into_iter().map(|chain| chain.path));
                found.extend(inner.chains_in_strings(&all));
            }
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
        let named = |token: &Token| token.kind == Kind::Ident && names.contains(&norm(&token.text));
        range.clone().any(|at| {
            let token = &self.tokens[at];
            named(token) || token.holes.iter().flatten().any(named)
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
        let mut found = Vec::new();
        for (at, token) in self.tokens.iter().enumerate() {
            if token.kind == Kind::Punct && ASSIGNMENTS.contains(&token.text.as_str()) {
                found.push(self.assignment_at(at));
            }
        }
        // The writes by a method : `query.put("find", …)`, `res.setStatusCode(403)`.
        for chain in self.chains() {
            if let Tail::Put { value } | Tail::Set { value } = &chain.tail {
                let value = value.clone();
                found.push(Assignment {
                    operator: None,
                    target: chain.tokens.start..value.start,
                    value,
                    chain: Some(chain),
                    name: None,
                });
            }
        }
        found.sort_by_key(|assignment| assignment.target.start);
        found
    }

    /// The value given by the operator at `at`.
    fn assignment_at(&self, at: usize) -> Assignment {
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
            if token.depth < depth || (token.depth == depth && is_boundary(token)) {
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
                if chain.tokens.len() == 1 {
                    self.read_chain(chain.tokens.start, false).unwrap_or(chain)
                } else {
                    chain
                }
            });
        Assignment { operator: Some(at), target, value, chain, name }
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

    /// Every call of the code, the ones of the code inside its strings too : the methods and functions called with
    /// arguments, and the macros of Rust.
    #[must_use]
    pub fn calls(&self) -> Vec<Call> {
        let mut found: Vec<Call> = Vec::new();
        for chain in self.chains() {
            // `Math.random()`, `MD5.Create()` : the calls without arguments the path went through.
            for (before, name_at) in &chain.bare_calls {
                let name = &self.tokens[*name_at];
                found.push(Call {
                    path: chain.path[..(*before).min(chain.path.len())].to_vec(),
                    method: norm(&name.text),
                    written: name.text.clone(),
                    args: Vec::new(),
                    tokens: chain.tokens.start..self.closing(name_at + 1) + 1,
                });
            }
            if let Tail::Call { method, written, args } = chain.tail {
                found.push(Call { path: chain.path, method, written, args, tokens: chain.tokens });
            }
        }
        found.sort_by_key(|call| call.tokens.start);
        found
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
        let mut found = Vec::new();
        for (at, token) in self.tokens.iter().enumerate() {
            if token.is_name("return") {
                let end = self.statement_end(at);
                if at + 1 < end {
                    found.push(at + 1..end);
                }
            }
        }
        for assignment in self.assignments() {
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
        for _ in 0..2 {
            let mut found: HashMap<String, Vec<String>> = HashMap::new();
            for assignment in self.assignments() {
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
                    found.insert(name, chain.path);
                }
            }
            // `const { auth, query: q } = g.req` of TypeScript : each name stands for its key.
            for at in 0..self.tokens.len() {
                if !self.is_punct(at, "=") || !self.tokens.get(at.wrapping_sub(1)).is_some_and(|token| token.is("}")) {
                    continue;
                }
                let close = at - 1;
                let depth = self.tokens[close].depth;
                let Some(open) =
                    (0..close).rev().find(|index| self.tokens[*index].depth == depth && self.is_punct(*index, "{"))
                else {
                    continue;
                };
                let declared = open
                    .checked_sub(1)
                    .and_then(|index| self.tokens.get(index))
                    .is_some_and(|token| DECLARATIONS.contains(&token.text.as_str()));
                let value = self.skip_casts(&self.value_after(at));
                let Some(chain) = self
                    .chain_at(value.start)
                    .filter(|chain| chain.tail == Tail::Path && chain.path.first() == Some(&self.root))
                else {
                    continue;
                };
                if !declared {
                    continue;
                }
                for part in self.arguments(open) {
                    let names: Vec<&Token> =
                        self.tokens[part.clone()].iter().filter(|token| token.kind == Kind::Ident).collect();
                    if self.tokens.get(part.start).is_some_and(|token| token.is("...")) {
                        continue;
                    }
                    let (key, local) = match names.as_slice() {
                        [one] => (one, one),
                        [key, local, ..] => (key, local),
                        [] => continue,
                    };
                    let mut path = chain.path.clone();
                    path.push(norm(&key.text));
                    found.insert(norm(&local.text), path);
                }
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
            if self.declares_function(at) {
                found.insert(norm(&token.text), self.parameters(at + 1));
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
        self.functions = found;
    }

    /// Whether the name at `at`, followed by `(`, is the one a function is declared with : after a keyword (`function`,
    /// `def`, `fn`, `fun`, `func`), or a method of Java and C# (`Type name(…) {` : a type before, a block or `=>` after).
    fn declares_function(&self, at: usize) -> bool {
        let tokens = &self.tokens;
        let Some(token) = tokens.get(at) else { return false };
        if token.kind != Kind::Ident || !self.is_punct(at + 1, "(") {
            return false;
        }
        let before = at.checked_sub(1).and_then(|index| tokens.get(index));
        let keyword =
            before.is_some_and(|before| ["function", "def", "fn", "fun", "func"].contains(&before.text.as_str()));
        let close = self.closing(at + 1);
        let after = tokens.get(close + 1);
        let method = false
            && before
                .is_some_and(|before| before.kind == Kind::Ident || before.is(">") || before.is("]") || before.is("?"))
            && before
                .is_some_and(|before| !["return", "new", "await", "throw", "else"].contains(&before.text.as_str()))
            && after.is_some_and(|after| after.is("{") || after.is("=>"));
        keyword || method
    }

    /// The functions the code declares by a name (`def merge(…):`, `function merge(…) {`, `fun merge(…) = …`,
    /// `JsonNode Merge(…) => …`), each with the tokens of its body : what a body reads is what a call of its function
    /// reads. The functions given to a name (`const merge = (…) => …`) are values of their assignments.
    #[must_use]
    pub fn function_bodies(&self) -> Vec<(String, Range<usize>)> {
        (0..self.tokens.len())
            .filter(|at| self.declares_function(*at))
            .filter_map(|at| Some((norm(&self.tokens[at].text), self.body_of(at)?)))
            .collect()
    }

    /// The body of the function declared by the name at `at` : the lines below `def name(…):` indented more than it in
    /// Python ; the block after the parameters, or the value after `=>` or `=`, in the other languages.
    fn body_of(&self, at: usize) -> Option<Range<usize>> {
        let tokens = &self.tokens;
        let depth = tokens.get(at)?.depth;
        let close = self.closing(at + 1);
        for (index, token) in tokens.iter().enumerate().skip(close + 1) {
            if token.depth < depth {
                return None;
            }
            if token.depth > depth {
                continue;
            }
            if token.is("{") {
                return Some(index + 1..self.closing(index));
            }
            if token.is("=>") || token.is("=") {
                return Some(self.value_after(index));
            }
            if token.is(";") {
                return None;
            }
        }
        None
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

    /// Whether the `(` at `open` is a cast of Java or C# : `(Type) value`, `(Map<String, Object>) row`.
    fn is_cast(&self, open: usize) -> bool {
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
fn is_link(token: &Token) -> bool {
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
        source.chains().iter().map(Chain::dotted).collect()
    }

    fn written(code: &str, family: Family) -> Vec<String> {
        let source = Source::read(code, family);
        source.assignments().iter().filter_map(|assignment| assignment.chain.as_ref().map(Chain::dotted)).collect()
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
