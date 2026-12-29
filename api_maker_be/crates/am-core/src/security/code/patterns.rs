//! What a pattern gives each of its names : `const [rows, secret] = await Promise.all([Orders.find(g, …), keyOf(g)]);`. With the
//! values beside each other each name has its own, and nothing of the others. Else each of them has something of the one value
//! there is.

use super::apart::plain;
use super::lexer::Kind;
use super::reader::{Assignment, Source, Tail, norm};
use std::ops::Range;

/// The words which declare a name.
const DECLARES: [&str; 3] = ["let", "const", "var"];

/// A name of a pattern, with the key it takes out of what it is given.
struct Taken {
    name: String,
    key: Option<String>,
}

impl Source<'_> {
    /// What the operator at `at` gives each name of the pattern before it. `None` for anything which is no pattern, and for one
    /// whose names have to be told by the operator ([`Source::names_given`]) : the value is one for all of them.
    pub(super) fn taken_apart(&self, at: usize) -> Option<Vec<Assignment>> {
        let targets = self.targets_before(at)?;
        let value = self.trimmed(at + 1..self.statement_end(at).max(at + 1));
        let values = self.values_beside_each_other(&value)?;
        let mut found = Vec::new();
        for (place, target) in targets.iter().enumerate() {
            let Some(one) = values.get(place).filter(|one| !one.is_empty()) else { continue };
            // `[first, ...others]`
            let is_the_rest = self.is_punct(target.start, "...");
            let one = if is_the_rest { one.start..values.last().map_or(one.end, |last| last.end) } else { one.clone() };
            found.extend(self.names_taken(target).into_iter().map(|taken| Assignment {
                operator: None,
                target: target.clone(),
                value: one.clone(),
                chain: None,
                name: Some(taken.name),
                key: taken.key,
                is_put_into: false,
                is_of_each: false,
            }));
        }
        Some(found)
    }

    /// The parts of the pattern before the operator at `at`, one for each value it takes : `rows` and `{ key }` of `const [rows, {
    /// key }] = …`. An empty one for a value which is left out.
    fn targets_before(&self, at: usize) -> Option<Vec<Range<usize>>> {
        let close = self.end_of_a_pattern(at).filter(|close| self.is_punct(*close, "]"))?;
        let depth = self.tokens[close].depth;
        let open = (0..close).rev().find(|open| self.tokens[*open].depth == depth && self.is_punct(*open, "["))?;
        // `rows[0] = …` is no pattern.
        let is_a_pattern = open.checked_sub(1).is_none_or(|before| {
            let token = &self.tokens[before];
            DECLARES.contains(&token.text.as_str())
                || token.kind == Kind::Newline
                || [";", "{", "}", "("].iter().any(|sign| token.is(sign))
        });
        is_a_pattern.then(|| self.parts_beside(open + 1..close))
    }

    /// The parts of a range at the commas of its own level, the empty ones too.
    fn parts_beside(&self, range: Range<usize>) -> Vec<Range<usize>> {
        let Some(depth) = self.tokens[range.clone()].iter().map(|token| token.depth).min() else { return Vec::new() };
        let mut parts = Vec::new();
        let mut start = range.start;
        for at in range.clone().filter(|at| self.tokens[*at].depth == depth && self.is_punct(*at, ",")) {
            parts.push(self.trimmed(start..at));
            start = at + 1;
        }
        parts.push(self.trimmed(start..range.end));
        parts
    }

    /// The names a part of a pattern takes : `id`, `{ id, name: title }`, `[first]`.
    fn names_taken(&self, part: &Range<usize>) -> Vec<Taken> {
        let start = part.start + usize::from(self.is_punct(part.start, "..."));
        if start >= part.end {
            return Vec::new();
        }
        let depth = self.tokens[start].depth;
        let is_at_its_level = |at: &usize| self.tokens[*at].depth == depth;
        // `name: title`
        let sign = (start..part.end).filter(is_at_its_level).find(|at| self.is_punct(*at, ":"));
        if let Some(sign) = sign.filter(|sign| *sign == start + 1) {
            let first = &self.tokens[start];
            let key = norm(if first.is_literal() { &first.value } else { plain(&first.text) });
            let inner = self.names_taken(&(sign + 1..part.end));
            return inner.into_iter().map(|taken| Taken { key: Some(key.clone()), ..taken }).collect();
        }
        if self.is_punct(start, "{") || self.is_punct(start, "[") {
            let is_an_object = self.is_punct(start, "{");
            let inner = self.parts_beside(start + 1..self.closing(start).min(part.end));
            return inner
                .iter()
                .flat_map(|one| self.names_taken(one))
                .map(|taken| {
                    let key = taken.key.clone().or_else(|| is_an_object.then(|| taken.name.clone()));
                    Taken { key, ..taken }
                })
                .collect();
        }
        // Without a default : `id = 1`. (`order.total` : a part of something is no name.)
        let end = (start..part.end).filter(is_at_its_level).find(|at| self.is_punct(*at, "=")).unwrap_or(part.end);
        let first = Some(&self.tokens[start]).filter(|first| first.kind == Kind::Ident && end == start + 1);
        first.map(|first| Taken { name: norm(&first.text), key: None }).into_iter().collect()
    }

    /// The values which stand beside each other in one : of a list, or what is waited for together. `None` for one value.
    fn values_beside_each_other(&self, value: &Range<usize>) -> Option<Vec<Range<usize>>> {
        let mut start = value.start;
        while start < value.end && self.tokens[start].is_name("await") {
            start += 1;
        }
        let end =
            (start..value.end).rfind(|at| !self.is_punct(*at, ";") && self.tokens[*at].kind != Kind::Newline)? + 1;
        if self.is_punct(start, "[") {
            let close = self.closing(start);
            return (close + 1 >= end).then(|| self.parts_beside(start + 1..close));
        }
        let chain = self.chain_at(start).filter(|chain| chain.tokens.end >= end)?;
        let Tail::Call { method, args, .. } = &chain.tail else { return None };
        let is_for_all = chain.path == ["promise"] && ["all", "allsettled"].contains(&method.as_str());
        let list = args.first().filter(|list| is_for_all && self.is_punct(list.start, "["))?;
        Some(self.parts_beside(list.start + 1..self.closing(list.start)))
    }
}
