//! What an object of the code holds under each of its keys. `about = { userId: me, shopId: g.req.body.shopId }` is the person's and
//! the caller's in one : `about.userId` is whom the token names, `about.shopId` is what was sent, and a filter with that reads the
//! rows of any shop. A name which holds an object is asked by the key which is read, then : what the object was made with, what that
//! key was given later (`about.shopId = …`, `about[name] = …`, `Object.assign(about, …)`), what the caller of a method handed over.
//!
//! Every value a key may have counts, whichever way the code takes. Where the code does not show what stands under a key (what a
//! call gives, an object somebody else may have changed), the object counts as a whole.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use super::super::library::Runs;
use super::super::reader::is_link;
use super::super::uses::is_a_look;
use super::guards::MOST_NAMES;
use super::names::{Asked, OtherName};
use super::*;

/// How many names and objects a key is followed through.
const MOST_STEPS: usize = 8;
/// How many questions are asked because of another one : what `a` holds because of what `b` holds, and so on.
const MOST_QUESTIONS: usize = 60;
/// A key the code works out, or the place of a row in a list : `about[name]`, `rows[0]`.
const ANY: &str = "*";
/// Where something stands in the order of the code which only runs behind the place that is asked about.
const LATER: usize = usize::MAX;
/// How [`Puts`] names a field of the instance : `this.about`.
const OF_THE_INSTANCE: &str = "this.";
/// The functions which put the keys of the others into the first object they are given : `Object.assign(about, more)`.
const FILLS_THE_FIRST: [&str; 6] = ["assign", "defaults", "defaultsdeep", "extend", "merge", "mergewith"];
/// The methods which put a value under a key the code works out : `about.set(field, value)`.
const PUTS_ONE: [&str; 1] = ["set"];
/// The functions which make one object of several, where the last one which has a key says what stands there.
const MAKES_ONE: [&str; 3] = ["assign", "extend", "merge"];
/// What a text says about itself.
const HOW_LONG: [&str; 2] = ["length", "size"];
/// What such a function is called on : `Object.assign`, `_.merge`, `R.merge`.
const OF_OBJECTS: [&str; 4] = ["_", "lodash", "object", "r"];
/// The methods which give some of the rows of a list, or all of them in another order.
const LEAVES_THEM: [&str; 11] =
    ["at", "concat", "filter", "find", "reverse", "slice", "sort", "sorted", "toreversed", "tosorted", "where"];

/// Something a name of the code is given, as a whole or under one of its keys.
#[derive(Debug, Clone)]
pub(super) struct Put {
    pub value: Range<usize>,
    /// The keys which are taken out of the value : `shopId` of `const { shopId: id } = about;`.
    pub taken: Vec<String>,
    /// The keys of the object it goes under. None when it is all the name holds.
    pub keys: Vec<String>,
    /// Whether it goes in key by key : `Object.assign(about, more)`.
    pub is_filled: bool,
    /// Whether it is a row more of a list : `rows.push(row)`.
    pub is_one_more: bool,
    /// The tokens of the key, when the code works it out : `name` of `about[name] = …`.
    pub by: Option<Range<usize>>,
    /// Whether the name gets something else when nothing stands there : `const { limit = 50 } = options;`.
    pub has_default: bool,
}

/// What the names of the code are given.
#[derive(Debug, Default)]
pub(super) struct Puts {
    /// In the order of the code, each with its name.
    all: Vec<(String, Put)>,
    /// Where each name stands in it.
    by_name: HashMap<String, Vec<usize>>,
    /// What the parameters of the functions of the code get, wherever these are called : `read(about)`.
    arguments: BTreeMap<String, Vec<Range<usize>>>,
}

/// Something which may stand under a key of an object.
#[derive(Debug, Clone)]
pub(super) struct Held {
    pub value: Range<usize>,
    /// The keys of the value it stands under : of what a call gives, of a row.
    pub keys: Vec<String>,
    /// The path of the request it is, with these keys : `g.req.body.shopId` for `shopId` of `const input = g.req.body;`.
    pub path: Option<Vec<String>>,
    /// The name of the code which was given that value, with the keys of the name : `order` and `_id` of `{ orderId: order._id }`.
    pub of: Option<(String, Vec<String>)>,
    /// How the code says it : `order._id`.
    pub said: Option<Range<usize>>,
}

/// Where a value comes from which is looked into.
#[derive(Debug, Default)]
struct From {
    /// The name which is given it, with the keys which are asked of the name.
    of: Option<(String, Vec<String>)>,
    /// How the code speaks of what is looked for.
    said: Option<Range<usize>>,
}

/// A call which gets an object and may do something with it.
#[derive(Debug)]
pub(super) struct Got {
    /// Where the call ends.
    before: usize,
    /// The method of a utility class which gets it, with the parameter. None for a function nobody shows.
    by: Option<(usize, usize, usize)>,
    /// Whether it gets the object itself, and not another one with it in it.
    is_it: bool,
}

/// All which may stand under a key of an object, as far as the code shows it.
#[derive(Debug, Clone, Default)]
pub(super) struct Under {
    /// The values of the code.
    pub held: Vec<Held>,
    /// The paths something stands for which was handed over.
    pub paths: Vec<Vec<String>>,
    /// Whether it may be that nothing stands there : an object of the code has no such key.
    pub has_nothing: bool,
    /// Whether nothing is known of what may stand there : the name is a parameter, and gets other keys here.
    pub is_untold: bool,
    /// Whether more may stand there than the code shows : what the whole object holds.
    pub is_open: bool,
    /// Whether nobody looked further, one object into the next.
    pub is_cut: bool,
    /// Whether the look came by a name again, whose values are here already.
    is_again: bool,
}

/// Where the code holds something.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) enum Holder {
    /// Under a name, whichever key of it.
    Name(String),
    /// Where the chain leads which starts there : `about.url`.
    At(usize),
    /// The same for a chain in a string, which has no place of its own : the name and the keys.
    Under(String, Vec<String>),
    /// Under some keys of the value which starts there : `url` of `const { url } = about;`.
    KeysOf(usize, Vec<String>),
}

/// What was found out about places of the code : it is asked for again and again.
#[derive(Debug, Default)]
pub(super) struct KnownLooks {
    /// The function around a place, by its name and its body.
    pub(super) around: HashMap<usize, Option<(String, Range<usize>)>>,
    /// What counts of what a name was given, by where that stands in [`Puts`].
    counting: HashMap<(String, usize), Rc<Vec<Counts>>>,
    /// What stands under some keys of a name.
    under: HashMap<(String, Vec<String>, usize), Option<Rc<Under>>>,
    /// The values each function of the code gives. None when the code does not show them.
    pub(super) given: HashMap<String, Option<Rc<Vec<Range<usize>>>>>,
    /// Where each function of the code is called or handed on first and last, by where its body starts.
    pub(super) used: HashMap<usize, Option<(usize, usize)>>,
    /// The calls which lead to a function of the code before a place, by where its body starts.
    pub(super) called: HashMap<CalledBefore, Option<Vec<usize>>>,
}

/// Which calls of a function are asked for.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct CalledBefore {
    /// Where its body starts.
    pub body: usize,
    pub at: usize,
    pub in_any_case: bool,
    pub for_the_first_time: bool,
    /// The name it is called with.
    pub with: Option<String>,
}

/// Something a name was given which counts at a place of the code.
#[derive(Debug)]
pub(super) struct Counts {
    /// When it runs : [`Scanning::when_it_runs`].
    pub runs: Vec<usize>,
    /// Where it stands in [`Puts`].
    one: usize,
    /// Whether the name was given something else since : it says nothing any more.
    is_over: bool,
    /// Whether it went into this object in any case, and not into one of several another name stands for.
    pub is_sure: bool,
    /// Whether nothing decides if it runs.
    pub in_any_case: bool,
}

impl Counts {
    /// Whether it only runs behind the place, where the code may come back.
    pub(super) fn is_later(&self) -> bool {
        self.runs.first() == Some(&LATER)
    }

    /// Whether it still says something there.
    pub(super) fn counts(&self) -> bool {
        !self.is_over
    }
}

/// The questions about objects which are being asked, each because of the one before.
#[derive(Debug, Default)]
pub(super) struct OpenQuestions {
    /// What was asked since the first one : by whom, and for what.
    asked: HashSet<(Holder, usize, usize)>,
    /// How many are open.
    deep: usize,
}

/// How far a look went from one object into the next, and the names it came by : one says the same once more.
#[derive(Clone, Copy)]
struct Way<'w> {
    steps: usize,
    seen: &'w RefCell<HashSet<(String, Vec<String>, usize)>>,
}

impl Way<'_> {
    fn on(self) -> Self {
        Self { steps: self.steps + 1, ..self }
    }
}

/// What is looked for in a value, and the names which are known to hold it.
pub(super) struct Wanted<'w> {
    /// The names of what it is, and of the objects which have it in them.
    pub names: &'w [String],
    /// The ones of them which are it whichever key is read : a row of the person.
    pub wholes: &'w [String],
    /// Whether something handed over, or given by a method, is it.
    pub of: fn(&Mark) -> bool,
    /// Whether a value of the code has it.
    pub holds: &'w dyn Fn(&Range<usize>) -> bool,
    /// The answer when nobody can say : what is told, then. Something may be the caller's, and nothing is the person for that.
    pub when_unsure: bool,
}

/// One layer of an object : what a later one says of a key comes before what an earlier one does.
pub(super) enum Layer {
    /// A key with its value.
    Of(String, Range<usize>),
    /// A value under a key the code works out, or a row of a list.
    OfAnyKey(Range<usize>),
    /// All the keys of another object.
    All(Range<usize>),
    /// Something else : a method.
    Unread,
}

impl Put {
    /// All a name holds.
    fn of(value: Range<usize>) -> Self {
        Self {
            value,
            taken: Vec::new(),
            keys: Vec::new(),
            is_filled: false,
            is_one_more: false,
            by: None,
            has_default: false,
        }
    }

    /// Whether it is all the name holds then, and not something of its object.
    pub(super) fn is_all(&self) -> bool {
        self.keys.is_empty() && !self.is_filled
    }
}

impl Puts {
    fn of(all: Vec<(String, Put)>) -> Self {
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, (name, _)) in all.iter().enumerate() {
            by_name.entry(name.clone()).or_default().push(at);
        }
        Self { all, by_name, arguments: BTreeMap::new() }
    }

    /// Each name with what it is given, in the order of the code.
    pub(super) fn in_order(&self) -> &[(String, Put)] {
        &self.all
    }

    /// What one name is given.
    pub(super) fn of_a_name<'p>(&'p self, name: &str) -> impl Iterator<Item = &'p Put> + Clone + 'p {
        self.by_name.get(name).map(Vec::as_slice).unwrap_or_default().iter().map(|at| &self.all[*at].1)
    }

    /// The parameters of the functions of the code, each with what it gets where these are called.
    pub(super) fn parameters(&self) -> impl Iterator<Item = (&String, &Vec<Range<usize>>)> {
        self.arguments.iter()
    }

    /// What a parameter of a function of the code gets where that is called.
    pub(super) fn arguments_of(&self, name: &str) -> &[Range<usize>] {
        self.arguments.get(name).map(Vec::as_slice).unwrap_or_default()
    }

    pub(super) fn has(&self, name: &str) -> bool {
        self.by_name.contains_key(name) || self.arguments.contains_key(name)
    }
}

impl Under {
    /// Whether nothing at all was found.
    fn is_empty(&self) -> bool {
        self.held.is_empty() && self.paths.is_empty() && !(self.is_open || self.is_cut || self.is_again)
    }

    /// Whether the code shows everything which may stand there.
    pub(super) fn is_shown(&self) -> bool {
        !(self.is_open || self.is_untold || self.is_cut)
            && self.paths.is_empty()
            && self.held.iter().all(|held| held.keys.is_empty() || held.path.is_some())
    }

    fn add(&mut self, other: Self) {
        self.held.extend(other.held);
        self.paths.extend(other.paths);
        self.has_nothing |= other.has_nothing;
        self.is_untold |= other.is_untold;
        self.is_open |= other.is_open;
        self.is_cut |= other.is_cut;
        self.is_again |= other.is_again;
    }
}

impl Scanning<'_> {
    // -------------------------------------------------------------------------------------------- what names are given

    /// What the names of the code are given.
    pub(super) fn puts(&self) -> &Puts {
        self.puts.get_or_init(|| {
            let mut all: Vec<(String, Put)> = self.assignments.iter().flat_map(|one| self.puts_of(one)).collect();
            all.extend(self.calls.iter().flat_map(|call| self.puts_of_a_fill(call)));
            self.leave_out_the_keys_of_texts(&mut all);
            // (The code may end behind the sign.)
            all.retain(|(_, put)| !put.value.is_empty());
            all.sort_by_key(|(_, put)| put.value.start);
            let mut puts = Puts::of(all);
            for call in self.calls.iter().filter(|call| call.path.is_empty()) {
                let parameters = self.source.functions.get(&call.method).map(Vec::as_slice).unwrap_or_default();
                for (parameter, argument) in parameters.iter().zip(&call.args) {
                    if *parameter != self.root() {
                        puts.arguments.entry(parameter.clone()).or_default().push(argument.clone());
                    }
                }
            }
            if puts.all.iter().all(|(_, put)| put.by.is_none()) {
                return puts;
            }
            let named = puts.all.iter().flat_map(|(name, put)| {
                let meant =
                    put.keys.split_last().and_then(|(_, under)| Some((under, self.keys_worked_out(&puts, put)?)));
                let each = match meant {
                    Some((under, keys)) => {
                        let of_a_key = |key: String| under.iter().cloned().chain(std::iter::once(key)).collect();
                        keys.into_iter().map(|key| Put { keys: of_a_key(key), by: None, ..put.clone() }).collect()
                    }
                    None => vec![put.clone()],
                };
                each.into_iter().map(|put| (name.clone(), put))
            });
            Puts { arguments: puts.arguments.clone(), ..Puts::of(named.collect()) }
        })
    }

    /// Leaves out what a text is given under a key : `me.note = …` goes nowhere when `me` is one.
    fn leave_out_the_keys_of_texts(&self, all: &mut Vec<(String, Put)>) {
        let is_all = |put: &Put| put.keys.is_empty() && !put.is_filled;
        // (A parameter was something else before it was given one.)
        let is_handed = |name: &String| {
            self.source.functions.values().any(|parameters| parameters.contains(name))
                || self.part.parameters.iter().flatten().any(|parameter| parameter == name)
        };
        let mut texts: HashSet<String> = HashSet::new();
        // (Twice : `const id = me;` is one when `me` is.)
        for _ in 0..2 {
            let is_a_text = |value: &Range<usize>| {
                self.is_a_plain_value(value) || self.name_alone(value).is_some_and(|name| texts.contains(&name))
            };
            let mut found: BTreeMap<&String, bool> = BTreeMap::new();
            for (name, put) in all.iter().filter(|(_, put)| is_all(put)) {
                let is_one = put.taken.is_empty() && is_a_text(&self.bare(&put.value));
                found.entry(name).and_modify(|all_are| *all_are &= is_one).or_insert(is_one);
            }
            let found = found.into_iter().filter(|(name, all_are)| *all_are && !is_handed(name));
            texts = found.map(|(name, _)| name.clone()).collect();
        }
        all.retain(|(name, put)| is_all(put) || !texts.contains(name));
    }

    /// The keys something may be put under when the code works the key out, and shows every one of them : `field` of
    /// `for (const field of ['name', 'note']) row[field] = body[field];`.
    fn keys_worked_out(&self, puts: &Puts, put: &Put) -> Option<Vec<String>> {
        let by = put.by.as_ref().map(|by| self.source.trimmed(by.clone())).filter(|by| by.len() == 1)?;
        let name = self.source.at(by.start).filter(|name| name.kind == Kind::Ident).map(|name| norm(&name.text))?;
        let text = |value: &Range<usize>| self.source.literal(value).map(norm);
        let mut keys = Vec::new();
        for put in puts.of_a_name(&name) {
            match put.taken.as_slice() {
                _ if !put.keys.is_empty() || put.is_filled => return None,
                [] => keys.push(text(&put.value)?),
                [any] if any == ANY => keys.extend(self.texts_of_a_list(puts, &put.value, 0)?),
                _ => return None,
            }
        }
        if let arguments @ [_, ..] = puts.arguments_of(&name) {
            // (A function which is handed on is called with who knows what : `fields.forEach(put)`.)
            let is_of_it = |parameters: &Vec<String>| parameters.contains(&name);
            let mut functions = self.source.functions.iter().filter(|(_, parameters)| is_of_it(parameters));
            if functions.any(|(function, _)| self.is_handed_on(function)) {
                return None;
            }
            for argument in arguments {
                keys.push(text(argument)?);
            }
        }
        (!keys.is_empty()).then_some(keys)
    }

    /// Whether the code names a function of its own without calling it.
    fn is_handed_on(&self, function: &str) -> bool {
        let is_named = |at: &usize| {
            let token = &self.source.tokens[*at];
            token.kind == Kind::Ident && norm(&token.text) == function
        };
        let is_called = |at: usize| self.source.open_of_call(at + 1).is_some();
        // (`const put = (…) => …`, `const put: TPut = …`)
        let is_given = |at: usize| [":", "=", ":="].iter().any(|sign| self.source.is_punct(at + 1, sign));
        self.part.within.clone().filter(is_named).any(|at| !is_called(at) && !is_given(at))
    }

    /// The texts of a list which holds nothing else : `['name', 'note']`, or a name of one.
    fn texts_of_a_list(&self, puts: &Puts, value: &Range<usize>, names: usize) -> Option<Vec<String>> {
        let value = self.bare(value);
        let tokens = &self.source.tokens;
        let first = tokens.get(value.start).filter(|_| !value.is_empty())?;
        if value.len() == 1 && first.kind == Kind::Ident {
            let mut given = puts.of_a_name(&norm(&first.text));
            let only = given.next().filter(|put| put.keys.is_empty() && put.taken.is_empty() && !put.is_filled)?;
            // (`a = b; b = a;` is no list.)
            let is_one = given.next().is_none() && names < MOST_NAMES;
            return if is_one { self.texts_of_a_list(puts, &only.value, names + 1) } else { None };
        }
        let end = self.source.closing(value.start) + 1;
        if !first.is("[") || !(end >= value.end || tokens[end].is_name("as")) {
            return None;
        }
        let texts = self.source.arguments(value.start).into_iter().map(|text| self.source.literal(&text).map(norm));
        texts.collect::<Option<Vec<String>>>().filter(|texts| !texts.is_empty())
    }

    /// The names an assignment gives something, each with what it gets.
    fn puts_of(&self, assignment: &Assignment) -> Vec<(String, Put)> {
        let given = |taken: Vec<String>, keys: Vec<String>| Put {
            taken,
            keys,
            is_one_more: assignment.is_put_into,
            by: assignment.chain.as_ref().and_then(|chain| self.key_worked_out(chain)),
            ..Put::of(assignment.value.clone())
        };
        let one = |name: &String, put: Put| vec![(name.clone(), put)];
        if assignment.value.is_empty() {
            return Vec::new();
        }
        if let Some(name) = &assignment.name {
            // `rows.push(row)` : a row more. `sql += …` : more of the same.
            if assignment.is_put_into {
                let keys = if assignment.operator.is_none() { vec![ANY.to_owned()] } else { Vec::new() };
                return one(name, given(Vec::new(), keys));
            }
            // `for (const { id } of rows)`, `rows.map((row) => …)`, `const [{ id }] = rows;`
            let of_each = assignment.is_of_each.then(|| ANY.to_owned());
            return one(name, given(of_each.into_iter().chain(assignment.key.clone()).collect(), Vec::new()));
        }
        // `const { shopId: id, ...rest } = about;`, `const [first] = rows;`
        let is_ended_by = |sign: &str| {
            let close = assignment.operator.and_then(|at| self.source.end_of_a_pattern(at));
            close.is_some_and(|close| self.source.is_punct(close, sign))
        };
        let named = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
        let is_an_object = is_ended_by("}");
        let mut found: Vec<(String, Put)> = Vec::with_capacity(named.len());
        for (key, name) in &named {
            let key = if is_an_object { norm(key) } else { ANY.to_owned() };
            let of_it = |at: &usize| self.source.tokens[*at].text == *name && self.source.is_punct(at + 1, "=");
            let has_default = assignment.target.clone().any(|at| of_it(&at));
            found.push((norm(name), Put { has_default, ..given(vec![key], Vec::new()) }));
        }
        if is_an_object || !named.is_empty() {
            for rest in self.names_of_row(assignment) {
                if !found.iter().any(|(name, _)| *name == rest) {
                    found.push((rest, given(Vec::new(), Vec::new())));
                }
            }
            return found;
        }
        // `about = …`, `about.shopId = …`
        let of_a_chain = assignment.chain.as_ref().and_then(|chain| self.name_and_keys(chain));
        of_a_chain.map(|(name, keys)| one(&name, given(Vec::new(), keys))).unwrap_or_default()
    }

    /// What a call puts into an object, key by key : `Object.assign(about, more)`, and `about.set(field, value)`.
    fn puts_of_a_fill(&self, call: &Call) -> Vec<(String, Put)> {
        let method = call.method.as_str();
        let fills_the_first = FILLS_THE_FIRST.contains(&method) && call.args.len() > 1;
        let puts_one = PUTS_ONE.contains(&method) && call.args.len() == 2 && !call.path.is_empty();
        if !(fills_the_first || puts_one) || self.runs_code_of_the_account(call) {
            return Vec::new();
        }
        let of_a_chain = |start: usize| self.source.chain_at(start).and_then(|chain| self.name_and_keys(&chain));
        let is_an_object = |(name, _): &(String, Vec<String>)| *name != self.root() && self.is_made_here(name);
        // `about.set(field, value)`
        if puts_one {
            let into = of_a_chain(call.tokens.start).filter(is_an_object).map(|(name, mut keys)| {
                keys.push(ANY.to_owned());
                (name, Put { keys, by: Some(call.args[0].clone()), ..Put::of(call.args[1].clone()) })
            });
            return into.into_iter().collect();
        }
        let Some((name, keys)) = of_a_chain(self.bare(&call.args[0]).start) else { return Vec::new() };
        let more = call.args[1..].iter();
        more.map(|value| (name.clone(), Put { keys: keys.clone(), is_filled: true, ..Put::of(value.clone()) }))
            .collect()
    }

    /// Whether a call runs a function of the code itself or a method of a utility class.
    fn runs_code_of_the_account(&self, call: &Call) -> bool {
        (call.path.is_empty() && self.source.functions.contains_key(&call.method))
            || self
                .part
                .follow
                .is_some_and(|follow| follow.library().runs(call, self.part.names, self.part.place).is_some())
    }

    /// Whether every value a name is given as a whole is an object the code makes there : `about = {}`, `new Map()`.
    pub(super) fn is_made_here(&self, name: &str) -> bool {
        let mut given = self
            .assignments
            .iter()
            .filter(|assignment| !assignment.is_put_into && self.gives_all_to(assignment, name))
            .filter(|assignment| !assignment.value.is_empty())
            .peekable();
        given.peek().is_some()
            && given.all(|assignment| {
                let value = self.bare(&assignment.value);
                let first = self.source.at(value.start).filter(|first| first.kind == Kind::Ident);
                self.source.entries(&value).is_some()
                    || first.is_some_and(|first| first.is_name("new") || first.is_name("Object"))
            })
    }

    /// The tokens of the last key of a chain, when the code works it out : `name` of `about[name]`.
    fn key_worked_out(&self, chain: &Chain) -> Option<Range<usize>> {
        let close = chain.tokens.end.checked_sub(1).filter(|_| chain.written.last().is_some_and(|last| last == ANY))?;
        let depth = self.source.tokens.get(close).filter(|token| token.is("]"))?.depth;
        let open = (chain.tokens.start..close)
            .rev()
            .find(|at| self.source.tokens[*at].depth == depth && self.source.is_punct(*at, "["))?;
        Some(open + 1..close)
    }

    /// Whether an assignment gives its value to one name as a whole : not `const { shopId } = about;`.
    pub(super) fn gives_all_to(&self, assignment: &Assignment, name: &str) -> bool {
        matches!(self.source.names_given(assignment).as_slice(), [only] if only == name) && !self.takes_keys(assignment)
    }

    /// Whether an assignment takes some keys out of its value : `const { shopId } = about;`, `rows.map(({ id }) => …)`.
    pub(super) fn takes_keys(&self, assignment: &Assignment) -> bool {
        assignment.key.is_some()
            || (assignment.name.is_none()
                && assignment.operator.is_some_and(|at| {
                    self.source.end_of_a_pattern(at).is_some_and(|close| self.source.is_punct(close, "}"))
                }))
    }

    /// The name a chain starts with, and the keys it takes of it : `about` and `shopId` of `about.shopId`. A field of the instance is
    /// a name of its own.
    pub(super) fn name_and_keys(&self, chain: &Chain) -> Option<(String, Vec<String>)> {
        let first = norm(chain.written.first()?);
        let is_a_field = chain.written.len() > 1 && self.source.is_itself(&first);
        let (name, from) =
            if is_a_field { (format!("{OF_THE_INSTANCE}{}", norm(&chain.written[1])), 2) } else { (first, 1) };
        Some((name, chain.written[from..].iter().map(|key| norm(key)).collect()))
    }

    // -------------------------------------------------------------------------------------------- what stands under a key

    /// What may stand where a chain leads : under `shopId` of `about.shopId`. None for a name alone, and for one nothing is known of.
    pub(super) fn under(&self, chain: &Chain) -> Option<Rc<Under>> {
        let at = chain.tokens.start;
        if let Some(known) = self.known_under.borrow().get(&at) {
            return known.clone();
        }
        let (name, mut keys) = self.name_and_keys(chain)?;
        // (`about.name.toLowerCase()` is made of what stands under `name`.)
        if let Some((before, _)) = chain.bare_calls.first() {
            keys.truncate(keys.len().saturating_sub(chain.path.len().saturating_sub(*before)));
        }
        let found = if keys.is_empty() { None } else { self.under_a_name(&name, &keys, at) };
        self.known_under.borrow_mut().insert(at, found.clone());
        found
    }

    /// What may stand under some keys of what a name holds at `at`. None for a name nothing is known of.
    pub(super) fn under_a_name(&self, name: &str, keys: &[String], at: usize) -> Option<Rc<Under>> {
        let asked = (name.to_owned(), keys.to_vec(), at);
        if let Some(known) = self.known_looks.borrow().under.get(&asked) {
            return known.clone();
        }
        let mut found = Under::default();
        let seen = RefCell::default();
        let way = Way { steps: 0, seen: &seen };
        let found = self.look_under_a_name(name, keys, at, None, way, &mut found).then(|| Rc::new(found));
        self.known_looks.borrow_mut().under.insert(asked, found.clone());
        found
    }

    /// What a name was given, and what its object was given by the other names it has, before `at`. In the order in which it runs.
    pub(super) fn which_count(&self, name: &str, at: usize) -> Rc<Vec<Counts>> {
        let asked = (name.to_owned(), at);
        let known = self.known_looks.borrow().counting.get(&asked).cloned();
        known.unwrap_or_else(|| {
            let counting = Rc::new(self.work_out_which_count(name, at));
            self.known_looks.borrow_mut().counting.insert(asked, Rc::clone(&counting));
            counting
        })
    }

    fn work_out_which_count(&self, name: &str, at: usize) -> Vec<Counts> {
        let puts = self.puts();
        let of_a_name = |name: &str| puts.by_name.get(name).map(Vec::as_slice).unwrap_or_default().iter().copied();
        // (A text gets no keys, by whatever name.)
        let mut given = puts.of_a_name(name).filter(|put| put.is_all()).peekable();
        let is_a_text = given.peek().is_some()
            && given.all(|put| put.taken.is_empty() && self.is_a_plain_value(&self.bare(&put.value)));
        let others = if is_a_text { Rc::default() } else { self.other_names_of(name) };
        // (What it held before it was given something else says nothing any more.)
        let is_a_new_one = |put: &&Put| put.is_all() && !(put.is_one_more || put.has_default);
        let given_anew = || puts.of_a_name(name).filter(is_a_new_one);
        let surely = Asked { in_any_case: true, for_the_first_time: true, with: None };
        let from = given_anew().filter_map(|put| self.when_it_runs(&put.value, at, surely)).max();
        let from = from.unwrap_or_default();
        // (An object which is kept in another one still gets something, until the name is given the next one.)
        let until = self.is_read_until(at);
        let next = given_anew().filter(|put| until > at && put.value.start > at);
        let next = next.filter_map(|put| self.when_it_runs(&put.value, until, Asked::default())).min();
        let counts = |one: usize, by: Option<&OtherName>| {
            let put = &puts.all[one].1;
            let with = by.and_then(|by| by.called_with.as_deref());
            let at = if put.is_all() { at } else { until };
            // (What only runs later comes last : the code may come back.)
            let runs = self.when_it_runs(&put.value, at, Asked { with, ..Asked::default() });
            let runs = runs.unwrap_or_else(|| vec![LATER, put.value.start]);
            let is_of_it = put.is_all() || next.as_ref().is_none_or(|next| runs < *next);
            (is_of_it && self.comes_before(put, at)).then(|| Counts {
                in_any_case: self.when_it_runs(&put.value, at, Asked { with, ..surely }).is_some(),
                // (A function may be read before it as well as behind it, and one which is handed on runs who knows when.)
                is_sure: by.is_none_or(|by| by.is_sure)
                    && runs.first() != Some(&at)
                    && self.when_it_runs(&put.value, at, Asked { with, in_any_case: false, ..surely }).is_some(),
                is_over: runs < from,
                runs,
                one,
            })
        };
        let mut counting: Vec<Counts> = of_a_name(name).filter_map(|one| counts(one, None)).collect();
        for other in others.iter() {
            let into_it = of_a_name(&other.name).filter(|one| !puts.all[*one].1.is_all());
            counting.extend(into_it.filter_map(|one| counts(one, Some(other))));
        }
        counting.sort_by(|one, other| (&one.runs, one.one).cmp(&(&other.runs, other.one)));
        counting
    }

    /// The ones of them which still say something at `at`.
    pub(super) fn puts_which_count(&self, name: &str, at: usize) -> Vec<&Put> {
        self.which_count(name, at).iter().filter(|counts| !counts.is_over).map(|counts| self.put_of(counts)).collect()
    }

    pub(super) fn put_of(&self, counts: &Counts) -> &Put {
        &self.puts().all[counts.one].1
    }

    /// What may stand under some keys of a value.
    pub(super) fn under_a_value(&self, value: &Range<usize>, keys: &[String]) -> Under {
        let mut found = Under::default();
        let seen = RefCell::default();
        self.look_in(value, keys, &From::default(), Way { steps: 0, seen: &seen }, &mut found);
        found
    }

    /// `said` : how the code speaks of what is looked for, when it does.
    fn look_under_a_name(
        &self,
        name: &str,
        keys: &[String],
        at: usize,
        said: Option<&Range<usize>>,
        way: Way<'_>,
        found: &mut Under,
    ) -> bool {
        let puts = self.puts();
        let is_made_here = puts.of_a_name(name).any(|put| put.keys.is_empty() && !put.is_filled)
            || !puts.arguments_of(name).is_empty();
        let handed = if is_made_here { Vec::new() } else { self.handed_under(name) };
        if !puts.has(name) && handed.is_empty() {
            return false;
        }
        if way.steps > MOST_STEPS {
            found.is_cut = true;
            return true;
        }
        if !way.seen.borrow_mut().insert((name.to_owned(), keys.to_vec(), at)) {
            found.is_again = true;
            return true;
        }
        let mut here = Under::default();
        for put in self.puts_which_count(name, at) {
            for rest in rests(&put.keys, keys) {
                match rest {
                    Some(rest) if !(put.is_filled && rest.is_empty()) => {
                        let of_the_value: Vec<String> = put.taken.iter().chain(rest).cloned().collect();
                        let of = put.keys.is_empty().then(|| (name.to_owned(), rest.to_vec()));
                        let from = From { of, said: said.cloned() };
                        self.look_in(&put.value, &of_the_value, &from, way.on(), &mut here);
                    }
                    // `about.shop.id = …`, asked for `about.shop`
                    _ => here.held.push(Held {
                        value: put.value.clone(),
                        keys: Vec::new(),
                        path: None,
                        of: None,
                        said: Some(put.value.clone()),
                    }),
                }
            }
        }
        for argument in puts.arguments_of(name) {
            let from = From { of: Some((name.to_owned(), keys.to_vec())), said: said.cloned() };
            self.look_in(argument, keys, &from, way.on(), &mut here);
        }
        // (A key which was told by its name is that, and nothing of what the object was filled with.)
        let is_handed = !handed.is_empty();
        let is_its_own = |under: &[String]| under.first().is_some_and(|first| first != ANY);
        let (own, others): (Vec<_>, Vec<_>) = handed.into_iter().partition(|(under, _)| is_its_own(under));
        for of_them in [own, others] {
            if here.paths.is_empty() {
                for (under, path) in of_them {
                    for rest in rests(under, keys) {
                        here.paths.push(path.iter().chain(rest.unwrap_or_default()).cloned().collect());
                    }
                }
            }
        }
        if here.is_empty() && self.may_have_more(name, keys, at) {
            here.is_open = true;
        } else if here.is_empty() && !here.has_nothing {
            if is_made_here || self.is_said_to_be_plain(name, keys) {
                here.has_nothing = true;
            } else if is_handed {
                here.is_open = true;
            } else {
                here.is_untold = true;
            }
        }
        found.add(here);
        true
    }

    /// What is known of a name because the caller of the method said it : each with the keys it stands under and the path it is.
    fn handed_under(&self, name: &str) -> Vec<(&[String], &[String])> {
        let field = name.strip_prefix(OF_THE_INSTANCE);
        let from = |path: &[String]| match field {
            Some(field) => (path.len() > 2 && self.source.is_itself(&path[0]) && path[1] == field).then_some(2),
            None => (path.len() > 1 && path[0] == name).then_some(1),
        };
        let mut found: Vec<(&[String], &[String])> = self
            .source
            .given
            .iter()
            .filter_map(|(path, stands_for)| from(path).map(|from| (&path[from..], stands_for.as_slice())))
            .collect();
        // (A name which stands for a path, and gets a key of its own here : `shop.userId = me`.)
        found.extend(self.source.aliases.get(name).map(|path| (&[][..], path.as_slice())));
        found
    }

    /// The name a value is, and nothing else.
    pub(super) fn name_alone(&self, value: &Range<usize>) -> Option<String> {
        let value = self.bare(value);
        let first = self.source.at(value.start).filter(|first| value.len() == 1 && first.kind == Kind::Ident)?;
        Some(norm(&first.text)).filter(|name| *name != self.root())
    }

    /// Whether a value is what a name holds, and nothing else.
    fn is_the_name(&self, value: &Range<usize>, name: &str) -> bool {
        let value = self.bare(value);
        let plain = name.strip_prefix(OF_THE_INSTANCE).unwrap_or(name);
        value.len() == 1
            && self.source.tokens[value.start].kind == Kind::Ident
            && norm(&self.source.tokens[value.start].text) == plain
    }

    /// Whether a function the code does not show may have put something under a key of an object before `at`.
    pub(super) fn may_have_more(&self, name: &str, keys: &[String], at: usize) -> bool {
        self.who_gets(name).iter().any(|got| {
            got.before <= at
                && match got.by {
                    Some((class, method, argument)) => {
                        let of = self.part.follow.and_then(|follow| follow.use_of(class, method, argument));
                        of.is_some_and(|of| of.may_change(if got.is_it { keys } else { &[] }))
                    }
                    None => true,
                }
        })
    }

    /// The calls which get the object under a name, or one with it in it, and may do something with it.
    fn who_gets(&self, name: &str) -> Rc<Vec<Got>> {
        /// The methods which keep what they are given in a list.
        const KEEPS_IT: [&str; 6] = ["add", "append", "concat", "push", "set", "unshift"];
        if let Some(known) = self.known_to_get.borrow().get(name) {
            return Rc::clone(known);
        }
        let mut found = Vec::new();
        for call in &self.calls {
            for (argument, value) in call.args.iter().enumerate() {
                let is_it = self.is_the_name(value, name);
                // (`{ shop }` holds the same object.)
                let holds_it = || {
                    let entries = self.source.entries(&self.bare(value)).unwrap_or_default();
                    entries.iter().any(|entry| entry.key.is_some() && self.is_the_name(&entry.value, name))
                };
                if !(is_it || holds_it()) || is_a_look(call, self.root()) || KEEPS_IT.contains(&call.method.as_str()) {
                    continue;
                }
                let runs =
                    self.part.follow.and_then(|follow| follow.library().runs(call, self.part.names, self.part.place));
                let by = match runs {
                    Some(Runs::Method(class, method)) => Some((class, method, argument)),
                    Some(Runs::Unknown(..)) => None,
                    // (What a function of the code puts into it is known by its own name for it, and a fill by what it does.)
                    None => {
                        let is_of_the_code = call.path.is_empty() && self.source.functions.contains_key(&call.method);
                        // (`Object.assign({}, about)` takes the keys of it, and gives it none.)
                        let method = call.method.as_str();
                        let is_copied = (MAKES_ONE.contains(&method) || COPIES.contains(&method))
                            && call.path.first().is_none_or(|of| OF_OBJECTS.contains(&of.as_str()));
                        if (is_it && is_of_the_code) || is_copied || !self.puts_of_a_fill(call).is_empty() {
                            continue;
                        }
                        None
                    }
                };
                found.push(Got { before: call.tokens.end, by, is_it });
            }
        }
        let found = Rc::new(found);
        self.known_to_get.borrow_mut().insert(name.to_owned(), Rc::clone(&found));
        found
    }

    /// Whether the caller of the method said that nothing the rules look for stands under a key of what it handed over.
    fn is_said_to_be_plain(&self, name: &str, keys: &[String]) -> bool {
        let absent = self.seen.absent.iter().map(|(path, _)| path);
        self.seen.plain.iter().chain(absent).any(|path| path[0] == name && keys.starts_with(&path[1..]))
    }

    /// Forgets what was worked out about the objects of the code : less of it runs than was thought.
    pub(super) fn forget_the_objects(&mut self) {
        self.puts = OnceCell::new();
        self.loops = OnceCell::new();
        self.known_under = RefCell::default();
        self.known_looks = RefCell::default();
        self.other_names = RefCell::default();
        self.given_names = OnceCell::new();
        self.keepers = OnceCell::new();
        self.known_to_get = RefCell::default();
        self.settled_by_nothing = RefCell::default();
    }

    /// Looks for what stands under some keys of a value.
    fn look_in(&self, value: &Range<usize>, keys: &[String], from: &From, way: Way<'_>, found: &mut Under) {
        let value = self.bare(value);
        if value.is_empty() {
            return;
        }
        if way.steps > MOST_STEPS {
            found.is_cut = true;
            return;
        }
        // `isNew ? {} : { userId: me }`, `given || {}`, `isOpen && { open: true }`
        if let Some(values) = self.one_of_several(&value) {
            for value in values {
                self.look_in(&value, keys, from, way.on(), found);
            }
            return;
        }
        let said = if keys.is_empty() { Some(value.clone()) } else { from.said.clone() };
        let held = |path: Option<Vec<String>>| Held {
            value: value.clone(),
            keys: keys.to_vec(),
            path,
            of: from.of.clone(),
            said: said.clone(),
        };
        let whole = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, &value));
        // Another name of the code, or a key of one ; a part of the request. (`rows` of `rows.map((row) => …)` is what the method is
        // called on.)
        let is_a_path = |chain: &&Arc<Chain>| chain.tail == Tail::Path || chain.tokens.end > value.end;
        if let Some(chain) = whole.as_ref().filter(is_a_path)
            && let Some((name, more)) = self.name_and_keys(chain)
        {
            let all: Vec<String> = more.iter().chain(keys).cloned().collect();
            let is_a_name = name != self.root() && !all.is_empty();
            if is_a_name && self.look_under_a_name(&name, &all, value.start, said.as_ref(), way.on(), found) {
                return;
            }
            if chain.path.first().is_some_and(|first| first == self.root()) {
                found.held.push(held(Some(chain.path.iter().chain(keys).cloned().collect())));
                return;
            }
        }
        let Some((key, rest)) = keys.split_first() else {
            found.held.push(held(None));
            return;
        };
        // (`me.shopId` of `const me = String(…);` : a text has no keys, but how long it is.)
        if self.is_a_plain_value(&value) && !HOW_LONG.contains(&key.as_str()) {
            found.has_nothing = true;
            return;
        }
        let inside = From::default();
        if let Some(layers) = self.layers_of(&value) {
            for layer in layers.into_iter().rev() {
                match layer {
                    Layer::Of(it, value) if it == *key => {
                        self.look_in(&value, rest, &inside, way.on(), found);
                        return;
                    }
                    Layer::Of(_, value) if key == ANY => self.look_in(&value, rest, &inside, way.on(), found),
                    Layer::Of(..) => {}
                    Layer::OfAnyKey(value) => self.look_in(&value, rest, &inside, way.on(), found),
                    Layer::All(value) => self.look_in(&value, keys, &inside, way.on(), found),
                    Layer::Unread => found.is_open = true,
                }
            }
            found.has_nothing = true;
            return;
        }
        // `scope(find)` of the code itself (Each function once : it may call itself.)
        if let Some((name, given)) = self.given_by_a_function(&value) {
            if !way.seen.borrow_mut().insert((name, keys.to_vec(), LATER)) {
                found.is_again = true;
                return;
            }
            for value in given.iter() {
                self.look_in(value, keys, &inside, way.on(), found);
            }
            return;
        }
        // `rows.map((row) => ({ id: row._id }))`, `rows.filter(…)`
        if let Some((values, is_each)) = whole.as_ref().and_then(|chain| self.rows_of_a_list(chain)) {
            let keys = if is_each && key == ANY { rest } else { keys };
            for value in values {
                self.look_in(&value, keys, &inside, way.on(), found);
            }
            return;
        }
        found.held.push(held(None));
    }

    /// A value without the brackets, the casts and the `await` around all of it.
    pub(super) fn bare(&self, value: &Range<usize>) -> Range<usize> {
        let mut value = self.source.trimmed(value.clone());
        loop {
            let Some(inner) = self.without_its_brackets(&value) else { return value.start..value.start };
            let first = &self.source.tokens[inner.start];
            // `!x` is no object, and a bracket which does not end with the value is one of a part of it.
            let is_left = first.is("!") || (first.is("(") && !self.source.is_cast(inner.start));
            let next = if is_left { inner } else { self.source.skip_casts(&inner) };
            if next == value {
                return value;
            }
            value = next;
        }
    }

    /// The values one of which a value is : both of a choice, each of `a || b`, the last of `test && a`.
    pub(super) fn one_of_several(&self, value: &Range<usize>) -> Option<Vec<Range<usize>>> {
        if let Some((yes, no)) = self.source.choice(value) {
            return Some(vec![yes, no]);
        }
        for signs in [["||", "or"], ["??", "?:"]] {
            let mut parts = self.parts_between(value, signs);
            if parts.len() > 1 {
                // (`me || g.req.body.userId` : nobody comes to the second one.)
                let last = parts.iter().position(|part| self.is_always_there(part, 0));
                parts.truncate(last.map_or(parts.len(), |last| last + 1));
                return Some(parts);
            }
        }
        let mut parts = self.parts_between(value, ["&&", "and"]);
        (parts.len() > 1).then(|| parts.split_off(parts.len() - 1))
    }

    /// Whether a value is there in any case : the person of the token, an object the code makes, a text of it.
    fn is_always_there(&self, value: &Range<usize>, names: usize) -> bool {
        let value = self.bare(value);
        let Some(first) = self.source.at(value.start).filter(|_| !value.is_empty() && names < 3) else { return false };
        let is_made_here = first.is("{") || first.is("[") || first.is_name("new");
        if value.len() == 1 && first.kind == Kind::Str {
            return !first.value.is_empty();
        }
        if let Some(name) = self.name_alone(&value).filter(|name| self.puts().has(name)) {
            let mut given = self.puts().of_a_name(&name).filter(|put| put.keys.is_empty() && !put.is_filled);
            return given.next().is_some_and(|put| put.taken.is_empty() && self.is_always_there(&put.value, names + 1))
                && given.next().is_none();
        }
        is_made_here || self.mentions_the_person(&value)
    }

    /// Whether a chain is all of a value, whatever type it is said to have : `about.shopId as string`, `about.shopId!`.
    pub(super) fn is_all_of(&self, chain: &Chain, value: &Range<usize>) -> bool {
        let end = self.source.significant(chain.tokens.end);
        end >= value.end
            || (self.source.is_punct(end, "!") && self.source.significant(end + 1) >= value.end)
            || self.source.at(end).is_some_and(|after| after.is_name("as"))
    }

    /// Whether a path is one of the functions of API Maker, and nothing the code or its caller made : `g.sys.db`.
    pub(super) fn is_of_api_maker(&self, path: &[String]) -> bool {
        path.first().is_some_and(|first| first == self.root()) && path.get(1).is_none_or(|part| part != "req")
    }

    /// What an object or a list is made of, one layer over the other. None for a value which makes neither.
    pub(super) fn layers_of(&self, value: &Range<usize>) -> Option<Vec<Layer>> {
        let tokens = &self.source.tokens;
        let entries = self.source.entries(value).filter(|entries| !(entries.is_empty() && tokens[value.start].is("[")));
        if let Some(entries) = entries {
            let open = value.clone().find(|at| ["{", "(", "["].iter().any(|open| tokens[*at].is(open)));
            let mut layers: Vec<Layer> = Vec::with_capacity(entries.len());
            let mut read: Vec<usize> = Vec::with_capacity(entries.len());
            for entry in entries {
                read.push(entry.value.start);
                layers.push(match entry.key {
                    Some(key) => Layer::Of(key, entry.value),
                    None => Layer::All(entry.value),
                });
            }
            let is_read = |part: &Range<usize>| read.iter().any(|at| part.contains(at));
            let parts = open.map(|open| self.source.arguments(open));
            for part in parts.unwrap_or_default().into_iter().filter(|part| !is_read(part)) {
                // `{ [name]: value }`, and what is no key with a value : a method.
                let after = tokens[part.start].is("[").then(|| self.source.closing(part.start) + 1);
                let sign = after.map(|after| self.source.significant(after)).filter(|sign| {
                    part.contains(sign) && [":", "="].iter().any(|gives| self.source.is_punct(*sign, gives))
                });
                layers.push(sign.map_or(Layer::Unread, |sign| Layer::OfAnyKey(sign + 1..part.end)));
            }
            return Some(layers);
        }
        // `[...rows, row]`
        if tokens.get(value.start)?.is("[") && self.source.closing(value.start) + 1 >= value.end {
            let rows = self.source.arguments(value.start).into_iter().map(|row| {
                let is_spread = ["...", "*"].iter().any(|sign| tokens[row.start].is(sign));
                if is_spread { Layer::All(row.start + 1..row.end) } else { Layer::OfAnyKey(row) }
            });
            return Some(rows.collect());
        }
        // `Object.assign({}, a, b)`, `structuredClone(a)`, `new Map(a)`
        let chain = self.source.chain_at(value.start).filter(|chain| self.is_all_of(chain, value))?;
        let Tail::Call { method, args, .. } = &chain.tail else { return None };
        // `JSON.parse(JSON.stringify(about))`
        if method == "parse"
            && let Some(Tail::Call { method: writes, args: written, .. }) =
                args.first().and_then(|text| self.source.chain_at(text.start)).map(|text| text.tail.clone())
            && writes == "stringify"
        {
            return written.first().cloned().map(|all| vec![Layer::All(all)]);
        }
        let is_a_function = chain.path.first().is_none_or(|of| OF_OBJECTS.contains(&of.as_str()));
        let is_one = MAKES_ONE.contains(&method.as_str()) || (COPIES.contains(&method.as_str()) && args.len() == 1);
        (is_a_function && is_one).then(|| args.iter().cloned().map(Layer::All).collect())
    }

    /// Whether a value is a text, a number, or yes or no : one of the code, or what a function makes one of (`String(user._id)`).
    fn is_a_plain_value(&self, value: &Range<usize>) -> bool {
        let Some(first) = self.source.at(value.start).filter(|_| !value.is_empty()) else { return false };
        let is_a_constant = value.len() == 1
            && (matches!(first.kind, Kind::Str | Kind::Num) || first.is_name("true") || first.is_name("false"));
        is_a_constant || self.what_is_made_the_same(value).is_some()
    }

    /// The rows a method makes of the ones of a list (`rows.map((row) => …)`), with true ; the list it gives some rows of
    /// (`rows.filter(…)`), with false.
    fn rows_of_a_list(&self, chain: &Chain) -> Option<(Vec<Range<usize>>, bool)> {
        let Tail::Call { method, args, .. } = &chain.tail else { return None };
        // (`Orders.find(g, …)` is a method of a class.)
        let is_of_the_account = || {
            let call = self.calls.iter().find(|call| call.tokens == chain.tokens);
            call.is_some_and(|call| self.runs_code_of_the_account(call))
        };
        if chain.path.is_empty() || self.is_of_api_maker(&chain.path) || is_of_the_account() {
            return None;
        }
        if method == "map" {
            let (body, is_value) = self.source.body_of_a_function(args.first()?)?;
            if is_value {
                return Some((vec![body], true));
            }
            let mut returned = self.source.returned_in(&body);
            returned.retain(|value| !self.is_in_a_function_of(value.start, &body));
            return Some((returned, true));
        }
        if !LEAVES_THEM.contains(&method.as_str()) {
            return None;
        }
        let tokens = &self.source.tokens;
        let first = args.first().map_or(chain.tokens.end, |first| first.start);
        let is_it = |at: &usize| tokens[*at].kind == Kind::Ident && norm(&tokens[*at].text) == *method;
        let link = self.source.significant_before((chain.tokens.start..first).rev().find(is_it)?)?;
        let list = Some(chain.tokens.start..link).filter(|list| !list.is_empty())?;
        // `rows.concat(others)`
        let more = args.iter().filter(|_| method == "concat").cloned();
        Some((std::iter::once(list).chain(more).collect(), false))
    }

    /// The loops of the code : what stands in one runs before and after everything else in it.
    pub(super) fn loops(&self) -> &[Range<usize>] {
        self.loops.get_or_init(|| {
            let tokens = &self.source.tokens;
            let words = ["for", "while"];
            let mut found = Vec::new();
            for at in self.part.within.clone().filter(|at| words.iter().any(|word| tokens[*at].is_name(word))) {
                let depth = tokens[at].depth;
                let open = (at + 1..self.part.within.end).find(|open| {
                    tokens[*open].depth < depth
                        || (tokens[*open].depth == depth && (tokens[*open].is("{") || tokens[*open].is(";")))
                });
                let end = open.map_or(self.part.within.end, |open| {
                    if tokens[open].is("{") { self.source.closing(open) } else { open }
                });
                found.push(at..end);
            }
            // `rows.forEach((row) => { … })`
            let of_a_function = |call: &Call| {
                call.args
                    .iter()
                    .filter_map(|argument| self.source.body_of_a_function(argument))
                    .map(|(body, _)| body)
                    .collect::<Vec<_>>()
            };
            found.extend(self.calls.iter().flat_map(of_a_function));
            found
        })
    }

    // ---------------------------------------------------------------------------------------------------- questions

    /// Whether a range speaks of something which is looked for, each name by the key which is taken of it : `about.userId` for the
    /// person, and not `about.shopId`.
    pub(super) fn speaks_of(&self, range: &Range<usize>, wanted: &Wanted<'_>) -> bool {
        if !self.source.names_any(range, wanted.names) {
            return false;
        }
        let tokens = &self.source.tokens;
        let end = range.end.min(tokens.len());
        (range.start.min(end)..end).any(|at| {
            if !tokens[at].holes.is_empty() {
                return tokens[at].holes.iter().any(|hole| self.is_spoken_of_in_a_string(hole, at, wanted));
            }
            if !(self.source.is_one_of(tokens, at, wanted.names) && self.source.stands_for_a_value(at)) {
                return false;
            }
            // (`rows[0]` is known by itself.)
            let name = norm(&tokens[at].text);
            if wanted.wholes.contains(&name) || !wanted.names.contains(&name) {
                return true;
            }
            // (A field of the instance starts with the instance.)
            let link = self.source.significant_before(at).filter(|link| is_link(&tokens[*link]));
            let start = link.and_then(|link| link.checked_sub(1)).unwrap_or(at);
            let under = self.source.chain_at(start).and_then(|chain| self.under(&chain));
            // (The object has it somewhere : one whose keys the code does not show counts as a whole.)
            under.is_none_or(|under| {
                self.counts_as_a_whole(&under, wanted) || self.has(Holder::At(start), &under, wanted)
            })
        })
    }

    /// Whether what stands under a key counts as the whole object, because the code does not show it. Where nobody looked further, it is
    /// what is told : something may be the caller's, and nothing is the person for that.
    fn counts_as_a_whole(&self, under: &Under, wanted: &Wanted<'_>) -> bool {
        under.is_open || (under.is_cut && wanted.when_unsure)
    }

    /// The same for the code in a string : `${about.shopId}`.
    fn is_spoken_of_in_a_string(&self, hole: &[Token], string: usize, wanted: &Wanted<'_>) -> bool {
        let inner = self.source.of_hole(hole);
        (0..hole.len()).any(|at| {
            if !hole[at].holes.is_empty() {
                return hole[at].holes.iter().any(|hole| self.is_spoken_of_in_a_string(hole, string, wanted));
            }
            let is_a_property = at.checked_sub(1).is_some_and(|before| is_link(&hole[before]));
            if is_a_property || !self.source.is_one_of(hole, at, wanted.names) {
                return false;
            }
            let name = norm(&hole[at].text);
            if wanted.wholes.contains(&name) || !wanted.names.contains(&name) {
                return true;
            }
            let of_it = inner.chain_at(at).and_then(|chain| self.name_and_keys(&chain));
            let under = of_it.filter(|(_, keys)| !keys.is_empty()).and_then(|(name, keys)| {
                let under = self.under_a_name(&name, &keys, string)?;
                Some((Holder::Under(name, keys), under))
            });
            under.is_none_or(|(holder, under)| {
                self.counts_as_a_whole(&under, wanted) || self.has(holder, &under, wanted)
            })
        })
    }

    /// Whether one of the values which may stand somewhere is what is looked for. That may be asked because of itself (`row = await
    /// next(row.id)` in a loop) : each is asked once then, a second time says nothing new.
    pub(super) fn has(&self, holder: Holder, under: &Under, wanted: &Wanted<'_>) -> bool {
        // (The names of one question stay where they are as long as it is open.)
        let what = (wanted.of as usize, wanted.names.as_ptr() as usize);
        {
            let mut open = self.questions.borrow_mut();
            if open.deep >= MOST_QUESTIONS {
                return wanted.when_unsure;
            }
            if !open.asked.insert((holder, what.0, what.1)) {
                return false;
            }
            open.deep += 1;
        }
        let found = self.is_among(under, wanted);
        let mut open = self.questions.borrow_mut();
        open.deep -= 1;
        if open.deep == 0 {
            open.asked.clear();
        }
        found
    }

    fn is_among(&self, under: &Under, wanted: &Wanted<'_>) -> bool {
        under.paths.iter().any(|path| (wanted.of)(&Mark::of_a_path(path)))
            || under.held.iter().any(|held| {
                let is_of_a_whole = held.of.as_ref().is_some_and(|(name, _)| wanted.wholes.contains(name));
                is_of_a_whole
                    || self.mark_of_held(held).map_or_else(|| (wanted.holds)(&held.value), |mark| (wanted.of)(&mark))
            })
    }

    /// What is known of something which stands under a key because of where it comes from : a part of the request, or what a method
    /// gives, which is known key by key.
    pub(super) fn mark_of_held(&self, held: &Held) -> Option<Mark> {
        if held.keys.is_empty() {
            return None;
        }
        let of_the_request = held.path.as_ref().map(|path| Mark::of_a_path(path));
        of_the_request.or_else(|| self.mark_of_a_call_under(&held.value, &held.keys))
    }

    /// Whether what a name is given is what is looked for, or has it in it.
    pub(super) fn is_put(&self, put: &Put, wanted: &Wanted<'_>) -> bool {
        if put.taken.is_empty() {
            return (wanted.holds)(&put.value);
        }
        let under = self.under_a_value(&put.value, &put.taken);
        let holder = Holder::KeysOf(put.value.start, put.taken.clone());
        self.has(holder, &under, wanted) || (self.counts_as_a_whole(&under, wanted) && (wanted.holds)(&put.value))
    }
}

/// What is left of the keys which are asked for, for something which was put under `put` : `id` of `shop.id`, put under `shop`. `None`
/// in it where it was put further in than what is asked for. More than one where a `*` may be a key or the place of a row.
fn rests<'k>(put: &[String], asked: &'k [String]) -> Vec<Option<&'k [String]>> {
    let Some((first, more)) = put.split_first() else { return vec![Some(asked)] };
    let Some((key, rest)) = asked.split_first() else { return vec![None] };
    let mut found = Vec::new();
    if first == key || first == ANY || key == ANY {
        found.extend(rests(more, rest));
    }
    // `rows[0].id` of a list which is known by what each of its rows is.
    if key == ANY && first != ANY {
        found.extend(rests(put, rest));
    }
    found
}

/// The name of a field without the instance : `about` of `this.about`.
pub(super) fn name_of_a_field(name: &str) -> &str {
    name.strip_prefix(OF_THE_INSTANCE).unwrap_or(name)
}
