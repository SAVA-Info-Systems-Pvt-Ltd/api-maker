//! Whether a filter keeps to the person whatever the caller sends. One can have the person in it and lose them again :
//! `{ userId: g.req.body.userId || me }`, `if (g.req.body.mine) find.userId = me;`, `find.userId = g.req.body.userId;`. Who
//! calls decides then whose rows they get.
//!
//! Only what the caller decides counts. A filter which goes without the person for whoever has a right (`if (!isAdmin) find.userId
//! = me;`), or by what the person is (`if (me.type === 'driver') find.driverId = me;`), is as it is meant to be.

use std::ops::Range;

use super::guards::MOST_NAMES;
use super::objects::{Layer, Put};
use super::*;

/// The functions which make a text, a number or an id of the one value they are given.
pub(super) const MAKES_THE_SAME: [&str; 14] = [
    "bigint",
    "int",
    "intval",
    "long",
    "number",
    "objectid",
    "parseint",
    "str",
    "string",
    "strval",
    "toobjectid",
    "tostring",
    "uuid",
    "valueof",
];

/// How many names are looked into for one filter, each because of another one.
const MOST_LOOKS: usize = 500;

/// How often it was asked whether a name has lost the person.
#[derive(Debug, Default)]
pub(super) struct Looks {
    /// How many of the questions are open.
    open: usize,
    /// How many were asked since the first of these.
    asked: usize,
}

/// What happens to a filter, or to a key of an object, on the way to where it is used.
enum Step {
    /// It is given a value.
    Is(Range<usize>),
    /// One of its columns is given a value. None for a column the caller names.
    Column(Option<String>, Range<usize>),
    /// All the keys of a value go into the object it is, or into the one it is below : with its keys there.
    Gets(Range<usize>, Vec<String>),
    /// It is given a value under a key the caller names : only when they name this one.
    MayBe(Range<usize>),
    /// It is what stands under some keys of another value : of a name, of one of several.
    Under(Range<usize>, Vec<String>),
    /// The object gets lost it was in.
    IsGone,
}

/// Whether the person is in a filter.
#[derive(Debug, Clone, Default)]
struct Kept {
    is_there: bool,
    /// The columns they stand in, when these are known.
    columns: Vec<String>,
    /// Whether they were put in only when the caller wanted it, or were taken out again.
    is_lost: bool,
    /// Whether what the caller sent stands there now, under the keys which are asked for.
    is_sent: bool,
    /// Whether a right lets somebody name another person.
    is_let: bool,
    /// The ways of the caller on which they are there although they are not on every one.
    ways: Vec<Way>,
}

/// A way the caller chooses, with the person on it : `if (g.req.body.shop) { find = { shopId, userId: me }; }`.
#[derive(Debug, Clone)]
struct Way {
    /// The conditions which lead there, each by where it stands, with its answer.
    when: Vec<(usize, bool)>,
    /// The columns the person stands in then.
    columns: Vec<String>,
}

/// What is known of a step whatever was there before : whether it gives the person, and whether they are lost in it.
#[derive(Debug, Clone, Copy)]
struct Given {
    has_the_person: bool,
    is_lost: bool,
    /// Whether they are only there when an object nobody knows the keys of has this one : `...g.req.auth.authAMDB`.
    is_maybe: bool,
}

/// When a step happens on the way to a place.
struct When<'w> {
    /// [`Scanning::when_it_runs`].
    runs: &'w [usize],
    /// Whether it happens to the object which is asked about, and not to one of several.
    is_sure: bool,
    at: usize,
}

impl<'w> When<'w> {
    /// In the value which is asked about itself.
    fn there(place: &'w [usize]) -> Self {
        Self { runs: place, is_sure: true, at: place[0] }
    }
}

impl Scanning<'_> {
    /// Whether whoever calls can take the person out of a filter, or put somebody else into it, where it stands.
    pub(super) fn is_left_out_by_the_caller(&self, filter: &Range<usize>) -> bool {
        self.has_the_person(filter) && self.loses_the_person(filter, 0)
    }

    /// The same for the filter in an object the call is given, when that gets another one later : `query.find.userId = …;`,
    /// `query.find = …;` before `g.sys.db.query(query)`. None when it is what it was made with.
    pub(super) fn filter_changed_in_its_object(&self, call: &Call) -> Option<bool> {
        let find = ["find".to_owned()];
        let object = call.args.first().map(|first| self.bare(first))?;
        let name = self.name_alone(&object)?;
        let is_changed = |put: &&Put| !put.is_all() && put.keys.first() == find.first();
        self.puts_which_count(&name, object.start).iter().find(|put| is_changed(put))?;
        Some(!self.has_the_person_under(&object, &find) || self.loses_the_person_under(&object, &find, 0))
    }

    fn has_the_person(&self, value: &Range<usize>) -> bool {
        self.is_about_the_person(value)
    }

    fn loses_the_person(&self, value: &Range<usize>, names: usize) -> bool {
        let Some(value) = self.without_its_brackets(&self.source.skip_casts(value)).filter(|_| names < MOST_NAMES)
        else {
            return false;
        };
        let loses = |value: &Range<usize>| self.loses_the_person(value, names + 1);
        if self.is_whom_a_right_lets_name(&value) || self.is_compared_with_the_person(&value) {
            return false;
        }
        // `String(body.userId || me)`
        if let Some(given) = self.what_is_made_the_same(&value) {
            return loses(&given);
        }
        // `body.all ? {} : { userId: me }`
        if let (Some((yes, no)), Some(test)) = (self.source.choice(&value), self.test_of_a_choice(&value)) {
            return match (self.has_the_person(&yes), self.has_the_person(&no)) {
                (true, true) => loses(&yes) || loses(&no),
                (false, false) => false,
                (has, _) => {
                    let (one, other) = if has { (&yes, &no) } else { (&no, &yes) };
                    self.is_up_to_the_caller(&test, has) || self.is_sent_without_a_right(other) || loses(one)
                }
            };
        }
        // `body.userId || me` : theirs, once they send one. `me || body.userId` : the person, whenever there is one.
        for signs in [["||", "or"], ["??", "?:"]] {
            let parts = self.parts_between(&value, signs);
            if parts.len() > 1 {
                let Some(first) = parts.iter().position(|part| self.has_the_person(part)) else { return false };
                let is_sent = |part: &Range<usize>| self.tainted(part) && !self.runs_behind(part.start, &self.guarded);
                return parts[..first].iter().any(is_sent) || loses(&parts[first]);
            }
        }
        // `...(body.mine && { userId: me })`
        let parts = self.parts_between(&value, ["&&", "and"]);
        if let [tests @ .., last] = parts.as_slice()
            && !tests.is_empty()
        {
            return self.has_the_person(last)
                && (tests.iter().any(|test| self.is_up_to_the_caller(test, true)) || loses(last));
        }
        if self.layers_of(&value).is_some() {
            let mut kept = Kept::default();
            self.go_on_with(&mut kept, &self.steps_of_a_value(&value, &[]), &When::there(&[value.start]), names + 1);
            return kept.is_lost && !kept.is_there;
        }
        // `scope(g.req.body.find)`
        if let Some((_, given)) = self.given_by_a_function(&value) {
            return self.is_lost_in_one_of(&given, value.start, &|value| self.has_the_person(value), &loses);
        }
        let chain = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, &value));
        chain
            .filter(|chain| chain.tail == Tail::Path)
            .and_then(|chain| self.name_and_keys(&chain))
            .is_some_and(|(name, keys)| self.name_loses_the_person(&name, &keys, value.start, names + 1))
    }

    /// Whether a value is what the caller sent, and no right lets them say it : `g.req.body.userId` of `isOpen ? g.req.body.userId : me`.
    /// (An object with something of the request in it is another filter.)
    fn is_sent_without_a_right(&self, value: &Range<usize>) -> bool {
        self.tainted(value)
            && self.layers_of(&self.bare(value)).is_none()
            && !self.runs_behind(value.start, &self.guarded)
    }

    /// Whether one of the values a function gives which is called at `at` has lost the person : itself, or because the caller decides
    /// that it is the one without them.
    fn is_lost_in_one_of(
        &self,
        given: &[Range<usize>],
        at: usize,
        has: &dyn Fn(&Range<usize>) -> bool,
        loses: &dyn Fn(&Range<usize>) -> bool,
    ) -> bool {
        let is_lost = |value: &Range<usize>| {
            if has(value) {
                loses(value)
            } else {
                self.is_sent_without_a_right(value) || self.is_in_a_branch_of_the_caller(value.start, at)
            }
        };
        given.iter().any(is_lost)
    }

    /// Whether what a name holds, or what stands under some keys of it, has lost the person where it is used : they were put in only
    /// when the caller wanted it, or what the caller sent took their place.
    pub(super) fn name_loses_the_person(&self, name: &str, keys: &[String], at: usize, names: usize) -> bool {
        let asked = {
            let mut looks = self.looks_for_the_person.borrow_mut();
            looks.open += 1;
            looks.asked += 1;
            looks.asked
        };
        // (Nobody looks further then, and it is told.)
        let is_lost = asked > MOST_LOOKS || self.is_lost_in_a_name(name, keys, at, names);
        let mut looks = self.looks_for_the_person.borrow_mut();
        looks.open -= 1;
        if looks.open == 0 {
            looks.asked = 0;
        }
        is_lost
    }

    fn is_lost_in_a_name(&self, name: &str, keys: &[String], at: usize, names: usize) -> bool {
        let mut kept = Kept::default();
        // All it was given on the way, what took the place of something else as well. By its other names too : `about = find;
        // about.userId = body.userId;`. (What a list gets more takes nothing out of it : `and.push({ open: true })`.)
        let counting = self.which_count(name, at);
        for counts in counting.iter().filter(|counts| !counts.is_later()) {
            let put = self.put_of(counts);
            let steps = if put.is_one_more { Vec::new() } else { self.steps_of_a_put(put, keys) };
            // (`if (isAdmin(g)) userId = body.userId;`)
            if counts.runs.iter().any(|from| self.runs_behind(*from, &self.guarded)) {
                kept.is_let |= !steps.is_empty();
            } else {
                self.go_on_with(&mut kept, &steps, &When { runs: &counts.runs, is_sure: counts.is_sure, at }, names);
            }
        }
        // (Somebody who only comes later is not there yet.)
        let come_later = || {
            let is_later = |put: &&Put| {
                !counting.iter().any(|counts| !counts.is_later() && std::ptr::eq(self.put_of(counts), *put))
            };
            let others = self.other_names_of(name);
            let by_others =
                others.iter().flat_map(|other| self.puts().of_a_name(&other.name)).filter(|put| !put.is_all());
            let mut later = self.puts().of_a_name(name).chain(by_others).filter(is_later);
            later.any(|put| self.steps_of_a_put(put, keys).iter().any(|step| self.gives_the_person(step)))
        };
        !(kept.is_there || kept.is_let) && (kept.is_lost || come_later())
    }

    /// What something a name is given does to what stands under some keys of it.
    fn steps_of_a_put(&self, put: &Put, keys: &[String]) -> Vec<Step> {
        // `about[key] = …` is one of its keys, and the caller says which when they send the key.
        let is_theirs_to_name = || put.by.as_ref().is_some_and(|key| self.tainted(key));
        if let Some(rest) = keys.strip_prefix(put.keys.as_slice()) {
            let keys: Vec<String> = put.taken.iter().chain(rest).cloned().collect();
            return if put.is_filled {
                vec![Step::Gets(put.value.clone(), keys)]
            } else if keys.is_empty() {
                vec![Step::Is(put.value.clone())]
            } else {
                self.steps_of_a_value(&put.value, &keys)
            };
        }
        match put.keys.strip_prefix(keys) {
            Some([_]) if put.is_filled => Vec::new(),
            Some([column]) if put.by.is_none() => vec![Step::Column(Some(column.clone()), put.value.clone())],
            Some([_]) if is_theirs_to_name() => vec![Step::Column(None, put.value.clone())],
            None if put.by.is_some() && put.keys.len() == keys.len() && is_theirs_to_name() => {
                vec![Step::MayBe(put.value.clone())]
            }
            _ => Vec::new(),
        }
    }

    /// The same for a value which is an object the code makes, layer by layer.
    fn steps_of_a_value(&self, value: &Range<usize>, keys: &[String]) -> Vec<Step> {
        let value = self.bare(value);
        let Some(layers) = self.layers_of(&value) else {
            return vec![if keys.is_empty() { Step::Is(value) } else { Step::Under(value, keys.to_vec()) }];
        };
        let mut steps = Vec::new();
        if !keys.is_empty() {
            steps.push(Step::IsGone);
        }
        for layer in layers {
            match (layer, keys.split_first()) {
                (Layer::Of(column, value), None) => steps.push(Step::Column(Some(column), value)),
                (Layer::Of(column, value), Some((key, []))) if column == *key => steps.push(Step::Is(value)),
                (Layer::Of(column, value), Some((key, rest))) if column == *key => {
                    steps.extend(self.steps_of_a_value(&value, rest));
                }
                (Layer::All(value), _) => steps.push(Step::Gets(value, keys.to_vec())),
                _ => {}
            }
        }
        steps
    }

    /// Goes on with what happens at once : all an object is made of.
    fn go_on_with(&self, kept: &mut Kept, steps: &[Step], when: &When<'_>, names: usize) {
        // `if (g.req.body.mine) find.userId = me;` : what was there before stays when they do not want it.
        let steps: Vec<(&Step, Given)> = steps.iter().map(|step| (step, self.given_by(step, names))).collect();
        let decided = self.decided_by_the_caller(when);
        let take_all =
            |kept: &mut Kept| steps.iter().for_each(|step| self.take_a_step(kept, step.0, step.1, when, names));
        // What happens now changes the ways which come by here.
        let mut ways = std::mem::take(&mut kept.ways);
        ways.retain_mut(|way| {
            if decided.iter().any(|(condition, is)| way.when.contains(&(*condition, !is))) {
                return true;
            }
            let mut there = Kept { is_there: true, columns: std::mem::take(&mut way.columns), ..Kept::default() };
            take_all(&mut there);
            way.columns = there.columns;
            there.is_there
        });
        let mut then = kept.clone();
        take_all(&mut then);
        if when.is_sure && decided.is_empty() {
            *kept = then;
        } else {
            match (kept.is_there, then.is_there) {
                (true, true) => kept.columns.retain(|column| then.columns.contains(column)),
                (false, true) => {
                    kept.is_lost = true;
                    ways.extend(when.is_sure.then_some(Way { when: decided, columns: then.columns }));
                }
                (_, false) => *kept = then,
            }
        }
        // `if (g.req.body.shop) { find = { shopId, userId: me }; } else { find = { userId: me }; }`
        if !kept.is_there
            && let Some(columns) = columns_on_every_way(&mut ways)
        {
            (kept.is_there, kept.columns) = (true, columns);
        }
        kept.ways = if kept.is_there { Vec::new() } else { ways };
    }

    /// The conditions of the caller something only runs behind, with their answers. Not the ones `at` stands behind as well.
    fn decided_by_the_caller(&self, when: &When<'_>) -> Vec<(usize, bool)> {
        let holds = |runs: &[Range<usize>], at: usize| runs.iter().any(|one| one.contains(&at));
        let mut found = Vec::new();
        for decision in self.decisions() {
            for (is, runs) in [(true, &decision.when_true), (false, &decision.when_false)] {
                let is_behind_it = when.runs.iter().any(|from| holds(runs, *from)) && !holds(runs, when.at);
                let one = (decision.condition.start, is);
                if is_behind_it && !found.contains(&one) && self.is_up_to_the_caller(&decision.condition, is) {
                    found.push(one);
                }
            }
        }
        found
    }

    fn given_by(&self, step: &Step, names: usize) -> Given {
        let has_the_person = self.gives_the_person(step);
        let is_lost = has_the_person
            && match step {
                Step::Is(value) | Step::MayBe(value) | Step::Column(_, value) => self.loses_the_person(value, names),
                Step::Gets(value, keys) if keys.is_empty() => self.loses_the_person(value, names),
                Step::Gets(value, keys) | Step::Under(value, keys) => self.loses_the_person_under(value, keys, names),
                Step::IsGone => false,
            };
        let is_maybe = has_the_person
            && !is_lost
            && match step {
                // (Every token has the id of the person.)
                Step::Gets(value, keys) if keys.last().is_some_and(|key| !self.is_the_key_of_a_table(key)) => {
                    let under = self.under_a_value(value, keys);
                    under.held.iter().all(|held| held.path.is_some())
                }
                _ => false,
            };
        Given { has_the_person, is_lost, is_maybe }
    }

    /// Whether what the caller sent stands under the keys which are asked for, once a step is done which does not give the person.
    fn is_sent_after(&self, step: &Step, was_sent: bool) -> bool {
        match step {
            Step::Is(value) => self.tainted(value),
            Step::MayBe(value) => was_sent || self.tainted(value),
            Step::Under(value, keys) => self.tainted(value) && self.is_theirs_to_say(value, keys),
            Step::Gets(value, keys) if !keys.is_empty() => {
                was_sent || (self.tainted(value) && self.is_theirs_to_say(value, keys))
            }
            Step::IsGone => false,
            Step::Gets(..) | Step::Column(..) => was_sent,
        }
    }

    fn gives_the_person(&self, step: &Step) -> bool {
        match step {
            Step::Is(value) | Step::MayBe(value) | Step::Column(_, value) => self.has_the_person(value),
            Step::Gets(value, keys) if keys.is_empty() => self.has_the_person(value),
            Step::Gets(value, keys) | Step::Under(value, keys) => self.has_the_person_under(value, keys),
            Step::IsGone => false,
        }
    }

    fn take_a_step(&self, kept: &mut Kept, step: &Step, given: Given, when: &When<'_>, names: usize) {
        let Given { has_the_person: gives_the_person, is_lost: is_lost_there, is_maybe } = given;
        // `{ ...g.req.body, ...g.req.auth.authAMDB }` : what was sent stays for a key the token does not have.
        if is_maybe && kept.is_sent {
            kept.is_lost = true;
            return;
        }
        kept.is_sent = !(gives_the_person && !is_lost_there) && self.is_sent_after(step, kept.is_sent);
        // `find[g.req.body.key] = me;`
        let is_named_by_them = matches!(step, Step::MayBe(_) | Step::Column(None, _));
        if gives_the_person && !is_lost_there && is_named_by_them {
            kept.is_lost = true;
            return;
        }
        kept.is_lost |= is_lost_there;
        if gives_the_person && !is_lost_there {
            kept.is_there = true;
            match step {
                Step::Is(value) => kept.columns = self.columns_in(value, names),
                Step::Gets(value, keys) if keys.is_empty() => kept.columns.extend(self.columns_in(value, names)),
                Step::Column(column, _) => kept.columns.extend(column.clone()),
                _ => {}
            }
            return;
        }
        // (A function which returns goes on behind its call.)
        if !kept.is_there || !when.runs.first().is_none_or(|from| self.comes_to(*from, when.at)) {
            return;
        }
        let before = kept.columns.len();
        match step {
            // `find = { open: true };`, `userId = body.userId;`, `find = { ...find, ...body.find };`
            Step::Is(value)
                if !is_lost_there && self.layers_of(&self.bare(value)).is_none() && !self.tainted(value) =>
            {
                return;
            }
            Step::Under(value, keys) if !is_lost_there && !self.is_theirs_to_say(value, keys) => return,
            Step::MayBe(value) if !self.tainted(value) => return,
            Step::Is(_) | Step::Under(..) | Step::MayBe(_) | Step::IsGone => kept.columns.clear(),
            // `find.userId = body.userId;`
            Step::Column(_, value) if !is_lost_there && !self.tainted(value) => return,
            Step::Column(None, _) => kept.columns.clear(),
            Step::Column(Some(column), _) if !kept.columns.contains(column) => return,
            Step::Column(Some(column), _) => kept.columns.retain(|known| known != column),
            // `Object.assign(find, body.find)`, `{ userId: me, ...body.find }` : the caller names the column.
            Step::Gets(value, keys) if !keys.is_empty() || kept.columns.is_empty() => {
                if !is_lost_there && !self.is_theirs_to_say(value, keys) {
                    return;
                }
                kept.columns.clear();
            }
            Step::Gets(value, _) => {
                kept.columns.retain(|column| !self.is_theirs_to_say(value, std::slice::from_ref(column)));
                if kept.columns.len() == before {
                    return;
                }
            }
        }
        kept.is_there = !kept.columns.is_empty();
        kept.is_lost |= !kept.is_there;
    }

    /// The columns a filter has the person in, the ones of what it is made of too : `new HashMap<>(Map.of("userId", me))`,
    /// `{ ...mine }`. None when the code does not show them.
    fn columns_in(&self, value: &Range<usize>, names: usize) -> Vec<String> {
        const ONE_NOBODY_NAMES: &str = "*";
        let mut found = self.columns_of_the_person(value, names);
        if names >= MOST_NAMES {
            return found;
        }
        let value = self.bare(value);
        if let Some(layers) = self.layers_of(&value) {
            let of_all = |layer: Layer| match layer {
                Layer::All(value) => self.columns_in(&value, names + 1),
                _ => Vec::new(),
            };
            let inside: Vec<String> = layers.into_iter().flat_map(of_all).collect();
            if !inside.is_empty() {
                found.retain(|column| column != ONE_NOBODY_NAMES);
                found.extend(inside);
            }
            return found;
        }
        let name = self.source.at(value.start).filter(|name| name.kind == Kind::Ident && value.len() == 1);
        let Some(name) = name.map(|name| norm(&name.text)) else { return found };
        let of_a_put = |put: &Put| match put.keys.as_slice() {
            [] if put.taken.is_empty() && put.value != value => self.columns_in(&put.value, names + 1),
            [column] if self.has_the_person(&put.value) => vec![column.clone()],
            _ => Vec::new(),
        };
        self.puts().of_a_name(&name).filter(|put| put.value.end <= value.start).flat_map(of_a_put).collect()
    }

    /// [`Self::loses_the_person`] for what stands under some keys of a value : of a name, of `{ userId: me, ...body.find }`, of
    /// `(body.isMine ? mine : body.find)`.
    fn loses_the_person_under(&self, value: &Range<usize>, keys: &[String], names: usize) -> bool {
        if names >= MOST_NAMES {
            return false;
        }
        let value = self.bare(value);
        let loses = |value: &Range<usize>| self.loses_the_person_under(value, keys, names + 1);
        let has = |value: &Range<usize>| self.has_the_person_under(value, keys);
        if let (Some((yes, no)), Some(test)) = (self.source.choice(&value), self.test_of_a_choice(&value)) {
            return match (has(&yes), has(&no)) {
                (true, true) => loses(&yes) || loses(&no),
                (false, false) => false,
                (has, _) => {
                    let (one, other) = if has { (&yes, &no) } else { (&no, &yes) };
                    self.is_up_to_the_caller(&test, has) || self.is_sent_without_a_right(other) || loses(one)
                }
            };
        }
        let parts = self.parts_between(&value, ["&&", "and"]);
        if let [tests @ .., last] = parts.as_slice()
            && !tests.is_empty()
        {
            return tests.iter().any(|test| self.is_up_to_the_caller(test, true)) || loses(last);
        }
        if let Some(values) = self.one_of_several(&value) {
            let Some(first) = values.iter().position(has) else { return false };
            return values[..first].iter().any(|one| self.is_theirs_to_say(one, keys)) || loses(&values[first]);
        }
        if self.layers_of(&value).is_some() {
            let mut kept = Kept::default();
            self.go_on_with(&mut kept, &self.steps_of_a_value(&value, keys), &When::there(&[value.start]), names + 1);
            return kept.is_lost && !kept.is_there;
        }
        if let Some((_, given)) = self.given_by_a_function(&value) {
            return self.is_lost_in_one_of(&given, value.start, &has, &loses);
        }
        let chain = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, &value));
        chain.filter(|chain| chain.tail == Tail::Path).and_then(|chain| self.name_and_keys(&chain)).is_some_and(
            |(name, more)| {
                let keys: Vec<String> = more.iter().chain(keys).cloned().collect();
                self.name_loses_the_person(&name, &keys, value.start, names + 1)
            },
        )
    }

    fn has_the_person_under(&self, value: &Range<usize>, keys: &[String]) -> bool {
        let under = self.under_a_value(value, keys);
        under.paths.iter().any(|path| Mark::of_a_path(path).is_theirs())
            || under.held.iter().any(|held| {
                self.mark_of_held(held).map_or_else(|| self.has_the_person(&held.value), |mark| mark.is_theirs())
            })
    }

    /// Whether the caller can say what stands under some keys of an object. Without keys : under one the code does not name.
    fn is_theirs_to_say(&self, value: &Range<usize>, keys: &[String]) -> bool {
        const NO_KEY_OF_THE_CODE: &str = " ";
        let any = [NO_KEY_OF_THE_CODE.to_owned()];
        let under = self.under_a_value(value, if keys.is_empty() { &any } else { keys });
        // (`if (isAdmin(g)) more.userId = body.userId;`)
        let mut held = under.held.iter().filter(|held| !self.runs_behind(held.value.start, &self.guarded));
        under.paths.iter().any(|path| Mark::of_a_path(path).holds_input())
            || held.any(|held| {
                self.mark_of_held(held).map_or_else(|| self.tainted(&held.value), |mark| mark.holds_input())
            })
            || ((under.is_open || under.is_cut) && self.tainted(value))
    }

    /// Whether something at `at` only runs when the caller wants it, and what runs at `then` comes in any case.
    fn is_in_a_branch_of_the_caller(&self, at: usize, then: usize) -> bool {
        let holds = |runs: &[Range<usize>], at: usize| runs.iter().any(|one| one.contains(&at));
        self.decisions().iter().any(|decision| {
            [(true, &decision.when_true), (false, &decision.when_false)].into_iter().any(|(is, runs)| {
                holds(runs, at) && !holds(runs, then) && self.is_up_to_the_caller(&decision.condition, is)
            })
        })
    }

    /// Whether the code goes from `at` on to `then` : not out of a branch which returns before.
    fn comes_to(&self, at: usize, then: usize) -> bool {
        !self
            .decisions()
            .iter()
            .flat_map(|decision| decision.when_true.iter().chain(&decision.when_false))
            .any(|branch| branch.contains(&at) && !branch.contains(&then) && self.leaves(branch))
    }

    /// Whether the caller decides what a test says, by nothing but what they send. Not when the other answer (than `is`) is one
    /// only persons with a right get.
    fn is_up_to_the_caller(&self, test: &Range<usize>, is: bool) -> bool {
        // (A name can hold the person on one way and what was sent on the other : `if (!userId) userId = me;`.)
        let of_the_person: Vec<String> =
            self.person.iter().filter(|name| !self.tainted.contains(name)).cloned().collect();
        let asks_the_person = self.source.chains_in(test).iter().any(|chain| {
            !self.tainted.contains(&norm(&self.source.tokens[chain.tokens.start].text))
                && self.is_about(&chain.tokens, &of_the_person, &self.scoped)
        });
        self.tainted(test)
            && !asks_the_person
            && !self.runs_behind(test.start, &self.guarded)
            && !self.lets_on(test, !is, &|part| self.says_a_right(part), 0)
    }

    /// Whether the code compared a value with the person before, and refused what is somebody else's.
    fn is_compared_with_the_person(&self, value: &Range<usize>) -> bool {
        self.own.iter().any(|row| {
            row.is_of_the_person
                && self.source.names_any(value, &row.compared)
                && self.runs_behind(value.start, &row.behind)
        })
    }

    /// The test of `test ? a : b`, when that is all of a value.
    fn test_of_a_choice(&self, value: &Range<usize>) -> Option<Range<usize>> {
        let depth = self.source.at(value.start)?.depth;
        let sign = value.clone().find(|at| self.source.is_punct(*at, "?") && self.source.tokens[*at].depth == depth)?;
        Some(value.start..sign)
    }

    /// What a call makes a text or an id of : `body.userId` of `String(body.userId)`, `new ObjectId(body.userId)`.
    pub(super) fn what_is_made_the_same(&self, value: &Range<usize>) -> Option<Range<usize>> {
        let start = if self.source.tokens[value.start].is_name("new") { value.start + 1 } else { value.start };
        let chain =
            self.source.chain_at(start).filter(|chain| self.source.significant(chain.tokens.end) >= value.end)?;
        match &chain.tail {
            Tail::Call { method, args, .. } if chain.path.len() < 2 && MAKES_THE_SAME.contains(&method.as_str()) => {
                args.first().filter(|_| args.len() == 1).cloned()
            }
            _ => None,
        }
    }
}

/// The columns the person stands in when the code goes by one of some ways in any case. Two which only differ in the answer of one
/// condition are one way without it.
fn columns_on_every_way(ways: &mut Vec<Way>) -> Option<Vec<String>> {
    let without_the_other_answer = |one: &Way, other: &Way| {
        let mut different = one.when.iter().filter(|condition| !other.when.contains(condition));
        let (condition, is) = different.next().filter(|_| one.when.len() == other.when.len())?;
        let is_the_only_one = different.next().is_none() && other.when.contains(&(*condition, !is));
        let rest = one.when.iter().filter(|(known, _)| known != condition).copied().collect::<Vec<_>>();
        is_the_only_one.then_some(rest)
    };
    loop {
        if let Some(always) = ways.iter().position(|way| way.when.is_empty()) {
            return Some(ways.swap_remove(always).columns);
        }
        let pairs = (0..ways.len()).flat_map(|one| (one + 1..ways.len()).map(move |other| (one, other)));
        let (one, other, when) = pairs
            .into_iter()
            .find_map(|(one, other)| Some((one, other, without_the_other_answer(&ways[one], &ways[other])?)))?;
        let (other, one) = (ways.remove(other), ways.remove(one));
        let columns = one.columns.into_iter().filter(|column| other.columns.contains(column)).collect();
        ways.push(Way { when, columns });
    }
}
