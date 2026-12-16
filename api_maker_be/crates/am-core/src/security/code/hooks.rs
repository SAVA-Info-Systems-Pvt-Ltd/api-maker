//! What a pre-hook does to the filter of the request, read from the tokens of its code ([`super::reader`]) : whether
//! it throws the filter away. The rest of what a hook does is read from the tree of its compiler
//! ([`super::super::hook_analyzer`]).

use am_sandbox::Family;

use super::reader::Source;

/// Whether a hook throws away the filter the request has : it gives `g.req.query.find` or `g.req.body.find` a new
/// value which does not read the old one (`find = { status: 'open' }`). A hook which runs after the row scoping and
/// does this undoes it.
#[must_use]
pub fn replaces_filter(code: &str, family: Family) -> bool {
    let source = Source::read(code, family);
    let root = source.root.clone();
    source.assignments().into_iter().any(|assignment| {
        let Some(chain) = assignment.chain.as_ref() else { return false };
        let path = &chain.path;
        let filter = path.len() == 4
            && path[0] == root
            && path[1] == "req"
            && (path[2] == "query" || path[2] == "body")
            && path[3] == "find";
        filter && {
            let wanted = [root.as_str(), "req", path[2].as_str(), "find"];
            // `find = find`, `find = merge(find)`, `find = { $and: [find, …] }` keep it ; `{}`, `null`, a new object do
            // not.
            let keeps = source.mentions(&assignment.value, &wanted)
                || (path[2] == "body" && source.mentions(&assignment.value, &[root.as_str(), "req", "body"]));
            !keeps
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_which_throws_the_filter_away() {
        assert!(replaces_filter("g.req.query.find = { status: 'open' };", Family::JavaScript));
        assert!(replaces_filter("g.req.body.find = null;", Family::JavaScript));
        assert!(!replaces_filter(
            "g.req.query.find = { $and: [g.req.query.find || {}, { status: 'open' }] };",
            Family::JavaScript
        ));
        assert!(!replaces_filter("g.req.query.find.status = 'open';", Family::JavaScript));
        assert!(!replaces_filter("g.req.body.find = Object.assign({}, g.req.body.find);", Family::JavaScript));
        assert!(!replaces_filter("g.req.body = { ...g.req.body, find: {} };", Family::JavaScript));
    }
}
