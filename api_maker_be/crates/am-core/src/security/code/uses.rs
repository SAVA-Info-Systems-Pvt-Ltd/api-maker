//! What the methods of the utility classes do with what they are given : which keys of an object they read, which ones a condition
//! asks for, which ones they put into it. What they hand on to other methods counts as these use it.
//!
//! The scan reads a method again for every other thing it is given ([`super::scanner`]). A context with twelve keys which goes from
//! method to method is the same thing for one which reads two of them, whatever stands under the others.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;

use super::lexer::{Kind, Token};
use super::library::{Library, Place, Runs};
use super::methods::{Method, Parameter};
use super::reader::{Call, Chain, Source, Tail, is_link, norm};

/// How many keys a path into an object has at most. What lies deeper counts as all of it.
const MOST_KEYS: usize = 3;
/// The words which ask whether something holds.
const ASKS: [&str; 2] = ["if", "while"];
/// The signs behind which the code goes on without a value.
const GOES_ON_WITHOUT: [&str; 3] = ["?", "??", "||"];
/// What an object is asked for by the name of a key : `shop.hasOwnProperty('id')`.
pub(super) const HAS_A_KEY: [&str; 3] = ["has", "hasown", "hasownproperty"];
/// The functions which only look at what they are given.
const LOOKS_AT_IT: [&str; 17] = [
    "abs",
    "array",
    "assert",
    "boolean",
    "entries",
    "freeze",
    "isarray",
    "keys",
    "log",
    "max",
    "min",
    "number",
    "parseint",
    "string",
    "stringify",
    "structuredclone",
    "values",
];

/// The words a bracket stands behind which calls nothing : `if (!shop) …`, `return (shop)`.
const WORDS: [&str; 13] =
    ["await", "case", "catch", "for", "if", "in", "of", "return", "switch", "throw", "typeof", "while", "with"];

/// Whether what reads as a call is none : `if (…)`.
fn is_a_word(call: &Call) -> bool {
    call.path.is_empty() && WORDS.contains(&call.method.as_str())
}

/// What a piece of code calls.
fn calls_of(source: &Source<'_>, within: &Range<usize>) -> Vec<Call> {
    let mut calls = source.calls_in(within);
    calls.retain(|call| !is_a_word(call));
    calls
}

/// Whether a call only looks at what it is given, as far as is known : `JSON.stringify(shop)`, and the functions of API Maker.
pub(super) fn is_a_look(call: &Call, root: &str) -> bool {
    is_a_word(call)
        || LOOKS_AT_IT.contains(&call.method.as_str())
        || call.path.first().is_some_and(|first| first == root)
}

/// What is done with something a method is given, or with what stands under a key of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Use {
    /// Whether all of it matters : it is given back, compared, put into something else.
    pub is_whole: bool,
    /// Whether a condition asks for it.
    pub is_asked: bool,
    /// Whether it is given another value : `shop._id = …`.
    pub is_put: bool,
    /// Whether it may get keys nobody shows : a function which is not known gets it.
    pub is_filled: bool,
    /// What is done with its keys.
    pub keys: BTreeMap<String, Use>,
}

/// Something a method hands on to another one.
#[derive(Debug, Clone)]
struct HandedOn {
    parameter: usize,
    /// Where it stands in what the method was given.
    path: Vec<String>,
    /// The class and the method which get it, and as which of their parameters.
    to: (usize, usize),
    argument: usize,
    /// The keys it gets there : `shop` of `{ shop: row }`.
    under: Vec<String>,
    /// Whether it goes there key by key (`{ ...row, note }`), and the keys something else has then.
    is_spread: bool,
    without: Vec<String>,
}

/// What every method of a library does with its parameters.
#[derive(Debug, Default)]
pub(super) struct Uses {
    of: Vec<Vec<Vec<Use>>>,
    /// The paths the conditions of each ask for, of each parameter.
    asked: Vec<Vec<Vec<Vec<Vec<String>>>>>,
}

impl Use {
    /// What is done with something below it, made when nothing was known of it.
    fn at(&mut self, path: &[String]) -> &mut Self {
        self.at_from(path, 0)
    }

    fn at_from(&mut self, path: &[String], depth: usize) -> &mut Self {
        let Some((key, rest)) = path.split_first() else { return self };
        if depth == MOST_KEYS || key == "*" {
            self.is_whole = true;
            return self;
        }
        self.keys.entry(key.clone()).or_default().at_from(rest, depth + 1)
    }

    /// Adds what somebody else does with the same thing, and says whether that is new. `is_a_copy` : what is put into that one
    /// changes nothing here.
    fn add(&mut self, other: &Self, depth: usize, is_a_copy: bool, without: &[String]) -> bool {
        let before = (self.is_whole, self.is_asked, self.is_filled);
        self.is_whole |= other.is_whole;
        self.is_asked |= other.is_asked;
        self.is_filled |= other.is_filled && !is_a_copy;
        let mut is_new = before != (self.is_whole, self.is_asked, self.is_filled);
        for (key, below) in other.keys.iter().filter(|(key, _)| !without.contains(key)) {
            if depth == MOST_KEYS {
                is_new |= !self.is_whole || !self.is_filled;
                (self.is_whole, self.is_filled) = (true, true);
                break;
            }
            is_new |= !self.keys.contains_key(key);
            let own = self.keys.entry(key.clone()).or_default();
            is_new |= below.is_put && !is_a_copy && !own.is_put;
            own.is_put |= below.is_put && !is_a_copy;
            is_new |= own.add(below, depth + 1, false, &[]);
        }
        is_new
    }

    /// What is done with something below it. `Err` when all of something above it matters, `Ok(None)` when nothing is.
    fn below(&self, path: &[String]) -> Result<Option<&Self>, ()> {
        let Some((key, rest)) = path.split_first() else { return Ok(Some(self)) };
        if self.is_whole {
            return Err(());
        }
        self.keys.get(key).map_or(Ok(None), |below| below.below(rest))
    }

    /// Whether nothing is done with it.
    pub(super) fn is_nothing(&self) -> bool {
        !(self.is_whole || self.is_asked || self.is_put || self.is_filled) && self.keys.is_empty()
    }

    /// The paths a condition asks for, the shortest ones first.
    fn asked(&self) -> Vec<Vec<String>> {
        fn walk(of: &Use, path: &[String], found: &mut Vec<Vec<String>>) {
            if of.is_asked {
                found.push(path.to_vec());
            }
            for (key, below) in &of.keys {
                walk(below, &path.iter().chain(std::iter::once(key)).cloned().collect::<Vec<_>>(), found);
            }
        }
        let mut found = Vec::new();
        walk(self, &[], &mut found);
        found.sort_by_key(Vec::len);
        found
    }

    /// Whether what stands under some keys may be another thing afterwards.
    pub(super) fn may_change(&self, keys: &[String]) -> bool {
        let mut at = self;
        for key in keys {
            if at.is_filled {
                return true;
            }
            match at.keys.get(key) {
                Some(below) if below.is_put => return true,
                Some(below) => at = below,
                None => return false,
            }
        }
        at.is_filled || at.keys.values().any(|below| below.is_put || below.may_change(&[]))
    }
}

impl Uses {
    /// Works out what every method of a library does with what it is given.
    pub(super) fn of(library: &Library<'_>) -> Self {
        let mut uses = Self::default();
        let mut handed_on: Vec<(usize, usize, HandedOn)> = Vec::new();
        for (class, of) in library.classes.iter().enumerate() {
            uses.of.push(Vec::with_capacity(of.methods.len()));
            for (at, method) in of.methods.iter().enumerate() {
                let mut reading = Reading::of(library, class, method);
                reading.read();
                uses.of[class].push(reading.found);
                handed_on.extend(reading.handed_on.into_iter().map(|one| (class, at, one)));
            }
        }
        // What the next method does counts as well, and the one after it : until nothing is new.
        loop {
            let mut is_new = false;
            for (class, method, one) in &handed_on {
                let there = &uses.of[one.to.0][one.to.1][one.argument];
                let (there, is_all) = match there.below(&one.under) {
                    Ok(None) => continue,
                    Ok(Some(there)) => (there.clone(), false),
                    Err(()) => (Use { is_whole: true, ..Use::default() }, true),
                };
                let depth = one.path.len().min(MOST_KEYS);
                let here = uses.of[*class][*method][one.parameter].at(&one.path);
                is_new |= here.add(&there, depth, one.is_spread && !is_all, &one.without);
            }
            if !is_new {
                let of_a_method = |method: &Vec<Use>| method.iter().map(Use::asked).collect();
                uses.asked = uses.of.iter().map(|class| class.iter().map(of_a_method).collect()).collect();
                return uses;
            }
        }
    }

    /// The paths the conditions of a method ask for of a parameter, the shortest ones first. An empty one for the parameter itself.
    pub(super) fn asked_of(&self, class: usize, method: usize, parameter: usize) -> &[Vec<String>] {
        let of_the_method = self.asked.get(class).and_then(|class| class.get(method));
        of_the_method.and_then(|method| method.get(parameter)).map(Vec::as_slice).unwrap_or_default()
    }

    /// What a method does with a parameter.
    pub(super) fn of_a_parameter(&self, class: usize, method: usize, parameter: usize) -> Option<&Use> {
        self.of.get(class)?.get(method)?.get(parameter)
    }
}

/// A piece of code of a method : its body, or the code in one of its strings.
struct Piece<'p, 'c> {
    source: &'p Source<'c>,
    within: Range<usize>,
    calls: Vec<Call>,
    /// The ranges which ask for something.
    tests: Vec<Range<usize>>,
    /// Where a name of its own is given a part of a parameter.
    given_on: HashSet<usize>,
}

/// A method being read.
struct Reading<'r, 'c> {
    library: &'r Library<'c>,
    class: usize,
    method: &'r Method,
    source: &'r Source<'c>,
    /// What each name stands for : a parameter, and the keys of it.
    names: HashMap<String, (usize, Vec<String>)>,
    found: Vec<Use>,
    handed_on: Vec<HandedOn>,
}

impl<'r, 'c> Reading<'r, 'c> {
    fn of(library: &'r Library<'c>, class: usize, method: &'r Method) -> Self {
        let source = &library.classes[class].source;
        let mut names: HashMap<String, (usize, Vec<String>)> = HashMap::new();
        for (at, parameter) in method.parameters.iter().enumerate() {
            match parameter {
                Parameter::Name(name) => {
                    names.insert(name.clone(), (at, Vec::new()));
                }
                Parameter::Keys(keys) => {
                    names.extend(keys.iter().map(|(key, local)| (local.clone(), (at, vec![key.clone()]))));
                }
            }
        }
        names.remove(&source.root);
        let found = vec![Use::default(); method.parameters.len()];
        Self { library, class, method, source, names, found, handed_on: Vec::new() }
    }

    fn read(&mut self) {
        if self.names.is_empty() {
            return;
        }
        let (source, within) = (self.source, self.method.body.clone());
        let given_on = self.follow_the_names();
        let (calls, tests) = (calls_of(source, &within), self.what_is_asked());
        self.read_a_piece(&Piece { source, within, calls, tests, given_on });
    }

    fn read_a_piece(&mut self, piece: &Piece<'_, '_>) {
        let source = piece.source;
        for at in piece.within.clone() {
            let token = &source.tokens[at];
            for hole in &token.holes {
                if !self.speaks_of_a_parameter(hole) {
                    continue;
                }
                let source = &source.of_hole(hole);
                let within = 0..source.tokens.len();
                let calls = calls_of(source, &within);
                self.read_a_piece(&Piece { source, within, calls, tests: Vec::new(), given_on: HashSet::new() });
            }
            if token.kind != Kind::Ident || piece.given_on.contains(&at) || !source.stands_for_a_value(at) {
                continue;
            }
            let Some((parameter, of)) = self.names.get(&norm(&token.text)).cloned() else { continue };
            // (`this.shop` is a field of the instance.)
            let before = source.significant_before(at);
            let is_a_field = before.is_some_and(|before| is_link(&source.tokens[before]));
            let Some(chain) = source.chain_at(at).filter(|_| !is_a_field) else { continue };
            let path: Vec<String> = of.into_iter().chain(chain.written.iter().skip(1).map(|key| norm(key))).collect();
            self.know(piece, parameter, &path, &chain);
        }
    }

    /// Whether the code in a string names a parameter, or a string in it does.
    fn speaks_of_a_parameter(&self, hole: &[Token]) -> bool {
        hole.iter().any(|token| {
            (token.kind == Kind::Ident && self.names.contains_key(&norm(&token.text)))
                || token.holes.iter().any(|hole| self.speaks_of_a_parameter(hole))
        })
    }

    /// The names which stand for a part of a parameter and for nothing else : `site` of `const { site } = context;`. Gives where
    /// that is taken out of it.
    fn follow_the_names(&mut self) -> HashSet<usize> {
        let mut given_on: HashSet<usize> = HashSet::new();
        let body = &self.method.body;
        let mut assignments = self.source.assignments_in(body);
        assignments.extend(self.source.handed_on_in(body));
        let mut times: HashMap<String, usize> = HashMap::new();
        // (`rows.push(row)` gives the name nothing else.)
        for assignment in assignments.iter().filter(|assignment| !assignment.is_put_into) {
            for name in self.source.names_given(assignment) {
                *times.entry(name).or_default() += 1;
            }
        }
        for _ in 0..2 {
            for assignment in &assignments {
                if assignment.is_of_each || assignment.is_put_into {
                    continue;
                }
                let value = self.source.skip_casts(&assignment.value);
                let Some(chain) = self.source.chain_at(value.start) else { continue };
                let is_all = chain.tail == Tail::Path && self.source.significant(chain.tokens.end) >= value.end;
                let first = norm(&self.source.tokens[value.start].text);
                let Some((parameter, of)) = self.names.get(&first).cloned().filter(|_| is_all) else { continue };
                let path: Vec<String> =
                    of.into_iter().chain(chain.written.iter().skip(1).map(|key| norm(key))).collect();
                let named = self.source.names_given(assignment);
                let is_free = |name: &String| times.get(name) == Some(&1) && !self.names.contains_key(name);
                let taken = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
                let is_an_object = assignment.name.is_none()
                    && assignment
                        .operator
                        .and_then(|at| self.source.end_of_a_pattern(at))
                        .is_some_and(|close| self.source.is_punct(close, "}"));
                // (With `...rest` all of it goes on.)
                let has_a_rest =
                    is_an_object && self.source.tokens[assignment.target.clone()].iter().any(|one| one.is("..."));
                let new: Vec<(String, Vec<String>)> = if is_an_object && !taken.is_empty() && !has_a_rest {
                    let below = |key: &str| path.iter().cloned().chain(std::iter::once(norm(key))).collect();
                    taken.iter().map(|(key, name)| (norm(name), below(key))).collect()
                } else if let ([name], None) = (named.as_slice(), &assignment.key) {
                    vec![(name.clone(), path)]
                } else {
                    continue;
                };
                if new.iter().all(|(name, _)| is_free(name)) {
                    given_on.insert(value.start);
                    self.names.extend(new.into_iter().map(|(name, path)| (name, (parameter, path))));
                }
            }
        }
        given_on
    }

    /// The ranges of the method in which something is asked for : the conditions, what stands before `?` and before `?? throw …`,
    /// and what the names in them are given.
    fn what_is_asked(&self) -> Vec<Range<usize>> {
        let tokens = &self.source.tokens;
        let body = &self.method.body;
        let mut found: Vec<Range<usize>> = Vec::new();
        for at in body.clone() {
            let token = &tokens[at];
            if token.kind == Kind::Ident {
                if ASKS.iter().any(|word| token.is_name(word)) {
                    found.extend(self.source.condition_after(at));
                }
            } else if GOES_ON_WITHOUT.iter().any(|sign| token.is(sign)) || self.runs_something_after(at) {
                found.push(self.source.statement_start(at)..at);
            }
        }
        // `const isNew = !environment._id; if (isNew) …`
        let named: Vec<String> = found
            .iter()
            .flat_map(|test| test.clone())
            .filter(|at| tokens[*at].kind == Kind::Ident)
            .map(|at| norm(&tokens[at].text))
            .collect();
        let given = self.source.assignments_in(body);
        let given =
            given.into_iter().filter(|one| self.source.names_given(one).iter().any(|name| named.contains(name)));
        found.extend(given.map(|assignment| assignment.value));
        found
    }

    /// Whether `&&` stands at `at`, and a call behind it : `id && this.find(g, id)`.
    fn runs_something_after(&self, at: usize) -> bool {
        self.source.is_punct(at, "&&")
            && (at + 1..self.source.statement_end(at)).any(|after| self.source.is_punct(after, "("))
    }

    /// Notes what is done with a part of a parameter where a chain takes it.
    fn know(&mut self, piece: &Piece<'_, '_>, parameter: usize, path: &[String], chain: &Chain) {
        let (is_done, handed_on) = self.what_is_done(piece, path, chain);
        if let Some(key) = key_asked_by_its_name(piece.source, chain).filter(|_| is_done.is_asked) {
            let path: Vec<String> = path.iter().cloned().chain(std::iter::once(key)).collect();
            self.found[parameter].at(&path).is_asked = true;
        }
        let here = self.found[parameter].at(path);
        here.is_whole |= is_done.is_whole;
        here.is_asked |= is_done.is_asked;
        here.is_put |= is_done.is_put;
        here.is_filled |= is_done.is_filled;
        self.handed_on.extend(handed_on.map(|one| HandedOn { parameter, ..one }));
    }

    fn what_is_done(&self, piece: &Piece<'_, '_>, path: &[String], chain: &Chain) -> (Use, Option<HandedOn>) {
        let at = chain.tokens.start;
        let source = piece.source;
        let mut here = Use { is_asked: piece.tests.iter().any(|test| test.contains(&at)), ..Use::default() };
        let after = source.significant(chain.tokens.end);
        let is_given = ["=", "??=", "||=", "&&=", "+="].iter().any(|sign| source.is_punct(after, sign));
        match &chain.tail {
            // `shop.put("id", 5)`, `shop.setId(5)`, `shop.id = 5`
            Tail::Put { .. } | Tail::Set { .. } => here.is_put = true,
            Tail::Path if is_given => here.is_put = true,
            // `shop.hasOwnProperty('id')`, `shop.rows.push(row)`
            Tail::Call { method, .. } => {
                (here.is_whole, here.is_filled) = (true, !HAS_A_KEY.contains(&method.as_str()));
            }
            Tail::Path => return self.where_it_goes(piece, path, &chain.tokens, here),
        }
        (here, None)
    }

    /// The same for one which is read : the call it is given to does something with it, any other place needs all of it.
    fn where_it_goes(
        &self,
        piece: &Piece<'_, '_>,
        path: &[String],
        tokens: &Range<usize>,
        mut here: Use,
    ) -> (Use, Option<HandedOn>) {
        let source = piece.source;
        let is_in = |argument: &Range<usize>| argument.start <= tokens.start && tokens.end <= argument.end;
        let around = piece
            .calls
            .iter()
            .filter_map(|call| Some((call, call.args.iter().position(is_in)?)))
            .min_by_key(|(call, argument)| call.args[*argument].len());
        let Some((call, argument)) = around else {
            // (Whether it is there says nothing about what it is.)
            here.is_whole = !(here.is_asked && path.is_empty() && is_asked_whether_it_is_there(source, tokens));
            return (here, None);
        };
        let place = Place { class: self.class, holder: self.method.holder.as_deref() };
        let names = self.library.names_of_class(self.class);
        let Some(Runs::Method(class, method)) = self.library.runs(call, names, Some(place)) else {
            (here.is_whole, here.is_filled) = (true, !is_a_look(call, &source.root));
            return (here, None);
        };
        let parameters = &self.library.classes[class].methods[method].parameters;
        let goes_to = place_in(source, &call.args[argument], tokens).filter(|_| argument < parameters.len());
        here.is_whole = goes_to.is_none();
        let handed_on = goes_to.map(|(under, is_spread, without)| HandedOn {
            parameter: 0,
            path: path.to_vec(),
            to: (class, method),
            argument,
            under,
            is_spread,
            without,
        });
        (here, handed_on)
    }
}

/// The key an object is asked for by its name : `'id' in shop`, `shop.hasOwnProperty('id')`.
fn key_asked_by_its_name(source: &Source<'_>, chain: &Chain) -> Option<String> {
    if let Tail::Call { args, .. } = &chain.tail {
        return args.first().and_then(|key| source.literal(key)).filter(|_| args.len() == 1).map(norm);
    }
    let before = source.significant_before(chain.tokens.start).filter(|word| source.tokens[*word].is_name("in"))?;
    let key = source.significant_before(before)?;
    source.literal(&(key..key + 1)).map(norm)
}

/// Whether a condition only asks whether something is there : `!shop`, `shop && …`.
fn is_asked_whether_it_is_there(source: &Source<'_>, tokens: &Range<usize>) -> bool {
    // (What a role or a right is called is asked for what it says.)
    const SAYS_MORE: [&str; 9] =
        ["admin", "role", "group", "permission", "staff", "super", "scope", "access", "manager"];
    let name = norm(&source.tokens[tokens.start].text);
    if SAYS_MORE.iter().any(|word| name.contains(word)) {
        return false;
    }
    let before = tokens.start.checked_sub(1).map(|before| &source.tokens[before]);
    let after = source.at(source.significant(tokens.end));
    let starts = before
        .is_none_or(|before| ["!", "!!", "(", "&&", "||"].iter().any(|sign| before.is(sign)) || before.is_name("if"));
    let ends = after.is_none_or(|after| [")", "&&", "||", ":", "{", "?"].iter().any(|sign| after.is(sign)));
    starts && ends
}

/// Where something stands in a value which is made of it : the keys of an object it is under, whether it goes in key by key, and
/// the keys which come from something else then. None when more is made of it.
fn place_in(
    source: &Source<'_>,
    value: &Range<usize>,
    tokens: &Range<usize>,
) -> Option<(Vec<String>, bool, Vec<String>)> {
    let value = source.trimmed(source.skip_casts(value));
    let is_all = value.start == tokens.start && {
        let end = source.significant(tokens.end);
        end >= value.end || source.at(end).is_some_and(|after| after.is_name("as") || after.is("!"))
    };
    if is_all {
        return Some((Vec::new(), false, Vec::new()));
    }
    let entries = source.entries(&value)?;
    let is_in = |range: &Range<usize>| range.start <= tokens.start && tokens.end <= range.end;
    let entry = entries.iter().find(|entry| is_in(&entry.value))?;
    let (under, is_spread, without) = place_in(source, &entry.value, tokens)?;
    match &entry.key {
        Some(key) => Some((std::iter::once(key.clone()).chain(under).collect(), is_spread, without)),
        None if under.is_empty() => Some((under, true, entries.iter().filter_map(|entry| entry.key.clone()).collect())),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use am_sandbox::Family;

    use super::super::library::ClassCode;
    use super::*;

    const SHOPS: &str = "class Shops {
    async nothing(g: any, shop: any) { return 1; }
    async whole(g: any, shop: any) { return shop; }
    async spread(g: any, shop: any) { return { ...shop, note: 'x' }; }
    async key(g: any, shop: any) { return shop.region; }
    async asks(g: any, shop: any) { if (!shop._id) return undefined; return shop.region; }
    async asksForIt(g: any, shop: any) { return shop ? 1 : 2; }
    async asksByName(g: any, shop: any) { if (!('_id' in shop)) return 1; return 2; }
    async puts(g: any, shop: any) { shop.note = 'x'; }
    async taken(g: any, { _id, region }: any) { if (!_id) return undefined; return region; }
    async named(g: any, shop: any) { const { _id: id } = shop; if (!id) return undefined; return 1; }
    async logs(g: any, shop: any) { g.logger.log(shop.region); }
    async unknown(g: any, shop: any) { await somebody(shop); }
    async handsOn(g: any, shop: any) { return this.asks(g, shop); }
    async handsOnAKey(g: any, about: any) { return this.asks(g, about.shop); }
    async handsOnUnderAKey(g: any, shop: any) { return this.handsOnAKey(g, { shop }); }
    async handsOnACopy(g: any, shop: any) { return this.puts(g, { ...shop }); }
    async inACircle(g: any, shop: any) { return shop.next ? this.inACircle(g, shop.next) : shop.region; }
    async inAText(g: any, shop: any) { return `${shop.region}/${this.key(g, shop.owner)}`; }
}
export = new Shops();";

    /// What is done with something, in short : `_id?` is asked for, `note=` is given something, `*` is all of it, `+` gets more.
    fn said(of: &Use) -> String {
        let marks = [(of.is_whole, "*"), (of.is_asked, "?"), (of.is_put, "="), (of.is_filled, "+")];
        let own: String = marks.iter().filter(|(is, _)| *is).map(|(_, mark)| *mark).collect();
        let keys: Vec<String> = of.keys.iter().map(|(key, below)| format!("{key}{}", said(below))).collect();
        if keys.is_empty() { own } else { format!("{own}{{{}}}", keys.join(" ")) }
    }

    #[test]
    fn what_each_method_does_with_what_it_is_given() {
        let class = ClassCode { name: "Shops", path: "shop/Shops".to_owned(), family: Family::JavaScript, code: SHOPS };
        let library = Library::of(vec![class]);
        let uses = Uses::of(&library);
        for (name, wanted) in [
            ("nothing", ""),
            ("whole", "*"),
            ("spread", "*"),
            ("key", "{region*}"),
            ("asks", "{id*? region*}"),
            ("asksForIt", "*?"),
            ("asksByName", "*?{id?}"),
            ("puts", "{note=}"),
            ("taken", "{id*? region*}"),
            ("named", "{id*?}"),
            ("logs", "{region*}"),
            ("unknown", "*+"),
            // What the other method does with it counts here.
            ("handsOn", "{id*? region*}"),
            ("handsOnAKey", "{shop{id*? region*}}"),
            ("handsOnUnderAKey", "{id*? region*}"),
            // (What a copy gets, the object does not have.)
            ("handsOnACopy", "{note}"),
            ("inACircle", "{next*?{next*?{next*?+ region*} region*} region*}"),
            ("inAText", "{owner{region*} region*}"),
        ] {
            let at = library.classes[0].methods.iter().position(|method| method.name == name).expect(name);
            assert_eq!(said(uses.of_a_parameter(0, at, 1).expect("the parameter")), wanted, "{name}");
        }
    }
}
