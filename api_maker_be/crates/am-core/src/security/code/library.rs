//! The utility classes of an account, and what a call of its code runs in them : which class and which method. The scan of
//! a code goes on there with what the call hands over ([`super::scanner`]).
//!
//! Nothing is typed : a name stands for what the code took it from (`import { Wallets } from 'cloud/Wallets'`), or for the
//! type it is an instance of (`wallets = new Wallets(g)`, `private wallets: Wallets`). A name which stands for nothing known
//! is left alone.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use am_sandbox::Family;

use super::lexer::{Kind, Token};
use super::methods::Method;
use super::reader::{Call, Import, Source, Tail, norm};

/// The methods which give an instance of the type they are called on : `Wallets.create(g)`, `Wallets.getInstance()`.
const GIVES_AN_INSTANCE: [&str; 11] =
    ["new", "create", "of", "instance", "getinstance", "init", "default", "make", "build", "newinstance", "with"];

/// How many types up a method is looked for.
const MOST_PARENTS: usize = 4;

/// A utility class, as the account keeps it.
#[derive(Debug, Clone)]
pub struct ClassCode<'c> {
    /// Its name : `Wallets`.
    pub name: &'c str,
    /// Its name after the folders it is in, as code imports it : `cloud/Wallets`.
    pub path: String,
    /// Its language.
    pub family: Family,
    /// Its code.
    pub code: &'c str,
}

/// A utility class, read.
#[derive(Debug)]
pub struct Class<'c> {
    /// Its name.
    pub name: &'c str,
    /// Its name after its folders.
    pub path: String,
    /// Its code.
    pub source: Source<'c>,
    /// What it declares.
    pub methods: Vec<Method>,
    /// Where its methods stand in them, by their names ([`norm`]).
    by_name: HashMap<String, Vec<usize>>,
    /// Its names which are given a text and nothing else, by their names ([`norm`]).
    pub constants: HashMap<String, String>,
    /// The types it declares, each with the types it is made from (`extends`), as written.
    types: HashMap<String, Vec<String>>,
}

/// What a name of a piece of code stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stands {
    /// A utility class as a whole : its functions, and what it declares.
    Class(usize),
    /// A type of a utility class, or an instance of it.
    Type(usize, String),
    /// A function, or another thing, of a utility class.
    Part(usize, String),
    /// What the code declares itself : no utility class of the same name.
    Own,
}

/// What the names of a piece of code stand for.
#[derive(Debug, Clone, Default)]
pub struct Names {
    /// By the names as written.
    stands: HashMap<String, Stands>,
    /// The values the instances were made with, by the names which hold them : the arguments of `new Wallets(g, userId)`.
    made_with: HashMap<String, Vec<Range<usize>>>,
}

impl Names {
    /// The arguments the instance a name holds was made with.
    #[must_use]
    pub fn made_with(&self, name: &str) -> &[Range<usize>] {
        self.made_with.get(name).map(Vec::as_slice).unwrap_or_default()
    }
}

/// Where a piece of code is : inside a method of a utility class.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    /// The class.
    pub class: usize,
    /// The type the method belongs to.
    pub holder: Option<&'a str>,
}

/// What a call runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runs {
    /// A method of a utility class : the class and the method in it.
    Method(usize, usize),
    /// A method the class does not show : the class, and the name of the method.
    Unknown(usize, String),
}

/// The utility classes of an account.
#[derive(Debug, Default)]
pub struct Library<'c> {
    /// The classes.
    pub classes: Vec<Class<'c>>,
    /// What the names of the code of each class stand for.
    names: Vec<Names>,
}

impl<'c> Library<'c> {
    /// Reads the utility classes of an account.
    #[must_use]
    pub fn of(classes: Vec<ClassCode<'c>>) -> Self {
        let mut library = Self { classes: classes.into_iter().map(Class::of).collect(), names: Vec::new() };
        library.names = library.classes.iter().map(|class| library.names_of(&class.source, Some(class))).collect();
        library
    }

    /// Whether the account has a utility class of a language.
    #[must_use]
    pub fn has(&self, family: Family) -> bool {
        self.classes.iter().any(|class| class.source.family == family)
    }

    /// What the names of the code of a class stand for.
    #[must_use]
    pub fn names_of_class(&self, class: usize) -> &Names {
        &self.names[class]
    }

    /// What the names of a piece of code stand for : what it imports, what it declares, what holds an instance. `own` is
    /// the utility class the code is of.
    #[must_use]
    pub fn names_of(&self, source: &Source<'_>, own: Option<&Class<'_>>) -> Names {
        let mut names = Names::default();
        if !self.has(source.family) {
            return names;
        }
        if own.is_none() {
            names.stands.extend(types_of(source, &[]).into_keys().map(|name| (name, Stands::Own)));
        }
        for import in source.imports() {
            if let Some((name, stands)) = self.imported(source.family, &import) {
                names.stands.insert(name, stands);
            }
        }
        for (name, stands) in self.typed(source, &names) {
            names.stands.entry(name).or_insert(stands);
        }
        // Twice : a name given a name which stands for an instance.
        let assignments = source.assignments();
        for _ in 0..2 {
            for assignment in &assignments {
                let Some((stands, made_with)) = self.value(source, &assignment.value, &names) else { continue };
                // `wallets = new Wallets(g)`, `this.wallets = …`, `private Wallets wallets = …` : the last name.
                let name = assignment
                    .target
                    .clone()
                    .rev()
                    .map(|at| &source.tokens[at])
                    .find(|token| token.kind == Kind::Ident)
                    .map(|token| token.text.trim_start_matches('$').to_owned());
                let Some(name) = name else { continue };
                if !made_with.is_empty() {
                    names.made_with.entry(name.clone()).or_insert(made_with);
                }
                names.stands.entry(name).or_insert(stands);
            }
        }
        names
    }

    /// The names which are declared with a type of a utility class : `private wallets: Wallets`.
    fn typed(&self, source: &Source<'_>, names: &Names) -> Vec<(String, Stands)> {
        let mut found = Vec::new();
        let is_name = |at: usize| source.at(at).is_some_and(|token| token.kind == Kind::Ident);
        for (at, token) in source.tokens.iter().enumerate() {
            if token.kind != Kind::Ident || !token.text.starts_with(char::is_uppercase) {
                continue;
            }
            let Some(stands @ Stands::Type(..)) = self.stands_for(&token.text, names) else { continue };
            let colon = at.checked_sub(1).filter(|at| source.is_punct(*at, ":"));
            let name = colon.and_then(|colon| {
                let before = colon.checked_sub(1)?;
                if source.is_punct(before, "?") { before.checked_sub(1) } else { Some(before) }
            });
            if let Some(name) = name.filter(|at| is_name(*at)) {
                found.push((source.tokens[name].text.clone(), stands));
            }
        }
        found
    }

    /// What a name taken from a module stands for, when the module is a utility class.
    fn imported(&self, family: Family, import: &Import) -> Option<(String, Stands)> {
        let class = self.class_of_module(family, &import.module)?;
        let of = &self.classes[class];
        let local = import.local.clone();
        let stands = match &import.name {
            None => Stands::Class(class),
            Some(name) if name == "default" => Stands::Class(class),
            Some(name) if of.types.contains_key(name) => Stands::Type(class, name.clone()),
            Some(name) => Stands::Part(class, name.clone()),
        };
        Some((local, stands))
    }

    /// The utility class a module names : `cloud/Wallets`, `./Wallets`.
    fn class_of_module(&self, family: Family, module: &str) -> Option<usize> {
        let module = module.replace("---", "/");
        let module = module.trim_end_matches(".ts").trim_end_matches(".js");
        let module = module.rsplit_once("utility_classes/").map_or(module, |(_, after)| after);
        let module = module.trim_start_matches(['.', '/']);
        let of_language = || self.classes.iter().enumerate().filter(|(_, class)| class.source.family == family);
        let exact = of_language().find(|(_, class)| class.path == module).map(|(index, _)| index);
        exact.or_else(|| {
            // Without its folder : the only class of the name.
            let last = module.rsplit(['/', '.']).next().unwrap_or(module);
            let mut named = of_language().filter(|(_, class)| class.name == last).map(|(index, _)| index);
            named.next().filter(|_| named.next().is_none())
        })
    }

    /// What a value is an instance of, and what it was made with : `new Wallets(g)`, `Wallets.create(g)`,
    /// `Wallets.INSTANCE`.
    #[must_use]
    pub fn value(
        &self,
        source: &Source<'_>,
        value: &Range<usize>,
        names: &Names,
    ) -> Option<(Stands, Vec<Range<usize>>)> {
        let value = source.skip_casts(value);
        let chain = source.chain_at(value.start)?;
        let of_name = |name: &str| self.stands_for(name, names);
        match chain.tail.clone() {
            Tail::Call { written, args, .. } if chain.written.is_empty() => match of_name(&written)? {
                stands @ Stands::Type(..) => Some((stands, args)),
                // `import Rows from 'cloud/Rows'` : what the module is about.
                Stands::Class(class) => {
                    let main = self.classes[class].main_type()?;
                    Some((Stands::Type(class, main.to_owned()), args))
                }
                _ => None,
            },
            Tail::Call { method, args, .. } => {
                let of = of_name(chain.written.last()?)?;
                gives_an_instance(&method).then_some((of, args))
            }
            Tail::Path => {
                // `Wallets.INSTANCE` is a path.
                let last = chain.written.last()?;
                let before = chain.written.len().checked_sub(2).and_then(|at| chain.written.get(at));
                if let Some(before) = before.filter(|_| gives_an_instance(&norm(last))) {
                    return of_name(before).map(|stands| (stands, Vec::new()));
                }
                // A name for another name.
                let is_a_name = chain.written.len() == 1 && chain.tokens.end >= value.end;
                is_a_name
                    .then(|| names.stands.get(chain.written.first()?).cloned())
                    .flatten()
                    .map(|stands| (stands, Vec::new()))
            }
            _ => None,
        }
    }

    /// What a name stands for, as the code which has it says.
    fn stands_for(&self, name: &str, names: &Names) -> Option<Stands> {
        names.stands.get(name).filter(|stands| **stands != Stands::Own).cloned()
    }

    /// What a call runs in the utility classes : `None` for a call of anything else.
    #[must_use]
    pub fn runs(&self, call: &Call, names: &Names, place: Option<Place<'_>>) -> Option<Runs> {
        let Some(holder) = call.holder.as_deref() else {
            return self.runs_without_holder(call, names, place);
        };
        if let Some(place) = place {
            let of_type = |name: &str| self.method_of(&Stands::Type(place.class, name.to_owned()), call);
            if holder == "this" {
                return of_type(place.holder?).map(|(class, method)| Runs::Method(class, method));
            }
            if holder == "super" {
                let parents = self.classes[place.class].types.get(place.holder?)?;
                return parents
                    .iter()
                    .find_map(|parent| of_type(parent))
                    .map(|(class, method)| Runs::Method(class, method));
            }
        }
        let stands = self.stands_for(holder, names)?;
        match (&stands, self.method_of(&stands, call)) {
            (_, Some((class, method))) => Some(Runs::Method(class, method)),
            (Stands::Class(class) | Stands::Type(class, _), None) => Some(Runs::Unknown(*class, call.written.clone())),
            _ => None,
        }
    }

    /// What a call of a method on an instance runs : `new Wallets(g).give(…)`, the call of `give` on what `made` stands for.
    #[must_use]
    pub fn runs_on(&self, made: &Stands, call: &Call) -> Option<Runs> {
        self.method_of(made, call).map(|(class, method)| Runs::Method(class, method))
    }

    /// What a call of a function by its name alone runs.
    fn runs_without_holder(&self, call: &Call, names: &Names, place: Option<Place<'_>>) -> Option<Runs> {
        if !call.path.is_empty() {
            return None;
        }
        let found = |(class, method): (usize, usize)| Runs::Method(class, method);
        // Inside a class : a function of the file.
        if let Some(own) =
            place.and_then(|place| self.method_of(&Stands::Part(place.class, call.written.clone()), call))
        {
            return Some(found(own));
        }
        match names.stands.get(&call.written)? {
            stands @ Stands::Part(..) => self.method_of(stands, call).map(found),
            // The constructor of a type : what it does with what it is given.
            Stands::Type(class, name) => self.constructor(*class, name).map(|at| Runs::Method(*class, at)),
            _ => None,
        }
    }

    /// The method a call runs on what a name stands for : of the type, else of a type it is made from.
    fn method_of(&self, on: &Stands, call: &Call) -> Option<(usize, usize)> {
        let (class, holders): (usize, Vec<Option<&str>>) = match on {
            // The functions of the module, else the methods of the type which has its name, else of any type.
            Stands::Class(class) => {
                let of = &self.classes[*class];
                let mut holders = vec![None, Some("default"), Some(of.name)];
                let mut others: Vec<&str> = of.types.keys().map(String::as_str).collect();
                others.sort_unstable();
                holders.extend(others.into_iter().map(Some));
                (*class, holders)
            }
            Stands::Type(class, name) => (*class, vec![Some(name.as_str())]),
            Stands::Part(class, _) => (*class, vec![None]),
            Stands::Own => return None,
        };
        let name = match on {
            Stands::Part(_, name) => norm(name),
            _ => call.method.clone(),
        };
        let own = holders.iter().find_map(|holder| self.method_named(class, *holder, &name, call.args.len()));
        let Stands::Type(_, of_type) = on else { return own.map(|method| (class, method)) };
        if let Some(own) = own {
            return Some((class, own));
        }
        // A method of a type it is made from.
        let mut at = vec![(class, of_type.clone())];
        for _ in 0..MOST_PARENTS {
            let mut above = Vec::new();
            for (class, name) in &at {
                let of = &self.classes[*class];
                for parent in of.types.get(name).into_iter().flatten() {
                    let stands = if of.types.contains_key(parent) {
                        Some(Stands::Type(*class, parent.clone()))
                    } else {
                        self.names.get(*class).and_then(|names| self.stands_for(parent, names))
                    };
                    match stands {
                        Some(Stands::Type(class, parent)) => above.push((class, parent)),
                        // `import Base from 'Base'` : what the module is about.
                        Some(Stands::Class(class)) => {
                            above.extend(self.classes[class].main_type().map(|main| (class, main.to_owned())));
                        }
                        _ => {}
                    }
                }
            }
            for (class, parent) in &above {
                if let Some(method) = self.method_named(*class, Some(parent), &name, call.args.len()) {
                    return Some((*class, method));
                }
            }
            at = above;
        }
        None
    }

    /// The method of a type of a class (or the function of its file) which has a name : of the overloads, the one which
    /// takes as many values.
    fn method_named(&self, class: usize, holder: Option<&str>, name: &str, values: usize) -> Option<usize> {
        let class = &self.classes[class];
        let named = class.by_name.get(name)?.iter().copied();
        named
            .filter(|at| class.methods[*at].holder.as_deref() == holder)
            .min_by_key(|at| class.methods[*at].parameters.len().abs_diff(values))
    }

    /// The constructor of a type of a class, when it declares one.
    #[must_use]
    pub fn constructor(&self, class: usize, name: &str) -> Option<usize> {
        self.classes[class]
            .methods
            .iter()
            .position(|method| method.holder.as_deref() == Some(name) && method.is_constructor())
    }

    /// The text a name of a class is given and which never changes : `Tables.WALLETS`, `WALLETS` of an import.
    #[must_use]
    pub fn constant(&self, names: &Names, holder: Option<&str>, name: &str) -> Option<&str> {
        let class = match names.stands.get(holder.unwrap_or(name))? {
            Stands::Class(class) | Stands::Type(class, _) | Stands::Part(class, _) => *class,
            Stands::Own => return None,
        };
        let wanted = match (holder, names.stands.get(name)) {
            (None, Some(Stands::Part(_, part))) => norm(part),
            _ => norm(name),
        };
        self.classes[class].constants.get(&wanted).map(String::as_str)
    }

    /// The texts of a key of an object of a class which says where a table is ([`Source::place_of_a_table`]) : `orders` for the
    /// `collection` of `Tables.orders`, with `class Tables { orders = { instance: 'sql', database: 'shop', collection: 'orders' } }`.
    /// None when there is no such object, or no such key.
    #[must_use]
    pub fn texts_of_a_place(&self, names: &Names, holder: &str, name: &str, key: &str) -> Option<Vec<String>> {
        let class = match names.stands.get(holder)? {
            Stands::Class(class) | Stands::Type(class, _) | Stands::Part(class, _) => *class,
            Stands::Own => return None,
        };
        let (of, own) = (&self.classes[class], self.names_of_class(class));
        let place = of.source.place_of_a_table(&norm(name), &(0..0))?;
        let entries = of.source.entries(place)?;
        let value = entries.into_iter().find(|entry| entry.key.as_deref() == Some(key))?.value;
        let tokens = &of.source.tokens;
        let texts = value.filter_map(|at| {
            let token = &tokens[at];
            if token.is_literal() {
                return Some(token.value.clone());
            }
            let before = at.checked_sub(2).map(|before| tokens[before].text.as_str());
            let of_a_class = before.and_then(|holder| self.constant(own, Some(holder), &token.text));
            of_a_class.or_else(|| of.constants.get(&norm(&token.text)).map(String::as_str)).map(str::to_owned)
        });
        Some(texts.collect())
    }

    /// The utility classes a piece of code speaks of, whatever it does with them : by their names, their types, their
    /// functions, or the module an import takes them from.
    #[must_use]
    pub fn spoken_of(&self, source: &Source<'_>) -> Vec<usize> {
        if !self.has(source.family) {
            return Vec::new();
        }
        let mut words: HashSet<&str> = HashSet::new();
        let mut texts: Vec<&str> = Vec::new();
        collect_words(&source.tokens, &mut words, &mut texts);
        self.classes
            .iter()
            .enumerate()
            .filter(|(_, class)| class.source.family == source.family)
            .filter(|(_, class)| {
                let folder = class.path.replace('/', "---");
                words.contains(class.name)
                    || class.types.keys().any(|name| words.contains(name.as_str()))
                    || class
                        .methods
                        .iter()
                        .any(|method| method.holder.is_none() && words.contains(method.name.as_str()))
                    || texts.iter().any(|text| text.ends_with(class.path.as_str()) || text.ends_with(&folder))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The utility classes a list of them leads to : the ones in it, the ones their code speaks of, and so on.
    #[must_use]
    pub fn all_spoken_of(&self, first: impl IntoIterator<Item = usize>) -> HashSet<usize> {
        let mut found: HashSet<usize> = HashSet::new();
        let mut open: Vec<usize> = first.into_iter().collect();
        while let Some(class) = open.pop() {
            if found.insert(class) {
                open.extend(self.spoken_of(&self.classes[class].source));
            }
        }
        found
    }

    /// The name a report gives a method : `Wallets.give`.
    #[must_use]
    pub fn label(&self, class: usize, method: usize) -> String {
        let of = &self.classes[class];
        let method = &of.methods[method];
        let holder = method.holder.as_deref().filter(|holder| *holder != "default").unwrap_or(of.name);
        if method.is_constructor() { format!("new {holder}") } else { format!("{holder}.{}", method.name) }
    }
}

impl<'c> Class<'c> {
    /// The type the class is about : the one of its name, else the only one it declares.
    fn main_type(&self) -> Option<&str> {
        if let Some((name, _)) = self.types.get_key_value(self.name) {
            return Some(name);
        }
        let mut names = self.types.keys();
        names.next().filter(|_| names.next().is_none()).map(String::as_str)
    }

    fn of(class: ClassCode<'c>) -> Self {
        // (Its methods are read one by one, so only their blocks can mix their names up.)
        let source = Source::read_blocks_apart(class.code, class.family);
        let methods = source.methods().to_vec();
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        for (at, method) in methods.iter().enumerate() {
            by_name.entry(norm(&method.name)).or_default().push(at);
        }
        Self {
            name: class.name,
            path: class.path,
            types: types_of(&source, &methods),
            constants: source.constants_outside(&methods.iter().map(|method| method.body.clone()).collect::<Vec<_>>()),
            methods,
            by_name,
            source,
        }
    }
}

/// The names of a code and the texts in it, the ones of the code inside its texts too.
fn collect_words<'t>(tokens: &'t [Token], words: &mut HashSet<&'t str>, texts: &mut Vec<&'t str>) {
    for token in tokens {
        match token.kind {
            Kind::Ident => {
                words.insert(token.text.as_str());
            }
            Kind::Str if token.is_literal() => texts.push(token.value.as_str()),
            _ => {}
        }
        for hole in &token.holes {
            collect_words(hole, words, texts);
        }
    }
}

fn gives_an_instance(method: &str) -> bool {
    GIVES_AN_INSTANCE.contains(&method) || (method.starts_with("new") && method.len() > 3)
}

/// The types a code declares : the ones its methods belong to, each with the names its declaration takes it from
/// (`class Wallets extends Base`).
fn types_of(source: &Source<'_>, methods: &[Method]) -> HashMap<String, Vec<String>> {
    let mut types: HashMap<String, Vec<String>> =
        methods.iter().filter_map(|method| method.holder.clone()).map(|name| (name, Vec::new())).collect();
    for at in 1..source.tokens.len() {
        let token = &source.tokens[at];
        if token.kind != Kind::Ident || !source.tokens[at - 1].is_name("class") || token.is_name("extends") {
            continue;
        }
        let depth = token.depth;
        let parents = source.tokens[at + 1..]
            .iter()
            .take_while(|token| !(token.depth < depth || (token.depth == depth && token.is("{")) || token.is(";")))
            .filter(|token| token.kind == Kind::Ident && token.text.starts_with(char::is_uppercase))
            .map(|token| token.text.clone())
            .collect();
        types.insert(token.text.clone(), parents);
    }
    types
}

#[cfg(test)]
#[path = "library_tests.rs"]
mod tests;
