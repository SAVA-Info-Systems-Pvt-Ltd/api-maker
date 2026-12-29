//! Which other names the code has for an object, and when what it gets by them counts.
//!
//! `const same = about; same.userId = …;` changes `about`, and so does a function of the code which is handed it :
//! `const mine = (of) => { of.userId = me; }; mine(about);`. What a function does happens where it is called, wherever it stands.
//!
//! The way goes from a name to the ones it was given, and on to the ones which were given one of these. Never back from there : what
//! else a function is handed is another object.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use super::guards::MOST_NAMES;
use super::objects::{CalledBefore, Layer, Put};
use super::*;

/// How many other names of one object are looked for.
const MOST_OTHERS: usize = 8;
/// How many objects in each other are looked into.
const MOST_OBJECTS: usize = 6;

/// Another name the code has for an object.
#[derive(Debug, Clone)]
pub(super) struct OtherName {
    pub name: String,
    /// Whether it is this object in any case. `const one = isNew ? about : other;` is one of two.
    pub is_sure: bool,
    /// For a parameter of a function of the code : the name that is called with.
    pub called_with: Option<String>,
}

/// A name which is given the object under another one.
#[derive(Debug)]
struct Given {
    name: String,
    of: String,
    /// Whether it is a parameter which gets it where its function is called.
    is_handed: bool,
}

/// How it is asked when something runs ([`Scanning::when_it_runs`]).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Asked<'a> {
    /// Only when nothing decides about it.
    pub in_any_case: bool,
    /// Before the code comes to the place for the first time, and not for the last one : what stands in a function is read each time
    /// that is called.
    pub for_the_first_time: bool,
    /// Only where the function it stands in is called with this name.
    pub with: Option<&'a str>,
}

/// Which names are given the objects under others.
#[derive(Debug, Default)]
pub(super) struct GivenNames {
    given: Vec<Given>,
    /// How many values each name may hold as a whole.
    values: HashMap<String, usize>,
}

impl Scanning<'_> {
    // -------------------------------------------------------------------------------------------- the names of an object

    /// The other names the code has for the object under a name : `const same = about;`, the parameter of `put(about, more)`.
    pub(super) fn other_names_of(&self, name: &str) -> Rc<Vec<OtherName>> {
        if let Some(known) = self.other_names.borrow().get(name) {
            return Rc::clone(known);
        }
        let known = self.given_names.get_or_init(|| self.names_which_are_given());
        let is_one = |name: &str| known.values.get(name) == Some(&1);
        // (`(of) => { of = {}; of.userId = me; }` changes nothing of what it is handed.)
        let is_kept = |name: &str| !self.puts().of_a_name(name).any(Put::is_all);
        let mut all = vec![OtherName { name: name.to_owned(), is_sure: true, called_with: None }];
        for is_before in [true, false] {
            let mut at = 0;
            while let Some(one) = all.get(at).cloned().filter(|_| all.len() <= MOST_OTHERS) {
                for given in &known.given {
                    let (from, to) = if is_before { (&given.name, &given.of) } else { (&given.of, &given.name) };
                    if *from != one.name || all.iter().any(|other| other.name == *to) {
                        continue;
                    }
                    let is_called = given.is_handed && !is_before;
                    all.push(OtherName {
                        name: to.clone(),
                        is_sure: one.is_sure && if is_called { is_kept(to) } else { is_one(&given.name) },
                        called_with: is_called.then(|| one.name.clone()),
                    });
                }
                at += 1;
            }
        }
        let others = Rc::new(all.split_off(1));
        self.other_names.borrow_mut().insert(name.to_owned(), Rc::clone(&others));
        others
    }

    fn names_which_are_given(&self) -> GivenNames {
        let puts = self.puts();
        let mut found = GivenNames::default();
        let mut give = |name: &String, value: &Range<usize>, is_handed: bool, is_it: bool| {
            let values = self.each_value(value);
            *found.values.entry(name.clone()).or_default() += values.len();
            let others = values.iter().filter(|_| is_it).filter_map(|value| self.name_alone(value));
            for of in others.filter(|other| other != name) {
                found.given.push(Given { name: name.clone(), of, is_handed });
            }
        };
        for (name, put) in puts.in_order().iter().filter(|(_, put)| put.is_all()) {
            give(name, &put.value, false, put.taken.is_empty());
        }
        for (name, values) in puts.parameters() {
            values.iter().for_each(|value| give(name, value, true, true));
        }
        found
    }

    /// The values one of which a value is : `(isIt ? a : (b || {}))` is one of three.
    fn each_value(&self, value: &Range<usize>) -> Vec<Range<usize>> {
        let each = |value: &Range<usize>| {
            let value = self.bare(value);
            self.one_of_several(&value).unwrap_or_else(|| vec![value])
        };
        each(value).iter().flat_map(each).collect()
    }

    /// Where the object under a name is read at last which stands at `at` : `find` of `const query = { find }; find.userId = me;` is the
    /// same object wherever `query` goes. The place itself for anything else.
    pub(super) fn is_read_until(&self, at: usize) -> usize {
        let keepers = self.keepers.get_or_init(|| {
            let puts = self.puts().in_order().iter();
            puts.flat_map(|(name, put)| {
                // (Another name for all of it is one of its names.)
                let is_another_name = put.is_all() && self.name_alone(&put.value).is_some();
                let kept = if is_another_name { Vec::new() } else { self.names_kept_in(&put.value, 0) };
                kept.into_iter().map(|at| (at, name.clone()))
            })
            .collect()
        });
        let mut until = at;
        for _ in 0..MOST_NAMES {
            let Some(keeper) = keepers.get(&until) else { break };
            let is_it = |at: &usize| {
                let token = &self.source.tokens[*at];
                token.kind == Kind::Ident && norm(&token.text) == *keeper
            };
            let Some(last) = (until + 1..self.part.within.end).rev().find(is_it) else { break };
            until = last;
        }
        until
    }

    /// Where the names stand whose objects are in a value as they are : `find` of `{ find, limit }`, and not of `{ ...find }`.
    fn names_kept_in(&self, value: &Range<usize>, objects: usize) -> Vec<usize> {
        let value = self.bare(value);
        if self.name_alone(&value).is_some() {
            return vec![value.start];
        }
        if objects >= MOST_OBJECTS || value.is_empty() {
            return Vec::new();
        }
        let of_a_layer = |layer: Layer| match layer {
            Layer::Of(_, value) | Layer::OfAnyKey(value) => self.names_kept_in(&value, objects + 1),
            Layer::All(_) | Layer::Unread => Vec::new(),
        };
        self.layers_of(&value).unwrap_or_default().into_iter().flat_map(of_a_layer).collect()
    }

    /// What a function of the code gives which a value calls, by its name : `{ ...find, userId: me }` for `scope(find)`.
    pub(super) fn given_by_a_function(&self, value: &Range<usize>) -> Option<(String, Rc<Vec<Range<usize>>>)> {
        let chain = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, value))?;
        let Tail::Call { method, .. } = &chain.tail else { return None };
        if !chain.path.is_empty() || !self.source.functions.contains_key(method) {
            return None;
        }
        let given = self.returned_by(method)?;
        let is_in_it = given.iter().any(|one| one.contains(&value.start));
        (!given.is_empty() && !is_in_it).then(|| (method.clone(), given))
    }

    /// The functions the code itself gives a name, in the order of the code.
    pub(super) fn functions_of_the_code(&self) -> Vec<String> {
        let is_a_function = |assignment: &Assignment| {
            let names = self.source.names_given(assignment);
            let name = names.first().filter(|name| names.len() == 1 && self.source.functions.contains_key(*name))?;
            self.source.body_of_a_function(&assignment.value).map(|_| name.clone())
        };
        let declared = self.source.function_bodies().iter().map(|(name, _)| name.clone());
        let mut found: Vec<String> = declared.chain(self.assignments.iter().filter_map(is_a_function)).collect();
        found.sort();
        found.dedup();
        found
    }

    /// The values a function of the code gives. None when the code does not show them, or too many.
    pub(super) fn returned_by(&self, function: &str) -> Option<Rc<Vec<Range<usize>>>> {
        let known = self.known_looks.borrow().given.get(function).cloned();
        known.unwrap_or_else(|| {
            let given = self.values_returned_by(function).map(Rc::new);
            self.known_looks.borrow_mut().given.insert(function.to_owned(), given.clone());
            given
        })
    }

    fn values_returned_by(&self, function: &str) -> Option<Vec<Range<usize>>> {
        const MOST_VALUES: usize = 12;
        let of_a_name = |assignment: &Assignment| {
            matches!(self.source.names_given(assignment).as_slice(), [name] if name == function)
                .then(|| self.source.body_of_a_function(&assignment.value))?
        };
        let declared = || {
            let of_it = self.source.function_bodies().iter().find(|(name, _)| name == function);
            of_it.map(|(_, body)| (body.clone(), false))
        };
        let (body, is_value) = self.assignments.iter().find_map(of_a_name).or_else(declared)?;
        if is_value {
            return Some(vec![self.bare(&body)]);
        }
        let mut given = self.source.returned_in(&body);
        given.retain(|value| !value.is_empty() && !self.is_in_a_function_of(value.start, &body));
        (given.len() <= MOST_VALUES).then_some(given)
    }

    // ----------------------------------------------------------------------------------------------- when something runs

    /// Whether what a name is given is there at a place of the code : it stands before it, or the code may come back there.
    pub(super) fn comes_before(&self, put: &Put, at: usize) -> bool {
        if put.value.end <= at {
            return true;
        }
        if put.value.contains(&at) {
            return false;
        }
        self.loops().iter().any(|round| round.contains(&at) && round.contains(&put.value.start))
            || self.function_around(at) != self.function_around(put.value.start)
    }

    /// Where something runs before `at` : in its place, and in a function of the code where that is called, the last time. Given as the
    /// calls which lead there, the outermost one first, and its place. None when it runs later.
    pub(super) fn when_it_runs(&self, what: &Range<usize>, at: usize, asked: Asked<'_>) -> Option<Vec<usize>> {
        self.when_it_runs_through(what, at, asked, 0)
    }

    /// Where the code is when it comes to `at`, for something which stands in another function : `ask()` for what `ask` reads.
    fn seen_from(&self, at: usize, other: usize, for_the_first_time: bool) -> usize {
        let mut place = at;
        for _ in 0..MOST_NAMES {
            let around = self.function_around(place).filter(|(_, body)| !body.contains(&other));
            let Some((first, last)) = around.and_then(|(name, body)| self.uses_of_a_function(&name, &body)) else {
                break;
            };
            place = if for_the_first_time { first } else { last };
        }
        place
    }

    /// Where the code calls a function or hands it on, for the first and for the last time. Not in the function itself.
    fn uses_of_a_function(&self, name: &str, body: &Range<usize>) -> Option<(usize, usize)> {
        if let Some(known) = self.known_looks.borrow().used.get(&body.start) {
            return *known;
        }
        let is_one = |at: &usize| !body.contains(at) && self.uses_the_name(*at, name);
        let mut uses = self.part.within.clone().filter(is_one);
        let found = uses.next().map(|first| (first, uses.last().unwrap_or(first)));
        self.known_looks.borrow_mut().used.insert(body.start, found);
        found
    }

    fn when_it_runs_through(
        &self,
        what: &Range<usize>,
        at: usize,
        asked: Asked<'_>,
        functions: usize,
    ) -> Option<Vec<usize>> {
        let Asked { in_any_case, for_the_first_time, with } = asked;
        let Some((name, body)) = self.function_around(what.start).filter(|(_, body)| !body.contains(&at)) else {
            let at = self.seen_from(at, what.start, for_the_first_time);
            let runs = what.end <= at && !(in_any_case && self.is_decided(what.start, at, at));
            return runs.then(|| vec![what.start]);
        };
        if in_any_case && self.is_decided(what.start, at, body.end.saturating_sub(1)) {
            return None;
        }
        let with_it = with.map(str::to_owned);
        let called = CalledBefore { body: body.start, at, in_any_case, for_the_first_time, with: with_it };
        let known = self.known_looks.borrow().called.get(&called).cloned();
        let calls = known.unwrap_or_else(|| {
            // (What it calls itself comes behind the call of somebody else.)
            self.known_looks.borrow_mut().called.insert(called.clone(), None);
            let is_one =
                |call: &&Call| call.path.is_empty() && call.method == name && !body.contains(&call.tokens.start);
            let is_with = |argument: &Range<usize>| {
                self.each_value(argument).iter().any(|value| self.name_alone(value).as_deref() == with)
            };
            let mut calls = self
                .calls
                .iter()
                .filter(is_one)
                .filter(|call| with.is_none() || call.args.iter().any(is_with))
                .peekable();
            let calls = if calls.peek().is_none() || functions >= MOST_NAMES {
                // (One nobody calls by its name is handed on, and runs who knows when.)
                (!in_any_case).then(|| vec![at])
            } else {
                let asked = Asked { with: None, ..asked };
                let runs = |call: &Call| self.when_it_runs_through(&call.tokens, at, asked, functions + 1);
                calls.filter_map(runs).max()
            };
            self.known_looks.borrow_mut().called.insert(called, calls.clone());
            calls
        });
        calls.map(|calls| calls.into_iter().chain(std::iter::once(what.start)).collect())
    }

    /// Whether something decides if what stands at `from` runs on the way to `at` : a branch, a loop or a block `at` is not in (`end` :
    /// where the function ends it stands in), or a sign (`isMine && scope()`).
    fn is_decided(&self, from: usize, at: usize, end: usize) -> bool {
        const DECIDES: [&str; 4] = ["&&", "||", "??", "?"];
        let tokens = &self.source.tokens;
        // (The code ends behind the sign : `about.shopId =`.)
        let Some(depth) = tokens.get(from).map(|token| token.depth) else { return true };
        let block = (self.part.within.start..from)
            .rev()
            .find(|open| tokens[*open].is("{") && tokens[*open].depth < depth && self.source.closing(*open) > from);
        let is_apart = |part: &Range<usize>| part.contains(&from) && !part.contains(&at);
        block.is_some_and(|open| self.source.closing(open) < end)
            || self.loops().iter().any(is_apart)
            || self.decisions().iter().any(|one| one.when_true.iter().chain(&one.when_false).any(is_apart))
            || (self.source.statement_start(from)..from)
                .any(|before| DECIDES.iter().any(|sign| tokens[before].is(sign)))
    }
}
