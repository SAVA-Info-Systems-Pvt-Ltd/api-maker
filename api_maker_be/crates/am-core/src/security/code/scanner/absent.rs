//! What is not there, and what never runs because of it. A method which begins with `if (!shop._id) return;` does nothing more for an
//! object without an id, so what stands behind says nothing about the code which hands it such a one.
//!
//! An object the code makes from its keys has no other ones, and `undefined` or `null` handed over is as good as nothing.
//! Only what is certain counts : an object which may have got the key meanwhile, from a function nobody shows or by a key the code
//! works out, may have it. A condition is settled when such a value decides it, whatever the rest of it says. Then the code behind a
//! branch which leaves, or in a branch nobody enters, is left out for this one call. Another call of the same method is read by itself.

use std::collections::HashMap;
use std::ops::Range;

use super::super::uses::HAS_A_KEY;
use super::objects::Put;
use super::*;

/// How many values and conditions are looked at for one, each because of the one before.
const MOST_VALUES: usize = 24;
/// What a value is asked when the answer is yes for one which is not there : `_.isNil(id)`, `_.isEmpty(id)`.
const IS_NOT_THERE: [&str; 3] = ["isempty", "isnil", "isnull"];
/// The same when it is no.
const IS_THERE: [&str; 1] = ["boolean"];
/// How many rows a list has.
const HOW_MANY: [&str; 2] = ["length", "size"];

/// How something is not there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Missing {
    /// Nobody gave it a value.
    Undefined,
    /// It was given nothing.
    Null,
    /// One of both.
    Either,
}

/// What was asked already : of a condition what it says, of a value whether it is missing. What is asked because of itself, as in
/// `id = id ? id : next;`, has no answer.
#[derive(Debug, Default)]
pub(super) struct Settled {
    conditions: HashMap<Range<usize>, Option<bool>>,
    values: HashMap<(Range<usize>, Vec<String>), Option<Missing>>,
    /// How many questions are open.
    open: usize,
}

impl Missing {
    fn or(self, other: Self) -> Self {
        if self == other { self } else { Self::Either }
    }
}

impl Scanning<'_> {
    /// Leaves out what never runs of the code which is read, for what it was handed.
    pub(super) fn leave_out_what_never_runs(&mut self) {
        let (idle, never_ends) = self.what_never_runs();
        self.never_ends |= never_ends;
        if idle == self.idle {
            return;
        }
        self.idle = idle;
        let runs = |at: usize, idle: &[Range<usize>]| !idle.iter().any(|place| place.contains(&at));
        self.calls.retain(|call| runs(call.tokens.start, &self.idle));
        self.assignments.retain(|assignment| runs(assignment.value.start, &self.idle));
        self.handed.retain(|(_, value)| runs(value.start, &self.idle));
        self.forget_the_objects();
    }

    /// Whether what stands at `at` never runs.
    pub(super) fn never_runs(&self, at: usize) -> bool {
        self.idle.iter().any(|place| place.contains(&at))
    }

    /// The parts of the code which is read which may run.
    pub(super) fn what_may_run(&self) -> Vec<Range<usize>> {
        let mut parts = vec![self.part.within.clone()];
        for place in &self.idle {
            parts = parts
                .into_iter()
                .flat_map(|part| {
                    let before = part.start..place.start.clamp(part.start, part.end);
                    let after = place.end.clamp(part.start, part.end)..part.end;
                    [before, after]
                })
                .filter(|part| !part.is_empty())
                .collect();
        }
        parts
    }

    /// The places which never run, and whether the code never gets to its end.
    fn what_never_runs(&self) -> (Vec<Range<usize>>, bool) {
        let mut found: Vec<Range<usize>> = Vec::new();
        let mut never_ends = false;
        // Where the code decides something, with what runs no more then.
        let mut never_run: Vec<(usize, Vec<Range<usize>>)> = Vec::new();
        for decision in self.decisions() {
            let Some(is) = self.settled(&decision.condition) else { continue };
            let never = if is { &decision.when_false } else { &decision.when_true };
            never_run.push((decision.condition.start, never.clone()));
        }
        // `this.assertThere(g, shop);`, which throws for an object without an id
        let only_throw = self.ran.iter().filter(|ran| ran.followed.gives.only_throws);
        never_run.extend(only_throw.map(|ran| (ran.tokens.start, self.rest_after_a_call(&ran.tokens))));
        for (at, places) in never_run {
            // (Behind a loop the code goes on when there was no round.)
            let is_behind_a_loop =
                |place: &Range<usize>| self.loops().iter().any(|round| round.contains(&at) && place.start >= round.end);
            for place in places.into_iter().filter(|place| !is_behind_a_loop(place)) {
                // (What comes behind a guard may be nothing more than the end.)
                never_ends |= place.end == self.part.within.end;
                found.extend(Some(place).filter(|place| !place.is_empty()));
            }
        }
        found.extend(self.what_a_value_leaves_out());
        found.extend(self.functions_nobody_names());
        found.sort_by_key(|place| (place.start, place.end));
        found.dedup();
        (found, never_ends)
    }

    /// The functions inside another one which are there by a name alone, and the code uses that nowhere, or only in others of the kind.
    /// (One of the file itself may be what API Maker calls.)
    fn functions_nobody_names(&self) -> Vec<Range<usize>> {
        let is_a_function = |assignment: &Assignment| {
            let names = self.source.names_given(assignment);
            let name = names.first().filter(|name| names.len() == 1 && self.source.functions.contains_key(*name))?;
            // (`const load = await Orders.find(g, {});` runs, also where another `load` is a function.)
            let (body, is_value) = self.source.body_of_a_function(&assignment.value)?;
            let is_all_of_it = body.end + usize::from(!is_value) >= assignment.value.end;
            is_all_of_it.then(|| (name.clone(), assignment.value.clone()))
        };
        let declared = self.source.function_bodies().iter().cloned();
        let given = self.assignments.iter().filter_map(is_a_function).collect::<Vec<_>>();
        let functions: Vec<(String, Range<usize>)> = declared.chain(given.iter().cloned()).collect();
        let is_there_by_its_name =
            |one: &&(String, Range<usize>)| given.contains(one) || self.is_declared_alone(&one.0, &one.1);
        let is_inside_of =
            |body: &Range<usize>, other: &Range<usize>| other.start < body.start && body.end <= other.end;
        let is_inside = |body: &Range<usize>| {
            is_inside_of(body, &self.part.within) && functions.iter().any(|(_, other)| is_inside_of(body, other))
        };
        let mut idle: Vec<Range<usize>> = Vec::new();
        loop {
            let before = idle.len();
            let ones = functions.iter().filter(|(_, body)| is_inside(body)).filter(is_there_by_its_name);
            for (name, body) in ones {
                let is_out = |at: &usize| !(body.contains(at) || idle.iter().any(|other| other.contains(at)));
                if !idle.contains(body)
                    && !self.part.within.clone().filter(is_out).any(|at| self.uses_the_name(at, name))
                {
                    idle.push(body.clone());
                }
            }
            if idle.len() == before {
                return idle;
            }
        }
    }

    /// Whether a function is a statement : `function later() { … }`. One which stands in a value runs whoever uses its
    /// name (`rows.forEach(function each(row) { … })`), and so does a method of an object.
    fn is_declared_alone(&self, name: &str, body: &Range<usize>) -> bool {
        let tokens = &self.source.tokens;
        let is_it = |at: &usize| {
            tokens[*at].is_name("function") && tokens.get(at + 1).is_some_and(|next| norm(&next.text) == name)
        };
        let Some(word) = (self.part.within.start..body.start).rev().find(is_it) else { return false };
        let before = self.source.significant_before(word);
        let is_async = before.is_some_and(|before| tokens[before].is_name("async"));
        let before = if is_async { before.and_then(|word| self.source.significant_before(word)) } else { before };
        before.is_none_or(|before| [";", "{", "}"].iter().any(|sign| tokens[before].is(sign)))
    }

    /// Whether a token uses the name of a function, in the code of a string as well, and not only gives it one : `const later = …`,
    /// `function later(…)`.
    pub(super) fn uses_the_name(&self, at: usize, name: &str) -> bool {
        fn is_in(hole: &[Token], name: &str) -> bool {
            hole.iter().any(|token| {
                (token.kind == Kind::Ident && norm(&token.text) == name)
                    || token.holes.iter().any(|hole| is_in(hole, name))
            })
        }
        let token = &self.source.tokens[at];
        if token.kind != Kind::Ident || norm(&token.text) != name {
            return token.holes.iter().any(|hole| is_in(hole, name));
        }
        let before = at.checked_sub(1).map(|before| &self.source.tokens[before]);
        let is_declared = before.is_some_and(|before| before.is_name("function"));
        let is_given = [":", "="].iter().any(|sign| self.source.is_punct(at + 1, sign));
        !(is_declared || is_given)
    }

    /// The parts of values which are never worked out : `this.find(g, id)` of `id && this.find(g, id)`, without an id.
    fn what_a_value_leaves_out(&self) -> Vec<Range<usize>> {
        const ENDS: [&str; 9] = ["||", "??", "?:", "?", ":", ",", ";", "=>", "="];
        let tokens = &self.source.tokens;
        let is_and = |at: &usize| tokens[*at].is("&&") || tokens[*at].is_name("and");
        let mut found = Vec::new();
        for at in self.part.within.clone().filter(is_and) {
            if self.settled(&self.value_before(at)) != Some(false) {
                continue;
            }
            let depth = tokens[at].depth;
            let ends = |after: &usize| {
                let token = &tokens[*after];
                token.depth < depth
                    || (token.depth == depth && (ENDS.iter().any(|sign| token.is(sign)) || token.is_name("or")))
            };
            let end = self.source.statement_end(at);
            found.push(at + 1..(at + 1..end).find(ends).unwrap_or(end).max(at + 1));
        }
        found
    }

    // ------------------------------------------------------------------------------------------- what a condition says

    /// What a condition says when a missing value decides it. None for any other one.
    fn settled(&self, condition: &Range<usize>) -> Option<bool> {
        {
            let mut known = self.settled_by_nothing.borrow_mut();
            if let Some(said) = known.conditions.get(condition) {
                return *said;
            }
            if known.open >= MOST_VALUES {
                return None;
            }
            known.open += 1;
            known.conditions.insert(condition.clone(), None);
        }
        let said = self.settled_by_its_parts(condition);
        let mut known = self.settled_by_nothing.borrow_mut();
        known.open -= 1;
        known.conditions.insert(condition.clone(), said);
        said
    }

    fn settled_by_its_parts(&self, condition: &Range<usize>) -> Option<bool> {
        let part = self.without_its_brackets(condition)?;
        let tokens = &self.source.tokens;
        for (signs, decides) in [(["||", "or"], true), (["&&", "and"], false)] {
            let parts = self.parts_between(&part, signs);
            if parts.len() > 1 {
                let said: Vec<Option<bool>> = parts.iter().map(|one| self.settled(one)).collect();
                if said.contains(&Some(decides)) {
                    return Some(decides);
                }
                return said.iter().all(|one| *one == Some(!decides)).then_some(!decides);
            }
        }
        if tokens[part.start].is("!") || tokens[part.start].is_name("not") {
            return self.settled(&(part.start + 1..part.end)).map(|is| !is);
        }
        if tokens[part.start].is("!!") {
            return self.settled(&(part.start + 1..part.end));
        }
        self.settled_by_a_comparison(&part)
            .or_else(|| self.settled_by_a_question(&part))
            .or_else(|| self.settled_by_a_value(&part))
    }

    /// `shop.id == null`, `shop.id === undefined`, `typeof shop.id !== 'string'`, `rows.length > 0`.
    fn settled_by_a_comparison(&self, part: &Range<usize>) -> Option<bool> {
        let tokens = &self.source.tokens;
        let depth = tokens[part.start].depth;
        let signs = ["===", "!==", "==", "!=", ">"];
        let is_a_sign = |at: &usize| {
            let token = &tokens[*at];
            token.depth == depth && signs.iter().any(|sign| token.is(sign))
        };
        let sign = part.clone().find(is_a_sign)?;
        let right = self.source.significant(sign + 1);
        let is_equal = !["!=", "!=="].iter().any(|not| tokens[sign].is(not));
        let sides = [part.start..sign, right..part.end];
        for (side, other) in [(&sides[0], &sides[1]), (&sides[1], &sides[0])] {
            let other = self.bare(other);
            let [constant] = tokens.get(other)? else { continue };
            let is_a_number = constant.kind == Kind::Num;
            // `rows.length > 0`
            if tokens[sign].is(">") {
                let is_none =
                    is_a_number && side == &sides[0] && (self.is_missing(side, &[]).is_some() || self.is_none_of(side));
                return is_none.then_some(false);
            }
            if is_a_number && constant.text == "0" && self.is_none_of(side) {
                return Some(is_equal);
            }
            let is_strict = ["===", "!=="].iter().any(|one| tokens[sign].is(one));
            let value = self.bare(side);
            if tokens.get(value.start).is_some_and(|word| word.is_name("typeof")) {
                let missing = self.is_missing(&(value.start + 1..value.end), &[]);
                return match (missing, constant.value.as_str()) {
                    (Some(Missing::Undefined), "undefined") => Some(is_equal),
                    (Some(Missing::Undefined), _) => Some(!is_equal),
                    (Some(_), "undefined" | "object") | (None, _) => None,
                    (Some(_), _) => Some(!is_equal),
                };
            }
            let Some(missing) = self.is_missing(side, &[]) else { continue };
            let is_undefined = constant.is_name("undefined");
            let is_nothing =
                is_undefined || (constant.kind == Kind::Ident && NOTHING.contains(&constant.text.as_str()));
            if is_nothing {
                let is_the_same = match missing {
                    _ if !is_strict => true,
                    Missing::Undefined => is_undefined,
                    Missing::Null => !is_undefined,
                    Missing::Either => return None,
                };
                return Some(is_the_same == is_equal);
            }
            let is_something =
                (constant.is_literal() && !constant.value.is_empty()) || (is_a_number && constant.text != "0");
            return is_something.then_some(!is_equal);
        }
        None
    }

    /// `_.isNil(id)`, `shop.hasOwnProperty('id')`, `'id' in shop`.
    fn settled_by_a_question(&self, part: &Range<usize>) -> Option<bool> {
        let tokens = &self.source.tokens;
        let depth = tokens[part.start].depth;
        if let Some(word) = part.clone().find(|at| tokens[*at].depth == depth && tokens[*at].is_name("in")) {
            let key = self.source.literal(&(part.start..word))?;
            return self.is_missing(&(word + 1..part.end), &[norm(key)]).map(|_| false);
        }
        let chain = self.source.chain_at(part.start).filter(|chain| self.is_all_of(chain, part))?;
        let says = |method: &str| {
            let is = |words: &[&str]| words.contains(&method);
            if is(&IS_NOT_THERE) { Some(true) } else { is(&IS_THERE).then_some(false) }
        };
        match &chain.tail {
            // `id.is_null()` : what is called without arguments is one more part of the path.
            Tail::Path => {
                let (before, name_at) = *chain.bare_calls.last()?;
                let is_the_last = before + 1 == chain.path.len();
                let said = says(&norm(&tokens[name_at].text)).filter(|_| is_the_last)?;
                let written = chain.written[..chain.written.len() - 1].to_vec();
                let asked = Chain { written, bare_calls: Vec::new(), ..Chain::clone(&chain) };
                self.is_missing_where(&asked, &[]).map(|_| said)
            }
            Tail::Call { method, args, .. } => {
                let [argument] = args.as_slice() else { return None };
                if let Some(key) = self.source.literal(argument).filter(|_| !chain.path.is_empty()) {
                    let is_asked_for = HAS_A_KEY.contains(&method.as_str());
                    let said = if is_asked_for { false } else { says(method)? };
                    return self.is_missing_where(&chain, &[norm(key)]).map(|_| said);
                }
                let said = says(method).or_else(|| HOW_MANY.contains(&method.as_str()).then_some(false))?;
                self.is_missing(argument, &[]).map(|_| said)
            }
            _ => None,
        }
    }

    /// `if (id)`, `if (isNew)`, `if (rows.length)` : a value as it is, and what a name was given.
    fn settled_by_a_value(&self, part: &Range<usize>) -> Option<bool> {
        let value = self.bare(part);
        let first = self.source.at(value.start).filter(|_| !value.is_empty())?;
        if value.len() == 1 && first.is_name("true") {
            return Some(true);
        }
        if value.len() == 1 && ["false", "False"].iter().any(|word| first.is_name(word)) {
            return Some(false);
        }
        if self.is_missing(&value, &[]).is_some() || self.is_none_of(&value) {
            return Some(false);
        }
        // `const isNew = !environment._id;`
        if value.len() != 1 || first.kind != Kind::Ident {
            return None;
        }
        let name = norm(&first.text);
        let is_all = |put: &&Put| put.keys.is_empty() && put.taken.is_empty() && !put.is_filled && !put.has_default;
        let puts = self.puts();
        let mut given = puts.of_a_name(&name).peekable();
        given.peek()?;
        let mut said = given.map(|put| {
            Some(put)
                .filter(is_all)
                .filter(|put| !put.value.contains(&value.start))
                .and_then(|put| self.settled(&put.value))
        });
        let first = said.next()??;
        (said.all(|one| one == Some(first))
            && !self.is_handed_over(&name)
            && !self.source.is_added_to(&name, &self.part.within))
        .then_some(first)
    }

    /// Whether a value is how many rows a list has, and it has none : `rows.length`, `len(rows)`.
    fn is_none_of(&self, value: &Range<usize>) -> bool {
        let value = self.bare(value);
        let Some(chain) = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, &value)) else {
            return false;
        };
        match &chain.tail {
            Tail::Path => {
                let is_asked = chain.written.len() > 1
                    && HOW_MANY.contains(&norm(&chain.written[chain.written.len() - 1]).as_str());
                let last = (value.start..chain.tokens.end).rev().find(|at| self.source.tokens[*at].kind == Kind::Ident);
                let link = last.filter(|_| is_asked).and_then(|last| self.source.significant_before(last));
                link.is_some_and(|link| self.is_an_empty_list(&(value.start..link), 0))
            }
            Tail::Call { method, args, .. } if chain.path.is_empty() && HOW_MANY.contains(&method.as_str()) => {
                args.first().is_some_and(|list| self.is_an_empty_list(list, 0))
            }
            _ => false,
        }
    }

    /// Whether a value is a list with nothing in it : `[]`, `[...(id ? [{ id }] : [])]` without an id, and a name which was given
    /// one and got no row since.
    fn is_an_empty_list(&self, value: &Range<usize>, step: usize) -> bool {
        let value = self.bare(value);
        if value.is_empty() || step > MOST_VALUES {
            return false;
        }
        if let Some((yes, no)) = self.source.choice(&value) {
            let test = value.start..self.source.significant_before(yes.start).unwrap_or(yes.start);
            return match self.settled(&test) {
                Some(true) => self.is_an_empty_list(&yes, step + 1),
                Some(false) => self.is_an_empty_list(&no, step + 1),
                None => self.is_an_empty_list(&yes, step + 1) && self.is_an_empty_list(&no, step + 1),
            };
        }
        let tokens = &self.source.tokens;
        if tokens[value.start].is("[") && self.source.closing(value.start) + 1 >= value.end {
            return self.source.arguments(value.start).into_iter().all(|row| {
                let is_spread = ["...", "*"].iter().any(|sign| tokens[row.start].is(sign));
                is_spread && self.is_an_empty_list(&(row.start + 1..row.end), step + 1)
            });
        }
        if value.len() != 1 || tokens[value.start].kind != Kind::Ident {
            return false;
        }
        let name = norm(&tokens[value.start].text);
        let puts = self.puts();
        let mut given = puts.of_a_name(&name).peekable();
        given.peek().is_some()
            && given.all(|put| {
                put.keys.is_empty()
                    && put.taken.is_empty()
                    && !put.is_filled
                    && self.is_an_empty_list(&put.value, step + 1)
            })
            && !self.is_handed_over(&name)
            && !self.may_have_more(&name, &[], value.start)
    }

    // ---------------------------------------------------------------------------------------------- what is not there

    /// Whether a value, or what stands under some keys of it, is not there for certain, and how.
    pub(super) fn is_missing(&self, value: &Range<usize>, keys: &[String]) -> Option<Missing> {
        let value = self.bare(value);
        if value.is_empty() {
            return None;
        }
        let asked = (value, keys.to_vec());
        {
            let mut known = self.settled_by_nothing.borrow_mut();
            if let Some(said) = known.values.get(&asked) {
                return *said;
            }
            if known.open >= MOST_VALUES {
                return None;
            }
            known.open += 1;
            known.values.insert(asked.clone(), None);
        }
        let said = self.is_missing_by_its_parts(&asked.0, keys);
        let mut known = self.settled_by_nothing.borrow_mut();
        known.open -= 1;
        known.values.insert(asked, said);
        said
    }

    fn is_missing_by_its_parts(&self, value: &Range<usize>, keys: &[String]) -> Option<Missing> {
        let tokens = &self.source.tokens;
        if value.len() == 1 && tokens[value.start].kind == Kind::Ident {
            let word = tokens[value.start].text.as_str();
            if word == "undefined" {
                return Some(Missing::Undefined);
            }
            if NOTHING.contains(&word) {
                return Some(Missing::Null);
            }
        }
        // `id ? id : null`, once it is known that there is no id
        if let Some((yes, no)) = self.source.choice(value) {
            let test = value.start..self.source.significant_before(yes.start).unwrap_or(yes.start);
            return match self.settled(&test) {
                Some(is) => self.is_missing(if is { &yes } else { &no }, keys),
                None => {
                    let yes = self.is_missing(&yes, keys)?;
                    Some(yes.or(self.is_missing(&no, keys)?))
                }
            };
        }
        // `shop._id || undefined`, `shop?._id ?? null`
        for signs in [["||", "or"], ["??", "?:"]] {
            let parts = self.parts_between(value, signs);
            if let [first, .., last] = parts.as_slice() {
                let is_of_all = parts.iter().all(|part| self.is_missing(part, &[]).is_some());
                return is_of_all.then(|| self.is_missing(last, keys).or_else(|| self.is_missing(first, keys)))?;
            }
        }
        // `shop && shop._id` : nothing when one of them is, or the `false` of another one.
        let parts = self.parts_between(value, ["&&", "and"]);
        if parts.len() > 1 {
            let mut said = parts.iter().map(|part| self.is_missing(part, &[]));
            return said.next()?.or_else(|| said.any(|one| one.is_some()).then_some(Missing::Either));
        }
        let chain = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, value));
        if let Some(chain) = chain.filter(|chain| chain.tail == Tail::Path && chain.bare_calls.is_empty()) {
            return self.is_missing_where(&chain, keys);
        }
        if keys.is_empty() || self.layers_of(value).is_none() {
            return None;
        }
        self.is_missing_there(&self.under_a_value(value, keys))
    }

    /// The same for what a chain leads to, whatever is called there.
    fn is_missing_where(&self, chain: &Chain, keys: &[String]) -> Option<Missing> {
        // (`row.get("id", 5)` gives something else then.)
        let is_given_a_default = |at: usize| self.source.is_punct(at, ",") && chain.tail == Tail::Path;
        if chain.tokens.clone().any(is_given_a_default) {
            return None;
        }
        let (name, more) = self.name_and_keys(chain)?;
        let keys: Vec<String> = more.iter().chain(keys).cloned().collect();
        self.is_missing_under(&name, &keys, chain.tokens.start)
    }

    /// The same for what a name holds at `at`.
    fn is_missing_under(&self, name: &str, keys: &[String], at: usize) -> Option<Missing> {
        if name == self.root() {
            return None;
        }
        let missing = self.is_missing_of_what_is_shown(name, keys, at)?;
        (!self.may_have_more(name, keys, at)).then_some(missing)
    }

    fn is_missing_of_what_is_shown(&self, name: &str, keys: &[String], at: usize) -> Option<Missing> {
        let puts = self.puts();
        let is_changed = || {
            puts.of_a_name(name)
                .any(|put| !put.is_one_more && self.comes_before(put, at) && is_of_the_same(&put.keys, keys))
        };
        let said = self.seen.absent.iter().find(|(path, _)| path[0] == name && keys.starts_with(&path[1..]));
        if let Some((_, missing)) = said {
            return (!is_changed()).then_some(*missing);
        }
        if keys.is_empty() {
            // `const id = shop._id;`
            let mut given = puts.of_a_name(name).filter(|put| self.comes_before(put, at)).peekable();
            given.peek()?;
            let mut found: Option<Missing> = None;
            for put in given {
                if !put.keys.is_empty() || put.is_filled || put.has_default {
                    return None;
                }
                let one = self.is_missing(&put.value, &put.taken)?;
                found = Some(found.map_or(one, |known| known.or(one)));
            }
            return found.filter(|_| !self.is_handed_over(name) && !self.source.is_added_to(name, &self.part.within));
        }
        let mut given = puts.of_a_name(name).filter(|put| put.keys.is_empty() && !put.is_filled).peekable();
        let is_known = given.peek().is_some() && given.all(|put| !put.has_default) && !self.is_handed_over(name);
        if !is_known {
            return None;
        }
        let under = self.under_a_name(name, keys, at)?;
        self.is_missing_there(&under)
    }

    /// Whether nothing stands under a key of an object, whatever way the code takes.
    fn is_missing_there(&self, under: &Under) -> Option<Missing> {
        if under.is_open || under.is_cut || under.is_untold || !under.paths.is_empty() {
            return None;
        }
        let mut found = under.has_nothing.then_some(Missing::Undefined);
        for held in &under.held {
            if held.path.is_some() {
                return None;
            }
            let one = self.is_missing(&held.value, &held.keys)?;
            found = Some(found.map_or(one, |known| known.or(one)));
        }
        found
    }

    /// Whether a name is one the code was handed : a parameter of the method which is read, or of a function in it.
    fn is_handed_over(&self, name: &str) -> bool {
        self.part.parameters.iter().flatten().any(|parameter| parameter == name)
            || self.handed.iter().any(|(parameter, _)| parameter == name)
            || !self.puts().arguments_of(name).is_empty()
    }
}

/// Whether what is put under some keys may be what stands under others : `shop` and `shop.id`.
fn is_of_the_same(put: &[String], asked: &[String]) -> bool {
    put.iter().zip(asked).all(|(one, other)| one == other || one == "*" || other == "*")
}

/// Whether a parameter of TypeScript gets a value of its own when nothing is handed over : `options = {}`, `{ limit = 50 }`.
pub(super) fn has_a_default(source: &Source<'_>, method: &Method, name: &str) -> bool {
    let tokens = &source.tokens;
    (method.at + 1..method.body.start)
        .filter(|at| tokens[*at].kind == Kind::Ident && norm(&tokens[*at].text) == name)
        .any(|at| {
            let depth = tokens[at].depth;
            (at + 1..method.body.start)
                .take_while(|after| {
                    let token = &tokens[*after];
                    token.depth > depth || (token.depth == depth && !token.is(",") && !token.is(")") && !token.is("}"))
                })
                .any(|after| tokens[after].depth == depth && tokens[after].is("="))
        })
}
