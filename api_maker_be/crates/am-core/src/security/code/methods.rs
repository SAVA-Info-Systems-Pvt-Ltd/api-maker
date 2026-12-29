//! The functions and the methods a piece of code declares : the type each belongs to, the names of its parameters, its
//! body. A call into a utility class finds here what it runs ([`super::library`]).

use std::ops::Range;

use super::lexer::{Kind, Token};
use super::reader::{Assignment, Source, norm};

/// The word a function is declared with.
const FUNCTION: &str = "function";

/// The words a type which holds methods is declared with.
const TYPES: [&str; 5] = ["class", "interface", "enum", "namespace", "module"];

/// The words before the name of a parameter.
const BEFORE_A_PARAMETER: [&str; 5] = ["public", "private", "protected", "readonly", "override"];

/// A parameter of a function, its names as [`norm`] has them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parameter {
    /// `userId`, whatever its type.
    Name(String),
    /// `{ userId, amount: sum }` of TypeScript : the keys it takes, each with the name it gets.
    Keys(Vec<(String, String)>),
}

/// A function or a method.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Method {
    /// The type it belongs to, as written : a class, a name which is given an object. `None` for a function of the file
    /// itself.
    pub holder: Option<String>,
    /// Its name, as written.
    pub name: String,
    /// Its parameters.
    pub parameters: Vec<Parameter>,
    /// The tokens of its body.
    pub body: Range<usize>,
    /// Whether the body is the value it gives : `(id) => find(id)`.
    pub is_value: bool,
    /// The token of its name.
    pub at: usize,
}

impl Method {
    /// Whether it makes the instances of its type.
    #[must_use]
    pub fn is_constructor(&self) -> bool {
        self.name == "constructor"
    }
}

/// What a function is declared in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Holder {
    /// The file.
    File,
    /// A type, by its name.
    Type(String),
    /// Another function : it is a part of that one.
    Function,
}

/// Where the parameters of a function are.
enum Parameters {
    /// Between the `(` here and its `)`.
    At(usize),
    /// One name without brackets : `row => row.id`.
    One(usize),
}

impl Source<'_> {
    /// Every function and method of the code which others can call, in the order of the code. What is declared inside
    /// the body of a function is a part of that function.
    #[must_use]
    pub fn methods(&self) -> &[Method] {
        self.known_methods.get_or_init(|| self.read_methods())
    }

    fn read_methods(&self) -> Vec<Method> {
        let mut found: Vec<Method> = (0..self.tokens.len()).filter_map(|at| self.declared_method(at)).collect();
        found.extend(self.functions_given_to_names());
        found.sort_by_key(|method| method.at);
        found
    }

    /// The function or method whose name is declared at `at`.
    fn declared_method(&self, at: usize) -> Option<Method> {
        let open = self.parameters_of_declared(at)?;
        let holder = match self.holder_of(at) {
            Holder::Function => return None,
            Holder::File => None,
            Holder::Type(name) => Some(name),
        };
        let (body, is_value) = self.body_after(at, open)?;
        Some(Method {
            holder,
            name: self.tokens[at].text.clone(),
            parameters: self.parameters_at(open),
            body,
            is_value,
            at,
        })
    }

    /// The `(` of the parameters when the name at `at` is the one a function or a method is declared with : after
    /// `function`, or as a method of a class.
    pub(super) fn parameters_of_declared(&self, at: usize) -> Option<usize> {
        let token = self.tokens.get(at).filter(|token| token.kind == Kind::Ident)?;
        let open = self.after_type_parameters(at + 1);
        if !self.is_punct(open, "(") || token.is_name(FUNCTION) {
            return None;
        }
        let before = at.checked_sub(1).and_then(|index| self.tokens.get(index));
        let is_word = |token: Option<&Token>| token.is_some_and(|token| token.is_name(FUNCTION));
        // `function* rows(…)`
        let gives_many =
            before.is_some_and(|before| before.is("*")) && is_word(at.checked_sub(2).and_then(|at| self.at(at)));
        (is_word(before) || gives_many || self.declares_method(at)).then_some(open)
    }

    /// The token after the parameters of a type which start at `at` : the `(` of `find<T>(…)`. `at` when there are none.
    pub(super) fn after_type_parameters(&self, at: usize) -> usize {
        if !self.is_punct(at, "<") {
            return at;
        }
        let mut open = 0_usize;
        for index in at..self.tokens.len().min(at + 60) {
            let token = &self.tokens[index];
            if token.is("<") {
                open += 1;
            } else if token.is(">") || token.is(">>") {
                open = open.saturating_sub(token.text.len());
                if open == 0 {
                    return index + 1;
                }
            } else if token.is(";") || token.is("{") || token.is("&&") || token.is("||") {
                return at;
            }
        }
        at
    }

    /// The body of the function whose name is at `at` and whose parameters start at `open`, and whether it is the value
    /// the function gives. `None` for a declaration without a body.
    pub(super) fn body_after(&self, at: usize, open: usize) -> Option<(Range<usize>, bool)> {
        let tokens = &self.tokens;
        let depth = tokens.get(at)?.depth;
        let close = self.closing(open);
        // `find(id: string): Promise<{ ok: boolean }> {` : the braces of a type are no body.
        let from = if self.is_punct(close + 1, ":") { self.after_type(close + 2) } else { close + 1 };
        for (index, token) in tokens.iter().enumerate().skip(from) {
            if token.depth < depth {
                return None;
            }
            if token.depth > depth {
                continue;
            }
            if token.is("{") {
                return Some((index + 1..self.closing(index), false));
            }
            if token.is("=>") || token.is("=") {
                return Some((self.value_after(index), true));
            }
            if token.is(";") {
                return None;
            }
        }
        None
    }

    /// The token after the type of TypeScript which starts at `at` : the `{` of a body, the `=>` of a lambda, what ends
    /// the declaration.
    fn after_type(&self, at: usize) -> usize {
        let mut at = at;
        let mut angles = 0_usize;
        // Whether what comes next is still a part of the type : after `:`, `|`, `<`.
        let mut goes_on = true;
        while let Some(token) = self.tokens.get(at) {
            if token.is("{") || token.is("(") || token.is("[") {
                if angles == 0 && !goes_on && token.is("{") {
                    return at;
                }
                at = self.closing(at) + 1;
                goes_on = false;
                continue;
            }
            match token.text.as_str() {
                "<" if token.kind == Kind::Punct => {
                    angles += 1;
                    goes_on = true;
                }
                ">" | ">>" | ">>>" if token.kind == Kind::Punct => {
                    angles = angles.saturating_sub(token.text.len());
                    goes_on = false;
                }
                "=>" | "=" | ";" | ")" | "}" if angles == 0 && token.kind == Kind::Punct => return at,
                "|" | "&" | "," | "." | "?" | ":" | "=>" if token.kind == Kind::Punct => goes_on = true,
                "typeof" | "keyof" | "readonly" | "is" | "asserts" | "extends" => goes_on = true,
                _ if token.kind == Kind::Newline => {}
                _ => goes_on = false,
            }
            at += 1;
        }
        at
    }

    /// The names of the parameters between the `(` at `open` and its `)`.
    fn parameters_at(&self, open: usize) -> Vec<Parameter> {
        self.arguments(open).into_iter().filter_map(|part| self.parameter(part)).collect()
    }

    fn parameter(&self, part: Range<usize>) -> Option<Parameter> {
        let mut at = part;
        let first = at.find(|at| {
            !self.is_punct(*at, "...") && !BEFORE_A_PARAMETER.iter().any(|word| self.tokens[*at].is_name(word))
        })?;
        if self.is_punct(first, "{") {
            let keys = self.arguments(first).into_iter().filter_map(|key| {
                let at = key.clone().find(|at| self.tokens[*at].kind == Kind::Ident)?;
                let local = if self.is_punct(at + 1, ":") {
                    (at + 2..key.end).find(|at| self.tokens[*at].kind == Kind::Ident)?
                } else {
                    at
                };
                Some((norm(&self.tokens[at].text), norm(&self.tokens[local].text)))
            });
            return Some(Parameter::Keys(keys.collect()));
        }
        if self.is_punct(first, "[") {
            return Some(Parameter::Keys(Vec::new()));
        }
        (!self.tokens[first].is_name("this")).then(|| Parameter::Name(norm(&self.tokens[first].text)))
    }

    /// The functions of TypeScript which are given to a name : `const give = async (g) => …`, `give = async (g) => …` in a
    /// class, `give: async (g) => …` in an object which has a name, `exports.give = …`.
    fn functions_given_to_names(&self) -> Vec<Method> {
        let mut found = Vec::new();
        for assignment in self.assignments() {
            let Some(operator) = assignment.operator else { continue };
            let Some((parameters, body, is_value)) = self.function_value(&assignment.value) else { continue };
            let exported = assignment.chain.as_ref().is_some_and(|chain| {
                chain.path.first().is_some_and(|first| first == "exports" || first == "module") && chain.path.len() > 1
            });
            let at = if exported {
                Some(operator - 1)
            } else {
                assignment.name.as_ref().and_then(|name| {
                    assignment
                        .target
                        .clone()
                        .find(|at| self.tokens[*at].kind == Kind::Ident && norm(&self.tokens[*at].text) == *name)
                })
            };
            let Some(at) = at else { continue };
            let holder = if exported { Holder::File } else { self.holder_of(at) };
            found.extend(self.given_function(at, holder, &parameters, body, is_value));
        }
        for at in 0..self.tokens.len() {
            let is_key = self.tokens[at].kind == Kind::Ident
                && self.is_punct(at + 1, ":")
                && self
                    .significant_before(at)
                    .is_some_and(|before| self.is_punct(before, "{") || self.is_punct(before, ","));
            if !is_key {
                continue;
            }
            let Some((parameters, body, is_value)) = self.function_value(&self.value_after(at + 1)) else { continue };
            found.extend(self.given_function(at, self.holder_of(at), &parameters, body, is_value));
        }
        found
    }

    /// The functions a part of a code gives to names, inside another one too (`const access = async () => ({ … })`) :
    /// each with its body, and whether that is the value it gives.
    #[must_use]
    pub fn functions_inside(&self, assignments: &[Assignment]) -> Vec<(String, Range<usize>, bool)> {
        let one = |assignment: &Assignment| {
            let (_, body, is_value) =
                self.function_value(&assignment.value).filter(|_| assignment.operator.is_some())?;
            Some((assignment.name.clone()?, body, is_value))
        };
        assignments.iter().filter_map(one).collect()
    }

    fn given_function(
        &self,
        at: usize,
        holder: Holder,
        parameters: &Parameters,
        body: Range<usize>,
        is_value: bool,
    ) -> Option<Method> {
        let holder = match holder {
            Holder::Function => return None,
            Holder::File => None,
            Holder::Type(name) => Some(name),
        };
        Some(Method {
            holder,
            name: self.tokens[at].text.clone(),
            parameters: match parameters {
                Parameters::At(open) => self.parameters_at(*open),
                Parameters::One(name) => vec![Parameter::Name(norm(&self.tokens[*name].text))],
            },
            body,
            is_value,
            at,
        })
    }

    /// The parameters and the body of the function a value of TypeScript is.
    fn function_value(&self, value: &Range<usize>) -> Option<(Parameters, Range<usize>, bool)> {
        let mut at = self.significant(value.start);
        if self.tokens.get(at)?.is_name("async") {
            at = self.significant(at + 1);
        }
        let block = |open: usize| (open + 1..self.closing(open), false);
        // What comes after `=>` : a block, or the value it gives.
        let after_arrow = |arrow: usize| {
            let first = self.significant(arrow + 1);
            if self.is_punct(first, "{") { block(first) } else { (first..self.value_after(arrow).end.max(first), true) }
        };
        let first = self.tokens.get(at)?;
        if first.is_name("function") {
            let open = (at + 1..self.tokens.len().min(at + 5)).find(|at| self.is_punct(*at, "("))?;
            let close = self.closing(open);
            let body =
                if self.is_punct(close + 1, ":") { self.after_type(close + 2) } else { self.significant(close + 1) };
            let (body, is_value) = self.is_punct(body, "{").then(|| block(body))?;
            return Some((Parameters::At(open), body, is_value));
        }
        if first.kind == Kind::Ident && self.is_punct(at + 1, "=>") {
            let (body, is_value) = after_arrow(at + 1);
            return Some((Parameters::One(at), body, is_value));
        }
        let open = self.after_type_parameters(at);
        if !self.is_punct(open, "(") {
            return None;
        }
        let close = self.closing(open);
        let arrow = if self.is_punct(close + 1, ":") { self.after_type(close + 2) } else { close + 1 };
        let (body, is_value) = self.is_punct(arrow, "=>").then(|| after_arrow(arrow))?;
        Some((Parameters::At(open), body, is_value))
    }

    /// What the name at `at` is declared in.
    fn holder_of(&self, at: usize) -> Holder {
        let depth = self.tokens[at].depth;
        let Some(open) = (0..at).rev().find(|index| self.tokens[*index].depth < depth) else { return Holder::File };
        if !self.is_punct(open, "{") {
            return Holder::Function;
        }
        let Some(before) = self.significant_before(open) else { return Holder::Function };
        // `export const Users = {`, `module.exports = {`, `export default {`, `const Users = Object.freeze({`
        let operator = if self.is_punct(before, "(") && before > 3 && self.tokens[before - 1].is_name("freeze") {
            before - 4
        } else {
            before
        };
        if self.is_punct(operator, "=") {
            let assignment = self.assignment_at(operator);
            let is_module = assignment
                .chain
                .as_ref()
                .is_some_and(|chain| chain.path.first().is_some_and(|first| first == "module" || first == "exports"));
            if is_module {
                return Holder::File;
            }
            let name = assignment
                .name
                .as_ref()
                .and_then(|name| assignment.target.clone().find(|at| norm(&self.tokens[*at].text) == *name));
            return name.map_or(Holder::Function, |at| Holder::Type(self.tokens[at].text.clone()));
        }
        if self.tokens[before].is_name("default") {
            return Holder::File;
        }
        // The words before the `{` : from the end of what comes before them.
        let level = self.tokens[open].depth;
        let start = (0..open)
            .rev()
            .find(|index| {
                let token = &self.tokens[*index];
                token.depth < level || (token.depth == level && (token.is(";") || token.is("{") || token.is("}")))
            })
            .map_or(0, |index| index + 1);
        let mut words = (start..open).filter(|index| self.tokens[*index].depth == level);
        let Some(word) = words.rfind(|index| {
            TYPES.iter().any(|word| self.tokens[*index].is_name(word))
                && !index.checked_sub(1).is_some_and(|before| self.is_punct(before, "."))
        }) else {
            return Holder::Function;
        };
        match self.tokens.get(word + 1).filter(|name| name.kind == Kind::Ident && !name.is_name("extends")) {
            Some(name) => Holder::Type(name.text.clone()),
            // `export default class {`, `const Users = class extends Base {`
            _ if self.tokens[word].is_name("class") => {
                let given = word.checked_sub(1).filter(|before| self.is_punct(*before, "="));
                let name = given.and_then(|operator| {
                    let name = self.assignment_at(operator).name?;
                    // As it is written : the name of an assignment is told in small letters.
                    let mut before = self.tokens[..operator].iter().rev();
                    before.find(|token| token.kind == Kind::Ident && norm(&token.text) == name)
                });
                Holder::Type(name.map_or_else(|| "default".to_owned(), |name| name.text.clone()))
            }
            _ => Holder::Function,
        }
    }
}

#[cfg(test)]
mod tests {
    use am_sandbox::Family;

    use super::*;

    /// The methods of a code : `Type.name(parameters) = body`.
    fn read(code: &str, family: Family) -> Vec<String> {
        let source = Source::read(code, family);
        source
            .methods()
            .iter()
            .map(|method| {
                let parameters: Vec<String> = method
                    .parameters
                    .iter()
                    .map(|parameter| match parameter {
                        Parameter::Name(name) => name.clone(),
                        Parameter::Keys(keys) => format!(
                            "{{{}}}",
                            keys.iter().map(|(key, local)| format!("{key}>{local}")).collect::<Vec<_>>().join(",")
                        ),
                    })
                    .collect();
                let body: Vec<&str> = source.tokens[method.body.clone()]
                    .iter()
                    .filter(|token| token.kind != Kind::Newline)
                    .map(|token| token.text.as_str())
                    .collect();
                let holder = method.holder.as_ref().map(|holder| format!("{holder}.")).unwrap_or_default();
                let sign = if method.is_value { "=" } else { ":" };
                format!("{holder}{}({}) {sign} {}", method.name, parameters.join(", "), body.join(" "))
            })
            .collect()
    }

    #[test]
    fn the_methods_of_typescript_in_every_way_they_are_written() {
        let code = "import * as T from 'types';\nconst limit = 5\nexport class Wallets extends Base<T.IAMGlobal> {\n    private g: T.IAMGlobal;\n    constructor(private readonly g: T.IAMGlobal, userId = 5) { super(); }\n    static async give(g: T.IAMGlobal, userId: string, amount?: number): Promise<{ ok: boolean }> {\n        const inner = (row) => row;\n        function deep(a) { return a; }\n        if (amount) { return 1; }\n    }\n    async find<R>(g, { userId, amount: sum = 5 }: { userId: string; amount: number }): Promise<R[]> { return rows; }\n    take = async (g: T.IAMGlobal): Promise<void> => { done(); };\n    first = id => id.key;\n    abstract later(g): void;\n    get total() { return 1; }\n}\nexport const Orders = {\n    async list(g) { return a; },\n    one: async (g, id) => b,\n    two: function (g) { return c; },\n    name: 'orders',\n};\nexport async function top(g: T.IAMGlobal) { return d; }\nexport const arrow = async <R,>(g: T.IAMGlobal, ...ids: string[]) => ({ ids });\nmodule.exports.given = (g) => e;\nexport default { async exported(g) { return f; } };";
        assert_eq!(
            read(code, Family::JavaScript),
            [
                "Wallets.constructor(g, userid) : super ( ) ;",
                "Wallets.give(g, userid, amount) : const inner = ( row ) => row ; function deep ( a ) { return a ; } if ( amount ) { return 1 ; }",
                "Wallets.find(g, {userid>userid,amount>sum}) : return rows ;",
                "Wallets.take(g) : done ( ) ;",
                "Wallets.first(id) = id . key",
                "Wallets.total() : return 1 ;",
                "Orders.list(g) : return a ;",
                "Orders.one(g, id) = b",
                "Orders.two(g) : return c ;",
                "top(g) : return d ;",
                "arrow(g, ids) = ( { ids } )",
                "given(g) = e",
                "exported(g) : return f ;",
            ]
        );
        // What is called is not declared.
        assert_eq!(
            read("give(g);\nif (ready) { give(g) }\nWallets.give(g);\nconst a = give(g);", Family::JavaScript),
            [""; 0]
        );
        assert_eq!(
            read("export const Orders = Object.freeze({ list(g) { return a; } });", Family::JavaScript),
            ["Orders.list(g) : return a ;"]
        );
        // A class without a name of its own has the one it is given.
        assert_eq!(
            read(
                "const Users = class extends Base { list(g) { return a; } };\nexport default class extends Base { one() { return b; } }",
                Family::JavaScript
            ),
            ["Users.list(g) : return a ;", "default.one() : return b ;"]
        );
    }
}
