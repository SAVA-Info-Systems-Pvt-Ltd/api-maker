//! The names two functions or two blocks of a code declare, told apart. What is known of a name counts wherever it stands : `id`
//! of one function may be the person's and `id` of the next one what the caller sent, and so may `order` of two loops. Such a
//! name gets the number of its function (`id'2`) or of its block (`order'b1`) behind it, in the tokens, before anything is read
//! out of them. What a name is called ([`plain`]) stays the same : the key of `{ id }` is `id`.

use std::collections::HashSet;
use std::ops::Range;

use am_sandbox::Family;

use super::lexer::{Kind, Token};
use super::methods::{Method, Parameter};
use super::reader::{Assignment, Source, norm};

/// What stands between a name and the number of its function. No language has it in a name.
const APART: char = '\'';

/// A name as the code writes it, without the number of its function.
#[must_use]
pub(super) fn plain(name: &str) -> &str {
    name.split_once(APART).map_or(name, |(name, _)| name)
}

/// A part of a function which declares names for itself : a block, a loop, a function written as a value.
struct Block {
    within: Range<usize>,
    names: Vec<String>,
}

impl<'c> Source<'c> {
    /// Reads a piece of code whose functions and blocks may have the same names for different things.
    #[must_use]
    pub(super) fn read_apart(code: &'c str, family: Family) -> Self {
        let source = Self::read_blocks_apart(code, family);
        let names = source.names_of_several_functions();
        source.with(&names)
    }

    /// Reads a piece of code whose blocks may have the same names for different things : the methods of a class are read one by
    /// one.
    #[must_use]
    pub(super) fn read_blocks_apart(code: &'c str, family: Family) -> Self {
        let source = Self::read(code, family);
        let names = source.names_of_several_blocks();
        source.with(&names)
    }

    /// The same code with what is told of some of its names.
    fn with(self, names: &[(usize, Told)]) -> Self {
        if names.is_empty() {
            return self;
        }
        let mut tokens = (*self.tokens).clone();
        for (at, told) in names {
            tell_apart(&mut tokens[*at], told);
        }
        Self::of_tokens(self.code, self.family, tokens, self.error.clone())
    }

    // ------------------------------------------------------------------------------------------------------- blocks

    /// The tokens of the names which another block of the same function declares as well, each with what is told of it. (Only
    /// where a word declares them : `const`, `let`, the parameters of a function.)
    fn names_of_several_blocks(&self) -> Vec<(usize, Told)> {
        let functions = self.methods();
        let is_all_of_one = |block: &Block| {
            functions.iter().any(|function| {
                block.within.start <= function.body.start
                    && function.body.end <= block.within.end.max(function.body.start)
            })
        };
        let mut blocks: Vec<Block> = self.blocks();
        // The ones around others first : what an inner one says counts in it.
        blocks.sort_by_key(|block| (block.within.start, std::cmp::Reverse(block.within.end)));
        let of = |at: usize| {
            functions.iter().position(|function| function.at <= at && at < function.body.end).unwrap_or(usize::MAX)
        };
        let mut found = Vec::new();
        for (number, block) in blocks.iter().enumerate() {
            // What a whole function declares keeps its name.
            if is_all_of_one(block) {
                continue;
            }
            let function = of(block.within.start);
            let is_elsewhere = |name: &&String| {
                let in_a_block = blocks.iter().enumerate().any(|(other, one)| {
                    other != number && of(one.within.start) == function && one.names.contains(*name)
                });
                in_a_block
                    || functions.get(function).is_some_and(|function| {
                        function.parameters.iter().any(|parameter| match parameter {
                            Parameter::Name(known) => known == *name,
                            Parameter::Keys(keys) => keys.iter().any(|(_, local)| local == *name),
                        })
                    })
            };
            let names: HashSet<String> =
                block.names.iter().filter(is_elsewhere).filter(|name| **name != self.root).cloned().collect();
            if names.is_empty() {
                continue;
            }
            let told = Told { names, suffix: format!("{APART}b{}", number + 1), is_of_a_block: true };
            found.extend(self.variables_of(&told, block.within.clone()));
        }
        found
    }

    /// The blocks of the code with the names they declare : `{ const a = …; }`, `for (const a of list) { … }`, `(a) => …`.
    fn blocks(&self) -> Vec<Block> {
        let mut found: Vec<Block> = Vec::new();
        for (at, token) in self.tokens.iter().enumerate() {
            if token.is_name("const") || token.is_name("let") {
                let names = self.names_declared_at(at);
                if let Some(within) = self.scope_of_a_declaration(at).filter(|_| !names.is_empty()) {
                    match found.iter_mut().find(|block| block.within == within) {
                        Some(block) => block.names.extend(names),
                        None => found.push(Block { within, names }),
                    }
                }
            } else if token.is("=>")
                && let Some(block) = self.block_of_an_arrow(at)
            {
                found.push(block);
            } else if token.is_name("function") && self.is_punct(at + 1, "(") {
                let close = self.closing(at + 1);
                let body = self.significant(close + 1);
                if self.is_punct(body, "{") {
                    let names = self.names_between(&(at + 2..close));
                    found.push(Block { within: at + 1..self.closing(body) + 1, names });
                }
            }
        }
        found
    }

    /// The names after `const` or `let` : of a pattern, or one after the other (`let a, b = 5;`).
    fn names_declared_at(&self, at: usize) -> Vec<String> {
        let first = self.significant(at + 1);
        let end = self.statement_end(first);
        let depth = self.tokens.get(first).map_or(0, |token| token.depth);
        let mut names = Vec::new();
        let mut is_next = true;
        for index in first..end.min(self.tokens.len()) {
            let token = &self.tokens[index];
            if token.depth != depth {
                continue;
            }
            if token.is(",") {
                is_next = true;
            } else if is_next && token.kind != Kind::Newline {
                is_next = false;
                if token.is("{") || token.is("[") {
                    names.extend(self.names_between(&(index..self.closing(index) + 1)));
                } else if token.kind == Kind::Ident {
                    // (`find: any` is a name with its type, and no key.)
                    names.push(norm(&token.text));
                }
            } else if token.is_name("of") || token.is_name("in") {
                break;
            }
        }
        names
    }

    /// Where a name counts which `const` or `let` at `at` declares : in its loop, else in the braces around it.
    fn scope_of_a_declaration(&self, at: usize) -> Option<Range<usize>> {
        let open = self.significant_before(at).filter(|open| self.is_punct(*open, "("));
        let word = open.and_then(|open| self.significant_before(open));
        let is_a_loop = word.is_some_and(|word| self.tokens[word].is_name("for") || self.tokens[word].is_name("await"));
        if let Some(open) = open.filter(|_| is_a_loop) {
            let body = self.significant(self.closing(open) + 1);
            let end = if self.is_punct(body, "{") { self.closing(body) + 1 } else { self.statement_end(body) };
            return Some(at..end);
        }
        let depth = self.tokens[at].depth;
        let open = (0..at).rev().find(|before| self.tokens[*before].depth < depth)?;
        self.is_punct(open, "{").then(|| open + 1..self.closing(open))
    }

    /// The function written as a value whose arrow is at `arrow`, with the names of its parameters.
    fn block_of_an_arrow(&self, arrow: usize) -> Option<Block> {
        let depth = self.tokens[arrow].depth;
        let before = self.significant_before(arrow)?;
        // `(row: Row): string => …`
        let close = (arrow.saturating_sub(12)..arrow)
            .rev()
            .take_while(|at| self.tokens[*at].depth >= depth)
            .find(|at| self.tokens[*at].depth == depth && self.is_punct(*at, ")"));
        let (start, parameters) = match close {
            Some(close) => {
                let open = (0..close).rev().find(|at| self.tokens[*at].depth == depth && self.is_punct(*at, "("))?;
                (open, open + 1..close)
            }
            None if self.tokens[before].kind == Kind::Ident => (before, before..before + 1),
            None => return None,
        };
        let body = self.significant(arrow + 1);
        let end = if self.is_punct(body, "{") {
            self.closing(body) + 1
        } else {
            let ends = |at: &usize| {
                let token = &self.tokens[*at];
                token.depth < depth || (token.depth == depth && (token.is(",") || token.is(";") || token.is(")")))
            };
            (body..self.statement_end(body).max(body)).find(ends).unwrap_or(self.statement_end(body).max(body))
        };
        let names = self.names_between(&parameters);
        (!names.is_empty()).then_some(Block { within: start..end, names })
    }

    /// The names parameters or a pattern give : `a, { b, c: d = 5 }, ...rest` gives `a`, `b`, `d` and `rest`.
    fn names_between(&self, range: &Range<usize>) -> Vec<String> {
        let end = range.end.min(self.tokens.len());
        // The next name of the same level : after a type or a default.
        let next_one = |at: usize| {
            let depth = self.tokens[at].depth;
            let is_next = |next: &usize| {
                let token = &self.tokens[*next];
                token.depth < depth || (token.depth == depth && token.is(","))
            };
            (at + 1..end).find(is_next).unwrap_or(end)
        };
        let mut names = Vec::new();
        let mut at = range.start;
        while at < end {
            let token = &self.tokens[at];
            let after = self.at(self.significant(at + 1));
            let is_a_key =
                after.is_some_and(|after| after.is(":")) && self.opener_of(at).is_some_and(|open| open.is("{"));
            // `{ a, b: c }: { a: string, b: number }`, `[a, b]: number[]`
            let ends_a_pattern =
                (token.is("}") || token.is("]")) && after.is_some_and(|after| after.is(":") || after.is("="));
            if token.kind == Kind::Ident && !is_a_key {
                names.push(norm(&token.text));
                at = next_one(at);
            } else if ends_a_pattern {
                at = next_one(at);
            } else {
                at += 1;
            }
        }
        names
    }

    /// The bracket what stands at `at` is in.
    fn opener_of(&self, at: usize) -> Option<&Token> {
        let depth = self.tokens.get(at)?.depth;
        (0..at).rev().map(|before| &self.tokens[before]).find(|before| before.depth < depth)
    }

    // ---------------------------------------------------------------------------------------------------- functions

    /// The tokens of the names which another function declares as well, each with what is told of it.
    fn names_of_several_functions(&self) -> Vec<(usize, Told)> {
        let functions = self.methods();
        if functions.is_empty() {
            return Vec::new();
        }
        let of_the_file: HashSet<String> = {
            let is_outside = |assignment: &Assignment| {
                !functions.iter().any(|function| function.body.contains(&assignment.target.start))
            };
            self.assignments()
                .iter()
                .filter(|assignment| is_outside(assignment) && self.declares_its_names(assignment))
                .flat_map(|assignment| self.names_given(assignment))
                .collect()
        };
        let declared: Vec<HashSet<String>> =
            functions.iter().map(|function| self.names_declared_in(function)).collect();
        let is_main = |function: &Method| function.holder.is_none() && function.name.eq_ignore_ascii_case("main");
        let mut found = Vec::new();
        for (number, function) in functions.iter().enumerate() {
            let is_elsewhere = |name: &&String| {
                of_the_file.contains(*name)
                    // The names of `main` keep their own.
                    || (!is_main(function)
                        && declared.iter().enumerate().any(|(other, names)| other != number && names.contains(*name)))
            };
            let names: HashSet<String> =
                declared[number].iter().filter(is_elsewhere).filter(|name| **name != self.root).cloned().collect();
            if names.is_empty() {
                continue;
            }
            let told = Told { names, suffix: format!("{APART}{}", number + 1), is_of_a_block: false };
            found.extend(self.variables_of(&told, function.at + 1..function.body.end));
        }
        found
    }

    /// The names a function declares : its parameters, its variables, what its loops and callbacks go through.
    fn names_declared_in(&self, function: &Method) -> HashSet<String> {
        let mut names: HashSet<String> = HashSet::new();
        for parameter in &function.parameters {
            match parameter {
                Parameter::Name(name) => {
                    names.insert(name.clone());
                }
                Parameter::Keys(keys) => names.extend(keys.iter().map(|(_, local)| local.clone())),
            }
        }
        let given = self.assignments_in(&function.body);
        let given = given.iter().filter(|assignment| self.declares_its_names(assignment));
        names.extend(given.flat_map(|assignment| self.names_given(assignment)));
        // (`rows.push(row)` declares nothing.)
        let handed_on = self.handed_on_in(&function.body);
        let handed_on = handed_on.iter().filter(|assignment| !assignment.is_put_into);
        names.extend(handed_on.flat_map(|assignment| self.names_given(assignment)));
        names
    }

    /// Whether an assignment makes its names, and does not only change them : `const id = …`.
    fn declares_its_names(&self, assignment: &Assignment) -> bool {
        const DECLARES: [&str; 6] = ["const", "let", "var", "val", "mut", "final"];
        let target = &self.tokens[assignment.target.clone()];
        // `const { limit } = …`
        assignment.operator.is_some_and(|at| !self.destructured(at).is_empty())
            || target.iter().any(|token| DECLARES.contains(&token.text.as_str()))
    }

    /// The tokens of a range which are one of the names something is told of, or a text with code in it.
    fn variables_of(&self, told: &Told, within: Range<usize>) -> Vec<(usize, Told)> {
        (within.start..within.end.min(self.tokens.len()))
            .filter(|at| {
                let token = &self.tokens[*at];
                !token.holes.is_empty() || (told.is_one(token) && self.is_a_variable(*at))
            })
            .map(|at| (at, told.clone()))
            .collect()
    }

    /// Whether the name at `at` stands for a variable, and not for a property, a key or a named argument.
    fn is_a_variable(&self, at: usize) -> bool {
        let before = self.significant_before(at).map(|before| &self.tokens[before]);
        if before.is_some_and(super::reader::is_link) {
            return false;
        }
        let after = self.at(self.significant(at + 1));
        let is_first = before.is_none_or(|before| before.is("{") || before.is(",") || before.is("("));
        if !is_first {
            return true;
        }
        if after.is_some_and(|after| after.is(":")) {
            // `(id: string)` : a parameter with its type. `{ id: … }` : a key.
            return self.opener_of(at).is_some_and(|open| open.is("("));
        }
        true
    }
}

/// What is told of some names.
#[derive(Clone)]
struct Told {
    names: HashSet<String>,
    suffix: String,
    is_of_a_block: bool,
}

impl Told {
    /// Whether a token is one of the names. (A class and a type begin with a capital letter : `Orders` is not `orders`.)
    fn is_one(&self, token: &Token) -> bool {
        token.kind == Kind::Ident
            && !token.text.starts_with(char::is_uppercase)
            // (An inner block has its own of a name which the one around it declares too.)
            && self.names.contains(&norm(if self.is_of_a_block { plain(&token.text) } else { &token.text }))
    }
}

/// Puts the number of its function or block behind a name, and behind the names in the code of a text.
fn tell_apart(token: &mut Token, told: &Told) {
    if told.is_one(token) {
        token.text = format!("{}{}", plain(&token.text), told.suffix);
    }
    for hole in &mut token.holes {
        for at in 0..hole.len() {
            let is_a_property = at.checked_sub(1).is_some_and(|before| super::reader::is_link(&hole[before]));
            if !hole[at].holes.is_empty() || !is_a_property {
                tell_apart(&mut hole[at], told);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// The names of a code which were told apart, each with how often it stands there.
    fn names_of(source: &Source<'_>) -> Vec<String> {
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        let told_apart = source.tokens.iter().filter(|token| token.kind == Kind::Ident && token.text.contains(APART));
        told_apart.for_each(|token| *seen.entry(token.text.as_str()).or_default() += 1);
        seen.into_iter().map(|(name, times)| format!("{name} {times}")).collect()
    }

    #[test]
    fn the_names_two_functions_declare_are_told_apart() {
        let code = "const rows = [];
async function mine(g: any, id: string, { limit, sort: by }: any) {
    const body = { id, limit, by, at: rows.length };
    body.id = `${id} ${body.id}`;
    return [id].map((one) => ({ id: one, body }));
}
async function main(g: any) {
    const id = g.req.body.id;
    const { limit } = g.req.body;
    const rows = await mine(g, id, { limit, sort: 1 });
    return rows.map((one) => one.id);
}";
        let source = Source::read_apart(code, Family::JavaScript);
        // `body` and `by` are of one function alone. `rows` of `main` hides the one of the file. A key is no variable.
        assert_eq!(names_of(&source), ["id'1 3", "limit'1 2", "one'1 2", "rows'2 2"]);
        let hole = source.tokens.iter().find(|token| !token.holes.is_empty()).expect("the text");
        assert_eq!(hole.holes[0][0].text, "id'1");
        assert_eq!(hole.holes[1].iter().map(|token| token.text.as_str()).collect::<Vec<_>>(), ["body", ".", "id"]);
        // What a function is called is no variable of it, and `g` is one thing everywhere.
        assert!(source.functions.contains_key("mine") && source.root == "g");
        assert_eq!(plain("id'1"), "id");
        // One function, or none whose names meet : nothing to tell apart.
        for alone in [
            "async function main(g: any) { const id = 1; return id; }",
            "function a(x) { return x; }\nfunction main(g) { const y = a(1); return y; }",
        ] {
            assert_eq!(names_of(&Source::read_apart(alone, Family::JavaScript)), Vec::<String>::new());
        }
    }

    #[test]
    fn the_names_two_blocks_declare_are_told_apart() {
        let code = "async function main(g: any, { limit }: any) {
    const Orders = 5;
    for (const order of mine) { use(order.id, `${order.name}`); }
    for (const order of others) { const { id, name: limit } = order; use(limit, { order, id }); }
    const ids = others.map((order: Row): string => order.id);
    const all = others.map(({ id, order }) => { return { id, at: order }; });
    if (a) { const id: number = 1; use(id); } else { const list: any[] = []; list.push(5); }
    list.filter(async function (id) { return id > limit; });
    order.save(Orders);
}";
        let source = Source::read_blocks_apart(code, Family::JavaScript);
        let names: Vec<&str> =
            source.tokens.iter().filter(|token| token.text.contains(APART)).map(|token| token.text.as_str()).collect();
        // Each block has its own `order`, `id` and `limit`. The `order` at the end is none of theirs, and `Orders` is no `orders`.
        let numbers: Vec<&str> = names.iter().map(|name| name.split_once(APART).expect("the number").1).collect();
        assert_eq!(
            names.iter().map(|name| plain(name)).collect::<Vec<_>>(),
            [
                "order", "order", "order", "id", "limit", "order", "limit", "order", "id", "order", "order", "id",
                "order", "id", "order", "id", "id", "id", "id",
            ]
        );
        let of_one = |range: Range<usize>| numbers[range].iter().collect::<HashSet<_>>().len() == 1;
        assert!(of_one(0..2) && of_one(9..11) && of_one(11..15) && of_one(15..17) && of_one(17..19), "{names:?}");
        assert_eq!(
            names.iter().map(|name| name.split_once(APART).expect("the number").1).collect::<HashSet<_>>().len(),
            7,
            "{names:?}"
        );
        // The names of the text in the first loop are the ones of the loop.
        let hole = source.tokens.iter().find(|token| !token.holes.is_empty()).expect("the text");
        assert_eq!(hole.holes[0][0].text, names[0]);
        // One declaration alone, and a name which is only given something else, stay as they are.
        let alone = "async function main(g: any) { let find = {}; if (g.req.body.a) { find = { a: 1 }; } for (const one of a) { use(one, find); } }";
        assert_eq!(names_of(&Source::read_blocks_apart(alone, Family::JavaScript)), Vec::<String>::new());
    }

    #[test]
    fn a_variable_of_the_file_is_the_same_in_every_function() {
        // `find` is made by one function and used by another one : nothing of it may be lost.
        let code = "let find = {};
const list = [];
function prepare(g) { find = g.req.body.find; list.push(find); }
async function main(g) { prepare(g); return [find, list]; }";
        assert_eq!(names_of(&Source::read_apart(code, Family::JavaScript)), Vec::<String>::new());
    }
}
