//! Which parts of `g.req` lean code is taken to write ([`super::Lean::writes`]).
//!
//! The engine of lean code freezes a part its code only reads, and keeps what it read of it for the next run
//! (`am_jslib::lean::Shown::only_read`). Frozen, the part can not be written : code which writes it all the same has
//! that run given up, and made again with nothing frozen. So what is found here is a guess, never a proof : a part
//! which is missed costs a run, a part too many costs what freezing would have saved, and neither changes an
//! answer. The guess only has to be right for the code people write.
//!
//! A part is taken to be written when the code
//!
//! - sets it, or sets, counts up or takes away something inside it : `g.req.query.find = …`, `delete g.req.body.x` ;
//! - does so through a name it gave something of the part : `const query = g.req.query; query.find = …`, the names
//!   of `const { query } = g.req`, of `for (const row of g.req.body.rows)`, and what a function is called with
//!   which the part hands its items to (`g.req.body.rows.forEach(row => { row.seen = true; })`) ;
//! - calls on it what changes a list where it is (`push`, `sort`, `splice`…) ;
//! - hands it to a function of its own, or to anything else which is not known to leave it as it is
//!   (`Object.assign(g.req.body, …)`).
//!
//! When the request itself goes somewhere this does not follow (`helper(g.req)`, `g.req[name]`, `{ ...g.req }`),
//! every part is taken to be written.

use std::collections::{BTreeSet, HashMap, HashSet};

use swc_common::SyntaxContext;
use swc_ecma_ast::{
    ArrowExpr, AssignExpr, AssignTarget, AssignTargetPat, BinaryOp, CallExpr, Callee, Expr, ForHead, ForOfStmt,
    Function, Lit, MemberExpr, MemberProp, ObjectPatProp, OptChainBase, Pat, PropName, Script, SimpleAssignTarget,
    UnaryExpr, UnaryOp, UpdateExpr, VarDeclarator,
};
use swc_ecma_visit::{Visit, VisitWith as _, noop_visit_type};

use super::Id;

/// What changes a list where it is.
const CHANGES_ITS_LIST: [&str; 9] =
    ["push", "pop", "shift", "unshift", "splice", "sort", "reverse", "fill", "copyWithin"];
/// The functions of `Object` which change what they are given first.
const CHANGES_ITS_FIRST: [&str; 6] =
    ["assign", "defineProperty", "defineProperties", "setPrototypeOf", "freeze", "seal"];
/// The methods which keep, or look for, what they are given, and leave it as it is : the ones of a list, a `Map`, a
/// `Set`, a text. A method of any other name may be one of the code, which does what it likes.
const LEAVES_WHAT_IT_IS_GIVEN: [&str; 22] = [
    "push",
    "unshift",
    "concat",
    "includes",
    "indexOf",
    "lastIndexOf",
    "set",
    "add",
    "has",
    "get",
    "delete",
    "fill",
    "splice",
    "join",
    "startsWith",
    "endsWith",
    "localeCompare",
    "test",
    "match",
    "replace",
    "split",
    "with",
];
/// What JavaScript itself has, of which no function changes what it is given (but the ones of `Object` above).
const OF_JAVASCRIPT: [&str; 12] =
    ["Object", "Array", "String", "Number", "Boolean", "JSON", "Math", "Symbol", "BigInt", "RegExp", "Map", "Set"];

/// What a value may lead into.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Into {
    /// Parts of the request, by name.
    parts: BTreeSet<String>,
    /// The request itself.
    request: bool,
    /// A part which is not known by its name : `g.req[name]`.
    any: bool,
}

impl Into {
    fn part(name: &str) -> Self {
        Self { parts: BTreeSet::from([name.to_owned()]), ..Self::default() }
    }

    fn is_none(&self) -> bool {
        self.parts.is_empty() && !self.request && !self.any
    }

    fn and(mut self, other: Self) -> Self {
        self.parts.extend(other.parts);
        self.request |= other.request;
        self.any |= other.any;
        self
    }

    /// What something inside it leads into : the same parts. Something inside the request itself, which is not
    /// said by its name, is a part which is not known.
    fn inside(self) -> Self {
        Self { parts: self.parts, request: false, any: self.any || self.request }
    }
}

/// The walk which finds the names which lead into parts, then the one which finds what is written.
struct Walk<'a> {
    g: &'a Id,
    /// What a name which was declared nowhere is marked with : JavaScript itself.
    unresolved: SyntaxContext,
    /// The names which stand for the request itself, and the ones which lead into parts of it.
    requests: HashSet<Id>,
    names: HashMap<Id, BTreeSet<String>>,
    /// Looking for names (they are found until no more is : a name can be given what another name holds), or for
    /// what is written.
    naming: bool,
    grew: bool,
    written: BTreeSet<String>,
    /// The request went somewhere this does not follow : any part may be written.
    any: bool,
}

/// The parts of `g.req` code is taken to write : `None` for any of them. `g` is the name the function the code
/// gives calls what it is called with ; code which is called with nothing writes no part.
pub(super) fn written(script: &Script, g: Option<&Id>, unresolved: SyntaxContext) -> Option<Vec<String>> {
    let Some(g) = g else { return Some(Vec::new()) };
    let mut walk = Walk {
        g,
        unresolved,
        requests: HashSet::new(),
        names: HashMap::new(),
        naming: true,
        grew: true,
        written: BTreeSet::new(),
        any: false,
    };
    // (A name is found in each round at the latest : code has few of them, and the rounds are counted.)
    for _ in 0..16 {
        if !walk.grew {
            break;
        }
        walk.grew = false;
        script.visit_with(&mut walk);
    }
    if walk.grew {
        return None;
    }
    walk.naming = false;
    script.visit_with(&mut walk);
    (!walk.any).then(|| walk.written.into_iter().collect())
}

/// The name of a property, when the code says it.
fn named(prop: &MemberProp) -> Option<&str> {
    match prop {
        MemberProp::Ident(name) => Some(name.sym.as_str()),
        MemberProp::Computed(computed) => match &*computed.expr {
            Expr::Lit(Lit::Str(name)) => name.value.as_str(),
            _ => None,
        },
        MemberProp::PrivateName(_) => None,
    }
}

impl Walk<'_> {
    fn is_g(&self, value: &Expr) -> bool {
        matches!(value, Expr::Ident(ident) if ident.sym == self.g.0 && ident.ctxt == self.g.1)
    }

    /// `g.req` itself.
    fn is_g_req(&self, member: &MemberExpr) -> bool {
        matches!(&member.prop, MemberProp::Ident(req) if req.sym == "req") && self.is_g(&member.obj)
    }

    /// `g.req`, or a name which stands for it.
    fn is_request(&self, value: &Expr) -> bool {
        match value {
            Expr::Member(member) => self.is_g_req(member),
            Expr::Ident(ident) => self.requests.contains(&ident.to_id()),
            Expr::Paren(inner) => self.is_request(&inner.expr),
            _ => false,
        }
    }

    /// A name of JavaScript itself : one which was declared nowhere.
    fn is_of_javascript(&self, value: &Expr, name: &str) -> bool {
        matches!(value, Expr::Ident(ident) if ident.ctxt == self.unresolved && ident.sym == name)
    }

    /// What a member leads into : a part of the request (`g.req.query`), or what the thing it is read of leads into.
    fn member(&self, member: &MemberExpr) -> Into {
        if self.is_request(&member.obj) {
            return match named(&member.prop) {
                Some(part) => Into::part(part),
                // `g.req[name]` : a part which is not known.
                None => Into { any: true, ..Into::default() },
            };
        }
        self.leads(&member.obj).inside()
    }

    /// What a value may lead into : what is written through it is written there.
    fn leads(&self, value: &Expr) -> Into {
        match value {
            _ if self.is_request(value) => Into { request: true, ..Into::default() },
            Expr::Ident(ident) => {
                Into { parts: self.names.get(&ident.to_id()).cloned().unwrap_or_default(), ..Into::default() }
            }
            Expr::Member(member) => self.member(member),
            Expr::Paren(inner) => self.leads(&inner.expr),
            Expr::OptChain(chain) => match &*chain.base {
                OptChainBase::Member(member) => self.member(member),
                OptChainBase::Call(call) => self.given_by(&call.callee, call.args.first().map(|first| &*first.expr)),
            },
            Expr::Cond(either) => self.leads(&either.cons).and(self.leads(&either.alt)),
            Expr::Bin(both)
                if matches!(both.op, BinaryOp::LogicalOr | BinaryOp::LogicalAnd | BinaryOp::NullishCoalescing) =>
            {
                self.leads(&both.left).and(self.leads(&both.right))
            }
            Expr::Assign(assigned) => self.leads(&assigned.right),
            Expr::Seq(sequence) => sequence.exprs.last().map(|last| self.leads(last)).unwrap_or_default(),
            Expr::Await(awaited) => self.leads(&awaited.arg),
            Expr::Call(call) => match &call.callee {
                Callee::Expr(callee) => self.given_by(callee, call.args.first().map(|first| &*first.expr)),
                _ => Into::default(),
            },
            _ => Into::default(),
        }
    }

    /// What a call may give which leads into a part : an item of a list it is called on (`rows.find(…)`,
    /// `rows.filter(…)`), or what `Object.values` and its like make of what they are given.
    fn given_by(&self, callee: &Expr, first: Option<&Expr>) -> Into {
        let Expr::Member(MemberExpr { obj, .. }) = callee else { return Into::default() };
        if self.is_of_javascript(obj, "Object") {
            return first.map(|first| self.leads(first).inside()).unwrap_or_default();
        }
        self.leads(obj).inside()
    }

    /// Gives the names of a pattern what a value leads into.
    fn name(&mut self, pattern: &Pat, into: &Into) {
        match pattern {
            Pat::Ident(name) => {
                let id = name.id.to_id();
                // A name for a part which is not known : whatever is done with it may be done to any part.
                if into.any {
                    self.any = true;
                }
                if into.request {
                    self.grew |= self.requests.insert(id);
                } else if !into.parts.is_empty() {
                    let known = self.names.entry(id).or_default();
                    let before = known.len();
                    known.extend(into.parts.iter().cloned());
                    self.grew |= known.len() != before;
                }
            }
            Pat::Object(object) => {
                for property in &object.props {
                    match property {
                        // `const { query: asked } = g.req` : the name leads into that part.
                        ObjectPatProp::KeyValue(pair) => {
                            let key = match &pair.key {
                                PropName::Ident(key) => Some(key.sym.as_str()),
                                PropName::Str(key) => key.value.as_str(),
                                _ => None,
                            };
                            let of = match (into.request, key) {
                                (true, Some(key)) => Into::part(key),
                                _ => into.clone().inside(),
                            };
                            self.name(&pair.value, &of);
                        }
                        ObjectPatProp::Assign(taken) => {
                            let of = if into.request {
                                Into::part(taken.key.id.sym.as_str())
                            } else {
                                into.clone().inside()
                            };
                            self.name(&Pat::Ident(taken.key.clone()), &of);
                        }
                        // `const { body, ...rest } = g.req` : the rest holds every other part.
                        ObjectPatProp::Rest(rest) => self.name(&rest.arg, into),
                    }
                }
            }
            Pat::Array(list) => {
                let of_items = into.clone().inside();
                for item in list.elems.iter().flatten() {
                    self.name(item, &of_items);
                }
            }
            Pat::Rest(rest) => self.name(&rest.arg, into),
            Pat::Assign(with_default) => self.name(&with_default.left, into),
            Pat::Expr(_) | Pat::Invalid(_) => {}
        }
    }

    /// Something is written through a value : into the parts it leads into.
    fn writes(&mut self, into: Into) {
        if into.request || into.any {
            self.any = true;
        }
        self.written.extend(into.parts);
    }

    /// A member which is set, counted up or taken away.
    fn writes_member(&mut self, member: &MemberExpr) {
        // `g.req.query = …` sets the part itself ; `g.req[name] = …` any part.
        let into = self.member(member);
        self.writes(into);
    }

    fn writes_target(&mut self, target: &Expr) {
        match target {
            Expr::Member(member) => self.writes_member(member),
            Expr::Paren(inner) => self.writes_target(&inner.expr),
            Expr::OptChain(chain) => {
                if let OptChainBase::Member(member) = &*chain.base {
                    self.writes_member(member);
                }
            }
            _ => {}
        }
    }

    fn writes_pattern(&mut self, pattern: &Pat) {
        match pattern {
            Pat::Expr(target) => self.writes_target(target),
            Pat::Array(list) => list.elems.iter().flatten().for_each(|item| self.writes_pattern(item)),
            Pat::Object(object) => {
                for property in &object.props {
                    match property {
                        ObjectPatProp::KeyValue(pair) => self.writes_pattern(&pair.value),
                        ObjectPatProp::Rest(rest) => self.writes_pattern(&rest.arg),
                        ObjectPatProp::Assign(_) => {}
                    }
                }
            }
            Pat::Rest(rest) => self.writes_pattern(&rest.arg),
            Pat::Assign(with_default) => self.writes_pattern(&with_default.left),
            Pat::Ident(_) | Pat::Invalid(_) => {}
        }
    }

    /// Whether a call leaves what it is given as it is, as far as its name tells : `first` for the first thing it is
    /// given, which some functions of `Object` change.
    fn leaves(&self, callee: &Callee, first: bool) -> bool {
        let Callee::Expr(callee) = callee else { return false };
        match &**callee {
            // A function of JavaScript itself (`String(…)`, `parseInt(…)`) : a name which was declared nowhere. A
            // name the code declared is a function of the code.
            Expr::Ident(function) => function.ctxt == self.unresolved,
            Expr::Member(MemberExpr { obj, prop, .. }) => {
                let method = named(prop).unwrap_or_default();
                match &**obj {
                    of if self.is_of_javascript(of, "Object") => !(first && CHANGES_ITS_FIRST.contains(&method)),
                    Expr::Ident(of) if of.ctxt == self.unresolved && OF_JAVASCRIPT.contains(&of.sym.as_str()) => true,
                    // `g.logger.log(…)`, `g.sys.db.getAll(…)` : what they are given is written as JSON.
                    of if self.leads_to_g(of) => true,
                    _ => LEAVES_WHAT_IT_IS_GIVEN.contains(&method),
                }
            }
            _ => false,
        }
    }

    /// `g.logger`, `g.sys`, and what is read of them.
    fn leads_to_g(&self, value: &Expr) -> bool {
        match value {
            Expr::Member(MemberExpr { obj, prop: MemberProp::Ident(part), .. }) if self.is_g(obj) => {
                matches!(part.sym.as_str(), "logger" | "sys")
            }
            Expr::Member(MemberExpr { obj, .. }) => self.leads_to_g(obj),
            _ => false,
        }
    }

    /// The names a function which is handed over takes its arguments by lead into what the items come from :
    /// `rows.forEach(row => …)`.
    fn names_arguments(&mut self, call: &CallExpr, into: &Into) {
        if into.is_none() {
            return;
        }
        let of_items = into.clone().inside();
        for handed in &call.args {
            match &*handed.expr {
                Expr::Arrow(arrow) => arrow.params.iter().for_each(|param| self.name(param, &of_items)),
                Expr::Fn(function) => {
                    function.function.params.iter().for_each(|param| self.name(&param.pat, &of_items));
                }
                _ => {}
            }
        }
    }
}

impl Visit for Walk<'_> {
    noop_visit_type!();

    fn visit_var_declarator(&mut self, declared: &VarDeclarator) {
        if let Some(value) = &declared.init {
            if self.naming {
                let into = self.leads(value);
                self.name(&declared.name, &into);
            }
            // `const req = g.req`, `const { query } = g.req` : the request went into names, which are followed.
            if self.is_request(value) && matches!(declared.name, Pat::Ident(_) | Pat::Object(_)) {
                return;
            }
        }
        declared.visit_children_with(self);
    }

    fn visit_for_of_stmt(&mut self, repeated: &ForOfStmt) {
        if self.naming {
            let of_items = self.leads(&repeated.right).inside();
            match &repeated.left {
                ForHead::VarDecl(declared) => declared.decls.iter().for_each(|one| self.name(&one.name, &of_items)),
                ForHead::Pat(pattern) => self.name(pattern, &of_items),
                ForHead::UsingDecl(_) => {}
            }
        }
        repeated.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assigned: &AssignExpr) {
        match &assigned.left {
            AssignTarget::Simple(SimpleAssignTarget::Ident(name)) => {
                if self.naming {
                    let into = self.leads(&assigned.right);
                    self.name(&Pat::Ident(name.clone()), &into);
                }
                // `req = g.req` : into a name, which is followed.
                if self.is_request(&assigned.right) {
                    return;
                }
            }
            AssignTarget::Simple(SimpleAssignTarget::Member(member)) => {
                if !self.naming {
                    self.writes_member(member);
                }
                // The member which is set is not read : what it is read of, what names it and the value are. (A part
                // which is set is read of the request itself, which goes nowhere by that.)
                if !self.is_request(&member.obj) {
                    member.obj.visit_with(self);
                }
                if let MemberProp::Computed(computed) = &member.prop {
                    computed.visit_with(self);
                }
                assigned.right.visit_with(self);
                return;
            }
            AssignTarget::Simple(SimpleAssignTarget::Paren(inner)) if !self.naming => self.writes_target(&inner.expr),
            AssignTarget::Simple(SimpleAssignTarget::OptChain(chain)) if !self.naming => {
                if let OptChainBase::Member(member) = &*chain.base {
                    self.writes_member(member);
                }
            }
            AssignTarget::Pat(pattern) => {
                let pattern = match pattern {
                    AssignTargetPat::Array(list) => Pat::Array(list.clone()),
                    AssignTargetPat::Object(object) => Pat::Object(object.clone()),
                    AssignTargetPat::Invalid(_) => return,
                };
                if self.naming {
                    let into = self.leads(&assigned.right);
                    self.name(&pattern, &into);
                } else {
                    self.writes_pattern(&pattern);
                }
            }
            _ => {}
        }
        assigned.visit_children_with(self);
    }

    fn visit_update_expr(&mut self, counted: &UpdateExpr) {
        if !self.naming {
            self.writes_target(&counted.arg);
        }
        counted.visit_children_with(self);
    }

    fn visit_unary_expr(&mut self, unary: &UnaryExpr) {
        if !self.naming && unary.op == UnaryOp::Delete {
            self.writes_target(&unary.arg);
        }
        unary.visit_children_with(self);
    }

    fn visit_call_expr(&mut self, call: &CallExpr) {
        // What the call is made on.
        let on = match &call.callee {
            Callee::Expr(callee) => match &**callee {
                Expr::Member(MemberExpr { obj, prop, .. }) => {
                    Some((self.leads(obj), named(prop).unwrap_or_default().to_owned()))
                }
                Expr::OptChain(chain) => match &*chain.base {
                    OptChainBase::Member(MemberExpr { obj, prop, .. }) => {
                        Some((self.leads(obj), named(prop).unwrap_or_default().to_owned()))
                    }
                    OptChainBase::Call(_) => None,
                },
                _ => None,
            },
            _ => None,
        };
        if self.naming {
            if let Some((into, _)) = &on {
                self.names_arguments(call, into);
            }
        } else {
            // A list which is changed where it is.
            if let Some((into, method)) = on
                && CHANGES_ITS_LIST.contains(&method.as_str())
            {
                self.writes(into.inside());
            }
            // What is handed to a function which may change it.
            for (at, handed) in call.args.iter().enumerate() {
                let into = self.leads(&handed.expr);
                if !into.is_none() && !self.leaves(&call.callee, at == 0) {
                    self.writes(into);
                }
            }
        }
        call.visit_children_with(self);
    }

    fn visit_member_expr(&mut self, member: &MemberExpr) {
        // `g.req.<part>` : read by its name. `g.req[name]` reads any part, which changes none.
        if self.is_request(&member.obj) {
            if let MemberProp::Computed(computed) = &member.prop {
                computed.visit_with(self);
            }
            return;
        }
        // `g.req` anywhere else : it goes where this does not follow.
        if self.is_g_req(member) {
            if !self.naming {
                self.any = true;
            }
            return;
        }
        member.visit_children_with(self);
    }

    fn visit_ident(&mut self, ident: &swc_ecma_ast::Ident) {
        // A name which stands for the request, anywhere but where a part is read of it : it goes where this does not
        // follow.
        if !self.naming && self.requests.contains(&ident.to_id()) {
            self.any = true;
        }
    }

    fn visit_function(&mut self, function: &Function) {
        function.visit_children_with(self);
    }

    fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
        arrow.visit_children_with(self);
    }
}
