//! Whom a row scoping hook lets through to every row : `if (person.userType === 'ROOT') return;`. That is right when the
//! value comes from the token, and nobody who reads a report should have to find it in the code.

use std::ops::Range;

use am_sandbox::Family;

use super::lexer::Kind;
use super::reader::{Source, norm};
use crate::security::hook_analyzer::IDENTITIES;

/// Persons a hook does not limit, by a field of their token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    /// The token : `authAMDB`.
    pub identity: String,
    /// The field, as the code writes it : `userType`.
    pub field: String,
    /// The values the code names. None for a field which is only there or not (`isAdmin`).
    pub values: Vec<String>,
    /// Everybody but the ones with these values.
    pub others: bool,
}

impl Exception {
    /// `persons whose userType is ROOT or ADMIN`
    #[must_use]
    pub fn who(&self) -> String {
        let values = self.values.join(" or ");
        match (self.values.is_empty(), self.others) {
            (true, false) => format!("persons with {}", self.field),
            (true, true) => format!("persons without {}", self.field),
            (false, false) => format!("persons whose {} is {values}", self.field),
            (false, true) => format!("persons whose {} is not {values}", self.field),
        }
    }
}

/// The persons a hook lets through without a filter : where it returns before it writes one, and where it writes one for the
/// others only.
#[must_use]
pub fn of(code: &str, family: Family) -> Vec<Exception> {
    let source = Source::read(code, family);
    let writes = filter_writes(&source);
    let mut found: Vec<Exception> = Vec::new();
    for at in 0..source.tokens.len() {
        let token = &source.tokens[at];
        if !token.is_name("if") {
            continue;
        }
        let Some(condition) = source.condition_after(at) else { continue };
        let returns = source.returns_early(condition.end);
        // `if (person.userType !== 'ROOT') { find = … }` : the others are the ones the condition does not hold for.
        let scopes = !returns && {
            let branch = branch_of(&source, condition.end);
            !writes.is_empty() && writes.iter().all(|write| branch.contains(write))
        };
        if !returns && !scopes {
            continue;
        }
        if let Some(mut exception) = exception_in(&source, &condition) {
            exception.others ^= scopes;
            if !found.contains(&exception) {
                found.push(exception);
            }
        }
    }
    found
}

/// The places which write a filter of the request.
fn filter_writes(source: &Source<'_>) -> Vec<usize> {
    let root = &source.root;
    source
        .assignments()
        .into_iter()
        .filter(|assignment| {
            assignment.chain.as_ref().is_some_and(|chain| {
                let path = &chain.path;
                path.len() == 4
                    && path[0] == *root
                    && path[1] == "req"
                    && (path[2] == "query" || path[2] == "body")
                    && path[3] == "find"
            })
        })
        .map(|assignment| assignment.target.start)
        .collect()
}

/// The tokens of the branch after a condition.
fn branch_of(source: &Source<'_>, after: usize) -> Range<usize> {
    let tokens = &source.tokens;
    let open = (after..tokens.len()).find(|at| tokens[*at].is("{") || tokens[*at].kind == Kind::Ident);
    match open {
        Some(open) if tokens[open].is("{") => open + 1..source.closing(open),
        Some(at) => at..source.statement_end(at),
        None => after..after,
    }
}

/// The field of the person a condition asks for, with the values it names.
fn exception_in(source: &Source<'_>, condition: &Range<usize>) -> Option<Exception> {
    let chain = source.chains_in(condition).into_iter().find(|chain| {
        let path = &chain.path;
        path.len() > 4 && path[0] == source.root && path[1] == "req" && path[2] == "auth"
    })?;
    let identity = IDENTITIES
        .iter()
        .copied()
        .chain(["authSupabase", "authAMUser"])
        .find(|identity| norm(identity) == chain.path[3])?;
    let below = chain.path.len() - 4;
    let field = match chain.written.len().checked_sub(below) {
        Some(from) => chain.written[from..].join("."),
        None => chain.path[4..].join("."),
    };
    let mut values: Vec<String> = Vec::new();
    let mut add = |range: &Range<usize>| {
        for at in range.clone() {
            // The name of a column read by its text (`person['userType']`) is no value.
            if chain.tokens.contains(&at) {
                continue;
            }
            let token = &source.tokens[at];
            if (token.is_literal() || token.kind == Kind::Num) && !values.contains(&shown(token)) {
                values.push(shown(token));
            }
        }
    };
    add(condition);
    for at in condition.clone().filter(|at| !chain.tokens.contains(at) && source.tokens[*at].kind == Kind::Ident) {
        // `STAFF.includes(person.role)` : the values are the ones of the list of that name.
        let name = norm(&source.tokens[at].text);
        for list in source.assignments().iter().filter(|assignment| assignment.name.as_ref() == Some(&name)) {
            add(&list.value);
        }
    }
    let negations = condition
        .clone()
        .filter(|at| {
            let token = &source.tokens[*at];
            ["!==", "!=", "!"].iter().any(|sign| token.is(sign))
        })
        .count();
    Some(Exception { identity: identity.to_owned(), field, values, others: negations % 2 == 1 })
}

fn shown(token: &super::lexer::Token) -> String {
    if token.is_literal() { token.value.clone() } else { token.text.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(code: &str, family: Family) -> Vec<String> {
        of(code, family).iter().map(|exception| format!("{} : {}", exception.identity, exception.who())).collect()
    }

    #[test]
    fn the_persons_a_hook_does_not_limit_are_named() {
        let code = "async function main(g) {\n  const person = g.req.auth?.authAMDB;\n  if (person.userType === 'ROOT') return;\n  g.req.query.find = { $and: [g.req.query.find || {}, { user_id: person._id }] };\n}";
        assert_eq!(who(code, Family::JavaScript), ["authAMDB : persons whose userType is ROOT"]);
    }

    #[test]
    fn the_forms_of_an_exception() {
        let hook = |statements: &str| {
            format!(
                "const STAFF = ['ROOT', 'ADMIN'];\nasync function main(g) {{\n  const person = g.req.auth.authAMDB;\n  {statements}\n}}"
            )
        };
        for (statements, expected) in [
            ("if (STAFF.includes(person.role)) return;", vec!["authAMDB : persons whose role is ROOT or ADMIN"]),
            ("if (['a', 'b'].includes(person.role)) { return; }", vec!["authAMDB : persons whose role is a or b"]),
            ("if (person.isAdmin) return;", vec!["authAMDB : persons with isAdmin"]),
            ("if (person.role !== 'CUSTOMER') return;", vec!["authAMDB : persons whose role is not CUSTOMER"]),
            (
                "if (person.role !== 'ROOT') { g.req.query.find = { user_id: person._id }; }",
                vec!["authAMDB : persons whose role is ROOT"],
            ),
            // Who is refused, who has no token, and a call of code are no exception.
            ("if (person.role !== 'CUSTOMER') throw new Error('No');", vec![]),
            ("if (!person) return;", vec![]),
            ("if (!g.req.isApiRequestFromUser) return;", vec![]),
            (
                "if (person.role === 'ROOT') { g.req.query.limit = 5; }\n  g.req.query.find = { user_id: person._id };",
                vec![],
            ),
        ] {
            assert_eq!(who(&hook(statements), Family::JavaScript), expected, "{statements}");
        }
        assert!(
            who(
                &crate::security::fix_templates::row_scope_hook_code(&crate::security::fix_templates::RowScopeHook {
                    owner_column: "a".to_owned(),
                    identity: "authAMDB".to_owned(),
                    identity_field: "_id".to_owned(),
                    ..Default::default()
                }),
                Family::JavaScript
            )
            .is_empty()
        );
    }
}
