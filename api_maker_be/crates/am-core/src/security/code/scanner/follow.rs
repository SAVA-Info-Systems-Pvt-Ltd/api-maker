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
use super::super::methods::{Method, Parameter};
use super::*;

/// How many methods a way goes through.
const MOST_LEVELS: usize = 5;
/// How many methods are read for a report : an account far beyond what people write ends here.
const MOST_READ: usize = 60_000;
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
    fn holds_input(&self) -> bool {
        match self {
            Self::Path(path) => {
                path.len() >= 2
                    && path[0] == "req"
                    && ([MADE, CHOSEN].contains(&path[1].as_str()) || REQUEST_INPUTS.contains(&path[1].as_str()))
            }
            Self::Object(keys) => keys.iter().any(|(_, mark)| mark.holds_input()),
            _ => false,
        }
    }

    /// Whether the value holds the person.
    fn holds_person(&self) -> bool {
        self.is_at(&["req", "auth"])
            || matches!(self, Self::Object(keys) if keys.iter().any(|(_, mark)| mark.holds_person()))
    }

    fn made_of_input() -> Self {
        Self::Path(vec!["req".to_owned(), MADE.to_owned()])
    }

    /// What depends on the input, and holds no text of it : a number, one of the values of the code.
    fn chosen_by_input() -> Self {
        Self::Path(vec!["req".to_owned(), CHOSEN.to_owned()])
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
    /// What the instance it is called on was made with, by the names of its fields.
    made_with: Vec<(String, Mark)>,
    /// The role of the code which calls it.
    role: Role,
    public: bool,
    /// Whether what it gives back is the answer of the API.
    answers: bool,
}

/// What a method gives back, and what it does with the person.
#[derive(Debug, Clone, Default)]
pub(super) struct Gives {
    /// What it gives back.
    pub mark: Mark,
    /// Whether that holds a secret of the account.
    pub secret: bool,
    /// Whether that holds a text the caller wrote. `None` when it is not known : the method gives nothing back, or the
    /// instance itself.
    pub sent_text: Option<bool>,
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

/// A call of a method of a utility class in a code.
#[derive(Debug, Clone)]
pub(super) struct Ran {
    /// The tokens of the call, from the start of what it is called on.
    pub tokens: Range<usize>,
    pub followed: Rc<Followed>,
}

impl Ran {
    /// Whether the call gives what the caller sent as it is.
    pub(super) fn gives_a_part_of_the_request(&self) -> bool {
        matches!(&self.followed.gives.mark, Mark::Path(path) if path.len() > 1 && path[0] == "req" && REQUEST_INPUTS.contains(&path[1].as_str()))
    }

    pub(super) fn gives_input(&self) -> bool {
        self.followed.gives.mark.holds_input()
    }

    /// Whether what the call gives holds a text the caller wrote.
    pub(super) fn gives_a_sent_text(&self) -> bool {
        self.followed.gives.sent_text == Some(true)
    }

    /// Whether the call was read whole, and gives nothing of the text it got.
    pub(super) fn keeps_the_text(&self) -> bool {
        let followed = &self.followed;
        followed.gives.sent_text == Some(false) && !followed.cut && followed.not_followed.is_empty()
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
}

impl<'l> Follow<'l> {
    /// Follows calls into these classes.
    #[must_use]
    pub fn new(library: &'l Library<'l>, context: &'l Context) -> Self {
        Self { library, context, known: RefCell::default(), open: RefCell::default(), read: Cell::new(0) }
    }

    /// The classes.
    #[must_use]
    pub fn library(&self) -> &'l Library<'l> {
        self.library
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
        if levels >= MOST_LEVELS || self.read.get() >= MOST_READ || self.open.borrow().contains(&asked) {
            return Rc::new(Followed { cut: true, ..Followed::default() });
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
            source: Source { aliases: HashMap::new(), given: Vec::new(), ..class.source.clone() },
            constants: class.constants.clone(),
            input_names: Vec::new(),
            person_names: Vec::new(),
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
        seen.source.add_aliases_of(&method.body);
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
        };
        let label = self.library.label(asked.class, asked.method);
        let read = read(&unit, self.context, seen, &part, |scanning| {
            scanning.of_the_request();
            scanning.told_in_the_class(asked.class, &label)
        });
        let Read { result: mut followed, gives } = read;
        followed.gives = gives;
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
pub(super) struct Seen<'c> {
    pub source: Source<'c>,
    pub constants: HashMap<String, String>,
    /// The names of objects which hold what the caller sent, and of the ones which hold the person.
    pub input_names: Vec<String>,
    pub person_names: Vec<String>,
}

impl Seen<'_> {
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
                if mark.holds_person() {
                    push_once(&mut self.person_names, name);
                }
            }
        }
    }

    /// Says what the keys of an object at a path hold.
    fn keys(&mut self, at: &[String], mark: &Mark) {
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
            self.keys(&path, mark);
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
                    let mark = given.iter().find(|(name, _)| name == key).map(|(_, mark)| mark.clone());
                    self.bind(local, &mark.unwrap_or_default());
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
                self.input_names.iter().chain(&self.person_names).any(|known| known == name)
                    || !(mark.holds_input() || mark.holds_person())
            }
        }
    }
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
    // What a call gives can be handed to the next one : as long as that teaches something, up to three times.
    let mut rounds = 0;
    loop {
        let learned = {
            let mut scanning = Scanning::of(unit, context, &seen, part);
            scanning.ran = scanning.follow_calls();
            let mut learned = scanning.results();
            learned.retain(|(name, mark)| !seen.knows(name, mark));
            if learned.is_empty() || rounds == 2 {
                scanning.prepare();
                let gives = scanning.gives();
                let result = rules(&mut scanning);
                return Read { result, gives };
            }
            learned
        };
        for (name, mark) in learned {
            seen.bind(&name, &mark);
        }
        rounds += 1;
    }
}

impl Scanning<'_> {
    /// The calls of the methods of utility classes, each followed.
    fn follow_calls(&self) -> Vec<Ran> {
        let Some(follow) = self.part.follow.filter(|follow| follow.library.has(self.unit.family)) else {
            return Vec::new();
        };
        let library = follow.library;
        let mut found = Vec::new();
        for call in &self.calls {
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
                    found.push(Ran { tokens: call.tokens.clone(), followed: Rc::new(followed) });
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
            made_with: Vec::new(),
            role: self.unit.role,
            public: self.unit.public,
            answers: false,
        };
        Some(Ran { tokens: call.tokens.clone(), followed: follow.follow(asked, self.part.levels) })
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
        for (at, argument) in arguments.iter().enumerate() {
            if let Some(place) = given.get_mut(at) {
                *place = self.mark(argument);
            }
        }
        let answers = self.part.answers && self.is_given_back(tokens.start);
        let asked = Asked { class, method, given, made_with, role: self.unit.role, public: self.unit.public, answers };
        Ran { tokens, followed: follow.follow(asked, self.part.levels) }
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
        self.source.returned_in(&self.part.within)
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
        if let Some(chain) = self.source.chain_at(value.start).filter(|chain| self.is_whole(chain, &value)) {
            match &chain.tail {
                Tail::Path if chain.path.len() == 1 && chain.path[0] == self.source.root => return Mark::Root,
                Tail::Path if chain.path[0] == self.source.root => {
                    return Mark::Path(chain.path[1..].iter().take(LONGEST_PATH).cloned().collect());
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
        // `JSON.parse(g.req.query.find)` : what the caller sent, read.
        if self.is_request_value(&value) {
            return Mark::Path(["req", "body", "*"].map(str::to_owned).to_vec());
        }
        if self.tainted(&value) {
            return if self.sends_a_text(&value, &[]) { Mark::made_of_input() } else { Mark::chosen_by_input() };
        }
        if self.is_about_the_person(&value) {
            return Mark::made_of_the_person();
        }
        Mark::Unknown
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
            match (&entry.key, mark) {
                (_, Mark::Unknown) => {}
                (Some(key), mark) => keys.push((key.clone(), mark)),
                (None, Mark::Object(inner)) => keys.extend(inner),
                // `...g.req.body` among other keys.
                (None, mark) => keys.push(("*".to_owned(), mark)),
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

    /// The names which are given the result of a call that was followed, with what it holds.
    fn results(&self) -> Vec<(String, Mark)> {
        let mut found = Vec::new();
        for ran in &self.ran {
            let mark = &ran.followed.gives.mark;
            if *mark == Mark::Unknown {
                continue;
            }
            for assignment in &self.assignments {
                let value = self.source.skip_casts(&assignment.value);
                if value.start != ran.tokens.start || ran.tokens.end < value.end {
                    continue;
                }
                match self.source.names_given(assignment).as_slice() {
                    [name] => found.push((name.clone(), mark.clone())),
                    names => {
                        // `const { userId, role } = AccessUtils.who(g)` : each by its key.
                        let Mark::Object(keys) = mark else { continue };
                        for name in names {
                            if let Some((_, mark)) = keys.iter().find(|(key, _)| key == name) {
                                found.push((name.clone(), mark.clone()));
                            }
                        }
                    }
                }
            }
        }
        found
    }

    /// What this code gives back.
    fn gives(&self) -> Gives {
        let returned = self.returned_values();
        let secret_names = self.secret_names();
        let marks: Vec<Mark> =
            returned.iter().map(|value| self.mark(value)).filter(|mark| *mark != Mark::Unknown).collect();
        // What the caller sent on one way and something else on the other : the first which holds it.
        let mark = marks
            .iter()
            .find(|mark| mark.holds_input())
            .or_else(|| marks.iter().find(|mark| mark.holds_person()))
            .or_else(|| marks.first().filter(|_| marks.len() == returned.len()))
            .cloned()
            .unwrap_or_default();
        let is_itself = |value: &Range<usize>| {
            let chain = self.source.chain_at(self.source.skip_casts(value).start);
            chain.is_some_and(|chain| matches!(chain.path.as_slice(), [only] if only == "this"))
        };
        let is_known = !returned.is_empty() && !returned.iter().any(is_itself);
        Gives {
            mark: if mark == Mark::Root { Mark::Unknown } else { mark },
            secret: returned.iter().any(|range| self.holds_a_secret(range, &secret_names)),
            sent_text: is_known.then(|| returned.iter().any(|range| self.sends_a_text(range, &[]))),
            reads_person: self.reads_person,
            checks_person: self.checks_person,
            caller_check: if self.unit.public { self.caller_check() } else { CallerCheck::default() },
        }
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
                match deep.issue.rule {
                    "CODE_ID_FROM_REQUEST" if self.reads_person => continue,
                    "CODE_OWNER_FROM_REQUEST" if self.checks_person => continue,
                    "CODE_OWNER_FROM_REQUEST" if self.reads_person => deep.issue.weighs_less(READS_THE_PERSON),
                    "CODE_OWNED_ROWS_UNSCOPED" if self.checks_person => deep.issue.weighs_less(CHECKS_THE_PERSON),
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
            let there = deep.issue;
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
            issue.attack = there.attack;
            issue.suggested = there.suggested;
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
