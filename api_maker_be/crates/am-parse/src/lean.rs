//! Whether code of an account needs nothing but what it is handed : such code is **lean**.
//!
//! The code of an account (a hook, a custom API) runs in a sandbox of its account : a process of Node.js in a
//! container, with the packages of the account, the file system and the network of that container. Most hooks need
//! none of that : they read the request and change it. Lean code can run where the request is, in the server itself,
//! by the engine of JavaScript the server has (QuickJS, `am-jslib`), and gives what the sandbox would give.
//!
//! [`lean`] reads the JavaScript an account's TypeScript was compiled to (`am_tsc::to_javascript`), in the program
//! `am_tools`, and says whether it is lean : when the code is saved, and the program seals what it found into the
//! JavaScript it gives back (`am_code::lean::seal`), which the server reads when a request runs the code. It is lean
//! when all of this holds :
//!
//! - It is strict code, and its top is nothing but declarations which never change : `const` of plain values (texts,
//!   numbers, lists and objects of them, functions), `require('types')`, functions, classes without anything
//!   `static`, and one `module.exports = <a function declared there>`. So nothing outlives a run : the code is a
//!   function of what it is called with.
//! - What it names and did not declare is JavaScript itself, of the kind every engine answers the same way
//!   ([`GLOBALS_OF_LEAN`]) : no `Date` (the time zone of the machine), no `Intl`, no `process`, no `Buffer`, no `console`, no
//!   timers, no `eval`, no errors of its own making (their stacks are the engine's).
//! - `require` is asked for `types` only : no package, no utility class.
//! - What it is called with (`g`) is used as `g.req`, `g.res`, `g.logger` and `g.sys` only, and what it asks of
//!   `g.sys` only reads ([`READS`]) : never `g.shared`, which is kept by the runner of a sandbox.
//! - It has no `try` : what the engine throws itself is worded by the engine, and must not become part of an answer
//!   (a `catch` could read it, a `finally` which returns could hide that anything was thrown).
//! - It reads no property whose answer is the engine's own ([`NEVER_READ`]) : the words of a place
//!   (`localeCompare`), what makes or reaches the makers of things (`constructor`, `prototype`), how a thing is made
//!   of.
//! - It does not raise to a power (`**` is the mathematics library of the machine).
//! - It takes no part of its request away (`delete g.req.body`) : where lean code runs the parts of a request are
//!   there for good. What is inside a part is the code's to change as it likes (`delete g.req.body.password`).
//!
//! Of lean code [`lean`] also says whether it **makes no promise** ([`Lean::makes_no_promise`]) : such code runs from
//! its first statement to its last without anything waiting, and is run without the turns promises take.
//!
//! This is the first of two gates : what runs lean code runs it in an engine in which nothing but JavaScript exists
//! and nothing can be changed, and gives a run up at the first thing which is not sure ([`am_jslib::lean`], which is
//! the second). Code which is not lean here simply runs in its sandbox, as it always did.

use swc_common::sync::Lrc;
use swc_common::{FileName, GLOBALS, Mark, SourceMap, SyntaxContext};
use swc_ecma_ast::{
    ArrowExpr, ArrowFunctionBody, AssignExpr, AssignOp, AssignPatProp, AssignTarget, BinExpr, BinaryOp, BindingIdent,
    CallExpr, Callee, Class, ClassMember, Decl, EsVersion, Expr, ExprStmt, Function, Ident, KeyValuePatProp, Lit,
    MemberExpr, MemberProp, MetaPropExpr, MetaPropKind, Pat, Program, Prop, PropName, PropOrSpread, Script,
    SimpleAssignTarget, Stmt, SuperProp, SuperPropExpr, UnaryOp, VarDeclKind,
};
use swc_ecma_parser::{EsSyntax, Syntax, parse_file_as_script};
use swc_ecma_transforms_base::resolver;
use swc_ecma_visit::{Visit, VisitMutWith as _, VisitWith as _, noop_visit_type};

pub use am_code::lean::Lean;
use am_code::lean::{GLOBALS_OF_LEAN, LONGEST, NEVER_READ, READS};

mod written;

/// What lean code may use of what it is called with : `g.req`, `g.res`, `g.logger`, `g.sys`.
const PARTS_OF_G: [&str; 4] = ["req", "res", "logger", "sys"];

/// What the logger of a run has : each writes what it is given the same way.
const LOGS: [&str; 5] = ["debug", "log", "info", "warn", "error"];

/// More of `g.sys` lean code never names : what changes something, or is answered where the code runs.
const NEVER_ASKED: [&str; 14] = [
    "queryByStream",
    "createIndexes",
    "dropIndexes",
    "applyRecordedChanges",
    "getLock",
    "releaseLock",
    "setKey",
    "removeKey",
    "resetCacheDB",
    "resetCacheCustomApis",
    "resetCacheSystemApis",
    "getToken",
    "isValidConnectionString",
    "runCustomApi",
];

/// Whether compiled code of an account is lean (see the module), and what is known of it then.
///
/// # Errors
///
/// Why the code is not lean, in words : it runs in its sandbox.
pub fn lean(javascript: &str) -> Result<Lean, String> {
    if javascript.len() > LONGEST {
        return Err("the code is long".to_owned());
    }
    // The walk goes a call a level, as the compiler does : it is made where the stack has room for the code.
    crate::with_room_for(javascript, 2, || read(javascript))?
}

fn read(javascript: &str) -> Result<Lean, String> {
    GLOBALS.set(&swc_common::Globals::default(), || {
        let source_map = SourceMap::default();
        let file = source_map.new_source_file(Lrc::new(FileName::Anon), javascript.to_owned());
        let mut errors = Vec::new();
        let parsed =
            parse_file_as_script(&file, Syntax::Es(EsSyntax::default()), EsVersion::latest(), None, &mut errors);
        let script = match parsed {
            Ok(script) if errors.is_empty() => script,
            _ => return Err("the code is no JavaScript this server reads".to_owned()),
        };
        let (unresolved, top_level) = (Mark::new(), Mark::new());
        let mut program = Program::Script(script);
        program.visit_mut_with(&mut resolver(unresolved, top_level, false));
        let Program::Script(script) = program else { return Err("the code is no script".to_owned()) };
        let mut found = checked(&script, SyntaxContext::empty().apply_mark(unresolved))?;
        // Where a word of the code stands is counted from where its file starts ; and the word is looked at once
        // more : the function is only run without it when it is there.
        if let Some(at) = found.async_at {
            found.async_at = at.checked_sub(file.start_pos.0);
            if found.without_async(javascript).is_none() {
                // The word is not where it was looked for : the code is run with its promises.
                found.async_at = None;
                found.makes_no_promise = false;
            }
        }
        Ok(found)
    })
}

/// A name and where it was declared : what tells two things of the same name apart.
type Id = swc_ecma_ast::Id;

fn id_of(ident: &Ident) -> Id {
    ident.to_id()
}

/// The function code gives : what it is called with, and what it does.
struct Main<'a> {
    params: Vec<&'a Pat>,
    is_generator: bool,
    is_async: bool,
    /// Where the function starts : at its word `async`, when it has one.
    starts_at: u32,
    /// The name a function which is a value has for itself (`const main = async function again(g) {…}`).
    own_name: Option<Id>,
    /// The statements of its body : none for an arrow which is one value.
    body: &'a [Stmt],
    /// The value an arrow without braces gives.
    value: Option<&'a Expr>,
}

impl<'a> Main<'a> {
    fn of_function(function: &'a Function) -> Self {
        Self {
            params: function.params.iter().map(|param| &param.pat).collect(),
            is_generator: function.is_generator,
            is_async: function.is_async,
            starts_at: function.span.lo.0,
            own_name: None,
            body: function.body.as_ref().map_or(&[], |body| body.stmts.as_slice()),
            value: None,
        }
    }

    fn of_arrow(arrow: &'a ArrowExpr) -> Self {
        let (body, value): (&[Stmt], Option<&Expr>) = match &*arrow.body {
            ArrowFunctionBody::FunctionBody(block) => (block.stmts.as_slice(), None),
            ArrowFunctionBody::Expr(value) => (&[], Some(&**value)),
        };
        Self {
            params: arrow.params.iter().collect(),
            is_generator: arrow.is_generator,
            is_async: arrow.is_async,
            starts_at: arrow.span.lo.0,
            own_name: None,
            body,
            value,
        }
    }
}

fn checked(script: &Script, unresolved: SyntaxContext) -> Result<Lean, String> {
    let mut statements = script.body.iter();
    match statements.next() {
        Some(Stmt::Expr(ExprStmt { expr, .. })) if matches!(&**expr, Expr::Lit(Lit::Str(text)) if text.value.as_atom().is_some_and(|text| text.as_str() == "use strict")) =>
            {}
        _ => return Err("the code is not strict".to_owned()),
    }

    // The top of the code : declarations which never change, and what the code gives.
    let mut top: Vec<Id> = Vec::new();
    let mut functions: Vec<(Id, Main<'_>)> = Vec::new();
    let mut exported: Option<Id> = None;
    let mut walk = Walk {
        unresolved,
        g: None,
        of_g: 0,
        all_g: 0,
        asks: false,
        why: None,
        asked: Vec::new(),
        handed: Vec::new(),
        named_sys: 0,
        named_logger: 0,
        logs: 0,
        waits: 0,
        awaits: 0,
        awaits_of_sys: 0,
        given: None,
        names_given: 0,
        own_name: None,
    };
    for statement in statements {
        match statement {
            Stmt::Decl(Decl::Fn(declared)) => {
                top.push(id_of(&declared.ident));
                functions.push((id_of(&declared.ident), Main::of_function(&declared.function)));
            }
            Stmt::Decl(Decl::Class(declared)) => top.push(id_of(&declared.ident)),
            Stmt::Decl(Decl::Var(declared)) => {
                if declared.kind != VarDeclKind::Const {
                    return Err("a variable at the top of the code can change".to_owned());
                }
                for one in &declared.decls {
                    let Pat::Ident(BindingIdent { id, .. }) = &one.name else {
                        return Err("the top of the code takes a value apart".to_owned());
                    };
                    let Some(value) = &one.init else { return Err("a constant without a value".to_owned()) };
                    if !never_changes(value, unresolved) {
                        return Err(format!(
                            "the constant '{}' at the top of the code is made by running code",
                            id.sym
                        ));
                    }
                    top.push(id_of(id));
                    match &**value {
                        Expr::Fn(function) => {
                            let own_name = function.ident.as_ref().map(id_of);
                            functions.push((id_of(id), Main { own_name, ..Main::of_function(&function.function) }));
                        }
                        Expr::Arrow(arrow) => functions.push((id_of(id), Main::of_arrow(arrow))),
                        _ => {}
                    }
                }
            }
            // `module.exports = main;`
            Stmt::Expr(ExprStmt { expr, .. }) => {
                let Expr::Assign(AssignExpr { op: AssignOp::Assign, left, right, .. }) = &**expr else {
                    return Err("the top of the code does something".to_owned());
                };
                let AssignTarget::Simple(SimpleAssignTarget::Member(MemberExpr { obj, prop, .. })) = left else {
                    return Err("the top of the code does something".to_owned());
                };
                let of_module = matches!(&**obj, Expr::Ident(module) if module.sym == "module" && module.ctxt == unresolved)
                    && prop.is_ident_with("exports");
                if !of_module || exported.is_some() {
                    return Err("the top of the code does something".to_owned());
                }
                let Expr::Ident(given) = &**right else {
                    return Err("what the code gives is no function it declares".to_owned());
                };
                exported = Some(id_of(given));
            }
            _ => return Err("the top of the code does something".to_owned()),
        }
    }
    let Some(exported) = exported else { return Err("the code gives nothing".to_owned()) };
    let Some((_, main)) = functions.iter().find(|(id, _)| *id == exported) else {
        return Err("what the code gives is no function it declares".to_owned());
    };
    // What the function is called with : `g`, by one name.
    match main.params.as_slice() {
        [] => {}
        [Pat::Ident(BindingIdent { id, .. })] => walk.g = Some(id_of(id)),
        [_] => return Err("what the code is called with is taken apart at once".to_owned()),
        _ => return Err("the code takes more than what it is called with".to_owned()),
    }
    if main.is_generator {
        return Err("what the code gives is a generator".to_owned());
    }
    walk.given = Some(exported.clone());
    walk.own_name.clone_from(&main.own_name);

    // Everything of the code but the statement which gives it.
    for statement in &script.body {
        if matches!(statement, Stmt::Expr(ExprStmt { expr, .. }) if matches!(&**expr, Expr::Assign(_))) {
            continue;
        }
        statement.visit_with(&mut walk);
        if let Some(why) = walk.why.take() {
            return Err(why);
        }
    }
    if walk.of_g != walk.all_g {
        return Err("what the code is called with goes somewhere else than g.req, g.res, g.logger and g.sys".to_owned());
    }
    // What the function hands straight back of what `g.sys` answers it : in its own statements, not in the
    // functions it declares, whose answers it may look at.
    hands_back(&mut walk, main.body);
    if let Some(call) = main.value.and_then(|value| walk.call_of_sys(value)) {
        walk.handed.push(call);
    }
    // Code which keeps `g.sys` or a part of it as a value may call it anywhere : nothing is known of its answers.
    // And nothing runs beside the calls which could find what stands for an answer : the code waits for its calls
    // only, and makes no promise of its own.
    let alone = walk.awaits == walk.awaits_of_sys
        && walk.waits == walk.awaits + usize::from(main.is_async)
        && walk.names_given == 0;
    let hands_back = walk.asks
        && alone
        && walk.named_sys == walk.asked.len()
        && walk.asked.iter().all(|asked| walk.handed.contains(asked));
    // No promise is made : nothing waits, nothing is `async` but the function the code gives (which is one of what
    // was counted), nothing is asked of `g.sys`, and that function is called by nobody but who runs the code.
    let makes_no_promise = !walk.asks && walk.waits == usize::from(main.is_async) && walk.names_given == 0;
    let async_at = (makes_no_promise && main.is_async).then_some(main.starts_at);
    let writes = written::written(script, walk.g.as_ref(), unresolved);
    Ok(Lean {
        top: top.into_iter().map(|(name, _)| name.to_string()).collect(),
        asks: walk.asks,
        hands_back,
        makes_no_promise,
        async_at,
        writes,
    })
}

/// Whether a value at the top of the code is made without running anything, and can not hold anything which
/// changes : a text, a number, a list or an object of such, a function, a class, `require('types')` and what is
/// read of it, another name.
fn never_changes(value: &Expr, unresolved: SyntaxContext) -> bool {
    match value {
        Expr::Lit(Lit::Regex(_)) => false,
        Expr::Lit(_) | Expr::Fn(_) | Expr::Arrow(_) | Expr::Ident(_) => true,
        Expr::Class(class) => class_is_plain(&class.class),
        Expr::Tpl(template) => template.exprs.is_empty(),
        Expr::Unary(unary) => {
            matches!(unary.op, UnaryOp::Minus | UnaryOp::Plus | UnaryOp::Bang | UnaryOp::Void)
                && never_changes(&unary.arg, unresolved)
        }
        Expr::Paren(inner) => never_changes(&inner.expr, unresolved),
        Expr::Array(list) => list.elems.iter().all(|item| {
            item.as_ref().is_none_or(|item| item.spread.is_none() && never_changes(&item.expr, unresolved))
        }),
        Expr::Object(object) => object.props.iter().all(|property| match property {
            PropOrSpread::Prop(property) => match &**property {
                Prop::KeyValue(pair) => {
                    !matches!(pair.key, PropName::Computed(_)) && never_changes(&pair.value, unresolved)
                }
                Prop::Shorthand(_) | Prop::Method(_) => true,
                _ => false,
            },
            PropOrSpread::Spread(_) => false,
        }),
        // `require('types')`, and a part of it : `_types.EStatusCode`.
        Expr::Call(call) => is_require_of_types(call, unresolved),
        Expr::Member(member) => matches!(member.prop, MemberProp::Ident(_)) && never_changes(&member.obj, unresolved),
        _ => false,
    }
}

/// `require('types')` : the one thing lean code asks `require` for (`store-types` is its name in code saved before).
fn is_require_of_types(call: &CallExpr, unresolved: SyntaxContext) -> bool {
    let Callee::Expr(callee) = &call.callee else { return false };
    let asked = matches!(&**callee, Expr::Ident(require) if require.sym == "require" && require.ctxt == unresolved);
    let of_types = match call.args.as_slice() {
        [named] if named.spread.is_none() => {
            matches!(&*named.expr, Expr::Lit(Lit::Str(name)) if name.value.as_atom().is_some_and(|name| matches!(name.as_str(), "types" | "store-types")))
        }
        _ => false,
    };
    asked && of_types
}

/// Whether a class keeps nothing of its own : nothing `static` (what a class holds itself outlives the runs).
fn class_is_plain(class: &Class) -> bool {
    class.body.iter().all(|member| match member {
        ClassMember::Method(method) => !method.is_static,
        ClassMember::PrivateMethod(method) => !method.is_static,
        ClassMember::ClassProp(property) => !property.is_static,
        ClassMember::PrivateProp(property) => !property.is_static,
        ClassMember::Constructor(_) | ClassMember::Empty(_) => true,
        _ => false,
    })
}

/// The walk through the code.
struct Walk {
    /// What a name which was declared nowhere is marked with.
    unresolved: SyntaxContext,
    /// What the code is called with.
    g: Option<Id>,
    /// How often it is used as `g.req`, `g.res`, `g.logger`, `g.sys`, and how often at all.
    of_g: usize,
    all_g: usize,
    /// The code asks `g.sys` for something.
    asks: bool,
    /// Why the code is not lean : the first thing found.
    why: Option<String>,
    /// Where the code asks `g.sys` (the start of each call), and which of those calls hand their answer straight back.
    asked: Vec<u32>,
    handed: Vec<u32>,
    /// How often the code names `g.sys` : as often as it calls it, unless it keeps it as a value.
    named_sys: usize,
    /// How often the code names `g.logger`, and how often as a call of it (`g.logger.log(…)`) : as often, unless it
    /// keeps the logger, or changes it.
    named_logger: usize,
    logs: usize,
    /// How often the code has what makes a promise or waits for one : an `await`, a function which is `async`, the
    /// name `Promise`.
    waits: usize,
    /// How often it waits (`await`), and how often for a call of `g.sys` itself.
    awaits: usize,
    awaits_of_sys: usize,
    /// The function the code gives, and how often the code names it besides where it declares and gives it.
    given: Option<Id>,
    /// The name that function has for itself, when it is a value with a name.
    own_name: Option<Id>,
    names_given: usize,
}

impl Walk {
    fn refuse(&mut self, why: impl Into<String>) {
        if self.why.is_none() {
            self.why = Some(why.into());
        }
    }

    fn is_g(&self, value: &Expr) -> bool {
        matches!((value, &self.g), (Expr::Ident(ident), Some(g)) if ident.sym == g.0 && ident.ctxt == g.1)
    }

    /// A property which is read, by its name.
    fn reads(&mut self, name: &str) {
        if NEVER_READ.contains(&name) || NEVER_ASKED.contains(&name) {
            self.refuse(format!("the code reads '{name}'"));
        }
    }

    /// `g.sys.<group>.<method>`, or `g.sys.db.gen.<method>` : the call as a runner names it (`db.getAll`,
    /// `db.gen.getAllGen`), when `value` is that.
    fn asked_of_sys(&self, value: &Expr) -> Option<String> {
        let Expr::Member(MemberExpr { obj: of_group, prop: MemberProp::Ident(method), .. }) = value else {
            return None;
        };
        let Expr::Member(MemberExpr { obj: of_sys, prop: MemberProp::Ident(group), .. }) = &**of_group else {
            return None;
        };
        let is_sys = |value: &Expr| matches!(value, Expr::Member(MemberExpr { obj: of_g, prop: MemberProp::Ident(sys), .. }) if sys.sym == "sys" && self.is_g(of_g));
        if is_sys(of_sys) {
            return Some(format!("{}.{}", group.sym, method.sym));
        }
        // `g.sys.db.gen.<method>` : the group is `db.gen`.
        let Expr::Member(MemberExpr { obj: of_sys, prop: MemberProp::Ident(db), .. }) = &**of_sys else { return None };
        (group.sym == "gen" && db.sym == "db" && is_sys(of_sys)).then(|| format!("db.gen.{}", method.sym))
    }

    /// `g.logger.<log>` : what the logger of the run writes with.
    fn is_log(&self, value: &Expr) -> bool {
        matches!(value, Expr::Member(MemberExpr { obj: of_logger, prop: MemberProp::Ident(log), .. })
            if LOGS.contains(&log.sym.as_str())
                && matches!(&**of_logger, Expr::Member(MemberExpr { obj: of_g, prop: MemberProp::Ident(logger), .. })
                    if logger.sym == "logger" && self.is_g(of_g)))
    }

    /// The call of `g.sys` a value is, behind `await` and brackets : where it starts.
    fn call_of_sys(&self, value: &Expr) -> Option<u32> {
        match value {
            Expr::Await(awaited) => self.call_of_sys(&awaited.arg),
            Expr::Paren(inner) => self.call_of_sys(&inner.expr),
            Expr::Call(call) => match &call.callee {
                Callee::Expr(callee) if self.asked_of_sys(callee).is_some() => Some(call.span.lo.0),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Visit for Walk {
    noop_visit_type!();

    fn visit_ident(&mut self, ident: &Ident) {
        if self.g.as_ref().is_some_and(|g| ident.sym == g.0 && ident.ctxt == g.1) {
            self.all_g += 1;
        }
        let is = |named: &Option<Id>| named.as_ref().is_some_and(|named| ident.sym == named.0 && ident.ctxt == named.1);
        if is(&self.given) || is(&self.own_name) {
            self.names_given += 1;
        }
        if ident.ctxt == self.unresolved && ident.sym == "Promise" {
            self.waits += 1;
        }
        // A name which was declared nowhere : JavaScript itself, of the kind every engine answers the same way.
        if ident.ctxt == self.unresolved && !GLOBALS_OF_LEAN.contains(&ident.sym.as_str()) && ident.sym != "arguments" {
            self.refuse(format!("the code names '{}'", ident.sym));
        }
    }

    fn visit_binding_ident(&mut self, _: &BindingIdent) {
        // A name which is declared : nothing is read by it.
    }

    fn visit_fn_decl(&mut self, declared: &swc_ecma_ast::FnDecl) {
        // The name of a function which is declared : nothing is read by it.
        declared.function.visit_with(self);
    }

    fn visit_class_decl(&mut self, declared: &swc_ecma_ast::ClassDecl) {
        declared.class.visit_with(self);
    }

    fn visit_fn_expr(&mut self, function: &swc_ecma_ast::FnExpr) {
        // The name a function which is a value has for itself is declared there.
        function.function.visit_with(self);
    }

    fn visit_class_expr(&mut self, class: &swc_ecma_ast::ClassExpr) {
        class.class.visit_with(self);
    }

    fn visit_function(&mut self, function: &Function) {
        if function.is_async {
            self.waits += 1;
        }
        function.visit_children_with(self);
    }

    fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
        if arrow.is_async {
            self.waits += 1;
        }
        arrow.visit_children_with(self);
    }

    fn visit_await_expr(&mut self, awaited: &swc_ecma_ast::AwaitExpr) {
        self.waits += 1;
        self.awaits += 1;
        if self.call_of_sys(&awaited.arg).is_some() {
            self.awaits_of_sys += 1;
        }
        awaited.visit_children_with(self);
    }

    fn visit_for_of_stmt(&mut self, repeated: &swc_ecma_ast::ForOfStmt) {
        if repeated.is_await {
            self.waits += 1;
        }
        repeated.visit_children_with(self);
    }

    fn visit_member_expr(&mut self, member: &MemberExpr) {
        match &member.prop {
            MemberProp::Ident(name) => self.reads(name.sym.as_str()),
            MemberProp::Computed(computed) => {
                if let Expr::Lit(Lit::Str(name)) = &*computed.expr {
                    match name.value.as_atom() {
                        Some(name) => self.reads(name.as_str()),
                        None => self.refuse("the code reads a property whose name is no text"),
                    }
                }
            }
            MemberProp::PrivateName(_) => {}
        }
        // `g.req`, `g.res`, `g.logger`, `g.sys` : the only ways what the code is called with is used.
        if self.is_g(&member.obj) {
            self.all_g += 1;
            match &member.prop {
                MemberProp::Ident(part) if PARTS_OF_G.contains(&part.sym.as_str()) => self.of_g += 1,
                _ => {
                    self.refuse(
                        "the code reads something else of what it is called with than req, res, logger and sys",
                    );
                }
            }
            if member.prop.is_ident_with("sys") {
                self.asks = true;
                self.named_sys += 1;
            }
            if member.prop.is_ident_with("logger") {
                self.named_logger += 1;
            }
            return;
        }
        // The statics of `RegExp` keep the last match of the whole process, in V8 only.
        if matches!(&*member.obj, Expr::Ident(of) if of.sym == "RegExp" && of.ctxt == self.unresolved) {
            self.refuse("the code reads the last match of RegExp");
        }
        member.visit_children_with(self);
    }

    fn visit_super_prop_expr(&mut self, read: &SuperPropExpr) {
        if let SuperProp::Ident(name) = &read.prop {
            self.reads(name.sym.as_str());
        }
        read.visit_children_with(self);
    }

    fn visit_key_value_pat_prop(&mut self, taken: &KeyValuePatProp) {
        match &taken.key {
            PropName::Ident(name) => self.reads(name.sym.as_str()),
            PropName::Str(name) => match name.value.as_atom() {
                Some(name) => self.reads(name.as_str()),
                None => self.refuse("the code reads a property whose name is no text"),
            },
            _ => {}
        }
        taken.visit_children_with(self);
    }

    fn visit_assign_pat_prop(&mut self, taken: &AssignPatProp) {
        self.reads(taken.key.id.sym.as_str());
        taken.visit_children_with(self);
    }

    fn visit_prop(&mut self, property: &Prop) {
        // `{ __proto__: … }` makes an object of another kind.
        let key = match property {
            Prop::KeyValue(pair) => Some(&pair.key),
            Prop::Getter(getter) => Some(&getter.key),
            Prop::Setter(setter) => Some(&setter.key),
            Prop::Method(method) => Some(&method.key),
            Prop::Shorthand(_) | Prop::Assign(_) => None,
        };
        let named_proto = match key {
            Some(PropName::Ident(name)) => name.sym == "__proto__",
            Some(PropName::Str(name)) => name.value.as_atom().is_none_or(|name| name.as_str() == "__proto__"),
            _ => matches!(property, Prop::Shorthand(name) if name.sym == "__proto__"),
        };
        if named_proto {
            self.refuse("the code makes an object of another kind (__proto__)");
        }
        property.visit_children_with(self);
    }

    fn visit_call_expr(&mut self, call: &CallExpr) {
        match &call.callee {
            Callee::Import(_) => self.refuse("the code imports while it runs"),
            Callee::Super(_) => {}
            Callee::Expr(callee) => {
                // `require` : of `types`, and never as a value.
                if matches!(&**callee, Expr::Ident(require) if require.sym == "require" && require.ctxt == self.unresolved)
                {
                    if !is_require_of_types(call, self.unresolved) {
                        self.refuse("the code asks require for something else than 'types'");
                    }
                    return;
                }
                if self.is_log(callee) {
                    self.logs += 1;
                }
                // `g.sys.<group>.<method>(…)` : a call which only reads.
                if let Some(asked) = self.asked_of_sys(callee) {
                    if !READS.contains(&asked.as_str()) {
                        self.refuse(format!("the code asks g.sys.{asked}"));
                    }
                    self.asked.push(call.span.lo.0);
                }
            }
        }
        call.visit_children_with(self);
    }

    fn visit_unary_expr(&mut self, unary: &swc_ecma_ast::UnaryExpr) {
        // The parts of a request are there for good where lean code runs : what takes one away runs in a sandbox.
        if unary.op == UnaryOp::Delete
            && let Expr::Member(taken) = &*unary.arg
            && let Expr::Member(MemberExpr { obj, prop: MemberProp::Ident(req), .. }) = &*taken.obj
            && req.sym == "req"
            && self.is_g(obj)
        {
            self.refuse("the code takes a part of g.req away");
        }
        unary.visit_children_with(self);
    }

    fn visit_bin_expr(&mut self, operation: &BinExpr) {
        if operation.op == BinaryOp::Exp {
            self.refuse("the code raises to a power");
        }
        operation.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assigned: &AssignExpr) {
        if assigned.op == AssignOp::ExpAssign {
            self.refuse("the code raises to a power");
        }
        assigned.visit_children_with(self);
    }

    fn visit_try_stmt(&mut self, _: &swc_ecma_ast::TryStmt) {
        self.refuse("the code has a try");
    }

    fn visit_meta_prop_expr(&mut self, meta: &MetaPropExpr) {
        if meta.kind == MetaPropKind::ImportMeta {
            self.refuse("the code reads import.meta");
        }
    }

    fn visit_class(&mut self, class: &Class) {
        if !class_is_plain(class) {
            self.refuse("a class of the code keeps something of its own (static)");
        }
        class.visit_children_with(self);
    }

    fn visit_with_stmt(&mut self, _: &swc_ecma_ast::WithStmt) {
        self.refuse("the code uses with");
    }

    fn visit_debugger_stmt(&mut self, _: &swc_ecma_ast::DebuggerStmt) {
        self.refuse("the code stops for a debugger");
    }
}

/// Notes the calls of `g.sys` a list of statements hands straight back : `return await g.sys…(…)`, and
/// `const name = await g.sys…(…);` (`let` and `var` alike) followed by `return name;`, with nothing between but calls
/// of the logger ([`logs_only`]). The statements inside them count too (an `if`, a loop, a block), the functions they
/// declare do not.
fn hands_back(walk: &mut Walk, statements: &[Stmt]) {
    for (at, statement) in statements.iter().enumerate() {
        match statement {
            Stmt::Block(block) => hands_back(walk, &block.stmts),
            Stmt::If(chosen) => {
                hands_back(walk, std::slice::from_ref(&*chosen.cons));
                if let Some(other) = &chosen.alt {
                    hands_back(walk, std::slice::from_ref(&**other));
                }
            }
            Stmt::Labeled(labeled) => hands_back(walk, std::slice::from_ref(&*labeled.body)),
            Stmt::While(repeated) => hands_back(walk, std::slice::from_ref(&*repeated.body)),
            Stmt::DoWhile(repeated) => hands_back(walk, std::slice::from_ref(&*repeated.body)),
            Stmt::For(repeated) => hands_back(walk, std::slice::from_ref(&*repeated.body)),
            Stmt::ForIn(repeated) => hands_back(walk, std::slice::from_ref(&*repeated.body)),
            Stmt::ForOf(repeated) => hands_back(walk, std::slice::from_ref(&*repeated.body)),
            Stmt::Switch(chosen) => {
                for case in &chosen.cases {
                    hands_back(walk, &case.cons);
                }
            }

            Stmt::Return(returned) => {
                if let Some(call) = returned.arg.as_deref().and_then(|value| walk.call_of_sys(value)) {
                    walk.handed.push(call);
                }
            }
            // Nothing runs between the name being given the answer and the name being returned but the logger : no
            // code of the account can change the name, or look at what it holds.
            Stmt::Decl(Decl::Var(declared)) => {
                let [one] = declared.decls.as_slice() else { continue };
                let (Pat::Ident(BindingIdent { id, .. }), Some(value)) = (&one.name, &one.init) else { continue };
                let Some(call) = walk.call_of_sys(value) else { continue };
                let rest = statements.get(at + 1..).unwrap_or_default();
                let logged = rest.iter().take_while(|next| logs_only(walk, next, id)).count();
                let returned_next = matches!(rest.get(logged), Some(Stmt::Return(returned))
                    if matches!(returned.arg.as_deref(), Some(Expr::Ident(name)) if name.sym == id.sym && name.ctxt == id.ctxt));
                if returned_next {
                    walk.handed.push(call);
                }
            }
            _ => {}
        }
    }
}

/// Whether a statement only logs, between an answer of `g.sys` being given to `name` and `name` being returned :
/// `g.logger.log('rows ', name);`, given texts, numbers, `true`, `false`, `null` and `name` itself. Nothing of
/// the account runs there : the logger is the run's own, which the code never keeps nor changes (it names it
/// nowhere but in such calls), and none of what it is given is code or holds code (no object made by the code,
/// whose `toJSON` would look at the answer). The logger writes the answer as JSON, which the server writes from the
/// answer itself : the answer is still never looked at.
fn logs_only(walk: &Walk, statement: &Stmt, name: &Ident) -> bool {
    let Stmt::Expr(ExprStmt { expr, .. }) = statement else { return false };
    let Expr::Call(CallExpr { callee: Callee::Expr(callee), args, .. }) = &**expr else { return false };
    walk.named_logger == walk.logs
        && walk.is_log(callee)
        && args.iter().all(|arg| {
            arg.spread.is_none()
                && match &*arg.expr {
                    Expr::Ident(given) => given.sym == name.sym && given.ctxt == name.ctxt,
                    Expr::Lit(Lit::Str(_) | Lit::Num(_) | Lit::Bool(_) | Lit::Null(_)) => true,
                    Expr::Tpl(template) => template.exprs.is_empty(),
                    _ => false,
                }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(typescript: &str) -> Result<Lean, String> {
        let compiled = am_tsc::to_javascript(typescript).expect("compiles");
        lean(&compiled.code)
    }

    fn refused(typescript: &str) -> String {
        of(typescript).expect_err("not lean")
    }

    const SCOPING: &str = "import * as T from 'types';

async function main(g: T.IAMGlobal) {
    if (!g.req.isApiRequestFromUser) return;
    const person = g.req.auth.authAMDB;
    if (!person) throw [{ code: T.EStatusCode.UNAUTHORIZED, message: 'Sign in first.' }];
    const find = g.req.query.find ? (typeof g.req.query.find === 'string' ? JSON.parse(g.req.query.find) : g.req.query.find) : {};
    g.req.query.find = { $and: [find, { country: person.country }] };
}
module.exports = main;";

    /// The parts of `g.req` the body of a function is taken to write : `None` for any of them.
    fn writes(body: &str) -> Option<Vec<String>> {
        let code = format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
        of(&code).unwrap_or_else(|why| panic!("{body} : {why}")).writes
    }

    #[test]
    fn the_parts_of_the_request_code_writes_are_guessed() {
        let parts = |names: &[&str]| Some(names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>());
        // The hook which keeps a caller to the rows of their country : it reads who calls, and writes the query.
        assert_eq!(of(SCOPING).expect("lean").writes, parts(&["query"]));
        for (body, written) in [
            // Reading writes nothing, whatever is read and however.
            ("return g.req.auth.authAMDB.country;", parts(&[])),
            (
                "const person = g.req.auth.authAMDB;\nreturn [person.country, JSON.stringify(g.req.query), Object.keys(g.req.headers), String(g.req.body.name)];",
                parts(&[]),
            ),
            (
                "g.logger.log(g.req.auth, g.req.body.rows.map((row: any) => row.id));\nreturn g.req.body.rows.filter((row: any) => row.ok).length;",
                parts(&[]),
            ),
            ("g.res.output = g.req.body;\ng.res.shared.who = g.req.auth;", parts(&[])),
            // What is set, counted up or taken away, of a part or inside it.
            ("g.req.query = { limit: 5 };", parts(&["query"])),
            ("g.req.query.find.owner = g.req.auth.authAMDB._id;", parts(&["query"])),
            ("g.req.query.limit++;\ng.req.body.total += 1;", parts(&["body", "query"])),
            ("delete g.req.body.password;", parts(&["body"])),
            ("g.req['headers']['x-seen'] = '1';", parts(&["headers"])),
            // Through a name which was given something of the part : at once, one name after the other, taken apart.
            ("const body = g.req.body;\nbody.name = 'x';", parts(&["body"])),
            ("const rows = g.req.body.rows;\nconst first = rows[0];\nfirst.seen = true;", parts(&["body"])),
            ("const { query, auth } = g.req;\nquery.limit = 5;\nreturn auth.authAMDB;", parts(&["query"])),
            ("const { query: asked = {} } = g.req;\nasked.limit = 5;", parts(&["query"])),
            ("const { body, ...rest } = g.req;\nrest.query.limit = 5;\nreturn body;", parts(&["query"])),
            ("const req = g.req;\nreq.headers.seen = true;\nreturn req.auth;", parts(&["headers"])),
            ("let find;\nfind = g.req.query.find || {};\nfind.owner = 5;", parts(&["query"])),
            ("const part = g.req.query.sort ? g.req.query : g.req.body;\npart.seen = true;", parts(&["body", "query"])),
            // The items of a list : the ones a loop takes, the ones a function is called with, the one which is found.
            ("for (const row of g.req.body.rows) row.n += 1;", parts(&["body"])),
            ("g.req.body.rows.forEach((row: any) => { row.seen = true; });", parts(&["body"])),
            ("const row = g.req.body.rows.find((row: any) => row.id === 1);\nrow.seen = true;", parts(&["body"])),
            ("Object.values(g.req.body).forEach((value: any) => { value.seen = true; });", parts(&["body"])),
            // What changes a list where it is.
            ("g.req.body.rows.push({ id: 1 });", parts(&["body"])),
            ("g.req.body.rows.sort((a: any, b: any) => a.id - b.id);", parts(&["body"])),
            ("const copy = [...g.req.body.rows].sort((a: any, b: any) => a.id - b.id);\nreturn copy;", parts(&[])),
            // What is handed to a function which may change it : one of the code, a method which is not known.
            ("const touch = (part: any) => { part.seen = true; };\ntouch(g.req.params);", parts(&["params"])),
            ("Object.assign(g.req.body, { seen: true });", parts(&["body"])),
            ("return Object.assign({}, g.req.body, g.req.query);", parts(&[])),
            ("const kept: any[] = [];\nkept.push(g.req.auth);\nreturn kept;", parts(&[])),
            // The request itself goes somewhere : any part may be written there.
            ("const touch = (req: any) => { req.query.limit = 5; };\ntouch(g.req);", None),
            ("return { ...g.req };", None),
            ("const part = g.req[g.req.params.name];\npart.seen = true;", None),
            ("g.req[g.req.params.name] = 5;", None),
            // Reading a part by a name which is made does not write.
            ("return g.req[g.req.params.name];", parts(&[])),
        ] {
            assert_eq!(writes(body), written, "{body}");
        }
        // A guess : what is written through a thing the part was put into is not seen. The engine holds it (a part
        // which is frozen throws), and the run is made again.
        assert_eq!(writes("const copy = { query: g.req.query };\ncopy.query.limit = 5;"), parts(&[]));
        // Code which is called with nothing writes nothing.
        assert_eq!(
            of("async function main() { return 1; }\nmodule.exports = main;").map(|lean| lean.writes),
            Ok(parts(&[]))
        );
    }

    #[test]
    fn a_hook_which_only_changes_its_request_is_lean() {
        let found = of(SCOPING).expect("lean");
        assert_eq!(found.top, ["_types", "main"]);
        assert!(!found.asks && !found.hands_back);
        // Nothing in it waits : it is run in one go, as the same function without its `async`.
        assert!(found.makes_no_promise);
        // So is code which does nothing, and code with helpers and constants which never change.
        assert!(of("async function main(g) {}\nmodule.exports = main;").is_ok());
        let helpers = "import * as T from 'types';
const LIMITS = { most: 100, names: ['a', 'b'], deep: { ok: true } };
const CODE = T.EStatusCode.BAD_REQUEST;
const double = (value: number) => value * 2;
function clamp(value: number) { return Math.min(LIMITS.most, Math.max(0, value)); }
class Page { size = 10; next() { return this.size + 1; } }
async function main(g: any) {
    const page = new Page();
    g.req.query.limit = clamp(double(Number(g.req.query.limit) || page.next()));
    for (const name of Object.keys(g.req.body)) if (!LIMITS.names.includes(name)) delete g.req.body[name];
    g.res.warnings = [{ code: CODE, message: `limited to ${LIMITS.most}` }];
    g.logger.log('limited', g.req.query);
}
module.exports = main;";
        let found = of(helpers).expect("lean");
        // The helper the compiler writes for the field of the class is a function of the code like any other.
        assert_eq!(found.top, ["_types", "_define_property", "LIMITS", "CODE", "double", "clamp", "Page", "main"]);
    }

    #[test]
    fn code_which_needs_its_sandbox_is_not_lean() {
        let wrapped = |body: &str| format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
        for (body, why) in [
            (
                "const _ = require('lodash'); return _.trim(g.req.body.a);",
                "the code asks require for something else than 'types'",
            ),
            ("return new Date().toISOString();", "the code names 'Date'"),
            ("console.log(g.req.body);", "the code names 'console'"),
            ("return process.env.SECRET;", "the code names 'process'"),
            ("return Buffer.from('a').toString('hex');", "the code names 'Buffer'"),
            ("await new Promise(done => setTimeout(done, 5));", "the code names 'setTimeout'"),
            ("throw new Error('no');", "the code names 'Error'"),
            ("return eval('1');", "the code names 'eval'"),
            ("return globalThis.x;", "the code names 'globalThis'"),
            ("return fetch('http://a');", "the code names 'fetch'"),
            (
                "g.shared.count = 1;",
                "the code reads something else of what it is called with than req, res, logger and sys",
            ),
            (
                "const { shared } = g; return shared;",
                "what the code is called with goes somewhere else than g.req, g.res, g.logger and g.sys",
            ),
            (
                "const { req } = g; return req.body;",
                "what the code is called with goes somewhere else than g.req, g.res, g.logger and g.sys",
            ),
            (
                "const all = g; return all.req.body;",
                "what the code is called with goes somewhere else than g.req, g.res, g.logger and g.sys",
            ),
            (
                "return helper(g);\n}\nfunction helper(all: any) { return all.req;",
                "what the code is called with goes somewhere else than g.req, g.res, g.logger and g.sys",
            ),
            (
                "return g['req'];",
                "the code reads something else of what it is called with than req, res, logger and sys",
            ),
            ("try { JSON.parse(g.req.body.a); } catch (e) { return e.message; }", "the code has a try"),
            ("try { JSON.parse(g.req.body.a); } catch { return 1; }", "the code has a try"),
            ("try { return g.req.body.a.b; } finally { return 1; }", "the code has a try"),
            ("return ['b', 'a'].sort((a, b) => a.localeCompare(b));", "the code reads 'localeCompare'"),
            ("return (5).toLocaleString();", "the code reads 'toLocaleString'"),
            ("return g.req.body.constructor;", "the code reads 'constructor'"),
            ("return g.req.body['constructor']('return 1')();", "the code reads 'constructor'"),
            ("return ({}).__proto__;", "the code reads '__proto__'"),
            ("return { __proto__: g.req.body };", "the code makes an object of another kind (__proto__)"),
            ("return 2 ** g.req.body.n;", "the code raises to a power"),
            ("let n = 2; n **= 3; return n;", "the code raises to a power"),
            ("return RegExp.$1;", "the code reads the last match of RegExp"),
            ("return await g.sys.db.saveSingleOrMultiple({});", "the code asks g.sys.db.saveSingleOrMultiple"),
            ("return await g.sys.system.callExternalApi({});", "the code asks g.sys.system.callExternalApi"),
            ("const db = g.sys.db; return await db.updateById({});", "the code reads 'updateById'"),
            ("const { removeById } = g.sys.db; return await removeById({});", "the code reads 'removeById'"),
            ("return await g.sys.db.aggregate({});", "the code asks g.sys.db.aggregate"),
            ("return await import('fs');", "the code imports while it runs"),
            ("const { prototype } = g.req.body; return prototype;", "the code reads 'prototype'"),
            ("delete g.req.query;", "the code takes a part of g.req away"),
            ("delete g.req['apiUser'];", "the code takes a part of g.req away"),
        ] {
            assert_eq!(refused(&wrapped(body)), why, "{body}");
        }
        // What the top of the code is made of.
        for (code, why) in [
            (
                "let count = 0;\nasync function main(g: any) { count++; }\nmodule.exports = main;",
                "a variable at the top of the code can change",
            ),
            (
                "const cache = new Map();\nasync function main(g: any) {}\nmodule.exports = main;",
                "the constant 'cache' at the top of the code is made by running code",
            ),
            (
                "const RE = /a/g;\nasync function main(g: any) {}\nmodule.exports = main;",
                "the constant 'RE' at the top of the code is made by running code",
            ),
            // What a class keeps itself is written by the compiler as a statement which sets it.
            (
                "class A { static count = 0; }\nasync function main(g: any) {}\nmodule.exports = main;",
                "the top of the code does something",
            ),
            (
                "class A { static make() { return new A(); } }\nasync function main(g: any) {}\nmodule.exports = main;",
                "a class of the code keeps something of its own (static)",
            ),
            (
                "async function main(g: any) {}\nmain.count = 0;\nmodule.exports = main;",
                "the top of the code does something",
            ),
            ("async function main(g: any) {}", "the code gives nothing"),
            ("module.exports = async (g: any) => {};", "what the code gives is no function it declares"),
            ("module.exports = main;", "what the code gives is no function it declares"),
            (
                "async function main({ req }: any) {}\nmodule.exports = main;",
                "what the code is called with is taken apart at once",
            ),
            (
                "async function main(g: any, more: any) {}\nmodule.exports = main;",
                "the code takes more than what it is called with",
            ),
            ("function* main(g: any) {}\nmodule.exports = main;", "what the code gives is a generator"),
            ("export default async function main(g: any) {}", "the top of the code does something"),
        ] {
            assert_eq!(refused(code), why, "{code}");
        }
        // Code which is not strict, or no JavaScript at all.
        assert_eq!(lean("async function main(g) {}\nmodule.exports = main;"), Err("the code is not strict".to_owned()));
        assert_eq!(lean("\"use strict\";\nlet a = ;"), Err("the code is no JavaScript this server reads".to_owned()));
        assert_eq!(lean(&format!("\"use strict\";\n// {}\n", "x".repeat(LONGEST))), Err("the code is long".to_owned()));
    }

    #[test]
    fn a_name_the_code_declares_is_its_own() {
        // `Date`, `process` and `g` as names of the code itself are not the ones of the engine.
        let own = "async function main(g: any) {
    const Date = { now: () => 5 };
    const process = (value: number) => value + Date.now();
    const inner = (g: any) => g.shared + g;
    return process(1) + inner({ shared: 1 });
}
module.exports = main;";
        // The `g` of the function inside is its own : what the code is called with is not read there.
        assert!(of(own).is_ok(), "{:?}", of(own));
        // What is inside a part of the request is the code's : only the parts themselves stay.
        assert!(of("async function main(g: any) { delete g.req.body.password; delete g.res.headers; }\nmodule.exports = main;").is_ok());
        // `g.res.shared` is a part of the answer, not what a runner keeps.
        assert!(of("async function main(g: any) { g.res.shared.seen = true; }\nmodule.exports = main;").is_ok());
    }

    #[test]
    fn code_which_only_reads_through_g_sys_is_lean_and_says_what_it_hands_back() {
        let passes = "async function main(g: any) {
    return await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'customers' });
}
module.exports = main;";
        assert_eq!(
            of(passes),
            Ok(Lean {
                top: vec!["main".to_owned()],
                asks: true,
                hands_back: true,
                makes_no_promise: false,
                async_at: None,
                writes: Some(Vec::new())
            })
        );
        let named = "async function main(g: any) {
    const rows = await g.sys.db.query({ instance: 'mongodb', database: 'shop', collection: 'customers', find: { country: g.req.query.country } });
    return rows;
}
module.exports = main;";
        assert_eq!(of(named).map(|lean| (lean.asks, lean.hands_back)), Ok((true, true)));
        // `let` and `var` hand back as `const` does, and the logger may be handed the answer on the way : it writes
        // it as JSON, which the server writes of the answer itself.
        for body in [
            "let rows = await g.sys.db.getAll({});\nreturn rows;",
            "var rows = await g.sys.db.getAll({});\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.log(rows);\nreturn rows;",
            "const rows = await g.sys.db.getAll({});\ng.logger.info('rows ', rows, ' : ', 2, true, null);\ng.logger.warn(`seen`);\nreturn rows;",
            "if (g.req.query.all) { let rows = await g.sys.db.getAll({}); g.logger.log(rows); return rows; }\nreturn await g.sys.db.query({ find: {} });",
        ] {
            let code = format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
            assert_eq!(of(&code).map(|lean| (lean.asks, lean.hands_back)), Ok((true, true)), "{body}");
        }
        // The answer is looked at by what the logger is handed beside it, or by a logger the code keeps or changes.
        for body in [
            "let rows = await g.sys.db.getAll({});\ng.logger.log(rows.length);\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.log({ rows });\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.log(...rows);\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.log(g.req.query);\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.log(`${rows}`);\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\nrows = [];\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.res.logs.push(rows);\nreturn rows;",
            "g.logger.log = (seen: any) => seen.length;\nlet rows = await g.sys.db.getAll({});\ng.logger.log(rows);\nreturn rows;",
            "const logger = g.logger;\nlet rows = await g.sys.db.getAll({});\ng.logger.log(rows);\nreturn rows;",
            "let rows = await g.sys.db.getAll({});\ng.logger.table(rows);\nreturn rows;",
        ] {
            let code = format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
            assert_eq!(of(&code).map(|lean| (lean.asks, lean.hands_back)), Ok((true, false)), "{body}");
        }
        // Code which looks at what it was answered reads it.
        let looks = "async function main(g: any) {
    const rows = await g.sys.db.getAll({ instance: 'mongodb', database: 'shop', collection: 'customers' });
    return rows.length;
}
module.exports = main;";
        assert_eq!(of(looks).map(|lean| (lean.asks, lean.hands_back)), Ok((true, false)));
        let both = "async function main(g: any) {
    const one = await g.sys.db.getById({ instance: 'mongodb', database: 'shop', collection: 'customers', id: g.req.params.id });
    if (!one) throw [{ code: 404, message: 'No such customer.' }];
    return await g.sys.db.count({ instance: 'mongodb', database: 'shop', collection: 'orders', find: { customer: one._id } });
}
module.exports = main;";
        assert_eq!(of(both).map(|lean| (lean.asks, lean.hands_back)), Ok((true, false)));
        // The calls of tables without a schema are the same calls.
        let twin = "async function main(g: any) {
    return await g.sys.db.gen.getAllGen({ instance: 'mongodb', database: 'shop', table: 'customers' });
}
module.exports = main;";
        assert_eq!(of(twin).map(|lean| (lean.asks, lean.hands_back)), Ok((true, true)));
        assert_eq!(
            refused(
                "async function main(g: any) { return await g.sys.db.gen.updateByIdGen({}); }\nmodule.exports = main;"
            ),
            "the code asks g.sys.db.gen.updateByIdGen"
        );
        // What is handed back is never looked at by anything : code which has something else running beside its calls
        // (a promise of its own, a function which is async, something it waits for) is not said to hand back.
        for body in [
            "const later = (async () => { await null; return g.res.output; })();\nreturn await g.sys.db.getAll({});",
            "Promise.resolve().then(() => g.res.output);\nreturn await g.sys.db.getAll({});",
            "await null;\nreturn await g.sys.db.getAll({});",
            "const count = g.sys.db.count({});\nreturn await g.sys.db.getAll({});",
            "return (await g.sys.db.getAll({})).length;",
            "return g.sys.db.getAll({}).then((rows: any) => rows);",
        ] {
            let code = format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
            assert_eq!(of(&code).map(|lean| (lean.asks, lean.hands_back)), Ok((true, false)), "{body}");
        }
        // Without `await` the call is what the function gives : handed back as well.
        assert_eq!(of("async function main(g: any) { if (g.req.query.all) return g.sys.db.getAll({}); return await g.sys.db.query({ find: {} }); }\nmodule.exports = main;").map(|lean| lean.hands_back), Ok(true));
        // `g.sys` as a value is still `g.sys` : what it holds in the server is only what reads.
        let aliased = "async function main(g: any) {
    const db = g.sys.db;
    return db.count({ instance: 'mongodb', database: 'shop', collection: 'orders' });
}
module.exports = main;";
        assert_eq!(of(aliased).map(|lean| (lean.asks, lean.hands_back)), Ok((true, false)));
    }

    #[test]
    fn code_which_makes_no_promise_is_known_and_runs_without_its_async() {
        let javascript = |typescript: &str| am_tsc::to_javascript(typescript).expect("compiles").code;
        let wrapped = |body: &str| format!("async function main(g: any) {{\n{body}\n}}\nmodule.exports = main;");
        // A function which waits for nothing : the word is where the code says, and the code without it is the same
        // code, as long as before, with a function which is no longer async.
        let code = javascript(&wrapped("g.req.query.limit = 5;\nreturn g.req.body.name;"));
        let found = lean(&code).expect("lean");
        assert!(found.makes_no_promise);
        let at = usize::try_from(found.async_at.expect("an async function")).expect("a place");
        assert_eq!(&code[at..at + 14], "async function");
        let without = found.without_async(&code).expect("the code without the word");
        assert_eq!(without.len(), code.len());
        assert_eq!(without, code.replacen("async function main", "      function main", 1));
        assert!(lean(&without).is_ok_and(|found| found.makes_no_promise && found.async_at.is_none()));
        // An arrow, and a function which is a value.
        for given in [
            "const main = async (g: any) => { g.req.body.seen = true; };",
            "const main = async function (g: any) { return 1; };",
            "const main = async (g: any) => g.req.body;",
        ] {
            let code = javascript(&format!("{given}\nmodule.exports = main;"));
            let found = lean(&code).expect("lean");
            assert!(found.makes_no_promise, "{given}");
            let without = found.without_async(&code).expect("the code without the word");
            assert!(!without.contains("async") && without.len() == code.len(), "{without}");
            assert!(lean(&without).is_ok_and(|found| found.makes_no_promise), "{without}");
        }
        // A function which is not async has no word to take away, and makes no promise either.
        let plain =
            lean(&javascript("function main(g: any) { return g.req.body; }\nmodule.exports = main;")).expect("lean");
        assert!(plain.makes_no_promise && plain.async_at.is_none());
        // What makes a promise, or waits for one : such code is run with the turns of its promises.
        for body in [
            "await null;",
            "const later = async () => 1; return later();",
            "const helper = async function () { return 1; }; return 1;",
            "return Promise.resolve(1);",
            "return new Promise(done => done(1));",
            "class A { async load() { return 1; } } return new A().load();",
            "const tools = { async load() { return 1; } }; return tools.load();",
            "for await (const one of [1]) g.req.body.one = one;",
            "return await g.sys.db.count({ instance: 'i', database: 'd', collection: 'c' });",
            "return g.sys.db.count({ instance: 'i', database: 'd', collection: 'c' });",
            // The function calls itself : what it gets back is a promise.
            "if (g.req.body.again) return main({ req: { body: {} } }); return 1;",
        ] {
            let found = lean(&javascript(&wrapped(body))).unwrap_or_else(|why| panic!("{body} : {why}"));
            assert!(!found.makes_no_promise && found.async_at.is_none(), "{body}");
        }
        // So does a function which is a value and calls itself by the name it has for itself.
        let named = javascript(
            "const main = async function again(g: any) { if (g.req.body.again) return again({ req: { body: {} } }); return 1; };\nmodule.exports = main;",
        );
        assert!(lean(&named).is_ok_and(|found| !found.makes_no_promise));
        // A name of the code which only looks like one of these is its own.
        let own =
            javascript(&wrapped("const Promise = { resolve: (value: number) => value }; return Promise.resolve(1);"));
        assert!(lean(&own).is_ok_and(|found| found.makes_no_promise));
        // The word is only taken away where it is : an offset which is not that word changes nothing.
        let found = Lean { makes_no_promise: true, async_at: Some(3), ..Lean::default() };
        assert_eq!(found.without_async("\"use strict\";\nasync function main(g) {}\nmodule.exports = main;"), None);
    }
}
