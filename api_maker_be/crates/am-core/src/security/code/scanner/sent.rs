//! Whether the text a caller writes gets into what the code makes of it : a statement of SQL, a path, an address, a
//! command.
//!
//! A value which only depends on the request holds no text of it : one the caller chooses among the ones of the code
//! (`kind === 'a' ? 'orders' : 'items'`, `TABLES[kind]`), a number made of it, and one which the code held to a list or to a
//! pattern first (`if (!SORTS.includes(sort)) throw …`). So what a finding advises closes it.

use super::super::reader::is_the_norm_of;
use super::follow::sounds_like_an_address;
use super::names::OtherName;
use super::objects::{Holder, Put, Under};
use super::*;

/// The methods which ask whether a list has a value.
const HAS: [&str; 8] =
    ["arraykeyexists", "contains", "containskey", "has", "haskey", "hasownproperty", "inarray", "includes"];
/// The ones which ask whether a pattern fits it.
const FITS: [&str; 8] = ["fullmatch", "ismatch", "match", "matches", "matchstring", "pregmatch", "search", "test"];

/// Whether an address has its host and a `/` behind it (`https://api.partner.com/v1`) : what is added to it stays there.
fn closes_its_host(address: &str) -> bool {
    address.split_once("://").is_some_and(|(_, rest)| rest.find('/').is_some_and(|at| at > 0))
}

/// How to tell a text which is not of the code : in a range, and in the code of a string.
struct Others<'o> {
    range: &'o dyn Fn(&Range<usize>) -> bool,
    hole: &'o dyn Fn(&[Token]) -> bool,
}

/// Whose text is looked for in a value.
#[derive(Debug, Clone, Copy)]
enum Texts<'t> {
    OfTheCaller,
    /// Of the rows this code reads, under these names, and of the ones it was handed : of the person, or by the choice of the
    /// caller.
    OfRows(&'t [String]),
}

/// How many questions about texts are asked because of another one at most, one name after the other. The answer is yes then : what
/// nobody can say is told.
const MOST_DEEP: usize = 100;

/// What is known of the names and the keys which hold a text the caller wrote.
#[derive(Debug, Default)]
pub(super) struct KnownTexts {
    /// How much was known of the calls.
    state: (usize, usize),
    /// Each of them with the functions its texts went through.
    found: HashMap<(usize, Holder), bool>,
    /// The ones which are being worked out, and hold none as far as is known now.
    open: HashSet<(usize, Holder)>,
    /// Whether one was found to hold a text since the first one was asked for.
    has_a_new_one: bool,
    /// How many are asked because of another one.
    deep: usize,
}

/// Whether a path of the request is a text the caller wrote, after the functions `cleans` had it.
fn is_a_text_of_the_request(path: &[String], root: &str, cleans: &[&str]) -> bool {
    path.len() >= 3
        && path[0] == root
        && path[1] == "req"
        && ([MADE, HOSTED].contains(&path[2].as_str())
            || (path[2] == QUOTED && cleans != flow::CLEANS_AN_ADDRESS)
            || REQUEST_INPUTS.contains(&path[2].as_str()))
        // (`const n = g.req.body.list.length` : `n` stands for that path.)
        && !(path.len() > 4 && path.last().is_some_and(|last| last == flow::LENGTH))
}

/// The column of a row the code was handed which a path is : of a row of the person, of one the caller chose, or of one the code
/// read (`hook.url` of `Sender.send(g, hook)`). Some(None) when it is one of the person's and not known which. (Not an address
/// whose host is one of the code, with such a value in it.)
fn column_of_a_row(path: &[String]) -> Option<Option<&String>> {
    if path.len() < 4 || path[1] != "req" || path.last().is_some_and(|last| last == HOSTED || last == flow::LENGTH) {
        return None;
    }
    let column_from = |at: usize| path[at..].iter().find(|part| *part != "*" && !part.starts_with(OF_A_TABLE));
    match (path[2].as_str(), path[3].as_str()) {
        ("auth", OWN) => Some(column_from(4)),
        (CHOSEN, ROW) => column_from(4).map(Some),
        (KEPT, _) => column_from(3).map(Some),
        _ => None,
    }
}

fn is_a_test(call: &Call) -> bool {
    HAS.contains(&call.method.as_str()) || FITS.contains(&call.method.as_str())
}

impl Scanning<'_> {
    /// Whether the text the caller writes is in a value, after the functions `cleans` had it.
    pub(super) fn sends_a_text(&self, range: &Range<usize>, cleans: &[&str]) -> bool {
        self.tainted(range) && self.holds_a_sent_text(range, cleans)
    }

    /// Whether the text the caller writes is in the code a string holds.
    pub(super) fn sends_a_text_into(&self, hole: &[Token], cleans: &[&str]) -> bool {
        let inner = self.source.of_hole(hole);
        self.is_text_in(&inner, &(0..inner.tokens.len()), Texts::OfTheCaller, cleans)
    }

    /// How many of the followed calls say something about where the texts go.
    fn calls_which_matter_to_texts(&self) -> usize {
        self.ran.iter().filter(|ran| ran.matters_to_texts()).count()
    }

    /// Whether a name holds a text the caller wrote, through assignments, loops, the keys of objects and the parameters of functions.
    /// Worked out when somebody asks for it, and from what it is given alone.
    fn is_given_a_sent_text(&self, name: &str, cleans: &[&str]) -> bool {
        // (A name which holds nothing of what was sent holds no text of it.)
        let is_one = |names: &[String]| names.iter().any(|known| known == name);
        if is_one(&self.seen.text_names) {
            return true;
        }
        if !(is_one(&self.tainted) || is_one(&self.sent_in_parts)) {
            return false;
        }
        self.holds_one(Holder::Name(name.to_owned()), cleans, &|| {
            let puts = self.puts();
            // (What its object got by another name : `const same = about; same.url = g.req.body.url;`.)
            let by_others = |other: &OtherName| {
                puts.of_a_name(&other.name).any(|put| !put.is_all() && self.puts_a_sent_text(put, cleans))
            };
            puts.of_a_name(name).any(|put| self.puts_a_sent_text(put, cleans))
                || puts.arguments_of(name).iter().any(|value| self.holds_a_sent_text(value, cleans))
                || self.other_names_of(name).iter().any(by_others)
        })
    }

    /// Whether something holds a text of the caller, by what it is given. That may be asked because of itself (`a = b; b = a;`, `row =
    /// next(row.id);`) : each is asked once then, however many ways lead to it, and all of them again as long as that finds a new one.
    fn holds_one(&self, holder: Holder, cleans: &[&str], is_given_one: &dyn Fn() -> bool) -> bool {
        // (The same as long as nothing more is known of the calls.)
        let state = (self.calls_which_matter_to_texts(), self.local.len());
        let key = (cleans.len(), holder);
        let is_the_first = {
            let mut known = self.sent_names.borrow_mut();
            if known.state != state {
                *known = KnownTexts { state, ..KnownTexts::default() };
            }
            if let Some(found) = known.found.get(&key) {
                return *found;
            }
            // What one of them holds is not said by itself.
            if known.open.contains(&key) {
                return false;
            }
            if known.deep >= MOST_DEEP {
                return true;
            }
            known.open.is_empty()
        };
        loop {
            {
                let mut known = self.sent_names.borrow_mut();
                known.open.insert(key.clone());
                known.deep += 1;
            }
            let holds_one = is_given_one();
            let known = &mut *self.sent_names.borrow_mut();
            known.deep -= 1;
            if holds_one {
                known.found.insert(key.clone(), true);
                known.has_a_new_one = true;
            }
            // (The others which were asked on the way stay open.)
            if !is_the_first {
                return holds_one;
            }
            let open = std::mem::take(&mut known.open);
            let has_a_new_one = std::mem::take(&mut known.has_a_new_one);
            if holds_one {
                return true;
            }
            // What held none before another one was found may hold one now.
            if !has_a_new_one {
                known.found.extend(open.into_iter().map(|key| (key, false)));
                return false;
            }
        }
    }

    /// Whether what a name is given holds such a text : of `const { url } = about;` what stands under the key.
    fn puts_a_sent_text(&self, put: &Put, cleans: &[&str]) -> bool {
        if put.taken.is_empty() {
            return self.holds_a_sent_text(&put.value, cleans);
        }
        let under = self.under_a_value(&put.value, &put.taken);
        let is_shown = !(under.is_open || under.is_cut);
        if is_shown { self.has_a_sent_text(&under, cleans) } else { self.holds_a_sent_text(&put.value, cleans) }
    }

    /// Whether such a text may stand under a key of an object.
    fn has_a_sent_text(&self, under: &Under, cleans: &[&str]) -> bool {
        let is_one = |path: &Vec<String>| is_a_text_of_the_request(path, self.root(), cleans);
        under.paths.iter().chain(under.held.iter().filter_map(|held| held.path.as_ref())).any(is_one)
            || under
                .held
                .iter()
                .filter(|held| held.path.is_none())
                .any(|held| self.holds_a_sent_text(&held.value, cleans))
    }

    fn holds_a_sent_text(&self, range: &Range<usize>, cleans: &[&str]) -> bool {
        self.is_text_in(self.source, range, Texts::OfTheCaller, cleans)
    }

    /// Whether a chain starts with a name which holds a text that is looked for, by the key it takes of it.
    fn is_named_there(&self, source: &Source<'_>, chain: &Chain, texts: Texts<'_>, cleans: &[&str]) -> bool {
        let token = &source.tokens[chain.tokens.start];
        match texts {
            Texts::OfRows(names) => names.iter().any(|name| is_the_norm_of(name, &token.text)),
            Texts::OfTheCaller => {
                if !self.is_given_a_sent_text(&norm(&token.text), cleans) {
                    return false;
                }
                // By the key which is read. One the code does not show counts as the whole.
                let asked = if std::ptr::eq(source, self.source) {
                    self.under(chain).map(|under| (Holder::At(chain.tokens.start), under))
                } else {
                    // (`${about.shopId}` : the code of a string has no place of its own. What the name is given anywhere counts.)
                    let of_it = self.name_and_keys(chain).filter(|(_, keys)| !keys.is_empty());
                    of_it.and_then(|(name, keys)| {
                        let under = self.under_a_name(&name, &keys, self.part.within.end)?;
                        Some((Holder::Under(name, keys), under))
                    })
                };
                asked.is_none_or(|(holder, under)| {
                    under.is_open
                        || under.is_cut
                        || self.holds_one(holder, cleans, &|| self.has_a_sent_text(&under, cleans))
                })
            }
        }
    }

    /// Whether the code of a string speaks of such a name at all.
    fn is_named_in(&self, hole: &[Token], texts: Texts<'_>, cleans: &[&str]) -> bool {
        hole.iter().any(|token| {
            token.holes.iter().any(|hole| self.is_named_in(hole, texts, cleans))
                || token.kind == Kind::Ident
                    && match texts {
                        Texts::OfRows(names) => names.iter().any(|name| is_the_norm_of(name, &token.text)),
                        Texts::OfTheCaller => self.is_given_a_sent_text(&norm(&token.text), cleans),
                    }
        })
    }

    /// The row an address comes from, when its host is one a row holds : `fetch(hook.url)`. The request says nothing of it, who
    /// wrote the row does.
    pub(super) fn stored_address(&self, address: &Range<usize>) -> Option<Stored> {
        let known = self.names_of_rows();
        let NamesOfRows { rows, texts: names } = known.as_ref();
        let texts = Texts::OfRows(names);
        let is_of_a_row = |range: &Range<usize>| self.is_text_in(self.source, range, texts, flow::CLEANS_AN_ADDRESS);
        let is_in_the_hole = |hole: &[Token]| {
            let inner = self.source.of_hole(hole);
            self.is_text_in(&inner, &(0..inner.tokens.len()), texts, flow::CLEANS_AN_ADDRESS)
        };
        let of_others = Others { range: &is_of_a_row, hole: &is_in_the_hole };
        if !is_of_a_row(address) || self.has_a_host(address, 0, &of_others) {
            return None;
        }
        // `hook.url`, and a name it was given : the column, and the table of the row.
        let mut found = Stored { table: None, column: None };
        let mut looked_at = vec![address.clone()];
        for at in 0..8 {
            let Some(range) = looked_at.get(at).cloned() else { break };
            let mut paths: Vec<(String, Vec<String>)> = Vec::new();
            for chain in self.source.chains_in(&range) {
                paths.push((norm(&self.source.tokens[chain.tokens.start].text), chain.path.clone()));
            }
            paths.extend(
                self.source
                    .chains_in_strings(&range)
                    .into_iter()
                    .map(|path| (path.first().cloned().unwrap_or_default(), path)),
            );
            for (first, path) in paths {
                let mut of_a_row: Option<Stored> = None;
                if let Some((_, table)) = rows.iter().find(|(name, _)| *name == first) {
                    // (`g.req.*chosen.url` is what `hook.url` stands for : the words with a `*` are no columns.)
                    let is_of_the_request = path.first().is_some_and(|root| root == self.root());
                    let from = if is_of_the_request { 3 } else { 1 };
                    let column = path.iter().skip(from).find(|part| !part.starts_with('*')).cloned();
                    let column = column.or_else(|| self.column_taken_as(&first));
                    of_a_row = Some(Stored { table: table.clone(), column });
                } else if let Some(column) = column_of_a_row(&path) {
                    let table = follow::table_of_a_path(&path).map(str::to_owned);
                    of_a_row = Some(Stored { table, column: column.cloned() });
                }
                // `${bucket.name}.${base.host}` : the one which reads as an address says where it leads, else the first one.
                if let Some(one) = of_a_row {
                    let is_an_address = one.column.as_deref().is_some_and(sounds_like_an_address);
                    if is_an_address {
                        return Some(one);
                    }
                    if found.column.is_none() {
                        found = one;
                    }
                }
                let given =
                    self.assignments.iter().filter(|assignment| self.source.names_given(assignment).contains(&first));
                looked_at.extend(
                    given
                        .map(|assignment| assignment.value.clone())
                        .filter(|value| !looked_at.contains(value))
                        .collect::<Vec<_>>(),
                );
            }
        }
        Some(found)
    }

    /// The column a name was taken out of a row by : `url` of `const { url: address } = hook;`, of `for (const { url } of hooks)`.
    pub(super) fn column_taken_as(&self, name: &str) -> Option<String> {
        self.assignments.iter().find_map(|assignment| {
            if assignment.name.as_deref() == Some(name) {
                return assignment.key.as_deref().map(norm);
            }
            let taken = assignment.operator.map(|at| self.source.destructured(at)).unwrap_or_default();
            taken.iter().find(|(_, local)| norm(local) == name).map(|(key, _)| norm(key))
        })
    }

    /// The table a call of the database names, when the account has it.
    pub(super) fn table_of_a_read(&self, call: &Call) -> Option<String> {
        self.names_table(call, &self.context.tables, |table| &table.table).map(|table| table.table.clone())
    }

    /// The names which hold the rows this code reads, each with its table.
    pub(super) fn rows_of_tables(&self) -> Rc<RowsOfTables> {
        // (The same as long as no other call gives rows.)
        let state = self.ran.iter().filter(|ran| ran.followed.gives.is_a_row).count();
        if let Some((_, known)) = self.rows_of_tables.borrow().as_ref().filter(|(known, _)| *known == state) {
            return Rc::clone(known);
        }
        let mut rows = RowsOfTables::new();
        for (call, _) in self.calls_of_db().filter(|(_, method)| READS.contains(method)) {
            let table = self.table_of_a_read(call);
            let names = self.names_of_the_rows_of(std::slice::from_ref(&call.tokens));
            rows.extend(names.into_iter().map(|name| (name, table.clone())));
        }
        // `Hooks.find(g, { open: true })` : the ones a method reads.
        for ran in self.ran.iter().filter(|ran| ran.followed.gives.is_a_row) {
            let names = self.names_of_the_rows_of(std::slice::from_ref(&ran.tokens));
            rows.extend(names.into_iter().map(|name| (name, ran.followed.gives.table.clone())));
        }
        let known = Rc::new(rows);
        *self.rows_of_tables.borrow_mut() = Some((state, Rc::clone(&known)));
        known
    }

    /// The names which hold the rows this code reads, and the ones which hold a text of a row.
    fn names_of_rows(&self) -> Rc<NamesOfRows> {
        // (The same as long as nothing more is known of the calls.)
        let of_rows = self.ran.iter().filter(|ran| ran.followed.gives.is_a_row).count();
        let state = (self.calls_which_matter_to_texts() + of_rows, self.local.len());
        if let Some((_, known)) = self.names_of_rows.borrow().as_ref().filter(|(known, _)| *known == state) {
            return Rc::clone(known);
        }
        let rows = self.rows_of_tables();
        let mut texts: Vec<String> = rows.iter().map(|(name, _)| name.clone()).collect();
        for _ in 0..3 {
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if given.iter().any(|name| !texts.contains(name))
                    && self.is_text_in(self.source, &assignment.value, Texts::OfRows(&texts), flow::CLEANS_AN_ADDRESS)
                {
                    texts.extend(given.into_iter().filter(|name| !texts.contains(name)).collect::<Vec<_>>());
                }
            }
        }
        let known = Rc::new(NamesOfRows { rows, texts });
        *self.names_of_rows.borrow_mut() = Some((state, Rc::clone(&known)));
        known
    }

    /// Whether a text of the caller, or one a row holds, is in the value of a range of a source.
    fn is_text_in(&self, source: &Source<'_>, range: &Range<usize>, texts: Texts<'_>, cleans: &[&str]) -> bool {
        let is_of_the_request = |path: &[String]| match texts {
            Texts::OfRows(_) => column_of_a_row(path).is_some(),
            Texts::OfTheCaller => is_a_text_of_the_request(path, &source.root, cleans),
        };
        let is_of_the_caller = matches!(texts, Texts::OfTheCaller);
        let is_of_the_code = std::ptr::eq(source, self.source);
        // The calls of helpers whose answer holds nothing of what they are given. (Asked for only where there is something.)
        let settled: OnceCell<Vec<Range<usize>>> = OnceCell::new();
        let settled_calls = || {
            settled.get_or_init(|| {
                if !is_of_the_code {
                    let mut calls = source.calls_in(range);
                    calls.retain(|call| is_of_the_caller && self.is_helper_which_keeps_the_text(source, call, cleans));
                    return calls.into_iter().map(|call| call.tokens).collect();
                }
                let is_there = |tokens: &Range<usize>| range.start <= tokens.start && tokens.end <= range.end;
                let rows =
                    self.calls_of_db().filter(|(_, method)| READS.contains(method)).map(|(call, _)| &call.tokens);
                let kept = self.ran.iter().filter(|ran| ran.keeps_the_text(cleans)).map(|ran| &ran.tokens);
                kept.chain(rows).filter(|tokens| is_there(tokens)).cloned().collect()
            })
        };
        // An argument is asked about inside the call it is given to : that call swallows nothing of it then.
        let is_swallowed = |start: usize| {
            settled_calls()
                .iter()
                .any(|call| range.start <= call.start && call.end <= range.end && call.contains(&start))
        };
        let sends = |start: usize| !is_swallowed(start) && flow::stays_a_text(source, range, start, cleans);
        let in_the_code = source.chains_in(range).iter().any(|chain| {
            let start = chain.tokens.start;
            let is_named = || !flow::names_a_key(source, start) && self.is_named_there(source, chain, texts, cleans);
            (is_of_the_request(&chain.path) || is_named()) && sends(start) && !self.is_held_to_a_list(chain)
        });
        in_the_code
            || (is_of_the_code
                && self.ran.iter().any(|ran| {
                    let gives_it =
                        if is_of_the_caller { ran.gives_a_sent_text(cleans) } else { ran.gives_a_text_of_a_row() };
                    range.contains(&ran.tokens.start) && gives_it && sends(ran.tokens.start)
                }))
            || range.clone().any(|at| {
                source.tokens[at].holes.iter().any(|hole| {
                    // (Most of them speak of something else.)
                    let is_worth_a_look = source.speaks_of_the_request(hole) || self.is_named_in(hole, texts, cleans);
                    is_worth_a_look && {
                        let inner = source.of_hole(hole);
                        self.is_text_in(&inner, &(0..inner.tokens.len()), texts, cleans)
                    }
                }) && sends(at)
            })
    }

    /// Whether the code goes by a test of a value before it uses it : that a list has it (`SORTS.includes(sort)`), or that a
    /// pattern from its start to its end fits it (`/^[a-z]+$/.test(sort)`).
    fn is_held_to_a_list(&self, chain: &Chain) -> bool {
        let is_it = |range: &Range<usize>| {
            let value = self.source.skip_casts(range);
            self.source.chain_at(value.start).is_some_and(|given| {
                given.path == chain.path
                    && given.tail == Tail::Path
                    && self.source.significant(given.tokens.end) >= range.end
            })
        };
        self.tests_of_values().iter().any(|call| {
            let method = call.method.as_str();
            let given = call.args.iter().position(is_it);
            let is_tested = if HAS.contains(&method) {
                // The list is one of the code, not of the caller.
                let holder = call.tokens.start..call.args.first().map_or(call.tokens.end, |first| first.start);
                given.is_some() && !self.tainted(&holder)
            } else {
                (given.is_some() || call.path == chain.path) && self.has_a_whole_pattern(call)
            };
            is_tested && self.decides_by(&call.tokens)
        })
    }

    /// The calls which ask whether a list has a value (`SORTS.includes(sort)`), or whether a pattern fits it.
    fn tests_of_values(&self) -> &[Call] {
        self.tests.get_or_init(|| {
            let tokens = &self.source.tokens;
            // `/^[a-z]+$/.test(sort)`, `['name', 'price'].includes(sort)` : on what is written there.
            let on_a_literal = self.part.within.clone().filter_map(|at| {
                let token = &tokens[at];
                if token.kind != Kind::Str && !token.is("]") {
                    return None;
                }
                let call = self.source.call_after(at + 1).filter(is_a_test)?;
                let start = if token.kind == Kind::Str {
                    at
                } else {
                    (0..at).rev().find(|open| tokens[*open].depth == token.depth && tokens[*open].is("["))?
                };
                Some(Call { tokens: start..call.tokens.end, ..call })
            });
            self.calls.iter().filter(|call| is_a_test(call)).cloned().chain(on_a_literal).collect()
        })
    }

    /// Whether the code goes by a test : it is asked by a condition, or before the `?` of a choice.
    fn decides_by(&self, test: &Range<usize>) -> bool {
        let depth = self.source.tokens[test.start].depth;
        let is_a_choice = (test.end..self.source.statement_end(test.start))
            .take_while(|at| self.source.tokens[*at].depth >= depth)
            .any(|at| self.source.tokens[at].is("?") && self.source.tokens[at].depth == depth);
        is_a_choice || self.is_gone_by(test)
    }

    /// Whether a call tests a text by a pattern from its start (`^`) to its end (`$`) : written there, or under a name.
    fn has_a_whole_pattern(&self, call: &Call) -> bool {
        let is_whole = |token: &Token| token.kind == Kind::Str && token.text.contains('^') && token.text.contains('$');
        let named = |at: usize| {
            let name = norm(&self.source.tokens[at].text);
            self.source.tokens[at].kind == Kind::Ident
                && self.assignments.iter().any(|assignment| {
                    self.source.names_given(assignment).contains(&name)
                        && self.source.tokens[assignment.value.clone()].iter().any(is_whole)
                })
        };
        call.tokens.clone().any(|at| is_whole(&self.source.tokens[at]) || named(at))
    }

    /// Whether a call inside a string runs a method of a utility class whose answer holds nothing of the text it is given.
    fn is_helper_which_keeps_the_text(&self, source: &Source<'_>, call: &Call, cleans: &[&str]) -> bool {
        let is_sent = |argument: &Range<usize>| self.is_text_in(source, argument, Texts::OfTheCaller, cleans);
        self.follow_in_a_string(source, call, is_sent).is_some_and(|ran| ran.keeps_the_text(cleans))
    }

    /// The string a text is made from with everything it is put together with : `'SELECT … ' + id`, `'SELECT … '.concat(id)`,
    /// `['SELECT … ', id].join(' ')`.
    pub(super) fn text_around(&self, at: usize) -> Range<usize> {
        const PUTS_TOGETHER: [&str; 4] = ["concat", "format", "join", "sprintf"];
        let tokens = &self.source.tokens;
        let mut range = self.source.statement_of(at);
        // The value of a key, an argument : up to the commas beside it.
        let own = |range: &Range<usize>, at: usize| {
            let depth = tokens[at].depth;
            let is_comma = |index: &usize| tokens[*index].depth == depth && tokens[*index].is(",");
            let start = (range.start..at).rev().find(is_comma).map_or(range.start, |comma| comma + 1);
            let end = (at..range.end).find(is_comma).unwrap_or(range.end);
            start..end
        };
        let mut start = at;
        loop {
            let Some(open) = range.start.checked_sub(1).filter(|open| tokens[*open].is("(") || tokens[*open].is("["))
            else {
                return own(&range, start);
            };
            let before = self.source.significant_before(open);
            let name = before.filter(|at| tokens[*at].kind == Kind::Ident).map(|at| norm(&tokens[at].text));
            let is_a_group = tokens[open].is("(") && name.is_none();
            let is_a_list = tokens[open].is("[") && {
                let after = self.source.closing(open) + 1;
                tokens.get(after + 1).is_some_and(|joins| norm(&joins.text) == "join")
            };
            let puts_together = name.is_some_and(|name| PUTS_TOGETHER.contains(&name.as_str()));
            if !(is_a_group || is_a_list || puts_together) {
                return own(&range, start);
            }
            start = open;
            range = self.source.statement_of(open);
        }
    }

    /// Whether the host of an address is in the code : `https://api.partner.com/orders/${id}`, `${BASE}/orders/${id}`. What
    /// the caller sends stands behind it then.
    pub(super) fn has_a_host_of_the_code(&self, address: &Range<usize>) -> bool {
        let is_sent = |range: &Range<usize>| self.sends_a_text(range, flow::CLEANS_AN_ADDRESS);
        let is_in_the_hole = |hole: &[Token]| self.sends_a_text_into(hole, flow::CLEANS_AN_ADDRESS);
        self.has_a_host(address, 0, &Others { range: &is_sent, hole: &is_in_the_hole })
    }

    /// [`Self::has_a_host_of_the_code`] for an address with a text of `others` in it.
    fn has_a_host(&self, address: &Range<usize>, level: usize, others: &Others<'_>) -> bool {
        const MAKES_A_TEXT: [&str; 3] = ["format", "sprintf", "url"];
        let value = self.source.skip_casts(address);
        let Some(first) = self.source.at(value.start).filter(|_| level < 4 && !value.is_empty()) else { return false };
        if first.kind == Kind::Str {
            return self.starts_with_a_host(first, level, others);
        }
        let Some(chain) = self.source.chain_at(value.start) else { return false };
        if let Tail::Call { method, args, .. } = &chain.tail {
            return MAKES_A_TEXT.contains(&method.as_str())
                && args.first().is_some_and(|text| self.has_a_host(text, level + 1, others));
        }
        // An address the caller of a method put together : its host is the one of the code.
        if chain.path.len() > 2 && chain.path[1] == "req" && chain.path.last().is_some_and(|last| last == HOSTED) {
            return true;
        }
        let after = self.source.significant(chain.tokens.end);
        // `BASE + '/orders/' + id`
        if after < value.end {
            let is_put_before = self.source.at(after).is_some_and(|plus| plus.is("+"));
            let next = self.source.at(self.source.significant(after + 1));
            let is_apart = next.is_some_and(|next| next.kind == Kind::Str && next.value.starts_with('/'));
            // `BASE = 'https://api.partner.com/v1'` : whatever comes behind it stays there.
            let is_whole = || {
                let texts = self.texts_in(&chain.tokens);
                !texts.is_empty() && texts.iter().all(|text| closes_its_host(text))
            };
            return is_put_before && (is_apart || is_whole()) && !(others.range)(&chain.tokens);
        }
        chain.tokens.len() == 1 && self.is_given_a_host(&norm(&first.text), level, others)
    }

    /// Whether every value a name is given has a host of the code : `const url = 'https://api.partner.com/' + id;`.
    fn is_given_a_host(&self, name: &String, level: usize, others: &Others<'_>) -> bool {
        // (What `url += id` puts behind it leaves the host as it is.)
        let is_all = |of: &&Assignment| !of.is_put_into && self.source.names_given(of).contains(name);
        let mut given = self.assignments.iter().filter(is_all).peekable();
        given.peek().is_some() && given.all(|of| self.has_a_host(&of.value, level + 1, others))
    }

    /// Whether a text starts with a host the code gives, and a `/` behind it.
    fn starts_with_a_host(&self, text: &Token, level: usize, others: &Others<'_>) -> bool {
        let written =
            text.text.trim_start_matches(|letter: char| letter.is_ascii_alphabetic() || letter == '$' || letter == '@');
        let written = written.trim_start_matches(['"', '\'', '`']);
        let first_hole = text.holes.first().and_then(|hole| hole.first()).map(|token| token.start);
        // Up to the first value of the code in it.
        let until = first_hole.and_then(|at| at.checked_sub(text.end - written.len().min(text.end)));
        let known = until.and_then(|until| written.get(..until)).unwrap_or(written);
        if let Some((_, rest)) = known.split_once("://") {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            if !host.is_empty() && host.len() < rest.len() && !host.contains(['$', '{', '%']) {
                return true;
            }
        }
        // `${BASE}/orders/${id}` : a value of the code, then a `/`.
        let Some(hole) = text.holes.first().filter(|_| known.trim_matches(['$', '{', '#']).is_empty()) else {
            return false;
        };
        // `${base}/events` : what was put together before (`base = 'https://api.partner.com/' + shop`) has its host.
        if let [only] = hole.as_slice()
            && only.kind == Kind::Ident
            && self.is_given_a_host(&norm(&only.text), level, others)
        {
            return true;
        }
        // `${this.registry}${name}` : a constant with its host and the `/` behind it.
        let is_a_constant = hole.iter().rev().find(|token| token.kind == Kind::Ident).is_some_and(|name| {
            let is_a_name = hole.iter().all(|token| token.kind == Kind::Ident || token.is("."));
            is_a_name && self.constants.get(&norm(&name.text)).is_some_and(|text| closes_its_host(text))
        });
        if is_a_constant {
            return true;
        }
        // What stands behind a value, up to the end of the text.
        let behind = |hole: &[Token]| {
            let end = hole.last().map_or(text.end, |last| last.end);
            let rest = self.source.code.get(end..text.end).unwrap_or_default();
            rest.trim_start_matches(|letter: char| letter == '}' || letter.is_whitespace())
        };
        let rest = behind(hole);
        // `${protocol}//${host}${path}` : the host is the next one.
        if let Some(rest) = rest.strip_prefix("//") {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            if !host.is_empty() && !host.contains(['$', '{']) {
                return host.len() < rest.len();
            }
            let Some(next) = text.holes.get(1) else { return false };
            let is_a_path = |hole: &Vec<Token>| {
                hole.iter()
                    .rfind(|token| token.kind == Kind::Ident)
                    .is_some_and(|name| norm(&name.text).contains("path"))
            };
            let after = behind(next);
            let is_closed =
                after.len() < 2 || after.starts_with(['/', '?']) || text.holes.get(2).is_some_and(is_a_path);
            return is_closed && !(others.hole)(hole) && !(others.hole)(next);
        }
        rest.starts_with('/') && !(others.hole)(hole)
    }
}

#[cfg(test)]
#[path = "sent_tests.rs"]
mod tests;
