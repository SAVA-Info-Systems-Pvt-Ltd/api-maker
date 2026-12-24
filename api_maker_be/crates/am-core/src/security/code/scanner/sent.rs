//! Whether the text a caller writes gets into what the code makes of it : a statement of SQL, a path, an address, a
//! command.
//!
//! A value which only depends on the request holds no text of it : one the caller chooses among the ones of the code
//! (`kind === 'a' ? 'orders' : 'items'`, `TABLES[kind]`), a number made of it, and one which the code held to a list or to a
//! pattern first (`if (!SORTS.includes(sort)) throw …`). So what a finding advises closes it.

use super::*;

impl Scanning<'_> {
    /// Whether the text the caller writes is in a value, after the functions `cleans` had it.
    pub(super) fn sends_a_text(&self, range: &Range<usize>, cleans: &[&str]) -> bool {
        self.tainted(range) && self.holds_a_sent_text(range, &self.names_with_a_sent_text(cleans), cleans)
    }

    /// Whether the text the caller writes is in the code a string holds.
    pub(super) fn sends_a_text_into(&self, hole: &[Token], cleans: &[&str]) -> bool {
        let inner = self.source.of_hole(hole);
        let names = self.names_with_a_sent_text(cleans);
        self.is_sent_in(&inner, &(0..inner.tokens.len()), &names, cleans)
    }

    /// The names which hold a text the caller wrote, through assignments, loops and the parameters of functions.
    fn names_with_a_sent_text(&self, cleans: &[&str]) -> Vec<String> {
        let mut names = self.seen.input_names.clone();
        for _ in 0..3 {
            let before = names.len();
            for assignment in &self.assignments {
                let given = self.source.names_given(assignment);
                if given.iter().any(|name| !names.contains(name))
                    && self.holds_a_sent_text(&assignment.value, &names, cleans)
                {
                    names.extend(given.into_iter().filter(|name| !names.contains(name)).collect::<Vec<_>>());
                }
            }
            for call in self.calls.iter().filter(|call| call.path.is_empty()) {
                let Some(parameters) = self.source.functions.get(&call.method) else { continue };
                for (arg, parameter) in call.args.iter().zip(parameters) {
                    if !names.contains(parameter) && self.holds_a_sent_text(arg, &names, cleans) {
                        names.push(parameter.clone());
                    }
                }
            }
            if names.len() == before {
                break;
            }
        }
        names
    }

    fn holds_a_sent_text(&self, range: &Range<usize>, names: &[String], cleans: &[&str]) -> bool {
        self.is_sent_in(self.source, range, names, cleans)
    }

    /// Whether a text of the caller is in the value of a range of a source : of the code, or of the code inside a string.
    fn is_sent_in(&self, source: &Source<'_>, range: &Range<usize>, names: &[String], cleans: &[&str]) -> bool {
        let is_of_the_request = |path: &[String]| {
            path.len() >= 3
                && path[0] == source.root
                && path[1] == "req"
                && (path[2] == MADE || REQUEST_INPUTS.contains(&path[2].as_str()))
                // (`const n = g.req.body.list.length` : `n` stands for that path.)
                && !(path.len() > 4 && path.last().is_some_and(|last| last == flow::LENGTH))
        };
        let is_of_the_code = std::ptr::eq(source, self.source);
        // The calls of helpers whose answer holds nothing of what they are given.
        let settled: Vec<Range<usize>> = if is_of_the_code {
            self.ran.iter().filter(|ran| ran.keeps_the_text()).map(|ran| ran.tokens.clone()).collect()
        } else {
            let calls = source.calls_in(range);
            calls
                .into_iter()
                .filter(|call| self.is_helper_which_keeps_the_text(source, call, names, cleans))
                .map(|call| call.tokens)
                .collect()
        };
        let sends = |start: usize| {
            !settled.iter().any(|call| call.contains(&start)) && flow::stays_a_text(source, range, start, cleans)
        };
        let in_the_code = source.chains_in(range).iter().any(|chain| {
            let start = chain.tokens.start;
            let is_named = names.contains(&norm(&source.tokens[start].text)) && !flow::names_a_key(source, start);
            (is_named || is_of_the_request(&chain.path)) && sends(start) && !self.is_held_to_a_list(chain)
        });
        in_the_code
            || (is_of_the_code
                && self
                    .ran
                    .iter()
                    .any(|ran| range.contains(&ran.tokens.start) && ran.gives_a_sent_text() && sends(ran.tokens.start)))
            || range.clone().any(|at| {
                source.tokens[at].holes.iter().any(|hole| {
                    let inner = source.of_hole(hole);
                    self.is_sent_in(&inner, &(0..inner.tokens.len()), names, cleans)
                }) && sends(at)
            })
    }

    /// Whether the code goes by a test of a value before it uses it : that a list has it (`SORTS.includes(sort)`), or that a
    /// pattern from its start to its end fits it (`/^[a-z]+$/.test(sort)`).
    fn is_held_to_a_list(&self, chain: &Chain) -> bool {
        const HAS: [&str; 3] = ["has", "hasownproperty", "includes"];
        const FITS: [&str; 3] = ["match", "search", "test"];
        let tokens = &self.source.tokens;
        let is_it = |range: &Range<usize>| {
            let value = self.source.skip_casts(range);
            self.source.chain_at(value.start).is_some_and(|given| {
                given.path == chain.path
                    && given.tail == Tail::Path
                    && self.source.significant(given.tokens.end) >= range.end
            })
        };
        // `/^[a-z]+$/.test(sort)`, `['name', 'price'].includes(sort)` : on what is written there.
        let on_a_literal = self.part.within.clone().filter_map(|at| {
            let token = &tokens[at];
            let start = if token.kind == Kind::Str {
                at
            } else if token.is("]") {
                (0..at).rev().find(|open| tokens[*open].depth == token.depth && tokens[*open].is("["))?
            } else {
                return None;
            };
            let call = self.source.call_after(at + 1)?;
            Some(Call { tokens: start..call.tokens.end, ..call })
        });
        self.calls.iter().cloned().chain(on_a_literal).any(|call| {
            let method = call.method.as_str();
            let is_given = call.args.first().is_some_and(is_it);
            let is_tested = if HAS.contains(&method) {
                // The list is one of the code, not of the caller.
                let holder = call.tokens.start..call.args.first().map_or(call.tokens.end, |first| first.start);
                is_given && !self.tainted(&holder)
            } else {
                FITS.contains(&method) && (is_given || call.path == chain.path) && self.has_a_whole_pattern(&call)
            };
            is_tested && self.decides_by(&call.tokens)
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
    fn is_helper_which_keeps_the_text(
        &self,
        source: &Source<'_>,
        call: &Call,
        names: &[String],
        cleans: &[&str],
    ) -> bool {
        let is_sent = |argument: &Range<usize>| self.is_sent_in(source, argument, names, cleans);
        self.follow_in_a_string(source, call, is_sent).is_some_and(|ran| ran.keeps_the_text())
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
        self.has_a_host(address, 0)
    }

    fn has_a_host(&self, address: &Range<usize>, level: usize) -> bool {
        const MAKES_A_TEXT: [&str; 3] = ["format", "sprintf", "url"];
        let value = self.source.skip_casts(address);
        let Some(first) = self.source.at(value.start).filter(|_| level < 4 && !value.is_empty()) else { return false };
        if first.kind == Kind::Str {
            return self.starts_with_a_host(first);
        }
        let Some(chain) = self.source.chain_at(value.start) else { return false };
        if let Tail::Call { method, args, .. } = &chain.tail {
            return MAKES_A_TEXT.contains(&method.as_str())
                && args.first().is_some_and(|text| self.has_a_host(text, level + 1));
        }
        let after = self.source.significant(chain.tokens.end);
        // `BASE + '/orders/' + id`
        if after < value.end {
            let is_put_before = self.source.at(after).is_some_and(|plus| plus.is("+"));
            let next = self.source.at(self.source.significant(after + 1));
            let is_apart = next.is_some_and(|next| next.kind == Kind::Str && next.value.starts_with('/'));
            return is_put_before && is_apart && !self.sends_a_text(&chain.tokens, flow::CLEANS_AN_ADDRESS);
        }
        // `const url = 'https://api.partner.com/' + id;`
        let name = norm(&first.text);
        let mut given = self.assignments.iter().filter(|of| self.source.names_given(of).contains(&name)).peekable();
        chain.tokens.len() == 1 && given.peek().is_some() && given.all(|of| self.has_a_host(&of.value, level + 1))
    }

    /// Whether a text starts with a host the code gives, and a `/` behind it.
    fn starts_with_a_host(&self, text: &Token) -> bool {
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
        let behind = hole.last().map_or(text.end, |last| last.end);
        let is_apart = self.source.code.get(behind..text.end).is_some_and(|behind| {
            behind.trim_start_matches(|letter: char| letter == '}' || letter.is_whitespace()).starts_with('/')
        });
        is_apart && !self.sends_a_text_into(hole, flow::CLEANS_AN_ADDRESS)
    }
}

#[cfg(test)]
#[path = "sent_tests.rs"]
mod tests;
