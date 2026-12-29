//! Small programs about objects, and an interpreter which knows what each value of them can be. The cases of `cases/` were written by
//! somebody who knew what the scan looks at ; these were drawn by lot, and nobody knew.
//!
//! Three names, four keys, and all which happens to objects : they are made of each other, get keys later, by another name, by a key
//! of the caller, in a branch, in a function of the code. At the end the code asks for rows. The interpreter goes every way through it : a program has a hole
//! when the owner in the filter can be what the caller sent, and is right when it is the person on every way.

use std::collections::{BTreeMap, BTreeSet};

use super::super::library::{ClassCode, Library};
use super::*;

/// The last one is the parameter of a function.
const NAMES: [&str; 4] = ["a", "b", "c", "of"];
const PARAMETER: usize = NAMES.len() - 1;
const KEYS: [&str; 4] = ["_id", "shopId", "userId", "x"];
/// How many ways through a program are looked at.
const MOST_WAYS: usize = 3000;

const ORDERS: &str = "class Orders {
    async find(g: any, find: any) { return g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'orders', find }); }
    async ofPerson(g: any, about: any) { return this.find(g, { userId: about.userId }); }
    async ofShop(g: any, shop: any) { if (!shop._id) return undefined; return this.find(g, { shopId: shop._id }); }
}
export = new Orders();";

/// A row of numbers which is the same each time.
struct Dice {
    number: u64,
    /// How many of the names there are where the code is written now.
    names: usize,
    /// The functions which may be called there : whether each has a parameter.
    functions: Vec<bool>,
}

impl Dice {
    fn next(&mut self, most: usize) -> usize {
        self.number ^= self.number << 13;
        self.number ^= self.number >> 7;
        self.number ^= self.number << 17;
        usize::try_from(self.number % most as u64).unwrap_or_default()
    }

    fn name(&mut self) -> usize {
        self.next(self.names)
    }

    fn key(&mut self) -> &'static str {
        KEYS[self.next(KEYS.len())]
    }
}

/// A value, as a program writes it.
enum Says {
    Me,
    Sent(&'static str),
    Body,
    Text,
    Name(usize),
    Key(usize, &'static str),
    /// `{ _id: me, ...a }`
    Object(Vec<(Option<&'static str>, Says)>),
    /// `Object.assign({}, a, b)`
    Assign(Box<Says>, Box<Says>),
    /// `(g.req.body.isIt ? a : b)`
    Choice(Box<Says>, Box<Says>),
    Or(Box<Says>, Box<Says>),
    Copy(Box<Says>),
}

/// A statement of a program.
enum Does {
    Is(usize, Says),
    Puts(usize, &'static str, Says),
    /// `a[g.req.body.key] = me;`
    PutsWhereTheySay(usize, Says),
    Fills(usize, Says),
    If(Vec<Does>, Vec<Does>),
    /// `for (const key of ['x', 'userId']) if (g.req.body[key]) a[key] = g.req.body[key];`
    TakesFields(usize, [&'static str; 2]),
    /// `f0();`, `f1(a);`
    Calls(usize, Option<usize>),
    /// `await ask();` : the rows are asked for once before the end already.
    Asks,
}

/// What a value is on one way through a program.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Value {
    Me,
    Sent,
    Text,
    Nothing,
    Object(usize),
}

/// One way through a program : its objects, and what its names hold.
#[derive(Default)]
struct Way<'p> {
    functions: &'p [Vec<Does>],
    /// What the code asks for, and what that was each time.
    asked: Option<&'p Says>,
    was: Vec<Value>,
    /// Each object with its keys, and whether every other key is the caller's (`{ ...g.req.body }`).
    objects: Vec<(BTreeMap<&'static str, Value>, bool)>,
    names: Vec<Value>,
    /// What the caller chose at each branch.
    turns: Vec<bool>,
    at: usize,
    /// It ended with an error, or nobody can say how it goes on : `undefined.x`, a key of what was sent is given a value.
    is_over: bool,
}

impl Way<'_> {
    fn turn(&mut self) -> bool {
        if self.at == self.turns.len() {
            self.turns.push(false);
        }
        self.at += 1;
        self.turns[self.at - 1]
    }

    fn make(&mut self) -> usize {
        self.objects.push((BTreeMap::new(), false));
        self.objects.len() - 1
    }

    fn key(&mut self, of: &Value, key: &str) -> Value {
        match of {
            Value::Object(at) => {
                let (keys, is_sent) = &self.objects[*at];
                keys.get(key).cloned().unwrap_or(if *is_sent { Value::Sent } else { Value::Nothing })
            }
            Value::Sent => Value::Sent,
            Value::Nothing => {
                self.is_over = true;
                Value::Nothing
            }
            Value::Me | Value::Text => Value::Nothing,
        }
    }

    fn puts(&mut self, into: &Value, key: &'static str, value: Value) {
        match into {
            Value::Object(at) => {
                self.objects[*at].0.insert(key, value);
            }
            Value::Nothing | Value::Sent => self.is_over = true,
            Value::Me | Value::Text => {}
        }
    }

    fn fills(&mut self, into: usize, from: &Value) {
        match from {
            Value::Object(at) => {
                let (keys, is_sent) = self.objects[*at].clone();
                if is_sent {
                    self.objects[into] = (BTreeMap::new(), true);
                }
                self.objects[into].0.extend(keys);
            }
            Value::Sent => self.objects[into] = (BTreeMap::new(), true),
            _ => {}
        }
    }

    fn copy(&mut self, value: &Value, copies: &mut BTreeMap<usize, usize>) -> Value {
        let Value::Object(at) = value else { return value.clone() };
        if let Some(copy) = copies.get(at) {
            return Value::Object(*copy);
        }
        let (keys, is_sent) = self.objects[*at].clone();
        let new = self.make();
        copies.insert(*at, new);
        let keys = keys.into_iter().map(|(key, value)| (key, self.copy(&value, copies))).collect();
        self.objects[new] = (keys, is_sent);
        Value::Object(new)
    }

    fn value(&mut self, says: &Says) -> Value {
        if self.is_over {
            return Value::Nothing;
        }
        match says {
            Says::Me => Value::Me,
            Says::Sent(_) | Says::Body => Value::Sent,
            Says::Text => Value::Text,
            Says::Name(name) => self.names[*name].clone(),
            Says::Key(name, key) => {
                let of = self.names[*name].clone();
                self.key(&of, key)
            }
            Says::Object(entries) => {
                let made = self.make();
                for (key, says) in entries {
                    let value = self.value(says);
                    match key {
                        Some(key) => {
                            self.objects[made].0.insert(key, value);
                        }
                        None => self.fills(made, &value),
                    }
                }
                Value::Object(made)
            }
            Says::Assign(first, second) => {
                let made = self.make();
                for says in [first, second] {
                    let value = self.value(says);
                    self.fills(made, &value);
                }
                Value::Object(made)
            }
            Says::Choice(yes, no) => {
                let says = if self.turn() { yes } else { no };
                self.value(says)
            }
            Says::Or(first, second) => match self.value(first) {
                Value::Nothing => self.value(second),
                Value::Sent if self.turn() => self.value(second),
                value => value,
            },
            Says::Copy(says) => {
                let value = self.value(says);
                self.copy(&value, &mut BTreeMap::new())
            }
        }
    }

    fn runs(&mut self, program: &[Does]) {
        for does in program {
            match does {
                _ if self.is_over => return,
                Does::Is(name, says) => self.names[*name] = self.value(says),
                Does::Puts(name, key, says) => {
                    let (value, into) = (self.value(says), self.names[*name].clone());
                    self.puts(&into, key, value);
                }
                Does::PutsWhereTheySay(name, says) => {
                    let (value, into) = (self.value(says), self.names[*name].clone());
                    let key = KEYS[usize::from(self.turn()) * 2 + usize::from(self.turn())];
                    self.puts(&into, key, value);
                }
                Does::Fills(name, says) => {
                    let value = self.value(says);
                    match self.names[*name].clone() {
                        Value::Object(at) => self.fills(at, &value),
                        Value::Nothing | Value::Sent => self.is_over = true,
                        _ => {}
                    }
                }
                Does::If(yes, no) => {
                    let branch = if self.turn() { yes } else { no };
                    self.runs(branch);
                }
                Does::TakesFields(name, keys) => {
                    let into = self.names[*name].clone();
                    for key in keys {
                        if self.turn() {
                            self.puts(&into, key, Value::Sent);
                        }
                    }
                }
                Does::Asks => {
                    let value = self.asked.map(|asked| self.value(asked));
                    self.was.extend(value.filter(|_| !self.is_over));
                }
                Does::Calls(function, with) => {
                    let handed = with.map_or(Value::Nothing, |name| self.names[name].clone());
                    let before = std::mem::replace(&mut self.names[PARAMETER], handed);
                    self.runs(&self.functions[*function]);
                    self.names[PARAMETER] = before;
                }
            }
        }
    }
}

impl Says {
    fn drawn(dice: &mut Dice, depth: usize) -> Self {
        let one = |dice: &mut Dice| Box::new(Self::drawn(dice, 0));
        match dice.next(if depth == 0 { 10 } else { 22 }) {
            0..=2 => Self::Me,
            3 | 4 => Self::Sent(dice.key()),
            5 => Self::Text,
            6 => Self::Name(dice.name()),
            7..=9 => Self::Key(dice.name(), dice.key()),
            10..=16 => {
                let mut entries: Vec<(Option<&'static str>, Self)> = Vec::new();
                for _ in 0..=dice.next(3) {
                    let entry = match dice.next(8) {
                        0 => (None, Self::Name(dice.name())),
                        1 => (None, Self::Body),
                        _ => (Some(dice.key()), Self::drawn(dice, depth - 1)),
                    };
                    // (TypeScript refuses an object with a key twice.)
                    if entry.0.is_none() || entries.iter().all(|(key, _)| *key != entry.0) {
                        entries.push(entry);
                    }
                }
                Self::Object(entries)
            }
            17 | 18 => Self::Assign(Box::new(Self::Name(dice.name())), Box::new(Self::drawn(dice, depth - 1))),
            19 => Self::Choice(Box::new(Self::drawn(dice, depth - 1)), Box::new(Self::drawn(dice, depth - 1))),
            20 => Self::Or(one(dice), one(dice)),
            _ => Self::Copy(Box::new(Self::Name(dice.name()))),
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Me => "me".to_owned(),
            Self::Sent(key) => format!("g.req.body.{key}"),
            Self::Body => "g.req.body".to_owned(),
            Self::Text => "'t'".to_owned(),
            Self::Name(name) => NAMES[*name].to_owned(),
            Self::Key(name, key) => format!("{}.{key}", NAMES[*name]),
            Self::Object(entries) => {
                let entry = |(key, says): &(Option<&str>, Self)| match key {
                    Some(key) => format!("{key}: {}", says.text()),
                    None => format!("...{}", says.text()),
                };
                format!("{{ {} }}", entries.iter().map(entry).collect::<Vec<_>>().join(", "))
            }
            Self::Assign(first, second) => format!("Object.assign({{}}, {}, {})", first.text(), second.text()),
            Self::Choice(yes, no) => format!("(g.req.body.isIt ? {} : {})", yes.text(), no.text()),
            Self::Or(first, second) => format!("({} || {})", first.text(), second.text()),
            Self::Copy(says) => format!("structuredClone({})", says.text()),
        }
    }
}

impl Does {
    fn drawn(dice: &mut Dice, depth: usize) -> Self {
        let name = dice.name();
        if !dice.functions.is_empty() && dice.next(3) == 0 {
            let function = dice.next(dice.functions.len());
            return Self::Calls(function, dice.functions[function].then_some(name));
        }
        match dice.next(if depth == 0 { 11 } else { 14 }) {
            0..=2 => Self::Is(name, Says::drawn(dice, 2)),
            3..=6 => Self::Puts(name, dice.key(), Says::drawn(dice, 1)),
            7 => Self::PutsWhereTheySay(name, Says::drawn(dice, 0)),
            8 => Self::Fills(name, Says::Body),
            9 => Self::Fills(name, Says::drawn(dice, 1)),
            10 => Self::TakesFields(name, [dice.key(), dice.key()]),
            _ => {
                let mut branch = |most: usize| (0..most).map(|_| Self::drawn(dice, depth - 1)).collect::<Vec<_>>();
                Self::If(branch(1 + name % 2), branch(name / 2))
            }
        }
    }

    fn text(&self) -> String {
        let all = |does: &[Self]| does.iter().map(Self::text).collect::<Vec<_>>().join(" ");
        match self {
            Self::Is(name, says) => format!("{} = {};", NAMES[*name], says.text()),
            Self::Puts(name, key, says) => format!("{}.{key} = {};", NAMES[*name], says.text()),
            Self::PutsWhereTheySay(name, says) => format!("{}[g.req.body.key] = {};", NAMES[*name], says.text()),
            Self::Fills(name, says) => format!("Object.assign({}, {});", NAMES[*name], says.text()),
            Self::If(yes, no) => format!("if (g.req.body.isThis) {{ {} }} else {{ {} }}", all(yes), all(no)),
            Self::Asks => "await ask();".to_owned(),
            Self::Calls(function, with) => format!("f{function}({});", with.map_or("", |name| NAMES[name])),
            Self::TakesFields(name, [first, second]) => {
                let name = NAMES[*name];
                format!(
                    "for (const key of ['{first}', '{second}']) {{ if (g.req.body[key]) {name}[key] = g.req.body[key]; }}"
                )
            }
        }
    }
}

/// What a value can be at the end of a program, whichever way it goes. None when there are too many.
fn what_it_can_be(program: &[Does], functions: &[Vec<Does>], asked: &Says) -> Option<BTreeSet<Value>> {
    let mut can_be = BTreeSet::new();
    let mut turns = Vec::new();
    for _ in 0..MOST_WAYS {
        let names = vec![Value::Nothing; NAMES.len()];
        let mut way = Way { functions, asked: Some(asked), names, turns, ..Way::default() };
        way.runs(program);
        way.runs(&[Does::Asks]);
        if !way.is_over {
            let is_an_object = |value: &Value| matches!(value, Value::Object(_));
            can_be.extend(way.was.drain(..).map(|value| if is_an_object(&value) { Value::Text } else { value }));
        }
        // The next way takes the other turn at the last branch which has one left.
        turns = way.turns;
        while turns.pop_if(|turn| *turn).is_some() {}
        let Some(last) = turns.last_mut() else { return Some(can_be) };
        *last = true;
    }
    None
}

/// How the scan did : how many programs had a hole and how many were right, and the ones it was wrong about.
#[derive(Default)]
struct Score {
    holes: usize,
    right: usize,
    missed: Vec<String>,
    alarms: Vec<String>,
}

/// The functions of a program, and how it writes them.
fn functions_drawn(dice: &mut Dice) -> (Vec<Vec<Does>>, String) {
    let mut functions = Vec::new();
    let mut text = String::new();
    for function in 0..=dice.next(2) {
        let has_a_parameter = dice.next(2) == 0;
        dice.names = if has_a_parameter { NAMES.len() } else { PARAMETER };
        let does: Vec<Does> = (0..=dice.next(2)).map(|_| Does::drawn(dice, 1)).collect();
        let parameter = if has_a_parameter { "of: any" } else { "" };
        let body = does.iter().map(Does::text).collect::<Vec<_>>().join(" ");
        text.push_str(&if dice.next(2) == 0 {
            format!("const f{function} = ({parameter}) => {{ {body} }}; ")
        } else {
            format!("function f{function}({parameter}) {{ {body} }} ")
        });
        functions.push(does);
        dice.functions.push(has_a_parameter);
    }
    dice.names = PARAMETER;
    (functions, text)
}

fn score(seed: u64, programs: usize, statements: usize, has_functions: bool) -> Score {
    let table =
        |table: &str| Table { table: table.to_owned(), credentials: Vec::new(), primary_key: Some("_id".to_owned()) };
    let owned = OwnedTable { table: "orders".to_owned(), owner_column: "userId".to_owned() };
    let context =
        Context { tables: vec![table("orders")], owned_tables: vec![owned], has_persons: true, ..Context::default() };
    let class = ClassCode { name: "Orders", path: "shop/Orders".to_owned(), family: Family::JavaScript, code: ORDERS };
    let library = Library::of(vec![class]);
    let mut dice = Dice { number: seed, names: PARAMETER, functions: Vec::new() };
    let mut score = Score::default();
    for _ in 0..programs {
        // `a` always starts as an object, so that something comes of most programs.
        let mut program = vec![Does::Is(0, Says::Object(vec![(Some("userId"), Says::Me)]))];
        program.extend((1..PARAMETER).map(|name| Does::Is(name, Says::drawn(&mut dice, 2))));
        let starts: String =
            program.iter().map(|does| format!("let {} ", does.text().replacen(" = ", ": any = ", 1))).collect();
        let (functions, told) = if has_functions { functions_drawn(&mut dice) } else { Default::default() };
        let starts = starts + &told;
        let mut body: Vec<Does> = (0..=dice.next(statements)).map(|_| Does::drawn(&mut dice, 1)).collect();
        dice.functions.clear();
        let (name, is_of_a_shop, kind) = (dice.name(), dice.next(4) == 0, dice.next(3));
        let is_of_a_query = !is_of_a_shop && kind == 2;
        let (asked, asks) = match (is_of_a_shop, kind) {
            (true, _) => ("_id", format!("return Orders.ofShop(g, {});", NAMES[name])),
            (_, 0) => ("userId", format!("return Orders.ofPerson(g, {});", NAMES[name])),
            (_, 1) => ("userId", format!("return Orders.find(g, {{ userId: {}.userId }});", NAMES[name])),
            _ => {
                let find = format!("find: {{ userId: {}.userId }}", NAMES[name]);
                let place = "instance: 'sql', database: 'shop', collection: 'orders'";
                ("userId", format!("return await g.sys.db.query({{ {place}, {find} }});"))
            }
        };
        // `const ask = () => Orders.find(g, …);`, which is called at the end, and sometimes before that too.
        let is_in_a_function = has_functions && !is_of_a_query && dice.next(3) == 0;
        let (starts, asks) = if is_in_a_function {
            let gives = asks.trim_start_matches("return ").trim_end_matches(';');
            (format!("{starts}const ask = () => {gives}; "), "return ask();".to_owned())
        } else {
            (starts, asks)
        };
        if is_in_a_function && dice.next(2) == 0 {
            body.insert(dice.next(body.len() + 1), Does::Asks);
        }
        let does: String = body.iter().map(|does| format!("{} ", does.text())).collect();
        program.extend(body);
        let Some(can_be) = what_it_can_be(&program, &functions, &Says::Key(name, asked)) else { continue };
        let has_a_hole = can_be.contains(&Value::Sent);
        // (A shop without an id is asked for nothing.)
        let only = if is_of_a_shop { Value::Nothing } else { Value::Me };
        if !has_a_hole && can_be != BTreeSet::from([only]) {
            continue;
        }
        let code = format!(
            "import * as Orders from 'shop/Orders';\nasync function main(g: any) {{ const me = String(g.req.auth.authAMDB._id); \
             {starts}{does}{asks} }}\nmodule.exports = main;"
        );
        let unit = Unit {
            name: "api",
            code: &code,
            family: Family::JavaScript,
            role: Role::CustomApi,
            public: false,
            tests_only: false,
            checked: false,
        };
        let is_told = !Follow::new(&library, &context).scan(&unit).issues.is_empty();
        *(if has_a_hole { &mut score.holes } else { &mut score.right }) += 1;
        match (has_a_hole, is_told) {
            (true, false) => score.missed.push(format!("{starts}{does}{asks}")),
            (false, true) => score.alarms.push(format!("{starts}{does}{asks}")),
            _ => {}
        }
    }
    for wrong in [&mut score.missed, &mut score.alarms] {
        wrong.sort_by_key(String::len);
    }
    score
}

/// Ten of a thousand holes may stay unseen, and one of twelve right programs may be told (one of seven with functions) : what is left
/// are programs nobody writes. A change of the scan which brings more has lost something, the shortest ones show what.
#[test]
fn the_scan_says_of_programs_drawn_by_lot_what_an_interpreter_says() {
    let mut found = String::new();
    let runs = [
        (0x9E37_79B9_7F4A_7C15, 2500, 3, false),
        (0x2545_F491_4F6C_DD1D, 800, 7, false),
        (0xD1B5_4A32_D192_ED03, 2500, 3, true),
    ];
    for (seed, programs, statements, has_functions) in runs {
        let score = score(seed, programs, statements, has_functions);
        let one_of = if has_functions { 7 } else { 12 };
        let few = |wrong: &[String]| wrong.iter().take(5).cloned().collect::<Vec<_>>().join("\n  ");
        assert!(score.holes > 60 && score.right > 40, "{} holes, {} right", score.holes, score.right);
        if score.missed.len() * 100 > score.holes || score.alarms.len() * one_of > score.right {
            found.push_str(&format!(
                "{} of {} holes are missed :\n  {}\n{} of {} right programs are told :\n  {}\n",
                score.missed.len(),
                score.holes,
                few(&score.missed),
                score.alarms.len(),
                score.right,
                few(&score.alarms)
            ));
        }
    }
    assert!(found.is_empty(), "{found}");
}
