//! The scan goes on inside the utility classes a code calls ([`super::super::library`]) : the method is read again with
//! what the call hands over (a part of the request, the person, a text), as the code which calls it. What is found there
//! is told at the call, with the way to it.
//!
//! The same method called with the same things is read once, however many custom APIs call it, and a way ends after
//! [`MOST_LEVELS`] methods.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::super::library::{Library, Names, Place, Runs, Stands};
use super::super::methods::Parameter;
use super::super::uses::{Use, Uses};
use super::absent::{Missing, has_a_default};
use super::objects::{Held, Layer, Put};
use super::*;

/// How many methods a way goes through. Far more than people write : what a scan finds may not depend on which code it reads
/// first, and a method read from near its end is known when a longer way comes to it.
const MOST_LEVELS: usize = 24;
/// How many methods are read for a report : an account far beyond what people write ends here.
const MOST_READ: usize = 60_000;
/// How often a code is read again because what a call gave taught something.
const MOST_ROUNDS: usize = 4;
/// How many names a path a method is given keeps.
const LONGEST_PATH: usize = 6;

/// What is known of a value a method is given, or gives back.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(super) enum Mark {
    /// Nothing.
    #[default]
    Unknown,
    /// `g` itself.
    Root,
    /// A part of `g` : `req.body.find`, `req.auth.authamdb.id`.
    Path(Vec<String>),
    /// A text of the code.
    Text(String),
    /// An object : what is known of its keys.
    Object(Vec<(String, Mark)>),
}

impl Mark {
    fn is_at(&self, start: &[&str]) -> bool {
        matches!(self, Self::Path(path) if path.len() >= start.len() && path.iter().zip(start).all(|(part, wanted)| part == wanted))
    }

    /// Whether the value holds what the caller of the API sent.
    pub(super) fn holds_input(&self) -> bool {
        match self {
            Self::Path(path) => {
                path.len() >= 2
                    && path[0] == "req"
                    && (OF_INPUT.contains(&path[1].as_str()) || REQUEST_INPUTS.contains(&path[1].as_str()))
            }
            Self::Object(keys) => keys.iter().any(|(_, mark)| mark.holds_input()),
            _ => false,
        }
    }

    /// Whether the value holds a text the caller wrote : not one which only depends on what they sent, as a row they chose.
    fn holds_a_sent_text(&self) -> bool {
        match self {
            Self::Path(path) => self.holds_input() && path.get(1).is_some_and(|of| of != CHOSEN),
            Self::Object(keys) => keys.iter().any(|(_, mark)| mark.holds_a_sent_text()),
            _ => false,
        }
    }

    /// Whether the value is a part of the request as it came.
    fn is_a_part_of_the_request(&self) -> bool {
        matches!(self, Self::Path(path) if path.len() > 1 && path[0] == "req" && REQUEST_INPUTS.contains(&path[1].as_str()))
    }

    /// Whether the value holds something of a row which is the caller's own.
    pub(super) fn holds_own_row(&self) -> bool {
        self.is_at(&["req", "auth", OWN])
            || matches!(self, Self::Object(keys) if keys.iter().any(|(_, mark)| mark.holds_own_row()))
    }

    /// Whether the value holds the key of a row which was made a moment ago.
    pub(super) fn holds_a_new_row(&self) -> bool {
        self.is_at(&["req", "auth", NEW])
            || matches!(self, Self::Object(keys) if keys.iter().any(|(_, mark)| mark.holds_a_new_row()))
    }

    /// Whether the value holds the person.
    pub(super) fn holds_person(&self) -> bool {
        (self.is_at(&["req", "auth"]) && !self.is_at(&["req", "auth", OWN]) && !self.is_at(&["req", "auth", NEW]))
            || matches!(self, Self::Object(keys) if keys.iter().any(|(_, mark)| mark.holds_person()))
    }

    /// Whether the value holds the person, or something of a row which is their own.
    pub(super) fn is_theirs(&self) -> bool {
        self.holds_person() || self.holds_own_row()
    }

    /// The same with nothing in it which says no more : a method is read again for every other thing it is given. A column counts
    /// where it stands in a row (an address of it is one somebody wrote), and an id is as good as the row.
    fn in_short(self) -> Self {
        let Self::Path(mut path) = self else { return self };
        let stands_for = |at: usize, what: &str| path.get(at).is_some_and(|part| part == what);
        let of_a_row = (stands_for(1, CHOSEN) && stands_for(2, ROW)) || (stands_for(1, "auth") && stands_for(2, OWN));
        // Where the column stands : behind the table, when that is known.
        let column_at = |at: usize| at + usize::from(path.get(at).is_some_and(|part| part.starts_with(OF_A_TABLE)));
        let is_an_id = path.last().is_some_and(|last| last.ends_with("id") && !last.starts_with(OF_A_TABLE));
        if of_a_row {
            let column = column_at(3);
            path.truncate(if is_an_id { 3 } else { column + 1 });
        } else if stands_for(1, KEPT) {
            let column = column_at(2);
            let is_an_address = path.get(column).is_some_and(|column| sounds_like_an_address(column));
            path.truncate(if is_an_id { 2 } else { column + usize::from(is_an_address) });
        } else if [MADE, CHOSEN, HOSTED, QUOTED].iter().any(|what| stands_for(1, what)) {
            path.truncate(2);
        } else if stands_for(1, "auth") && (stands_for(2, MADE) || stands_for(2, NEW)) {
            path.truncate(3);
        }
        Self::Path(path)
    }

    /// The same for a method which does this with it : without the keys it never looks at. `plain` : the keys it reads which are
    /// known to hold nothing the rules look for.
    fn for_a_use(self, of: &Use, plain: &[&[String]]) -> Self {
        let keys = match self {
            Self::Root => return Self::Root,
            _ if of.is_nothing() => return Self::Unknown,
            Self::Object(keys) if !of.is_whole => keys,
            mark => return mark,
        };
        // A key nobody told of counts as the whole object, and that is what all of its keys make of it.
        let is_told = |key: &String| of_a_key(&keys, key).is_some() || plain.iter().any(|path| *path == [key.clone()]);
        if !of.keys.keys().all(is_told) {
            return Self::Object(keys);
        }
        let read = |(key, mark): (String, Self)| {
            // (`...row` : what is read may be one of its columns.)
            if key == "*" {
                return Some((key, mark));
            }
            let below: Vec<&[String]> =
                plain.iter().filter(|path| path.len() > 1 && path[0] == key).map(|path| &path[1..]).collect();
            let mark = mark.for_a_use(of.keys.get(&key)?, &below);
            (mark != Self::Unknown).then_some((key, mark))
        };
        let mut keys: Vec<(String, Self)> = keys.into_iter().filter_map(read).collect();
        match keys.as_slice() {
            [] => Self::Unknown,
            // (What is left of `{ ...row, note }` is the row.)
            [(key, _)] if key == "*" => keys.remove(0).1,
            _ => Self::Object(keys),
        }
    }

    /// What a path of the code stands for : `g.req.body.id`.
    pub(super) fn of_a_path(path: &[String]) -> Self {
        Self::Path(path.iter().skip(1).cloned().collect())
    }

    fn made_of_input() -> Self {
        Self::Path(vec!["req".to_owned(), MADE.to_owned()])
    }

    /// What depends on the input, and holds no text of it : a number, one of the values of the code.
    fn chosen_by_input() -> Self {
        Self::Path(vec!["req".to_owned(), CHOSEN.to_owned()])
    }

    /// The table of the rows a value is made of, when it is known and the only one.
    fn table(&self) -> Option<&str> {
        match self {
            Self::Path(path) => table_of_a_path(path),
            Self::Object(keys) => {
                let mut tables = keys.iter().filter_map(|(_, mark)| mark.table());
                let first = tables.next()?;
                tables.all(|table| table == first).then_some(first)
            }
            _ => None,
        }
    }

    /// Something of a row, as `of` says whose or which one it is : with its table and the column, when these are known.
    fn of_a_row(of: &[&str], table: Option<&str>, column: Option<String>) -> Self {
        let table = table.map(|table| format!("{OF_A_TABLE}{table}"));
        Self::Path(of.iter().map(|part| (*part).to_owned()).chain(table).chain(column).collect())
    }

    fn of_a_new_row() -> Self {
        Self::Path(vec!["req".to_owned(), "auth".to_owned(), NEW.to_owned()])
    }

    fn made_of_the_person() -> Self {
        Self::Path(vec!["req".to_owned(), "auth".to_owned(), MADE.to_owned()])
    }
}

/// A method and how it is called.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Asked {
    class: usize,
    method: usize,
    /// What each parameter is given.
    given: Vec<Mark>,
    /// The keys of what they are given which are read there, and hold nothing the rules look for : each with its parameter.
    plain: Vec<(usize, Vec<String>)>,
    /// What a condition asks for there and is not there : a parameter, or a key of one.
    absent: Vec<(usize, Vec<String>, Missing)>,
    /// The parameters whose values the calling code refuses when they are missing or no text.
    checked: Vec<usize>,
    /// What the instance it is called on was made with, by the names of its fields.
    made_with: Vec<(String, Mark)>,
    /// The role of the code which calls it.
    role: Role,
    public: bool,
    /// Whether what it gives back is the answer of the API.
    answers: bool,
    /// Whether the rows it is given name their tables ([`Part::names_tables`]).
    names_tables: bool,
}

/// What a method gives back, and what it does with the person.
#[derive(Debug, Clone, Default)]
pub(super) struct Gives {
    /// What it gives back.
    pub mark: Mark,
    /// Whether that holds a secret of the account.
    pub secret: bool,
    /// The keys of the object it gives back which hold one : `key` of `return { key, setUp };`. None when it gives something else.
    pub secret_keys: Option<Vec<String>>,
    /// Whether that holds a text the caller wrote. `None` when it is not known : the method gives nothing back, or the
    /// instance itself.
    pub sent_text: Option<bool>,
    /// Whether that holds a text the caller wrote which could lead an address somewhere else.
    pub sent_address: Option<bool>,
    /// Whether what it gives back is known : it gives something.
    pub is_read: bool,
    /// Whether it gives rows of a table.
    pub is_a_row: bool,
    /// The table, when it is known and the only one it reads.
    pub table: Option<String>,
    /// What it hands to the functions it is given : the row of `work(shop)` in `withLock(g, id, work)`.
    pub hands_on: Option<Mark>,
    /// Whether it gives one at most, whatever it is asked for.
    pub is_one_row: bool,
    /// Whether it gives the row of whoever calls, found by a secret they sent.
    pub proven: bool,
    /// Whether it looks for such a row at all.
    pub proves: bool,
    /// Where it would find such a row, if what the caller sent did not go into the filter as it came : `Users.byToken, line
    /// 12`, and the column.
    pub nearly: Option<(String, String)>,
    /// Whether it decides something by one.
    pub checks_own: bool,
    /// Whether it gives a row it made a moment ago.
    pub created: bool,
    /// Whether it signs the caller in with the password they sent.
    pub signs_in: bool,
    /// Whether it checks a signature, or a secret of the account.
    pub checks_the_sender: bool,
    /// Whether only persons with a right get through it : `assertRoot(g)`.
    pub refuses_others: bool,
    /// Whether nobody gets through it, and what comes after a call of it never runs : `refuse(g, 401, '…')`.
    pub only_throws: bool,
    /// The parameters which are rows of the person's own once it is through : `assertOwner(g, row)`.
    pub own_parameters: Vec<usize>,
    /// Whether what it gives is true for a person with a right alone : `isRoot(g)`.
    pub tells_a_right: bool,
    /// The parameters which are rows of the person's own when what it gives is true : `isOwner(g, row)`.
    pub tells_own: Vec<usize>,
    /// Whether the method reads who the person is.
    pub reads_person: bool,
    /// Whether it decides something by who the person is.
    pub checks_person: bool,
    /// How it checks who calls an API without a token : only for one which asks for none.
    pub caller_check: CallerCheck,
}

/// An issue in a utility class, on the way of a call.
#[derive(Debug, Clone)]
pub(super) struct Deep {
    /// The issue, as a scan of the class finds it.
    pub issue: Issue,
    /// The methods on the way, each with the line in it the way goes on at. The last one is the line of the issue.
    pub way: Vec<(String, usize)>,
    /// The class it is in.
    pub class: usize,
}

/// What came of following a call.
#[derive(Debug, Default)]
pub(super) struct Followed {
    pub issues: Vec<Deep>,
    pub gives: Gives,
    /// The methods which got what the caller sent and could not be read.
    pub not_followed: Vec<String>,
    /// Whether a way was cut because it was too long, or came back to where it had been.
    cut: bool,
}

impl Followed {
    /// Whether something on the way could not be read.
    pub(super) fn cut_or_unknown(&self) -> bool {
        self.cut || !self.not_followed.is_empty()
    }
}

/// A call of a method of a utility class in a code.
#[derive(Debug, Clone)]
pub(super) struct Ran {
    /// The tokens of the call, from the start of what it is called on.
    pub tokens: Range<usize>,
    pub followed: Rc<Followed>,
    /// Whether it is given something of what the caller sent.
    pub gets_input: bool,
}

impl Ran {
    /// Whether it matters to where the texts of the caller and of the rows go : any other call says nothing about them.
    pub(super) fn matters_to_texts(&self) -> bool {
        let gives = &self.followed.gives;
        self.gets_input
            || gives.sent_text == Some(true)
            || gives.sent_address == Some(true)
            || self.gives_a_text_of_a_row()
    }

    /// Whether the call gives what the caller sent as it is.
    pub(super) fn gives_a_part_of_the_request(&self) -> bool {
        self.followed.gives.mark.is_a_part_of_the_request()
    }

    /// Whether the call gives something of a row of the person, or a column of one the caller chose.
    pub(super) fn gives_a_text_of_a_row(&self) -> bool {
        let is_of_one = |mark: &Mark| mark.is_at(&["req", CHOSEN, ROW]);
        let mark = &self.followed.gives.mark;
        mark.holds_own_row()
            || is_of_one(mark)
            || matches!(mark, Mark::Object(keys) if keys.iter().any(|(_, mark)| is_of_one(mark)))
    }

    pub(super) fn gives_input(&self) -> bool {
        self.followed.gives.mark.holds_input()
    }

    /// Whether what the call gives holds a text the caller wrote.
    pub(super) fn gives_a_sent_text(&self, cleans: &[&str]) -> bool {
        self.sent(cleans) == Some(true)
    }

    fn sent(&self, cleans: &[&str]) -> Option<bool> {
        let gives = &self.followed.gives;
        if cleans == flow::CLEANS_AN_ADDRESS { gives.sent_address } else { gives.sent_text }
    }

    /// Whether the call was read whole, and gives nothing of the text it got.
    pub(super) fn keeps_the_text(&self, cleans: &[&str]) -> bool {
        self.sent(cleans) == Some(false) && !self.followed.cut_or_unknown()
    }

    pub(super) fn gives_person(&self) -> bool {
        self.followed.gives.mark.holds_person()
    }
}

/// Follows the calls of the code of an account into its utility classes.
#[derive(Debug)]
pub struct Follow<'l> {
    library: &'l Library<'l>,
    context: &'l Context,
    /// What is known already, with how many methods the way to it had.
    known: RefCell<HashMap<Asked, (usize, Rc<Followed>)>>,
    /// The methods being read : a way which comes back to one of them ends.
    open: RefCell<Vec<Asked>>,
    read: Cell<usize>,
    /// What the methods do with what they are given.
    uses: OnceCell<Uses>,
}

impl<'l> Follow<'l> {
    /// Follows calls into these classes.
    #[must_use]
    pub fn new(library: &'l Library<'l>, context: &'l Context) -> Self {
        Self {
            library,
            context,
            known: RefCell::default(),
            open: RefCell::default(),
            read: Cell::new(0),
            uses: OnceCell::new(),
        }
    }

    /// The classes.
    #[must_use]
    pub fn library(&self) -> &'l Library<'l> {
        self.library
    }

    /// The keys of a parameter the conditions of a method ask for.
    fn asked_of(&self, class: usize, method: usize, parameter: usize) -> &[Vec<String>] {
        self.uses.get_or_init(|| Uses::of(self.library)).asked_of(class, method, parameter)
    }

    /// What a method does with one of its parameters.
    pub(super) fn use_of(&self, class: usize, method: usize, parameter: usize) -> Option<&Use> {
        self.uses.get_or_init(|| Uses::of(self.library)).of_a_parameter(class, method, parameter)
    }

    /// What the account tells the rules.
    #[must_use]
    pub fn context(&self) -> &'l Context {
        self.context
    }

    /// What comes of calling a method.
    fn follow(&self, asked: Asked, levels: usize) -> Rc<Followed> {
        if let Some((known_at, known)) = self.known.borrow().get(&asked)
            && (!known.cut || levels >= *known_at)
        {
            return Rc::clone(known);
        }
        if self.open.borrow().contains(&asked) {
            return Rc::new(Followed { cut: true, ..Followed::default() });
        }
        if levels >= MOST_LEVELS || self.read.get() >= MOST_READ {
            // The report says where it stopped, when there was something of the request to follow.
            let gets_input = asked.given.iter().any(Mark::holds_input);
            let not_followed = gets_input.then(|| self.library.label(asked.class, asked.method)).into_iter().collect();
            return Rc::new(Followed { cut: true, not_followed, ..Followed::default() });
        }
        self.read.set(self.read.get() + 1);
        self.open.borrow_mut().push(asked.clone());
        let followed = Rc::new(self.read_method(&asked, levels));
        self.open.borrow_mut().pop();
        self.known.borrow_mut().insert(asked, (levels, Rc::clone(&followed)));
        followed
    }

    /// Reads a method as the code which calls it.
    fn read_method(&self, asked: &Asked, levels: usize) -> Followed {
        let class = &self.library.classes[asked.class];
        let method = &class.methods[asked.method];
        let unit = Unit {
            name: "",
            code: class.source.code,
            family: class.source.family,
            role: asked.role,
            public: asked.public,
            tests_only: false,
            checked: false,
        };
        let mut seen = Seen {
            source: class.source.of_a_method(),
            constants: class.constants.clone(),
            input_names: Vec::new(),
            text_names: Vec::new(),
            person_names: Vec::new(),
            own_names: Vec::new(),
            new_names: Vec::new(),
            checked_names: asked.checked.iter().filter_map(|at| name_of(method.parameters.get(*at)?)).collect(),
            plain: Vec::new(),
            absent: Vec::new(),
        };
        // The name `g` has here : a parameter, else a field of the instance.
        let parameters = method.parameters.iter().zip(&asked.given).filter_map(|(parameter, mark)| match parameter {
            Parameter::Name(name) => Some((name, mark)),
            Parameter::Keys(_) => None,
        });
        let fields = asked.made_with.iter().map(|(name, mark)| (name, mark));
        if let Some((root, _)) = parameters.chain(fields).find(|(_, mark)| **mark == Mark::Root) {
            seen.source.root.clone_from(root);
        }
        for (field, mark) in &asked.made_with {
            seen.field(field, mark);
        }
        for (parameter, mark) in method.parameters.iter().zip(&asked.given) {
            seen.parameter(parameter, mark);
        }
        seen.plain =
            asked.plain.iter().filter_map(|(at, keys)| path_below(method.parameters.get(*at)?, keys)).collect();
        for (at, keys, missing) in &asked.absent {
            // (A default takes the place of what is not there.)
            let path = method.parameters.get(*at).and_then(|parameter| path_below(parameter, keys));
            let is_itself = |path: &Vec<String>| path.len() == 1 && *missing != Missing::Null;
            let path = path.filter(|path| !(is_itself(path) && has_a_default(&class.source, method, &path[0])));
            seen.absent.extend(path.map(|path| (path, *missing)));
        }
        seen.source.add_aliases_of(&method.body);
        seen.know_the_constants_of(&method.body);
        let parameters: Vec<Option<String>> = method.parameters.iter().map(name_of).collect();
        let part = Part {
            within: method.body.clone(),
            class: Some(asked.class),
            place: Some(place_of(asked.class, method)),
            names: self.library.names_of_class(asked.class),
            follow: Some(self),
            levels: levels + 1,
            answers: asked.answers,
            made_with: &asked.made_with,
            is_value: method.is_value,
            parameters: &parameters,
            names_tables: asked.names_tables,
        };
        let label = self.library.label(asked.class, asked.method);
        let (mut nearly, mut nearly_below) = (None, None);
        let read = read(&unit, self.context, seen, &part, |scanning| {
            scanning.of_the_request();
            nearly.clone_from(&scanning.nearly);
            nearly_below = scanning.ran.iter().find_map(|ran| ran.followed.gives.nearly.clone());
            scanning.told_in_the_class(asked.class, &label)
        });
        let Read { result: mut followed, gives } = read;
        followed.gives = gives;
        followed.gives.nearly = nearly.map(|(line, column)| (format!("{label}, line {line}"), column)).or(nearly_below);
        // What the class does whatever it is given is told by its own scan.
        let has_own = asked.role != Role::Internal
            || asked.public
            || asked
                .given
                .iter()
                .chain(asked.made_with.iter().map(|(_, mark)| mark))
                .any(|mark| *mark != Mark::Root && *mark != Mark::Unknown);
        if has_own && !followed.issues.is_empty() {
            let only_g = |mark: &Mark| if *mark == Mark::Root { Mark::Root } else { Mark::Unknown };
            let own = self.follow(
                Asked {
                    given: asked.given.iter().map(only_g).collect(),
                    plain: Vec::new(),
                    absent: Vec::new(),
                    checked: Vec::new(),
                    made_with: asked.made_with.iter().map(|(name, mark)| (name.clone(), only_g(mark))).collect(),
                    role: Role::Internal,
                    public: false,
                    answers: false,
                    ..asked.clone()
                },
                levels,
            );
            followed.issues.retain(|deep| {
                !own.issues.iter().any(|known| {
                    known.class == deep.class
                        && known.issue.rule == deep.issue.rule
                        && known.issue.line == deep.issue.line
                        && badness(known.issue.severity) >= badness(deep.issue.severity)
                })
            });
        }
        followed
    }

    /// What the fields of an instance hold, from the values it was made with : the parameters of its constructor, by
    /// their names and by the names of the fields they are given to.
    fn fields(&self, class: usize, of_type: &str, made_with: &[Mark]) -> Vec<(String, Mark)> {
        let of = &self.library.classes[class];
        let Some(method) = self.library.constructor(class, of_type).map(|at| &of.methods[at]) else {
            return Vec::new();
        };
        let mut fields: Vec<(String, Mark)> = Vec::new();
        for (parameter, mark) in method.parameters.iter().zip(made_with) {
            if *mark == Mark::Unknown {
                continue;
            }
            let Parameter::Name(name) = parameter else { continue };
            fields.push((name.clone(), mark.clone()));
            for assignment in of.source.assignments_in(&method.body) {
                let field = assignment.chain.as_ref().filter(|chain| chain.path.len() == 2);
                let value = of.source.chain_at(assignment.value.start);
                let is_given = value.is_some_and(|value| value.path.len() == 1 && value.path[0] == *name);
                if let Some(field) = field.filter(|chain| chain.path[0] == "this" && is_given)
                    && field.path[1] != *name
                {
                    fields.push((field.path[1].clone(), mark.clone()));
                }
            }
        }
        fields
    }
}

/// A code with what is known of its names.
#[derive(Clone)]
pub(super) struct Seen<'c> {
    pub source: Source<'c>,
    pub constants: HashMap<String, String>,
    /// The names of objects which hold what the caller sent, and of the ones which hold the person.
    pub input_names: Vec<String>,
    /// The ones of them which hold a text the caller wrote.
    pub text_names: Vec<String>,
    pub person_names: Vec<String>,
    /// The names of objects which hold something of a row which is the caller's own.
    pub own_names: Vec<String>,
    /// The names of objects which hold the key of a new row, or a secret nobody has yet.
    pub new_names: Vec<String>,
    /// The parameters whose values the caller of the method refuses when they are missing or no text.
    pub checked_names: Vec<String>,
    /// The keys of the objects a method is handed which hold nothing the rules look for, each behind the name of its object.
    pub plain: Vec<Vec<String>>,
    /// What a method was handed and is not there : a parameter, or a key of one behind its name.
    pub absent: Vec<(Vec<String>, Missing)>,
}

impl Seen<'_> {
    /// What is known of the names of a part of a utility class, read by itself : its own and no other's.
    pub(super) fn of_a_part(&self, within: &Range<usize>) -> Self {
        let mut seen = self.clone();
        seen.source.aliases = HashMap::new();
        seen.source.add_aliases_of(within);
        seen.know_the_constants_of(within);
        seen
    }

    /// Adds the texts a method gives its variables, and takes out the names of the file it gives something else.
    fn know_the_constants_of(&mut self, body: &Range<usize>) {
        for assignment in self.source.assignments_in(body) {
            let names = self.source.names_given(&assignment);
            let text = self.source.literal(&assignment.value).map(str::to_owned);
            for name in names {
                match &text {
                    Some(text) if !self.source.is_added_to(&name, body) => self.constants.insert(name, text.clone()),
                    _ => self.constants.remove(&name),
                };
            }
        }
    }

    /// Says what a name holds.
    fn bind(&mut self, name: &str, mark: &Mark) {
        // The name had another value before : the parameter of a method and the field of the same name.
        self.source.aliases.remove(name);
        match mark {
            Mark::Unknown => {}
            Mark::Root if self.source.root == name => {}
            Mark::Root => {
                self.source.aliases.insert(name.to_owned(), vec![self.source.root.clone()]);
            }
            Mark::Path(path) => {
                let path = self.of_root(path);
                self.source.aliases.insert(name.to_owned(), path);
            }
            Mark::Text(text) => {
                self.constants.insert(name.to_owned(), text.clone());
            }
            Mark::Object(_) => {
                self.keys(&[name.to_owned()], mark);
                if mark.holds_input() {
                    push_once(&mut self.input_names, name);
                }
                if mark.holds_a_sent_text() {
                    push_once(&mut self.text_names, name);
                }
                if mark.holds_person() {
                    push_once(&mut self.person_names, name);
                }
                if mark.holds_own_row() {
                    push_once(&mut self.own_names, name);
                }
                if mark.holds_a_new_row() {
                    push_once(&mut self.new_names, name);
                }
            }
        }
    }

    /// Says what the keys of an object at a path hold, instead of what was known of them.
    fn keys(&mut self, at: &[String], mark: &Mark) {
        self.source.given.retain(|(known, _)| !known.starts_with(at));
        self.add_keys(at, mark);
    }

    fn add_keys(&mut self, at: &[String], mark: &Mark) {
        let Mark::Object(keys) = mark else {
            if let Mark::Path(path) = mark {
                let path = self.of_root(path);
                self.source.given.push((at.to_vec(), path));
            }
            return;
        };
        for (key, mark) in keys {
            let mut path = at.to_vec();
            path.push(key.clone());
            self.add_keys(&path, mark);
        }
    }

    /// Whether this is known of the keys of an object at a path already.
    fn knows_the_keys(&self, at: &[String], mark: &Mark) -> bool {
        match mark {
            Mark::Object(keys) => keys.iter().all(|(key, mark)| {
                let mut path = at.to_vec();
                path.push(key.clone());
                self.knows_the_keys(&path, mark)
            }),
            Mark::Path(path) => {
                self.source.given.iter().any(|(known, to)| known == at && to.get(1..) == Some(path.as_slice()))
            }
            _ => true,
        }
    }

    fn of_root(&self, path: &[String]) -> Vec<String> {
        let mut whole = vec![self.source.root.clone()];
        whole.extend(path.iter().cloned());
        whole
    }

    /// Says what a field of the instance holds : read by its name alone, or on the instance.
    fn field(&mut self, field: &str, mark: &Mark) {
        self.bind(field, mark);
        self.keys(&["this".to_owned(), field.to_owned()], mark);
    }

    /// Says what a parameter is given.
    fn parameter(&mut self, parameter: &Parameter, mark: &Mark) {
        match (parameter, mark) {
            (Parameter::Name(name), mark) => self.bind(name, mark),
            (Parameter::Keys(keys), Mark::Object(given)) => {
                for (key, local) in keys {
                    self.bind(local, &of_a_key(given, key).unwrap_or_default());
                }
            }
            (Parameter::Keys(keys), Mark::Path(path)) => {
                for (key, local) in keys {
                    let mut path = path.clone();
                    path.push(key.clone());
                    self.bind(local, &Mark::Path(path));
                }
            }
            _ => {}
        }
    }

    /// Whether a name is known to hold this.
    fn knows(&self, name: &str, mark: &Mark) -> bool {
        match mark {
            Mark::Unknown | Mark::Root => true,
            Mark::Path(path) => self.source.aliases.get(name).is_some_and(|known| known[1..] == path[..]),
            Mark::Text(text) => self.constants.get(name) == Some(text),
            Mark::Object(_) => {
                self.knows_the_keys(&[name.to_owned()], mark)
                    || !(mark.holds_input()
                        || mark.holds_person()
                        || mark.holds_own_row()
                        || mark.holds_a_new_row()
                        || mark.table().is_some())
            }
        }
    }
}

/// What is known of a key of an object : of the key itself, else of what the object was filled with (`{ ...run, isMine }`).
fn of_a_key(keys: &[(String, Mark)], key: &str) -> Option<Mark> {
    let of = |wanted: &str| keys.iter().find(|(known, _)| known == wanted).map(|(_, mark)| mark);
    if let Some(mark) = of(key) {
        return Some(mark.clone());
    }
    match of("*")? {
        Mark::Path(path) => {
            Some(Mark::Path(path.iter().chain(std::iter::once(&key.to_owned())).cloned().collect()).in_short())
        }
        mark => Some(mark.clone()),
    }
}

/// An object by the paths of what is known in it.
fn object_of(below: &[(&[String], &[String])]) -> Mark {
    let mut keys: Vec<(String, Mark)> = Vec::new();
    for (at, to) in below {
        let Some((key, rest)) = at.split_first() else { continue };
        if keys.iter().any(|(known, _)| known == key) {
            continue;
        }
        let mark = if rest.is_empty() {
            Mark::Path(to.to_vec())
        } else {
            let inner: Vec<(&[String], &[String])> =
                below.iter().filter(|(at, _)| at.len() > 1 && at[0] == *key).map(|(at, to)| (&at[1..], *to)).collect();
            object_of(&inner)
        };
        keys.push((key.clone(), mark));
    }
    Mark::Object(keys)
}

/// Which part of a code is read, and as what.
pub(super) struct Part<'p> {
    /// The tokens which are read.
    pub within: Range<usize>,
    /// The utility class the code is of.
    pub class: Option<usize>,
    /// The method of the class which is read. None when all of a code is.
    pub place: Option<Place<'p>>,
    pub names: &'p Names,
    pub follow: Option<&'p Follow<'p>>,
    /// How many methods the way to here has.
    pub levels: usize,
    /// Whether what the part gives back is the answer of the API.
    pub answers: bool,
    /// What the instance the method is called on was made with.
    pub made_with: &'p [(String, Mark)],
    /// Whether the part is the value it gives back : `(id) => find(id)`.
    pub is_value: bool,
    /// The names of the parameters of the method, by their places. None for one which takes an object apart.
    pub parameters: &'p [Option<String>],
    /// Whether the rows a method is given name their tables ([`OF_A_TABLE`]). A method is read again for every other thing it is
    /// given : only for a code which calls an address of a row whose table is not known without ([`Follow::scan`]).
    pub names_tables: bool,
}

/// What reading a part of a code gave.
pub(super) struct Read<T> {
    pub result: T,
    pub gives: Gives,
}

/// Reads a part of a code : the calls of utility classes in it are followed, what they give back is known by the names
/// it is given to, then the rules run.
pub(super) fn read<T>(
    unit: &Unit<'_>,
    context: &Context,
    mut seen: Seen<'_>,
    part: &Part<'_>,
    rules: impl FnOnce(&mut Scanning<'_>) -> T,
) -> Read<T> {
    // What a call gives can be handed to the next one : as long as that teaches something.
    let mut rounds = 0;
    loop {
        seen.source.keep_the_chains_of(&part.within);
        let (learned, is_taken_apart) = {
            let mut scanning = Scanning::of(unit, context, &seen, part);
            scanning.follow_in_order();
            // Which rows a call gives is known by the names they are given to : once more, when that says something new.
            if scanning.ran.iter().any(|ran| {
                ran.followed.gives.proves
                    || ran.followed.gives.signs_in
                    || ran.followed.gives.checks_the_sender
                    || ran.followed.gives.refuses_others
                    || ran.followed.gives.only_throws
                    || ran.followed.gives.tells_a_right
                    || !ran.followed.gives.own_parameters.is_empty()
                    || !ran.followed.gives.tells_own.is_empty()
                    || ran.followed.gives.mark.holds_own_row()
                    || ran.followed.gives.created
                    || ran.followed.gives.is_a_row
                    || ran.gives_input()
                    || ran.gives_person()
            }) {
                let before = scanning.what_the_names_hold();
                scanning.know_the_names();
                if scanning.what_the_names_hold() != before {
                    scanning.follow_in_order();
                }
            }
            let mut learned = scanning.results();
            learned.retain(|(name, mark)| !seen.knows(name, mark));
            if learned.is_empty() || rounds == MOST_ROUNDS {
                scanning.prepare();
                let gives = scanning.gives();
                let result = rules(&mut scanning);
                return Read { result, gives };
            }
            // `const { url } = hook;`, now that `hook` is known.
            let is_taken_apart = learned.iter().any(|(name, mark)| {
                matches!(mark, Mark::Path(_)) && scanning.assignments.iter().any(|one| scanning.starts_with(one, name))
            });
            (learned, is_taken_apart)
        };
        for (name, mark) in learned {
            seen.bind(&name, &mark);
        }
        if is_taken_apart {
            seen.source.add_aliases_of(&part.within);
        }
        rounds += 1;
    }
}

impl Scanning<'_> {
    /// Whether a value starts with a name : `hook` or `hook.url`.
    fn starts_with(&self, assignment: &Assignment, name: &str) -> bool {
        let start = self.source.skip_casts(&assignment.value).start;
        self.source.at(start).is_some_and(|first| first.kind == Kind::Ident && norm(&first.text) == name)
    }

    /// Follows the calls of the methods of utility classes, in the order they run in : what an inner call gives, and one of a
    /// line before, is known when the next one is asked what it is given.
    fn follow_in_order(&mut self) {
        let mut calls = self.calls.clone();
        calls.sort_by_key(|call| (call.tokens.end, std::cmp::Reverse(call.tokens.start)));
        self.ran = Vec::new();
        for call in &calls {
            if self.never_runs(call.tokens.start) {
                continue;
            }
            // What a checked signature leads to is no more reached by anybody.
            if self.unit.public {
                self.known = self.where_the_sender_is_known();
                self.signed = self.where_the_sender_is_checked();
            }
            let ran = self.follow_calls(std::slice::from_ref(call));
            // Where the code goes on is another thing once it is known that a call never comes back.
            let goes_no_further = ran.iter().any(|ran| ran.followed.gives.only_throws);
            self.ran.extend(ran);
            if goes_no_further {
                self.decided = OnceCell::new();
                self.leave_out_what_never_runs();
            }
        }
        // (Twice : one function gives what another one gives.)
        for _ in 0..2 {
            self.know_the_functions();
        }
    }

    /// The calls of the methods of utility classes, each followed.
    fn follow_calls(&self, calls: &[Call]) -> Vec<Ran> {
        let Some(follow) = self.part.follow.filter(|follow| follow.library.has(self.unit.family)) else {
            return Vec::new();
        };
        let library = follow.library;
        let mut found = Vec::new();
        for call in calls {
            // `new Wallets(g).give(…)` : the call on what this one makes.
            if let Some((made @ Stands::Type(..), arguments)) =
                library.value(self.source, &call.tokens, self.part.names)
                && let Some((after, end)) = self.call_on_made(call)
                && let Some(Runs::Method(class, method)) = library.runs_on(&made, &after)
            {
                let given: Vec<Mark> = arguments.iter().map(|argument| self.mark(argument)).collect();
                let Stands::Type(of_class, of_type) = &made else { continue };
                let fields = follow.fields(*of_class, of_type, &given);
                found.push(self.follow_one(follow, class, method, &after.args, fields, call.tokens.start..end));
                continue;
            }
            match library.runs(call, self.part.names, self.place(call)) {
                Some(Runs::Method(class, method)) => {
                    let fields = self.fields_of_holder(follow, call, class);
                    found.push(self.follow_one(follow, class, method, &call.args, fields, call.tokens.clone()));
                }
                Some(Runs::Unknown(class, name)) if self.tainted(&call.all_args()) => {
                    let label = format!("{}.{name}", library.classes[class].name);
                    let followed = Followed { not_followed: vec![label], ..Followed::default() };
                    found.push(Ran { tokens: call.tokens.clone(), followed: Rc::new(followed), gets_input: true });
                }
                _ => {}
            }
        }
        found
    }

    /// Follows a call of the code inside a string : `${shop.table(kind, 'orders')}`. `is_sent` says whether an argument
    /// holds a text of the caller.
    pub(super) fn follow_in_a_string(
        &self,
        source: &Source<'_>,
        call: &Call,
        is_sent: impl Fn(&Range<usize>) -> bool,
    ) -> Option<Ran> {
        let follow = self.part.follow.filter(|follow| follow.library.has(self.unit.family))?;
        let runs = follow.library.runs(call, self.part.names, self.part.place);
        let Some(Runs::Method(class, method)) = runs else { return None };
        let mark = |argument: &Range<usize>| match source.literal(argument) {
            Some(text) => Mark::Text(text.to_owned()),
            None if is_sent(argument) => Mark::made_of_input(),
            None => Mark::Unknown,
        };
        let asked = Asked {
            class,
            method,
            given: call.args.iter().map(mark).collect(),
            plain: Vec::new(),
            absent: Vec::new(),
            checked: Vec::new(),
            made_with: Vec::new(),
            role: self.unit.role,
            public: self.unit.public,
            answers: false,
            names_tables: self.part.names_tables,
        };
        let gets_input = asked.given.iter().any(Mark::holds_input);
        Some(Ran { tokens: call.tokens.clone(), followed: follow.follow(asked, self.part.levels), gets_input })
    }

    /// The method of a utility class a call is in.
    fn place(&self, call: &Call) -> Option<Place<'_>> {
        if self.part.place.is_some() {
            return self.part.place;
        }
        let class = self.part.class?;
        let methods = &self.part.follow?.library.classes[class].methods;
        methods.iter().find(|method| method.body.contains(&call.tokens.start)).map(|method| place_of(class, method))
    }

    /// The call of a method on the instance a call makes, with where it ends : `new Wallets(g).give(…)`, and
    /// `(new Wallets(g)).give(…)`.
    pub(super) fn call_on_made(&self, call: &Call) -> Option<(Call, usize)> {
        let mut start = call.tokens.start;
        let mut end = call.tokens.end;
        if start.checked_sub(1).is_some_and(|before| self.source.tokens[before].is_name("new")) {
            start -= 1;
        }
        if let Some(open) = start.checked_sub(1).filter(|open| self.source.tokens[*open].is("(")) {
            let is_called = open.checked_sub(1).is_some_and(|before| {
                let before = &self.source.tokens[before];
                before.kind == Kind::Ident
                    && !["return", "await", "yield", "throw", "in", "of", "case"].contains(&before.text.as_str())
            });
            if self.source.closing(open) == end && !is_called {
                end += 1;
            }
        }
        let after = self.source.call_after(end)?;
        let end = after.tokens.end;
        Some((after, end))
    }

    /// What the instance a method is called on holds.
    fn fields_of_holder(&self, follow: &Follow<'_>, call: &Call, class: usize) -> Vec<(String, Mark)> {
        let Some(holder) = call.holder.as_deref() else {
            return if self.part.place.is_some_and(|place| place.class == class) {
                self.part.made_with.to_vec()
            } else {
                Vec::new()
            };
        };
        if ["this", "super"].contains(&holder) {
            return self.part.made_with.to_vec();
        }
        let arguments = self.part.names.made_with(holder);
        // The arguments are where the instance is made : in this part of the code, or in the constructor of the class.
        let given: Vec<Mark> = arguments
            .iter()
            .map(|argument| {
                if self.part.within.contains(&argument.start) || self.part.place.is_none() {
                    self.mark(argument)
                } else {
                    let is_g = self
                        .source
                        .chain_at(argument.start)
                        .is_some_and(|chain| chain.path == [self.source.root.as_str()]);
                    if is_g { Mark::Root } else { Mark::Unknown }
                }
            })
            .collect();
        if given.is_empty() {
            return Vec::new();
        }
        let of_type = follow.library.classes[class].methods.iter().find_map(|method| method.holder.clone());
        of_type.map(|of_type| follow.fields(class, &of_type, &given)).unwrap_or_default()
    }

    fn follow_one(
        &self,
        follow: &Follow<'_>,
        class: usize,
        method: usize,
        arguments: &[Range<usize>],
        made_with: Vec<(String, Mark)>,
        tokens: Range<usize>,
    ) -> Ran {
        let parameters = &follow.library.classes[class].methods[method].parameters;
        let mut given = vec![Mark::Unknown; parameters.len()];
        let mut checked = Vec::new();
        let mut plain = Vec::new();
        let mut absent = Vec::new();
        for (at, argument) in arguments.iter().enumerate() {
            if let Some(place) = given.get_mut(at) {
                *place = match &parameters[at] {
                    Parameter::Name(name) => self.as_an_address(name, argument, self.mark(argument)),
                    Parameter::Keys(_) => self.mark(argument),
                };
                if place.is_a_part_of_the_request() && self.is_a_text_of_the_caller(argument, tokens.start) {
                    checked.push(at);
                }
                if let Some(of) = follow.use_of(class, method, at) {
                    let keys = self.plain_keys(argument, place, of, &[]);
                    plain.extend(keys.into_iter().map(|keys| (at, keys)));
                    let missing = self.what_is_missing_of(argument, follow.asked_of(class, method, at));
                    absent.extend(missing.into_iter().map(|(keys, missing)| (at, keys, missing)));
                }
            }
        }
        // `find(g)` : what is not handed over is not there.
        if !arguments.iter().any(|one| self.source.is_punct(one.start, "...")) {
            let is_asked = |at: &usize| !follow.asked_of(class, method, *at).is_empty();
            absent.extend(
                (arguments.len()..parameters.len()).filter(is_asked).map(|at| (at, Vec::new(), Missing::Undefined)),
            );
        }
        // What a method never looks at makes no other call of it.
        for (at, mark) in given.iter_mut().enumerate() {
            let plain: Vec<&[String]> =
                plain.iter().filter(|(of, _)| *of == at).map(|(_, keys)| keys.as_slice()).collect();
            let is_used = follow.use_of(class, method, at);
            *mark = is_used.map_or_else(Mark::default, |of| std::mem::take(mark).for_a_use(of, &plain));
        }
        // (Beside nothing else a plain key says nothing.)
        plain.retain(|(at, _)| matches!(given[*at], Mark::Object(_)));
        checked.retain(|at| given[*at] != Mark::Unknown);
        let answers = self.part.answers && self.is_given_back(tokens.start);
        let (role, public) = (self.unit.role, self.is_open_to_anybody_at(tokens.start));
        let gets_input = arguments.iter().any(|argument| self.tainted(argument))
            || given.iter().chain(made_with.iter().map(|(_, mark)| mark)).any(Mark::holds_input);
        let names_tables = self.part.names_tables;
        let asked =
            Asked { class, method, given, plain, absent, checked, made_with, role, public, answers, names_tables };
        Ran { tokens, followed: follow.follow(asked, self.part.levels), gets_input }
    }

    /// What a method asks for of something it is given, and is not there : the value itself, or some of its keys.
    fn what_is_missing_of(&self, value: &Range<usize>, asked: &[Vec<String>]) -> Vec<(Vec<String>, Missing)> {
        let mut found: Vec<(Vec<String>, Missing)> = Vec::new();
        for path in asked {
            let is_known = found.iter().any(|(known, _)| path.starts_with(known));
            let missing =
                || (0..=path.len()).find_map(|to| Some((path[..to].to_vec(), self.is_missing(value, &path[..to])?)));
            if !is_known {
                found.extend(missing());
            }
        }
        found
    }

    /// The keys of an object a method reads whose values the code shows, and which hold nothing the rules look for : `shopId` of
    /// `{ userId: me, shopId: settings.shop }`, and of `{ userId: me }`. What nobody says of any other key the method has to take as
    /// the rest of the object.
    fn plain_keys(&self, value: &Range<usize>, mark: &Mark, of: &Use, above: &[String]) -> Vec<Vec<String>> {
        let Mark::Object(known) = mark else { return Vec::new() };
        if !(mark.holds_input() || mark.holds_person() || mark.holds_own_row() || mark.holds_a_new_row()) {
            return Vec::new();
        }
        let mut found = Vec::new();
        for (key, below) in &of.keys {
            let path: Vec<String> = above.iter().chain(std::iter::once(key)).cloned().collect();
            match of_a_key(known, key) {
                Some(Mark::Text(_)) => found.push(path),
                Some(mark) => found.extend(self.plain_keys(value, &mark, below, &path)),
                None if self.under_a_value(value, &path).is_shown() => found.push(path),
                None => {}
            }
        }
        found
    }

    /// Whether what a call gives is a part of what this code gives back.
    pub(super) fn is_given_back(&self, start: usize) -> bool {
        let is_the_call = |chain: &Chain| chain.tokens.start == start;
        let mut names: Vec<String> = Vec::new();
        for _ in 0..2 {
            for assignment in &self.assignments {
                if flow::holds(self.source, &assignment.value, &names, &is_the_call, &|_| false) {
                    for name in self.source.names_given(assignment) {
                        push_once(&mut names, &name);
                    }
                }
            }
        }
        self.returned_values().iter().any(|range| flow::holds(self.source, range, &names, &is_the_call, &|_| false))
    }

    /// The values this code gives back.
    pub(super) fn returned_values(&self) -> Vec<Range<usize>> {
        if self.part.is_value {
            return vec![self.part.within.clone()];
        }
        let mut returned = self.source.returned_in(&self.part.within);
        returned.retain(|value| !self.never_runs(value.start));
        returned
    }

    /// What is known of a value.
    fn mark(&self, value: &Range<usize>) -> Mark {
        self.mark_in(value, 0)
    }

    fn mark_in(&self, value: &Range<usize>, level: usize) -> Mark {
        let value = self.source.skip_casts(value);
        if value.is_empty() {
            return Mark::Unknown;
        }
        if let Some(text) = self.source.literal(&value) {
            return Mark::Text(text.to_owned());
        }
        if level < 3
            && let Some(entries) = self.source.entries(&value)
        {
            return self.object(&entries, level);
        }
        // `Object.assign({}, find, { userId: me })`
        if level < 3
            && let Some(object) = self.object_of_several(&value, level)
        {
            return object;
        }
        // `isRoot(g) ? g.req.body.userId : personId(g)`
        if self.is_whom_a_right_lets_name(&value) {
            return Mark::made_of_the_person();
        }
        // `about.shopId` of an object of the code : what stands there.
        if let Some(mark) = self.mark_under(&value, level) {
            return mark;
        }
        if level < 3
            && let Some(last) = self.given_last(&value)
        {
            return self.mark_in(&last, level + 1);
        }
        // `shop.note = g.req.body.note; await Shops.save(g, shop);`
        if self.is_changed(&value)
            && let Some(object) = self.object_under_a_name(&value, level)
        {
            return object;
        }
        self.mark_as_made(&value, level)
    }

    /// The same for a name without what its object gets later.
    fn mark_as_made(&self, value: &Range<usize>, level: usize) -> Mark {
        let value = value.clone();
        // `user._id`, once a secret of that row was compared, or its owner. (The name of a row which was found by something of
        // the request stands for a part of the request.)
        if self.is_only_of_an_own_row(&value) {
            return self.mark_of_an_own_row(&value);
        }
        if let Some(chain) = self.source.chain_at(value.start).filter(|chain| self.is_whole(chain, &value)) {
            match &chain.tail {
                // `saved._id` : given by the database.
                Tail::Path if self.is_a_new_key(&chain) => return Mark::of_a_new_row(),
                _ if self.is_the_key_of_a_new_row(&value) => return Mark::of_a_new_row(),
                Tail::Path if chain.path.len() == 1 && chain.path[0] == self.source.root => return Mark::Root,
                // (The other columns of such a row say nothing.)
                Tail::Path if self.is_a_path_of(&chain.path, KEPT) => {
                    let is_kept = self.is_kept(&value);
                    return if is_kept {
                        self.mark_of_a_kept_row(&value)
                    } else {
                        self.address_in_a_row(&value).unwrap_or_default()
                    };
                }
                Tail::Path if chain.path[0] == self.source.root => {
                    return Mark::Path(chain.path[1..].iter().take(LONGEST_PATH).cloned().collect()).in_short();
                }
                Tail::Path if chain.path.len() == 1 => {
                    if let Some(text) = self.constants.get(&chain.path[0]) {
                        return Mark::Text(text.clone());
                    }
                }
                _ => {}
            }
        }
        if let Some(ran) = self.ran.iter().find(|ran| ran.tokens.start == value.start && ran.tokens.end >= value.end) {
            return ran.followed.gives.mark.clone();
        }
        if let Some((_, mark)) =
            self.local.iter().find(|(tokens, _)| tokens.start == value.start && tokens.end >= value.end)
        {
            return mark.clone();
        }
        // `scope(find)` of a function in the code
        if level < 3
            && let Some((_, given)) = self.given_by_a_function(&value)
        {
            let mark = self.mark_of_values(&given, level + 1);
            if mark != Mark::Unknown {
                return mark;
            }
        }
        // `JSON.parse(g.req.query.find)` : what the caller sent, read.
        if self.is_request_value(&value) {
            return Mark::Path(["req", "body", "*"].map(str::to_owned).to_vec());
        }
        // An object with several things in it, or a list of them : each by its key.
        if let Some(object) = self.object_at(&value).or_else(|| self.object_of_a_call(&value, level)) {
            return self.with_its_new_key(object, &value);
        }
        if let Some(object) = self.object_under_a_name(&value, level) {
            return object;
        }
        // `let find = { userId: me }; if (body.shop) find = { userId: me, shop: body.shop };` : the person's, whatever else it has.
        if let Some(filter) = self.filter_of_the_person(&value) {
            return filter;
        }
        if self.tainted(&value) {
            return self.what_is_sent_in(&value);
        }
        if self.is_about(&value, &self.person, &self.scoped) {
            // `const find = {}; if (body.mine) find.userId = me;`
            return if self.is_left_out_by_the_caller(&value) { Mark::Unknown } else { Mark::made_of_the_person() };
        }
        if self.is_of_an_own_row(&value) {
            return self.mark_of_an_own_row(&value);
        }
        // `String(saved._id)` (Not the address of a row which goes along with a new secret : `{ endpoint: bucket.endpoint, key }`.)
        if self.is_of_a_new_row(&value) {
            return self.address_in_a_row(&value).unwrap_or_else(Mark::of_a_new_row);
        }
        // `Shops.withLock(g, g.req.body.id, async (shop) => Shops.update(g, shop._id, …))`
        if self.is_chosen_by_the_caller(&value) {
            return self.of_a_row_they_chose(&value).unwrap_or_else(Mark::chosen_by_input);
        }
        if self.is_kept(&value) {
            return self.mark_of_a_kept_row(&value);
        }
        self.address_in_a_row(&value).unwrap_or_default()
    }

    /// What is known of what stands under the keys a chain takes of an object of the code, when the code shows all of it.
    fn mark_under(&self, value: &Range<usize>, level: usize) -> Option<Mark> {
        let chain = self.source.chain_at(value.start).filter(|chain| chain.tail == Tail::Path)?;
        let under = Some(&chain)
            .filter(|chain| level < 3 && self.is_all_of(chain, value))
            .and_then(|chain| self.under(chain))?;
        // `const input = g.req.body; input.userId = me;` : the person, unless the caller can take their place.
        let (name, _) = self.name_and_keys(&chain)?;
        let is_changed =
            || self.puts().of_a_name(&name).any(|put| !put.is_one_more && (put.is_filled || !put.keys.is_empty()));
        // (A row is known by its name.)
        if !(self.is_made_here(&name) || is_changed()) {
            return None;
        }
        if self.is_about_the_person(value) {
            // (What a call made of the person and of something sent : `Object.fromEntries([['shopId', body.shopId], ['userId', me]])`.)
            let is_of_nobody = |held: &Held| {
                let call = self.source.chain_at(self.source.skip_casts(&held.value).start);
                let is_a_call = call.as_ref().is_some_and(|call| matches!(call.tail, Tail::Call { .. }));
                let is_known = |call: &Arc<Chain>| {
                    self.is_of_api_maker(&call.path) || self.ran.iter().any(|ran| ran.tokens.start == call.tokens.start)
                };
                !held.keys.is_empty() && held.path.is_none() && is_a_call && !call.as_ref().is_some_and(is_known)
            };
            if under.held.iter().any(is_of_nobody) && self.tainted(value) {
                return None;
            }
            if self.is_left_out_by_the_caller(value) {
                return Some(self.what_is_sent_in(value));
            }
            let is_the_person = self.is_about(value, &self.person, &self.scoped);
            return Some(if is_the_person { Mark::made_of_the_person() } else { self.mark_of_an_own_row(value) });
        }
        let is_told = !(under.is_open || under.is_cut || under.is_untold) && under.paths.is_empty();
        if !is_told || under.held.is_empty() {
            return None;
        }
        // (`about.url` of `{ url: hook.url }` is what the scan says of `hook.url`.)
        let of_one = |held: &Held| match &held.said {
            Some(said) if *said != *value => Some(self.mark_in(said, level + 1)),
            _ => self.mark_of_held(held).map(Mark::in_short),
        };
        let marks: Vec<(usize, Mark)> =
            under.held.iter().map(|held| Some((held.value.start, of_one(held)?))).collect::<Option<_>>()?;
        let values = marks.len();
        Some(self.mark_of_all(marks, values)).filter(|mark| *mark != Mark::Unknown)
    }

    /// What is known of an object which is put together of several : `Object.assign({}, find, { userId: me })`, `array_merge($a, $b)`.
    fn object_of_several(&self, value: &Range<usize>, level: usize) -> Option<Mark> {
        let first = self.source.at(value.start).filter(|first| first.kind == Kind::Ident);
        let layers = first.and_then(|_| self.layers_of(value))?;
        let mut keys: Vec<(String, Mark)> = Vec::new();
        for layer in layers {
            let Layer::All(value) = layer else { return None };
            self.put_all_of(&mut keys, &value, level + 1);
        }
        Some(match keys.as_slice() {
            [] => Mark::Unknown,
            [(key, _)] if key == "*" => keys.remove(0).1,
            _ => Mark::Object(keys),
        })
    }

    /// Puts the keys of an object into what is known of another one, of `...(isOpen ? { open: true } : {})` the ones of both.
    fn put_all_of(&self, keys: &mut Vec<(String, Mark)>, value: &Range<usize>, level: usize) {
        let Some(values) = self.one_of_several(&self.bare(value)).filter(|_| level < 4) else {
            return put_under(keys, &[], self.mark_in(value, level), true);
        };
        let mut more = Vec::new();
        for value in &values {
            self.put_all_of(&mut more, value, level + 1);
        }
        // `...(g.req.body.mine ? { userId: me } : {})`
        if more.iter().any(|(_, mark)| mark.is_theirs()) && self.is_left_out_by_the_caller(value) {
            more.retain(|(_, mark)| !mark.is_theirs());
        }
        put_under(keys, &[], Mark::Object(more), true);
    }

    /// Whether a value is a name whose object gets something more here than it was made with.
    fn is_changed(&self, value: &Range<usize>) -> bool {
        let is_a_name = value.len() == 1 && self.source.tokens[value.start].kind == Kind::Ident;
        is_a_name && {
            let name = norm(&self.source.tokens[value.start].text);
            let is_more = |put: &Put| !put.is_all() && !put.is_one_more;
            self.puts().of_a_name(&name).any(is_more)
                || self.puts_which_count(&name, value.start).into_iter().any(is_more)
        }
    }

    /// What a name was given last, when it held something else before : `let who = g.req.body.userId; who = me;`.
    fn given_last(&self, value: &Range<usize>) -> Option<Range<usize>> {
        let name = self.name_alone(value)?;
        if self.puts().of_a_name(&name).filter(|put| put.is_all()).count() < 2 {
            return None;
        }
        let counting = self.puts_which_count(&name, value.start);
        let [last] = counting.as_slice() else { return None };
        let is_it = last.is_all() && last.taken.is_empty() && !(last.is_one_more || last.has_default);
        (is_it && self.puts().arguments_of(&name).is_empty()).then(|| last.value.clone())
    }

    /// An address a row holds which the code read, with its column : `hook.url` of `Sender.post(g, hook.url, …)`. Who wrote the row
    /// says where it leads.
    fn address_in_a_row(&self, value: &Range<usize>) -> Option<Mark> {
        let (column, table) = self.column_of_an_address(value)?;
        Some(Mark::of_a_row(&["req", KEPT], self.as_told(table).as_deref(), Some(column)))
    }

    /// A row the code has, or its key, which the caller did not choose. With the table when it is all of a row : an address in it is
    /// one somebody wrote there.
    fn mark_of_a_kept_row(&self, value: &Range<usize>) -> Mark {
        Mark::of_a_row(&["req", KEPT], self.table_of_a_row(value).as_deref(), self.column_it_was(value)).in_short()
    }

    /// The column a name stands for which was taken out of a row : `const { url } = hook;`.
    fn column_it_was(&self, value: &Range<usize>) -> Option<String> {
        let name = self.source.at(value.start).filter(|name| name.kind == Kind::Ident && value.len() == 1)?;
        self.column_taken_as(&norm(&name.text))
    }

    /// A table as a mark names it.
    fn as_told(&self, table: Option<String>) -> Option<String> {
        table.filter(|_| self.part.names_tables)
    }

    /// The table of a row, for a value which is a name of one or a part of what the code was handed. None for a column of it.
    fn table_of_a_row(&self, value: &Range<usize>) -> Option<String> {
        let chain = self.source.chain_at(value.start)?;
        if let Some(table) = table_of_a_path(&chain.path) {
            let is_all_of_it = chain.path.last().is_some_and(|last| last.starts_with(OF_A_TABLE));
            return is_all_of_it.then(|| table.to_owned());
        }
        let first = norm(&self.source.tokens[chain.tokens.start].text);
        let known = self.rows_of_tables();
        let (_, table) = known.iter().find(|(name, _)| *name == first && chain.tokens.len() == 1)?;
        self.as_told(table.clone())
    }

    /// What this code hands to the functions it is given, when it is the same everywhere : the row of `work(shop)` in
    /// `withLock(g, id, work)`.
    fn what_it_hands_on(&self) -> Option<Mark> {
        let is_given = |name: &str| self.part.parameters.iter().flatten().any(|parameter| parameter == name);
        let is_one = |call: &&Call| call.path.is_empty() && is_given(&call.method);
        let of_calls =
            self.calls.iter().filter(is_one).filter_map(|call| call.args.first()).map(|first| self.mark(first));
        // `return this.withLock(g, id, work);`
        let passes_one_on = |ran: &&Ran| {
            let is_one = |arg: &Range<usize>| arg.len() == 1 && is_given(&norm(&self.source.tokens[arg.start].text));
            self.calls.iter().any(|call| call.tokens == ran.tokens && call.args.iter().any(is_one))
        };
        let of_others = self.ran.iter().filter(passes_one_on).filter_map(|ran| ran.followed.gives.hands_on.clone());
        let mut marks = of_calls.chain(of_others);
        let first = marks.next().filter(|mark| *mark != Mark::Unknown && *mark != Mark::Root)?;
        marks.all(|mark| mark == first).then_some(first)
    }

    /// The names the functions of this code get what a method hands them by : `shop` of
    /// `Shops.withLock(g, id, async (shop) => …)`, and `userId` of one which takes it apart.
    fn names_of_what_is_handed_on(&self) -> Vec<(String, Mark)> {
        let mut found = Vec::new();
        for ran in &self.ran {
            let Some(mark) = &ran.followed.gives.hands_on else { continue };
            let Some(call) = self.calls.iter().find(|call| call.tokens == ran.tokens) else { continue };
            for (name, key) in self.source.first_names_in(call) {
                let mark = match (&key, mark) {
                    (None, mark) => mark.clone(),
                    (Some(key), Mark::Object(keys)) => of_a_key(keys, key).unwrap_or_default(),
                    (Some(key), Mark::Path(path)) => {
                        Mark::Path(path.iter().chain(std::iter::once(key)).cloned().collect()).in_short()
                    }
                    _ => Mark::Unknown,
                };
                if mark != Mark::Unknown {
                    found.push((name, mark));
                }
            }
        }
        found
    }

    /// The same for a value which is given a name of an address (`{ url: `${base}/events` }`, the parameter `url` of a method), when
    /// nothing else is known of it.
    fn as_an_address(&self, name: &str, value: &Range<usize>, mark: Mark) -> Mark {
        let of: &[&str] = match &mark {
            _ if !sounds_like_an_address(name) => return mark,
            Mark::Unknown => &["req", KEPT],
            mark if mark.is_at(&["req", KEPT]) => &["req", KEPT],
            mark if *mark == Mark::chosen_by_input() || mark.is_at(&["req", CHOSEN, ROW]) => &["req", CHOSEN, ROW],
            _ => return mark,
        };
        match self.stored_address(value) {
            Some(Stored { table, column: Some(column) }) => {
                Mark::of_a_row(of, self.as_told(table).as_deref(), Some(column))
            }
            _ => mark,
        }
    }

    /// The column of a row an address stands in, and its table when it is known, for a value which speaks of one : by the name of a
    /// column, or by a text with `://`. (A column by another name is found where the row itself is handed over.)
    fn column_of_an_address(&self, value: &Range<usize>) -> Option<(String, Option<String>)> {
        let speaks_of_one = value.clone().any(|at| {
            let token = &self.source.tokens[at];
            match token.kind {
                Kind::Ident => sounds_like_an_address(&norm(&token.text)),
                Kind::Str => token.text.contains("://"),
                _ => false,
            }
        });
        let Stored { table, column } = speaks_of_one.then(|| self.stored_address(value))??;
        Some((column?, table))
    }

    /// Something of a row the caller chose, with the column when it is one, or is made of one : `hook`, `hook.url`,
    /// `https://${hook.host}`.
    fn of_a_row_they_chose(&self, value: &Range<usize>) -> Option<Mark> {
        let of = |table: Option<String>, column: Option<String>| {
            Mark::of_a_row(&["req", CHOSEN, ROW], table.as_deref(), column)
        };
        let is_a_row = value.len() == 1 && self.rows.contains(&norm(&self.source.tokens[value.start].text));
        // `return g.sys.db.query({ …, find });`, `(await this.find(g, { _id: id }))[0]`
        if is_a_row {
            return Some(of(self.table_of_a_row(value), self.column_it_was(value)));
        }
        let is_there = |tokens: &Range<usize>| value.start <= tokens.start && tokens.end <= value.end + 1;
        let mut of_db = self.calls_of_db().filter(|(_, method)| READS.contains(method) && *method != "count");
        if let Some((call, _)) = of_db.find(|(call, _)| is_there(&call.tokens)) {
            return Some(of(self.as_told(self.table_of_a_read(call)), None));
        }
        if let Some(ran) = self.ran.iter().find(|ran| ran.followed.gives.is_a_row && is_there(&ran.tokens)) {
            return Some(of(self.as_told(ran.followed.gives.table.clone()), None));
        }
        let (column, table) = self.column_of_an_address(value)?;
        Some(of(self.as_told(table), Some(column)))
    }

    /// What a value holds of what the caller sent : a text of theirs, one which can not lead an address elsewhere, or none.
    fn what_is_sent_in(&self, value: &Range<usize>) -> Mark {
        let of = |what: &str| Mark::Path(vec!["req".to_owned(), what.to_owned()]);
        match (self.sends_a_text(value, &[]), self.sends_a_text(value, flow::CLEANS_AN_ADDRESS)) {
            (false, _) => self.of_a_row_they_chose(value).unwrap_or_else(Mark::chosen_by_input),
            (true, false) => of(QUOTED),
            (true, true) if self.has_a_host_of_the_code(value) => of(HOSTED),
            _ => Mark::made_of_input(),
        }
    }

    /// The keys of an object a method is handed which hold a text of the caller of the API. None for one nothing is known of.
    pub(super) fn keys_with_a_sent_text(&self, value: &Range<usize>) -> Option<Vec<String>> {
        let Some(Mark::Object(keys)) = self.object_at(value) else { return None };
        let holds_a_text = |mark: &Mark| match mark {
            Mark::Path(path) => {
                path.first().is_some_and(|first| first == "req")
                    && path.get(1).is_some_and(|of| {
                        [MADE, QUOTED, HOSTED].contains(&of.as_str()) || REQUEST_INPUTS.contains(&of.as_str())
                    })
            }
            other => other.holds_input(),
        };
        Some(keys.into_iter().filter(|(_, mark)| holds_a_text(mark)).map(|(key, _)| key).collect())
    }

    /// What is known of the keys of an object a name holds, or a key of one : `query`, `quote.lines`. (A row of a list is known
    /// by what is known of each.)
    fn object_at(&self, value: &Range<usize>) -> Option<Mark> {
        let chain = self.source.chain_at(value.start)?;
        // The value of a callback is what its method is called on : `quote.lines` of `quote.lines.map(…)`.
        let is_called_on = chain.tokens.end > value.end && matches!(chain.tail, Tail::Call { .. });
        let is_all =
            is_called_on || (chain.tail == Tail::Path && self.source.significant(chain.tokens.end) >= value.end);
        let path: Vec<&String> = chain.path.iter().filter(|part| *part != "*").collect();
        let root = self.root();
        let below: Vec<(&[String], &[String])> = self
            .source
            .given
            .iter()
            .filter(|(at, to)| {
                at.len() > path.len()
                    && at.iter().zip(&path).all(|(part, wanted)| part == *wanted)
                    && to.first().is_some_and(|first| first == root)
            })
            .map(|(at, to)| (&at[path.len()..], &to[1..]))
            .collect();
        (is_all && !path.is_empty() && !below.is_empty()).then(|| object_of(&below))
    }

    /// Something of a row of the person. An address with it in it whose host stands in the code leads nowhere else.
    fn mark_of_an_own_row(&self, value: &Range<usize>) -> Mark {
        let own = ["req", "auth", OWN];
        match self.column_of_an_address(value) {
            Some((column, table)) => Mark::of_a_row(&own, self.as_told(table).as_deref(), Some(column)),
            None if self.has_a_host_of_the_code(value) && self.stored_address(value).is_none() => {
                Mark::of_a_row(&own, None, Some(HOSTED.to_owned()))
            }
            None => Mark::of_a_row(&own, self.table_of_a_row(value).as_deref(), None),
        }
    }

    /// What is known of a filter a name holds which has the person in it on every way, and something of the caller too.
    fn filter_of_the_person(&self, value: &Range<usize>) -> Option<Mark> {
        let is_a_name = value.len() == 1 && self.source.tokens[value.start].kind == Kind::Ident;
        if !is_a_name || !self.tainted(value) || !self.keeps_to_the_person(value, 0) {
            return None;
        }
        let name = norm(&self.source.tokens[value.start].text);
        let made = self.assignments.iter().find(|one| self.gives_all_to(one, &name))?;
        let columns = self.columns_of_the_person(&made.value, 1);
        let mut keys: Vec<(String, Mark)> =
            columns.into_iter().map(|column| (column, Mark::made_of_the_person())).collect();
        keys.push(("*".to_owned(), self.what_is_sent_in(value)));
        Some(Mark::Object(keys))
    }

    /// What is known of a row, with its key when the code made it a moment ago : the database gave it that one, whatever was saved.
    fn with_its_new_key(&self, object: Mark, value: &Range<usize>) -> Mark {
        let is_a_new_row = value.len() == 1 && self.created.contains(&norm(&self.source.tokens[value.start].text));
        match object {
            Mark::Object(mut keys) if is_a_new_row => {
                let of_the_tables =
                    self.context.tables.iter().filter_map(|table| table.primary_key.as_deref()).map(norm);
                for key in std::iter::once("id".to_owned()).chain(of_the_tables) {
                    if !keys.iter().any(|(known, _)| *known == key) {
                        keys.push((key, Mark::of_a_new_row()));
                    }
                }
                Mark::Object(keys)
            }
            object => object,
        }
    }

    /// What is known of the objects a list holds which a call makes of another one : `rows.map((row) => ({ id: row._id }))`, or
    /// takes out of it (`rows.filter(…)`).
    fn object_of_a_call(&self, value: &Range<usize>, level: usize) -> Option<Mark> {
        const LEAVES_THEM: [&str; 9] =
            ["at", "concat", "filter", "find", "reverse", "slice", "sort", "toreversed", "tosorted"];
        let is_it = |chain: &Chain| level < 3 && chain.tokens.end <= value.end && self.is_whole(chain, value);
        let chain = self.source.chain_at(value.start).filter(|chain| is_it(chain))?;
        let Tail::Call { method, args, .. } = &chain.tail else { return None };
        if chain.path.is_empty() || self.is_of_api_maker(&chain.path) {
            return None;
        }
        let mark = if method == "map" {
            let (body, is_value) = self.source.body_of_a_function(args.first()?)?;
            let returned = if is_value {
                // (`(row) => ({ id: row._id })`)
                vec![self.without_its_brackets(&body)?]
            } else {
                let returned = self.source.returned_in(&body);
                returned.into_iter().filter(|value| !self.is_in_a_function_of(value.start, &body)).collect()
            };
            // (Not from the start again : `b.map((row) => a.x)`, where `a.x` is what `b.map(…)` gives.)
            self.mark_of_values(&returned, level + 1)
        } else if LEAVES_THEM.contains(&method.as_str()) {
            let first = args.first().map_or(chain.tokens.end, |first| first.start);
            let name = (chain.tokens.start..first).rev().find(|at| {
                self.source.tokens[*at].kind == Kind::Ident && norm(&self.source.tokens[*at].text) == *method
            })?;
            self.object_at(&(chain.tokens.start..self.source.significant_before(name)?))?
        } else {
            return None;
        };
        matches!(mark, Mark::Object(_)).then_some(mark)
    }

    /// What is known of a list by what is put into it : `rows.push({ license, months })`.
    fn mark_of_a_list(&self, name: &str) -> Option<Mark> {
        let of_it = |assignment: &&Assignment| self.gives_all_to(assignment, name);
        let (put, made): (Vec<&Assignment>, Vec<&Assignment>) =
            self.assignments.iter().filter(of_it).partition(|assignment| assignment.is_put_into);
        // (`const rows = [];`)
        let is_empty = |assignment: &&Assignment| {
            let value = self.source.skip_casts(&assignment.value);
            value.is_empty()
                || (self.source.is_punct(value.start, "[") && self.source.arguments(value.start).is_empty())
        };
        if !made.iter().all(is_empty) {
            return None;
        }
        let mut marks = put.iter().map(|assignment| self.mark(&assignment.value));
        let first = marks.next().filter(|mark| matches!(mark, Mark::Object(_)))?;
        marks.all(|mark| mark == first).then_some(first)
    }

    /// What is known of an object which is made under a name, and of what gets into it afterwards : `const order = { userId, note };`,
    /// `order.shopId = g.req.body.shopId;`, `Object.assign(order, g.req.body)`. A row too, once it gets something of its own here.
    fn object_under_a_name(&self, value: &Range<usize>, level: usize) -> Option<Mark> {
        let name = self.source.at(value.start).filter(|name| name.kind == Kind::Ident && value.len() == 1)?;
        let name = norm(&name.text);
        if level > 1 {
            return None;
        }
        let counting = self.which_count(&name, value.start);
        let puts = counting.iter().filter(|counts| counts.counts()).map(|counts| (self.put_of(counts), counts));
        let puts = puts.filter(|(put, _)| !put.is_one_more);
        let (made, later): (Vec<_>, Vec<_>) = puts.partition(|(put, _)| put.is_all());
        let is_all = later.is_empty();
        let mut is_known = !made.is_empty();
        let mut ways: Vec<(usize, Vec<(String, Mark)>)> = Vec::with_capacity(made.len());
        for (put, _) in made {
            let (keys, is_shown) = self.keys_as_made(&name, value, put, is_all, level)?;
            is_known &= is_shown;
            ways.push((put.value.start, keys));
        }
        let mut keys = self.keys_of_one_of(ways)?;
        for (put, counts) in later {
            // (`if (isAdmin(g)) find.userId = body.userId;`)
            if counts.runs.iter().any(|from| self.runs_behind(*from, &self.guarded)) {
                continue;
            }
            if put.is_filled && put.keys.is_empty() {
                self.put_all_of(&mut keys, &put.value, level + 1);
                continue;
            }
            let mark = self.mark_in(&put.value, level + 1);
            // (What goes into one of several objects : only what the caller sent counts for each of them.)
            if !(counts.is_sure || mark.holds_input()) {
                continue;
            }
            // `about.userId = me;`, whatever stood there before
            let is_plain = !put.is_filled && put.by.is_none();
            if let [key] = put.keys.as_slice()
                && is_plain
                && counts.in_any_case
                && counts.is_sure
            {
                keys.retain(|(known, _)| known != key);
            }
            let is_named_by_them = put.by.as_ref().is_some_and(|key| self.tainted(key));
            put_under(&mut keys, &put.keys, mark, put.is_filled || is_named_by_them);
        }
        // `if (g.req.body.mine) find.userId = me;` : not theirs, unless the caller wants it.
        keys.retain(|(key, mark)| {
            key == "*"
                || !mark.is_theirs()
                || !self.name_loses_the_person(&name, std::slice::from_ref(key), value.start, 0)
        });
        match keys.as_slice() {
            [] => is_known.then_some(Mark::Unknown),
            [(key, _)] if key == "*" => Some(keys.remove(0).1),
            _ => Some(Mark::Object(keys)),
        }
    }

    /// What is known of the keys of an object by what its name was given, and whether the code shows that it is one. `is_all` : it gets
    /// nothing more later.
    fn keys_as_made(
        &self,
        name: &str,
        value: &Range<usize>,
        made: &Put,
        is_all: bool,
        level: usize,
    ) -> Option<(Vec<(String, Mark)>, bool)> {
        let value_of_it = self.bare(&made.value);
        let entries = self.source.entries(&value_of_it).filter(|entries| made.taken.is_empty() && !entries.is_empty());
        // (`const about = mine;` : another name of an object the code made.)
        let is_another_name = || {
            let other = self.name_alone(&value_of_it).filter(|_| made.taken.is_empty());
            other.is_some_and(|other| other != name && self.is_made_here(&other))
        };
        let is_made_here = self.is_made_here(name) || is_another_name();
        let is_put_together = || self.layers_of(&value_of_it).is_some_and(|layers| !layers.is_empty());
        if is_all && !(made.taken.is_empty() && (is_put_together() || is_another_name())) {
            return None;
        }
        let mark = match entries {
            Some(entries) => self.object(&entries, level + 1),
            None if is_made_here => self.mark_in(&value_of_it, level + 1),
            // (A row is what the scan knows of it by its name.)
            None if is_all => self.mark_in(&value_of_it, level + 1),
            None => self.mark_as_made(value, level + 1),
        };
        let keys = match mark {
            Mark::Object(keys) => keys,
            whole @ Mark::Path(_) => vec![("*".to_owned(), whole)],
            Mark::Unknown => Vec::new(),
            _ => return None,
        };
        let is_known = is_made_here || !keys.is_empty();
        Some((keys, is_known))
    }

    /// The keys of an object which is one of several, each with where it is made : what the caller may say of one of them counts.
    fn keys_of_one_of(&self, mut made: Vec<(usize, Vec<(String, Mark)>)>) -> Option<Vec<(String, Mark)>> {
        if made.len() < 2 {
            return made.pop().map(|(_, keys)| keys);
        }
        let mut names: Vec<&String> = Vec::new();
        for (key, _) in made.iter().flat_map(|(_, keys)| keys) {
            if !names.contains(&key) {
                names.push(key);
            }
        }
        let of_all = |key: &String| {
            let marks = made.iter().map(|(at, keys)| (*at, of_a_key(keys, key).unwrap_or_default())).collect();
            (key.clone(), self.mark_of_all(marks, made.len()))
        };
        Some(names.into_iter().map(of_all).filter(|(_, mark)| *mark != Mark::Unknown).collect())
    }

    /// What is known of an object. One which only holds what the caller sent is what the caller sent.
    fn object(&self, entries: &[Entry], level: usize) -> Mark {
        if let [only] = entries
            && only.key.is_none()
        {
            return self.mark_in(&only.value, level + 1);
        }
        let mut keys: Vec<(String, Mark)> = Vec::new();
        for entry in entries {
            let mark = self.mark_in(&entry.value, level + 1);
            let mark = self.as_an_address(entry.key.as_deref().unwrap_or_default(), &entry.value, mark);
            match (&entry.key, mark) {
                // `find: { licenseKey: drawn }` : a secret the code made up finds nobody's row.
                (Some(key), Mark::Unknown)
                    if self.is_a_credential(None, key, None) && self.is_something(&entry.value) =>
                {
                    keys.push((key.clone(), Mark::of_a_new_row()));
                }
                (_, Mark::Unknown) => {}
                // A secret the code made sure of here : the method it is given to finds a row by a text.
                (Some(key), mark)
                    if mark.is_a_part_of_the_request()
                        && self.is_a_credential(None, key, None)
                        && self.is_a_text_of_the_caller(&entry.value, entry.value.start) =>
                {
                    keys.push((key.clone(), Mark::made_of_input()));
                }
                (Some(key), mark) => keys.push((key.clone(), mark)),
                // `...g.req.body` among other keys : what stands before it may be the caller's then.
                (None, _) => self.put_all_of(&mut keys, &entry.value, level + 1),
            }
        }
        // `{ ...row, _id: String(row._id) }` : a row all the same.
        if let Some((_, filled @ Mark::Path(of))) = keys.iter().find(|(key, _)| key == "*") {
            let is_of_the_same = |mark: &Mark| {
                matches!(mark, Mark::Path(path) if path.len() > 1 && of.len() > 1 && path[1] == of[1]
                    && (of[1] != "auth" || path.get(2) == of.get(2)))
            };
            // (`{ ...g.shared, note }` : a path of one word says nothing.)
            let is_a_word = of.get(1).is_some_and(|word| [CHOSEN, KEPT].contains(&word.as_str()))
                || filled.is_at(&["req", "auth", OWN]);
            if is_a_word && keys.iter().all(|(_, mark)| is_of_the_same(mark)) {
                return filled.clone().in_short();
            }
        }
        if keys.is_empty() { Mark::Unknown } else { Mark::Object(keys) }
    }

    /// Whether a chain is all of a value, or the value given a default or a type : `x as T`, `x ?? {}`.
    fn is_whole(&self, chain: &Chain, value: &Range<usize>) -> bool {
        chain.tokens.end >= value.end
            || self.source.at(chain.tokens.end).is_some_and(|after| {
                ["??", "?:", "||", "!", ";", ")"].iter().any(|punct| after.is(punct))
                    || after.is_name("as")
                    || after.is_name("or")
            })
    }

    /// What is known of something a followed call gives, by the keys which are taken of it : `userId` of `Access.who(g)`.
    pub(super) fn mark_of_a_call_under(&self, value: &Range<usize>, keys: &[String]) -> Option<Mark> {
        let is_it = |tokens: &Range<usize>| tokens.start == value.start && tokens.end >= value.end;
        let of_a_method = self.ran.iter().find(|ran| is_it(&ran.tokens)).map(|ran| &ran.followed.gives.mark);
        let given =
            of_a_method.or_else(|| self.local.iter().find(|(tokens, _)| is_it(tokens)).map(|(_, mark)| mark))?;
        let mut mark = given.clone();
        for key in keys {
            mark = match &mark {
                Mark::Object(known) => of_a_key(known, key)?,
                Mark::Path(path) => Mark::Path(path.iter().chain(std::iter::once(key)).cloned().collect()).in_short(),
                _ => return None,
            };
        }
        Some(mark)
    }

    /// The names which are given the result of a call that was followed, with what it holds.
    fn results(&self) -> Vec<(String, Mark)> {
        let mut found = Vec::new();
        // A row which was saved holds what was saved : `saved.userId` is the `userId` of `saveData`.
        for (call, _) in self.calls_of_db().filter(|(_, method)| *method == "savesingleormultiple") {
            let Some(data) = self.value_of_key(&self.call_with_builders(call), "savedata") else { continue };
            let mark @ Mark::Object(_) = self.mark(&data) else { continue };
            let holds_it =
                |of: &&Assignment| of.value.start <= call.tokens.start && call.tokens.end <= of.value.end + 1;
            for assignment in self.assignments.iter().filter(|one| holds_it(one) && !self.takes_keys(one)) {
                if let [name] = self.source.names_given(assignment).as_slice() {
                    found.push((name.clone(), mark.clone()));
                }
            }
        }
        // `const query = { userId: me, open: true };` : what is known of the keys of an object the code makes and never changes.
        for assignment in &self.assignments {
            let names = self.source.names_given(assignment);
            let [name] = names.as_slice() else { continue };
            let is_an_object = self.source.entries(&assignment.value).is_some_and(|entries| entries.len() > 1);
            if !is_an_object || self.takes_keys(assignment) || self.is_given_more(name, assignment) {
                continue;
            }
            let mark = self.mark(&assignment.value);
            if matches!(mark, Mark::Object(_))
                && (mark.holds_person() || mark.holds_own_row() || mark.holds_a_new_row())
            {
                found.push((name.clone(), mark));
            }
        }
        found.extend(self.parameters_of_the_functions());
        found.extend(self.names_of_the_parts_of_lists());
        found.extend(self.names_of_what_is_handed_on());
        // `let userId = Access.id(g); if (body.userId) userId = body.userId;` : not the person alone.
        let is_sent_too = |name: &str, mark: &Mark, but: &Assignment| {
            (mark.holds_person() || mark.holds_own_row())
                && self.assignments.iter().any(|other| {
                    other.value != but.value
                        && self.source.names_given(other).iter().any(|given| given == name)
                        && self.tainted(&other.value)
                })
        };
        let of_methods = self.ran.iter().map(|ran| (&ran.tokens, &ran.followed.gives.mark));
        for (tokens, mark) in of_methods.chain(self.local.iter().map(|(tokens, mark)| (tokens, mark))) {
            if *mark == Mark::Unknown {
                continue;
            }
            for assignment in &self.assignments {
                let value = self.source.skip_casts(&assignment.value);
                if value.start != tokens.start || tokens.end < value.end {
                    continue;
                }
                // `const { userId, role: is } = AccessUtils.who(g)` : each by its key.
                let taken = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
                if let Mark::Object(keys) = mark
                    && assignment.name.is_none()
                    && !taken.is_empty()
                {
                    for (key, name) in taken {
                        let mark = keys.iter().find(|(known, _)| *known == norm(&key)).map(|(_, mark)| mark);
                        if let Some(mark) = mark.filter(|mark| !is_sent_too(&norm(&name), mark, assignment)) {
                            found.push((norm(&name), mark.clone()));
                        }
                    }
                } else if let [name] = self.source.names_given(assignment).as_slice()
                    && !is_sent_too(name, mark, assignment)
                {
                    found.push((name.clone(), mark.clone()));
                }
            }
        }
        found
    }

    /// The names which hold a list of objects, one of its rows, or a part of one, each with what is known of it : `rows` of
    /// `rows.push({ license, months })`, `row` of `for (const row of rows)`, `license` of `rows.map(({ license }) => …)` and of
    /// `const { license } = rows[0];`.
    fn names_of_the_parts_of_lists(&self) -> Vec<(String, Mark)> {
        let is_worth_it = |mark: &Mark| mark.holds_person() || mark.holds_own_row() || mark.holds_a_new_row();
        let mut found: Vec<(String, Mark)> = Vec::new();
        for assignment in &self.assignments {
            if assignment.is_put_into {
                let name = assignment.name.clone().unwrap_or_default();
                let is_known = found.iter().any(|(known, _)| *known == name);
                let mark = if is_known { None } else { self.mark_of_a_list(&name) };
                found.extend(mark.filter(is_worth_it).map(|mark| (name, mark)));
                continue;
            }
            let value = self.source.skip_casts(&assignment.value);
            let mark = self.object_at(&value).or_else(|| self.object_of_a_call(&value, 0));
            let Some(mark) = mark.filter(is_worth_it) else { continue };
            let Mark::Object(keys) = &mark else { continue };
            let taken = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
            let of_key = |key: &str| of_a_key(keys, key);
            if let (Some(key), Some(name)) = (&assignment.key, &assignment.name) {
                found.extend(of_key(key).map(|mark| (name.clone(), mark)));
            } else if !taken.is_empty() && assignment.name.is_none() {
                found.extend(taken.iter().filter_map(|(key, name)| Some((norm(name), of_key(&norm(key))?))));
            } else if let [name] = self.source.names_given(assignment).as_slice()
                && !self.is_given_more(name, assignment)
            {
                found.push((name.clone(), mark));
            }
        }
        found
    }

    /// Whether a name is given another value too, or one of its keys is : `query.userId = g.req.body.userId`.
    fn is_given_more(&self, name: &str, but: &Assignment) -> bool {
        self.assignments.iter().any(|other| {
            other.value != but.value
                && (self.source.names_given(other).iter().any(|given| given == name)
                    || other.chain.as_ref().is_some_and(|chain| {
                        chain.tokens.len() > 1 && norm(&self.source.tokens[chain.tokens.start].text) == name
                    }))
        })
    }

    /// What is known of the values a code gives back : on one way what the caller sent and on another one something else, the
    /// first which holds that.
    fn mark_of_what_is_given(&self, returned: &[Range<usize>]) -> Mark {
        self.mark_of_values(returned, 0)
    }

    /// The same for the values one thing may have.
    fn mark_of_values(&self, returned: &[Range<usize>], level: usize) -> Mark {
        let marks = returned.iter().map(|value| (value.start, self.mark_in(value, level))).collect();
        self.mark_of_all(marks, returned.len())
    }

    /// One mark for the ones of several values, each with where the value stands.
    fn mark_of_all(&self, marks: Vec<(usize, Mark)>, values: usize) -> Mark {
        let marks: Vec<(usize, Mark)> = marks.into_iter().filter(|(_, mark)| *mark != Mark::Unknown).collect();
        // `if (isRoot(g) && requested) return requested; return personId(g);` : whom a right lets the person name is as good as
        // the person.
        let gives_the_person = marks.iter().any(|(_, mark)| mark.holds_person());
        let marks: Vec<Mark> = marks
            .into_iter()
            .map(|(at, mark)| {
                let is_one = matches!(mark, Mark::Path(_)) && mark.holds_input();
                let is_let = is_one && gives_the_person && self.runs_behind(at, &self.guarded);
                if is_let { Mark::made_of_the_person() } else { mark }
            })
            .collect();
        marks
            .iter()
            .find(|mark| mark.holds_input())
            .or_else(|| marks.iter().find(|mark| mark.holds_person()))
            .or_else(|| marks.iter().find(|mark| mark.holds_own_row()))
            .or_else(|| marks.first().filter(|_| marks.len() == values))
            .cloned()
            .unwrap_or_default()
    }

    /// What the functions of the code itself give where they are called : `const { environment } = await allowed(g, body);`.
    /// (Their calls of utility classes are followed with the ones of the code.)
    fn know_the_functions(&mut self) {
        let of_the_file = self.source.methods().iter().filter(|function| function.holder.is_none());
        // (Each by its name, its body, and whether that is the value it gives.)
        let mut functions: Vec<(String, Range<usize>, bool)> =
            of_the_file.map(|function| (norm(&function.name), function.body.clone(), function.is_value)).collect();
        // `const access = async () => ({ endpoint: bucket.endpoint, … });` in a function : the ones which put an address together.
        let of_an_address = |(_, body, is_value): &(String, Range<usize>, bool)| {
            let entries = self.source.entries(&self.source.skip_casts(body)).filter(|_| *is_value).unwrap_or_default();
            entries.iter().any(|entry| entry.key.as_deref().is_some_and(sounds_like_an_address))
        };
        functions.extend(self.source.functions_inside(&self.assignments).into_iter().filter(of_an_address));
        *self.sent_names.borrow_mut() = KnownTexts::default();
        self.local = Vec::new();
        for call in self.calls.iter().filter(|call| call.path.is_empty()) {
            let of_it =
                functions.iter().find(|(name, body, _)| *name == call.method && !body.contains(&call.tokens.start));
            let Some((_, body, is_value)) = of_it else { continue };
            let returned = if *is_value {
                vec![body.clone()]
            } else {
                let returned = self.source.returned_in(body);
                returned.into_iter().filter(|value| !self.is_in_a_function_of(value.start, body)).collect()
            };
            let mark = self.mark_of_what_is_given(&returned);
            if mark != Mark::Unknown {
                self.local.push((call.tokens.clone(), mark));
            }
        }
    }

    /// The names of the parameters of the functions of the code which get the person or a row of their own, wherever they are
    /// called : `async function welcome(g, userId) { … }`, `await welcome(g, String(user._id));`.
    fn parameters_of_the_functions(&self) -> Vec<(String, Mark)> {
        let mut found: Vec<(String, Mark)> = Vec::new();
        for (function, parameters) in self.source.functions.iter() {
            let calls: Vec<&Call> =
                self.calls.iter().filter(|call| call.path.is_empty() && call.method == *function).collect();
            for (at, parameter) in parameters.iter().enumerate() {
                let is_used_elsewhere =
                    self.assignments.iter().any(|one| self.source.names_given(one).contains(parameter))
                        || self
                            .source
                            .functions
                            .iter()
                            .any(|(other, names)| other != function && names.contains(parameter));
                if is_used_elsewhere {
                    continue;
                }
                // (`answer(g, false, null)` : nothing is nobody's.)
                let is_nothing = |arg: &&Range<usize>| {
                    let value = self.source.skip_casts(arg);
                    value.len() == 1 && NOTHING.contains(&self.source.tokens[value.start].text.as_str())
                };
                let given = calls.iter().filter_map(|call| call.args.get(at)).filter(|arg| !is_nothing(arg));
                let mut marks = given.map(|arg| self.mark(arg));
                let Some(first) = marks.next() else { continue };
                let is_known = first.holds_person() || first.holds_own_row() || first.holds_a_new_row();
                if is_known && !first.holds_input() && marks.all(|mark| mark == first) {
                    found.push((parameter.clone(), first));
                }
            }
        }
        found
    }

    /// What this code gives back.
    fn gives(&self) -> Gives {
        let returned = self.returned_values();
        let secret_names = self.secret_names();
        // (`return this;`, not what a method of it gives : `return this.find(g, { _id: id });`.)
        let is_itself = |value: &Range<usize>| {
            let chain = self.source.chain_at(self.source.skip_casts(value).start);
            chain.is_some_and(|chain| {
                chain.tail == Tail::Path && matches!(chain.path.as_slice(), [only] if only == "this")
            })
        };
        let is_known = !returned.is_empty() && !returned.iter().any(is_itself);
        // (Not what a function inside gives back : `rows.map((row) => { return row.id; })`.)
        let given_back: Vec<Range<usize>> = returned
            .iter()
            .filter(|value| self.part.is_value || !self.is_in_a_function_of(value.start, &self.part.within))
            .cloned()
            .collect();
        // (`return withLock(g, () => { return row; });` : what the function inside gives counts where nothing else is known.)
        let mark = match self.mark_of_what_is_given(&given_back) {
            Mark::Unknown => self.mark_of_what_is_given(&returned),
            mark => mark,
        };
        // `return g.sys.db.query(…)`
        let holds_one =
            |calls: &[Range<usize>], range: &Range<usize>| calls.iter().any(|call| range.contains(&call.start));
        let reads: Vec<Range<usize>> = self
            .calls_of_db()
            .filter(|(_, method)| READS.contains(method))
            .map(|(call, _)| call.tokens.clone())
            .collect();
        let gives_a_row = |holds: &dyn Fn(&Range<usize>) -> bool, of: fn(&Gives) -> bool| {
            self.gives_a_row(&given_back, holds, of) || self.gives_a_row(&returned, holds, of)
        };
        Gives {
            table: self.only_table_it_reads(),
            hands_on: self.what_it_hands_on(),
            mark: if mark == Mark::Root { Mark::Unknown } else { mark },
            secret: returned.iter().any(|range| self.holds_a_secret(range, &secret_names)),
            secret_keys: self.keys_with_a_secret(&given_back, &secret_names),
            sent_text: is_known.then(|| returned.iter().any(|range| self.sends_a_text(range, &[]))),
            sent_address: is_known
                .then(|| returned.iter().any(|range| self.sends_a_text(range, flow::CLEANS_AN_ADDRESS))),
            is_read: is_known,
            is_a_row: gives_a_row(
                &|range| self.source.names_any(range, &self.rows) || holds_one(&reads, range),
                |gives| gives.is_a_row,
            ),
            is_one_row: self.gives_one_row(&given_back),
            proven: gives_a_row(
                &|range| self.is_of_an_own_row_there(range) || holds_one(&self.proving, range),
                |gives| gives.proven,
            ),
            proves: self.own.iter().any(|row| !row.is_given),
            nearly: None,
            checks_own: self.checks_own,
            created: gives_a_row(
                &|range| self.source.names_any(range, &self.created) || holds_one(&self.creating, range),
                |gives| gives.created,
            ),
            signs_in: !self.known.is_empty(),
            checks_the_sender: !self.signed.is_empty(),
            refuses_others: self.refuses_others(),
            only_throws: self.only_throws(),
            own_parameters: self.own_parameters(),
            tells_a_right: self.tells_a_right(&given_back),
            tells_own: self.tells_own(&given_back),
            reads_person: self.reads_person,
            checks_person: self.checks_person,
            caller_check: if self.unit.role == Role::CustomApi || self.unit.public {
                self.caller_check()
            } else {
                CallerCheck::default()
            },
        }
    }

    /// The table of the rows this code reads, when all of them are of one.
    fn only_table_it_reads(&self) -> Option<String> {
        let of_db = self.calls_of_db().filter(|(_, method)| READS.contains(method));
        let of_db = of_db.map(|(call, _)| self.table_of_a_read(call));
        let of_methods = self.ran.iter().map(|ran| &ran.followed.gives).filter(|gives| gives.is_a_row);
        let mut tables = of_db.chain(of_methods.map(|gives| gives.table.clone()));
        let first = tables.next()??;
        tables.all(|table| table.as_ref() == Some(&first)).then_some(first)
    }

    /// The keys of the objects these values are which hold a secret of the account.
    fn keys_with_a_secret(&self, returned: &[Range<usize>], names: &[String]) -> Option<Vec<String>> {
        let mut keys = Vec::new();
        for value in returned {
            for entry in self.source.entries(&self.source.skip_casts(value))? {
                if self.holds_a_secret(&entry.value, names) {
                    push_once(&mut keys, &norm(entry.key.as_deref()?));
                }
            }
        }
        (!returned.is_empty()).then_some(keys)
    }

    /// Whether a value names a row which is the caller's own, where that is proven : `return user.code === code ? user : null`.
    fn is_of_an_own_row_there(&self, range: &Range<usize>) -> bool {
        self.own.iter().any(|row| {
            range
                .clone()
                .any(|at| self.source.names_any(&(at..at + 1), &row.names) && self.runs_behind(at, &row.behind))
        })
    }

    /// Whether what this code gives back is a row `holds` is true for, or one a method gives, or nothing.
    fn gives_a_row(
        &self,
        returned: &[Range<usize>],
        holds: &dyn Fn(&Range<usize>) -> bool,
        of: fn(&Gives) -> bool,
    ) -> bool {
        let is_nothing = |range: &Range<usize>| {
            let value = self.source.skip_casts(range);
            value.is_empty() || (value.len() == 1 && NOTHING.contains(&self.source.tokens[value.start].text.as_str()))
        };
        let given: Vec<&Range<usize>> = returned.iter().filter(|range| !is_nothing(range)).collect();
        !given.is_empty()
            && given.iter().all(|range| {
                holds(range) && !self.source.tokens[self.source.skip_casts(range).start].is("{")
                    || self.ran.iter().any(|ran| range.contains(&ran.tokens.start) && of(&ran.followed.gives))
            })
    }

    /// What the rules found in a method of a class, and in the methods it calls, for the code which calls it.
    fn told_in_the_class(&mut self, class: usize, label: &str) -> Followed {
        let mut followed = Followed::default();
        for issue in std::mem::take(&mut self.issues) {
            let way = vec![(label.to_owned(), issue.line)];
            followed.issues.push(Deep { issue, way, class });
        }
        for (ran, deep) in self.found_deep() {
            let mut way = vec![(label.to_owned(), self.source.line_of(ran.tokens.start))];
            way.extend(deep.way);
            followed.issues.push(Deep { way, ..deep });
        }
        // One issue per rule and place, however many ways lead there.
        let mut seen: Vec<(&str, usize, usize)> = Vec::new();
        followed.issues.retain(|deep| {
            let key = (deep.issue.rule, deep.class, deep.issue.line);
            let is_new = !seen.contains(&key);
            seen.push(key);
            is_new
        });
        for ran in &self.ran {
            followed.cut |= ran.followed.cut;
            for name in &ran.followed.not_followed {
                push_once(&mut followed.not_followed, name);
            }
        }
        followed
    }

    /// The issues in the methods this code calls, as they weigh for it : what it checks itself counts.
    pub(super) fn found_deep(&self) -> Vec<(Ran, Deep)> {
        let mut found = Vec::new();
        for ran in &self.ran {
            for deep in &ran.followed.issues {
                let mut deep = deep.clone();
                let at = ran.tokens.start;
                match deep.issue.rule {
                    "CODE_ID_FROM_REQUEST" if self.reads_person_at(at) => continue,
                    "CODE_OWNER_FROM_REQUEST" if self.checks_person_at(at) => continue,
                    "CODE_OWNER_FROM_REQUEST" if self.reads_person => deep.issue.weighs_less(READS_THE_PERSON),
                    "CODE_OWNED_ROWS_UNSCOPED"
                        if self.opens_every_row_at(at)
                            || (deep.issue.only_reads
                                && (self.is_checked_for_its_owner(&ran.tokens)
                                    || (!deep.issue.names_whose && self.is_only_asked_about(&ran.tokens)))) =>
                    {
                        continue;
                    }
                    "CODE_OWNED_ROWS_UNSCOPED" if self.checks_person_at(at) => {
                        deep.issue.weighs_less(CHECKS_THE_PERSON);
                    }
                    _ => {}
                }
                found.push((ran.clone(), deep));
            }
        }
        found
    }

    /// Tells the issues found in the methods this code calls, at the calls.
    pub(super) fn told_at_the_calls(&mut self) {
        // One finding per rule and line is told : the worst of them.
        let mut found = self.found_deep();
        found.sort_by_key(|(_, deep)| std::cmp::Reverse(badness(deep.issue.severity)));
        for (ran, deep) in found {
            let line = self.source.line_of(ran.tokens.start);
            let here = if self.unit.name.is_empty() {
                format!("line {line}")
            } else {
                format!("{}, line {line}", self.unit.name)
            };
            let way: Vec<String> = std::iter::once(here)
                .chain(deep.way.iter().map(|(label, line)| format!("{label}, line {line}")))
                .collect();
            let (label, line_there) = deep.way.last().cloned().unwrap_or_default();
            let fingerprint_there = deep.issue.fingerprint.clone();
            let itself = (deep.issue.rule == "CODE_SSRF").then(|| Box::new(deep.issue.clone()));
            let there = deep.issue;
            let attack = self.attack_with(ran.tokens.start, ran.tokens.end);
            let issue = self.found(
                there.rule,
                there.severity,
                ran.tokens.start,
                ran.tokens.end,
                format!("{} ({label})", there.title),
                format!("{} This happens in {label}, line {line_there}, which this code calls.", there.description),
                there.remediation,
            );
            issue.fingerprint =
                am_crypto::hash::sha1_hex(format!("{}|{label}|{fingerprint_there}", issue.fingerprint).as_bytes())
                    .chars()
                    .take(12)
                    .collect();
            issue.evidence.extend(there.evidence.into_iter().filter(|(label, _)| label != "Language"));
            issue.evidence.push(("Way".to_owned(), way.join(" → ")));
            issue.evidence.push(("Code there".to_owned(), there.snippet));
            // (The part of the request is the one of this code : the class only knows what it is given.)
            issue.attack = match there.rule {
                "CODE_SSRF" if there.attack.is_some() => Some(attack),
                _ => there.attack,
            };
            issue.suggested = there.suggested;
            issue.stored = there.stored;
            issue.itself = itself;
            issue.there = Some(There { class: deep.class, line: line_there, column: there.column });
        }
    }

    /// The methods which got what the caller sent and could not be read, on the ways of this code.
    pub(super) fn not_followed(&self) -> Vec<String> {
        let mut found = Vec::new();
        for ran in &self.ran {
            for name in &ran.followed.not_followed {
                push_once(&mut found, name);
            }
        }
        found
    }
}

/// The table a path of a row names : `hooks` of `g.req.*kept.*of hooks.url`.
pub(super) fn table_of_a_path(path: &[String]) -> Option<&str> {
    path.iter().find_map(|part| part.strip_prefix(OF_A_TABLE))
}

/// Whether a name is one people give to an address : `url`, `webhookUrl`, `api_host`.
pub(super) fn sounds_like_an_address(name: &str) -> bool {
    const WORDS: [&str; 10] =
        ["address", "callback", "domain", "endpoint", "host", "href", "link", "uri", "url", "webhook"];
    WORDS.iter().any(|word| name.contains(word))
}

/// The name of a parameter which has one.
fn name_of(parameter: &Parameter) -> Option<String> {
    match parameter {
        Parameter::Name(name) => Some(name.clone()),
        Parameter::Keys(_) => None,
    }
}

/// Puts something under a path of keys of an object nobody made whole yet. What the caller sent stays, whichever way the code takes ;
/// so does what is known when nothing is known of what comes. `is_filled` : it is an object whose keys all go in, or the caller names
/// the key.
fn put_under(keys: &mut Vec<(String, Mark)>, path: &[String], mark: Mark, is_filled: bool) {
    let replaces = |known: &Mark, mark: &Mark| *mark != Mark::Unknown && !known.holds_input();
    if let [first, rest @ ..] = path
        && first != "*"
    {
        let at = keys.iter().position(|(known, _)| known == first);
        if rest.is_empty() && !is_filled {
            match at {
                Some(at) if replaces(&keys[at].1, &mark) => keys[at].1 = mark,
                None if mark != Mark::Unknown => keys.push((first.clone(), mark)),
                _ => {}
            }
            return;
        }
        let known = at.map(|at| keys.remove(at).1).or_else(|| of_a_key(keys, first)).unwrap_or_default();
        let mut below = match known {
            Mark::Object(below) => below,
            Mark::Unknown => Vec::new(),
            whole => vec![("*".to_owned(), whole)],
        };
        put_under(&mut below, rest, mark, is_filled);
        if !below.is_empty() {
            keys.push((first.clone(), Mark::Object(below)));
        }
        return;
    }
    match mark {
        Mark::Object(more) if is_filled => {
            // (Its `*` first : its own keys say more.)
            let (all, own): (Vec<_>, Vec<_>) = more.into_iter().partition(|(key, _)| key == "*");
            for (_, mark) in all {
                put_under(keys, &[], mark, true);
            }
            for (key, mark) in own {
                put_under(keys, &[key], mark, false);
            }
        }
        Mark::Unknown | Mark::Root | Mark::Text(_) => {}
        mark => {
            // The caller names the keys : each of them may be theirs now.
            if is_filled && mark.holds_input() {
                for (key, known) in keys.iter_mut().filter(|(key, known)| key != "*" && !known.holds_input()) {
                    *known = below_a_key(&mark, key);
                }
            }
            match keys.iter_mut().find(|(key, _)| key == "*") {
                Some((_, known)) if replaces(known, &mark) => *known = mark,
                Some(_) => {}
                None => keys.push(("*".to_owned(), mark)),
            }
        }
    }
}

/// What stands under a key of something.
fn below_a_key(mark: &Mark, key: &str) -> Mark {
    match mark {
        Mark::Path(path) => {
            Mark::Path(path.iter().cloned().chain(std::iter::once(key.to_owned())).collect()).in_short()
        }
        Mark::Object(keys) => of_a_key(keys, key).unwrap_or_default(),
        mark => mark.clone(),
    }
}

/// The path of some keys of what a parameter is given, by the names the method has for it.
fn path_below(parameter: &Parameter, keys: &[String]) -> Option<Vec<String>> {
    match parameter {
        Parameter::Name(name) => Some(std::iter::once(name).chain(keys).cloned().collect()),
        Parameter::Keys(taken) => {
            let (first, rest) = keys.split_first()?;
            let (_, local) = taken.iter().find(|(key, _)| key == first)?;
            Some(std::iter::once(local).chain(rest).cloned().collect())
        }
    }
}

fn place_of(class: usize, method: &Method) -> Place<'_> {
    Place { class, holder: method.holder.as_deref() }
}

/// How bad a severity is.
fn badness(severity: &str) -> usize {
    ["INFO", "LOW", "MEDIUM", "HIGH", "CRITICAL"].iter().position(|known| *known == severity).unwrap_or(0)
}

fn push_once(names: &mut Vec<String>, name: &str) {
    if !names.iter().any(|known| known == name) {
        names.push(name.to_owned());
    }
}

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;
