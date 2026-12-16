//! What a pre-hook written in TypeScript does with the request (`SecurityHookAnalyzer`) : a plain walk over the syntax
//! tree, no types, nothing is run. A hook which builds its filter in a way the walk does not follow is reported as not
//! scoping, which errs on the side of a warning the user can skip with a reason.
//!
//! The Node.js backend walks the tree of the TypeScript compiler, this walk the tree of swc, rule for rule : every
//! identifier (also a property name) is read through the aliases, a string literal is any text in quotes or a
//! template without substitutions. A source which does not parse gives the error of swc, whose text is not the one
//! of TypeScript, and none of the flags : TypeScript reads on after an error, swc stops.
//!
//! The program `am_tools` walks it, when the security report asks (`Ask::AnalyzeHook`) : what it found crosses to the
//! server as [`Analysis`].

use std::collections::{HashMap, HashSet};

pub use am_code::hooks::Analysis;
use am_code::hooks::{IDENTITIES, NEGATIONS, Pick, Picks, UNSCOPABLE_IDS};
use swc_common::sync::Lrc;
use swc_common::{FileName, SourceMap};
use swc_ecma_ast::{
    ArrowExpr, ArrowFunctionBody, AssignExpr, AssignOp, AssignTarget, BinExpr, BinaryOp, CallExpr, Callee, Expr,
    ExprOrSpread, FnDecl, FnExpr, ForHead, ForOfStmt, Ident, IdentName, IfStmt, Lit, MemberExpr, MemberProp,
    ObjectPatProp, OptCall, OptChainBase, Pat, Program, Prop, PropName, PropOrSpread, SimpleAssignTarget, Stmt, Str,
    SwitchStmt, ThrowStmt, Tpl, UnaryOp, VarDeclarator,
};
use swc_ecma_parser::error::SyntaxError;
use swc_ecma_parser::{Parser, StringInput, Syntax, TsSyntax};
use swc_ecma_visit::{Visit, VisitWith};

const ERROR_STATUS_NAMES: [&str; 4] = ["FORBIDDEN", "UNAUTHORIZED", "BAD_REQUEST", "RESOURCE_NOT_FOUND"];
const MERGE_METHODS: [&str; 6] = ["assign", "merge", "extend", "defaults", "defaultsDeep", "mergeWith"];

/// `^(SCHEMA|GEN)_[A-Z_]+$`
fn is_api_id(text: &str) -> bool {
    let rest = text.strip_prefix("SCHEMA_").or_else(|| text.strip_prefix("GEN_"));
    rest.is_some_and(|rest| !rest.is_empty() && rest.chars().all(|letter| letter.is_ascii_uppercase() || letter == '_'))
}

/// `path === wanted || path.startsWith(wanted + '.')`
fn is_at_or_below(path: &str, wanted: &str) -> bool {
    path.strip_prefix(wanted).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// What a hook written in TypeScript does (`analyze`).
#[must_use]
pub fn analyze(code: &str) -> Analysis {
    let source = code.trim();
    if source.is_empty() {
        return Analysis::default();
    }
    // Read where the stack has room for it, as it is compiled (`crate::with_room`) : code which nests too deep to be
    // compiled is code which could not be read. The steps of this walk are larger than the ones of the compiler.
    match crate::with_room_for(source, 2, || analyze_source(source)) {
        Ok(result) => result,
        Err(refused) => Analysis { parse_error: Some(refused), ..Analysis::default() },
    }
}

fn analyze_source(source: &str) -> Analysis {
    let mut result = Analysis::default();
    let map: Lrc<SourceMap> = Lrc::default();
    let file = map.new_source_file(Lrc::new(FileName::Custom("hook.ts".to_owned())), source.to_owned());
    let syntax = Syntax::Typescript(TsSyntax { decorators: true, ..TsSyntax::default() });
    let mut parser = Parser::new(syntax, StringInput::from(&*file), None);
    let program = parser.parse_program();
    // TypeScript leaves a `return` or an `await` at the top of a hook to the checker : no error of the syntax.
    let mut errors: Vec<_> = parser
        .take_errors()
        .into_iter()
        .filter(|error| {
            !matches!(
                error.kind(),
                SyntaxError::ReturnNotAllowed | SyntaxError::TopLevelAwaitInScript | SyntaxError::AwaitInFunction
            )
        })
        .collect();
    let program = match program {
        Ok(program) => program,
        Err(error) => {
            result.parse_error = Some(error.kind().msg().into_owned());
            return result;
        }
    };
    if !errors.is_empty() {
        result.parse_error = Some(errors.remove(0).kind().msg().into_owned());
    }
    let mut walker = Walker::default();
    walker.collect_aliases(&program);
    walker.collect_person(&program);
    let mut literal_names = LiteralNames(HashSet::new());
    program.visit_with(&mut literal_names);
    walker.literal_names = literal_names.0;
    let mut api_lists = ApiLists(HashMap::new());
    program.visit_with(&mut api_lists);
    walker.api_lists = api_lists.0;
    walker.walk(&program, &mut result);
    walker.finish(&mut result);
    result
}

/// What one walk over the tree keeps (`HookWalker`).
#[derive(Debug, Default)]
struct Walker {
    /// identifier → the `g....` path it stands for.
    aliases: HashMap<String, String>,
    /// identifiers which hold the body, or rows taken out of it.
    body_derived: HashSet<String>,
    /// identifiers which hold the person behind the request, or what is made of it : `me`, `scope`, `merge`.
    person: HashSet<String>,
    find_assignments: usize,
    spreads_find: bool,
    has_and_operator: bool,
    /// An `$or` gives the person as one choice beside a filter the code did not write (the one of the caller), or a
    /// `$nor` names the person : any caller widens the rows with `find={}`.
    widens_filter: bool,
    /// The person is the value of an operator which keeps the rows of the others (`$ne`, `$nin` ... [`NEGATIONS`]).
    negates_person: bool,
    /// The names given an object or an array written in the code : a choice of an `$or` which is one of them is no
    /// filter of the caller.
    literal_names: HashSet<String>,
    has_default_deny: bool,
    mentions_unscopable: bool,
    literals: Vec<String>,
    api_ids: Vec<String>,
    /// The names given a list of API ids : `QUERY_FIND_APIS` of `const QUERY_FIND_APIS = new Set([…])`.
    api_lists: HashMap<String, Vec<String>>,
    /// What the part of the code being walked is picked for by the id of the API, from the outside in : the
    /// conditions of the `if`s and the `case`s around it, and the returns before it ([`Pick`]) ; each one with
    /// whether its condition reads nothing but the id of the API (it holds for exactly the APIs it picks).
    picks: Vec<(Pick, bool)>,
    /// What each write of the person is made for.
    writes: Picks,
}

fn push_once(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|known| known == value) {
        list.push(value.to_owned());
    }
}

/// The text of a string of swc.
fn text_of(text: &Str) -> String {
    text.value.to_atom_lossy().to_string()
}

/// The text of a template without substitutions, `None` for one with them.
fn template_text(template: &Tpl) -> Option<String> {
    if !template.exprs.is_empty() {
        return None;
    }
    let quasi = template.quasis.first()?;
    Some(quasi.cooked.as_ref().map_or_else(|| quasi.raw.to_string(), |cooked| cooked.to_atom_lossy().to_string()))
}

/// `g.req.auth.authAMDB._id` for a chain of property and element accesses (with `?.` and `!`), through the
/// aliases (`getPath`). `None` for anything else.
fn path_of(expr: &Expr, aliases: &HashMap<String, String>) -> Option<String> {
    match expr {
        Expr::Paren(inner) => path_of(&inner.expr, aliases),
        Expr::TsNonNull(inner) => path_of(&inner.expr, aliases),
        Expr::TsAs(inner) => path_of(&inner.expr, aliases),
        Expr::TsTypeAssertion(inner) => path_of(&inner.expr, aliases),
        Expr::Ident(ident) => Some(name_path(&ident.sym, aliases)),
        Expr::Member(member) => member_path(member, aliases),
        Expr::OptChain(chain) => match &*chain.base {
            OptChainBase::Member(member) => member_path(member, aliases),
            OptChainBase::Call(_) => None,
        },
        _ => None,
    }
}

fn name_path(name: &str, aliases: &HashMap<String, String>) -> String {
    aliases.get(name).cloned().unwrap_or_else(|| name.to_owned())
}

fn member_path(member: &MemberExpr, aliases: &HashMap<String, String>) -> Option<String> {
    let base = path_of(&member.obj, aliases)?;
    Some(match &member.prop {
        MemberProp::Ident(name) => format!("{base}.{}", name.sym),
        MemberProp::PrivateName(name) => format!("{base}.#{}", name.name),
        // A computed key : row[ownerColumn].
        MemberProp::Computed(computed) => match &*computed.expr {
            Expr::Lit(Lit::Str(text)) => format!("{base}.{}", text_of(text)),
            Expr::Tpl(template) => {
                template_text(template).map_or_else(|| format!("{base}.*"), |text| format!("{base}.{text}"))
            }
            _ => format!("{base}.*"),
        },
    })
}

/// The path a target of an assignment stands for.
fn simple_target_path(target: &SimpleAssignTarget, aliases: &HashMap<String, String>) -> Option<String> {
    match target {
        SimpleAssignTarget::Ident(ident) => Some(name_path(&ident.id.sym, aliases)),
        SimpleAssignTarget::Member(member) => member_path(member, aliases),
        SimpleAssignTarget::Paren(inner) => path_of(&inner.expr, aliases),
        SimpleAssignTarget::OptChain(chain) => match &*chain.base {
            OptChainBase::Member(member) => member_path(member, aliases),
            OptChainBase::Call(_) => None,
        },
        SimpleAssignTarget::TsAs(inner) => path_of(&inner.expr, aliases),
        SimpleAssignTarget::TsNonNull(inner) => path_of(&inner.expr, aliases),
        SimpleAssignTarget::TsTypeAssertion(inner) => path_of(&inner.expr, aliases),
        _ => None,
    }
}

fn target_path(target: &AssignTarget, aliases: &HashMap<String, String>) -> Option<String> {
    match target {
        AssignTarget::Simple(simple) => simple_target_path(simple, aliases),
        AssignTarget::Pat(_) => None,
    }
}

/// The expression inside parentheses, `!` and type assertions (`unwrap`).
fn unwrap(expr: &Expr) -> &Expr {
    match expr {
        Expr::Paren(inner) => unwrap(&inner.expr),
        Expr::TsNonNull(inner) => unwrap(&inner.expr),
        Expr::TsAs(inner) => unwrap(&inner.expr),
        Expr::TsTypeAssertion(inner) => unwrap(&inner.expr),
        other => other,
    }
}

/// `403`, `T.EStatusCode.FORBIDDEN` ... (`isErrorStatus`).
fn is_error_status(expr: &Expr, aliases: &HashMap<String, String>) -> bool {
    let path = path_of(expr, aliases).unwrap_or_default();
    if path.rsplit('.').next().is_some_and(|last| ERROR_STATUS_NAMES.contains(&last)) {
        return true;
    }
    matches!(expr, Expr::Lit(Lit::Num(number)) if (400.0..600.0).contains(&number.value))
}

/// `g.res.statusCode <op> <error status>`, any binary operator or assignment.
fn sets_error_status(left: Option<&str>, right: &Expr, aliases: &HashMap<String, String>) -> bool {
    left == Some("g.res.statusCode") && is_error_status(right, aliases)
}

/// Whether a subtree reads a path, or something below it (`mentionsPath`) : every identifier, also a property
/// name, counts through the aliases.
struct Mentions<'a> {
    aliases: &'a HashMap<String, String>,
    wanted: &'a str,
    found: bool,
}

impl Mentions<'_> {
    fn check(&mut self, path: Option<String>) -> bool {
        if path.is_some_and(|path| is_at_or_below(&path, self.wanted)) {
            self.found = true;
        }
        self.found
    }
}

impl Visit for Mentions<'_> {
    fn visit_expr(&mut self, expr: &Expr) {
        if !self.found && !self.check(path_of(expr, self.aliases)) {
            expr.visit_children_with(self);
        }
    }

    fn visit_simple_assign_target(&mut self, target: &SimpleAssignTarget) {
        if !self.found && !self.check(simple_target_path(target, self.aliases)) {
            target.visit_children_with(self);
        }
    }

    fn visit_ident(&mut self, ident: &Ident) {
        if !self.found {
            self.check(Some(name_path(&ident.sym, self.aliases)));
        }
    }

    fn visit_ident_name(&mut self, ident: &IdentName) {
        if !self.found {
            self.check(Some(name_path(&ident.sym, self.aliases)));
        }
    }
}

/// Whether an expression reads a path (`mentionsPath`).
fn mentions_path(node: &Expr, wanted: &str, aliases: &HashMap<String, String>) -> bool {
    let mut visitor = Mentions { aliases, wanted, found: false };
    node.visit_with(&mut visitor);
    visitor.found
}

/// Whether a path is the one of a person behind the request, or below it : `g.req.auth.authAMDB._id`.
fn is_person_path(path: &str) -> bool {
    path.strip_prefix("g.req.auth.")
        .is_some_and(|rest| IDENTITIES.contains(&rest.split('.').next().unwrap_or_default()))
}

/// Whether a subtree reads the person behind the request : a path at or below `g.req.auth.<identity>` (through the
/// aliases), or a name which holds what was made of the person ([`Walker::person`]). A property name is no name
/// which is read : `{ me: 1 }` reads nothing.
struct ReadsPerson<'a> {
    aliases: &'a HashMap<String, String>,
    person: &'a HashSet<String>,
    found: bool,
}

impl Visit for ReadsPerson<'_> {
    fn visit_expr(&mut self, expr: &Expr) {
        if self.found {
            return;
        }
        if path_of(expr, self.aliases).is_some_and(|path| is_person_path(&path)) {
            self.found = true;
            return;
        }
        expr.visit_children_with(self);
    }

    fn visit_ident(&mut self, ident: &Ident) {
        if self.person.contains(&*ident.sym) || is_person_path(&name_path(&ident.sym, self.aliases)) {
            self.found = true;
        }
    }

    fn visit_ident_name(&mut self, _: &IdentName) {}
}

/// Whether a node reads the person behind the request ([`ReadsPerson`]).
fn reads_person<'a, N>(node: &N, aliases: &'a HashMap<String, String>, person: &'a HashSet<String>) -> bool
where
    N: VisitWith<ReadsPerson<'a>> + ?Sized,
{
    let mut visitor = ReadsPerson { aliases, person, found: false };
    node.visit_with(&mut visitor);
    visitor.found
}

/// The name a chain of accesses starts with : `scope` of `scope.user_id` and of `scope['user_id'].x`.
fn base_name(expr: &Expr) -> Option<&str> {
    match unwrap(expr) {
        Expr::Ident(ident) => Some(&ident.sym),
        Expr::Member(member) => base_name(&member.obj),
        Expr::OptChain(chain) => match &*chain.base {
            OptChainBase::Member(member) => base_name(&member.obj),
            OptChainBase::Call(_) => None,
        },
        _ => None,
    }
}

/// The names a pattern binds : `me` of `const me = …`, `a` and `b` of `const { a, x: b } = …`.
fn pattern_names(pat: &Pat, names: &mut Vec<String>) {
    match pat {
        Pat::Ident(ident) => names.push(ident.id.sym.to_string()),
        Pat::Array(array) => array.elems.iter().flatten().for_each(|elem| pattern_names(elem, names)),
        Pat::Rest(rest) => pattern_names(&rest.arg, names),
        Pat::Object(object) => {
            for prop in &object.props {
                match prop {
                    ObjectPatProp::KeyValue(pair) => pattern_names(&pair.value, names),
                    ObjectPatProp::Assign(assign) => names.push(assign.key.id.sym.to_string()),
                    ObjectPatProp::Rest(rest) => pattern_names(&rest.arg, names),
                }
            }
        }
        Pat::Assign(assign) => pattern_names(&assign.left, names),
        _ => {}
    }
}

/// One round of the names which hold the person behind the request, or what is made of it (`me`, `scope`, `merge`) :
/// a name given a value which reads the person, the object one of whose properties is given one, the list a call
/// puts one into, a function whose body reads the person. The names of the request itself (aliases of `g....`) are
/// none of them.
struct PersonNames<'a> {
    aliases: &'a HashMap<String, String>,
    /// The names the code declares : only those hold what the code made, `Object` or `console` never do.
    declared: &'a HashSet<String>,
    person: &'a mut HashSet<String>,
    changed: bool,
}

/// The names a piece of code declares : its variables, its functions and their parameters.
struct Declared(HashSet<String>);

/// The names given an object or an array written in the code (`const PUBLIC = { public: true }`).
struct LiteralNames(HashSet<String>);

impl Visit for LiteralNames {
    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let (Pat::Ident(name), Some(init)) = (&declarator.name, &declarator.init)
            && matches!(unwrap(init), Expr::Object(_) | Expr::Array(_))
        {
            self.0.insert(name.id.sym.to_string());
        }
        declarator.visit_children_with(self);
    }
}

/// The names given a list of API ids, with the ids (`const QUERY_FIND_APIS = new Set<string>(['SCHEMA_GET_ALL', …])`,
/// `const READS = [T.EAPIId.SCHEMA_GET_ALL]`).
struct ApiLists(HashMap<String, Vec<String>>);

impl Visit for ApiLists {
    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let (Pat::Ident(name), Some(init)) = (&declarator.name, &declarator.init)
            && matches!(unwrap(init), Expr::Array(_) | Expr::New(_))
        {
            let ids = api_ids_in(init);
            if !ids.is_empty() {
                self.0.insert(name.id.sym.to_string(), ids);
            }
        }
        declarator.visit_children_with(self);
    }
}

/// The API ids an expression names : its texts which are ids, and the constants of an enum of the APIs.
fn api_ids_in(expr: &Expr) -> Vec<String> {
    struct Ids(Vec<String>);
    impl Visit for Ids {
        fn visit_str(&mut self, text: &Str) {
            let text = text_of(text);
            if is_api_id(&text) {
                push_once(&mut self.0, &text);
            }
        }
        fn visit_tpl(&mut self, template: &Tpl) {
            if let Some(text) = template_text(template).filter(|text| is_api_id(text)) {
                push_once(&mut self.0, &text);
            }
        }
        fn visit_member_expr(&mut self, member: &MemberExpr) {
            if let Some(id) = enum_api_id(member) {
                push_once(&mut self.0, &id);
            }
            member.visit_children_with(self);
        }
    }
    let mut ids = Ids(Vec::new());
    expr.visit_with(&mut ids);
    ids.0
}

/// `T.EAPIId.SCHEMA_GET_ALL`, `EAPIIdEnum.GEN_GET_ALL` : a constant of an enum of the APIs.
fn enum_api_id(member: &MemberExpr) -> Option<String> {
    let MemberProp::Ident(name) = &member.prop else { return None };
    let owner = path_of(&member.obj, &HashMap::new()).unwrap_or_default();
    (is_api_id(&name.sym) && (owner.ends_with("EAPIId") || owner.ends_with("EAPIIdEnum"))).then(|| name.sym.to_string())
}

/// Whether a statement leaves the function on every way through it : a `return`, a `throw`, a block which ends
/// with one, an `if` whose branches both do.
fn exits(statement: &Stmt) -> bool {
    match statement {
        Stmt::Return(_) | Stmt::Throw(_) => true,
        Stmt::Block(block) => block.stmts.last().is_some_and(exits),
        Stmt::If(branch) => exits(&branch.cons) && branch.alt.as_deref().is_some_and(exits),
        _ => false,
    }
}

/// Whether the statements of a `case` end it : the next `case` is not run after them.
fn ends_case(statements: &[Stmt]) -> bool {
    statements.last().is_some_and(|last| matches!(last, Stmt::Break(_) | Stmt::Continue(_)) || exits(last))
}

/// A number written in the code : `0`, `-1`.
fn number_of(expr: &Expr) -> Option<f64> {
    match unwrap(expr) {
        Expr::Lit(Lit::Num(number)) => Some(number.value),
        Expr::Unary(unary) if unary.op == UnaryOp::Minus => number_of(&unary.arg).map(|number| -number),
        _ => None,
    }
}

impl Visit for Declared {
    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        let mut names = Vec::new();
        pattern_names(&declarator.name, &mut names);
        self.0.extend(names);
        declarator.visit_children_with(self);
    }

    fn visit_fn_decl(&mut self, declaration: &FnDecl) {
        self.0.insert(declaration.ident.sym.to_string());
        declaration.visit_children_with(self);
    }

    fn visit_param(&mut self, param: &swc_ecma_ast::Param) {
        let mut names = Vec::new();
        pattern_names(&param.pat, &mut names);
        self.0.extend(names);
        param.visit_children_with(self);
    }

    fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
        let mut names = Vec::new();
        for param in &arrow.params {
            pattern_names(param, &mut names);
        }
        self.0.extend(names);
        arrow.visit_children_with(self);
    }
}

impl PersonNames<'_> {
    fn reads<N>(&self, node: &N) -> bool
    where
        N: for<'b> VisitWith<ReadsPerson<'b>> + ?Sized,
    {
        reads_person(node, self.aliases, self.person)
    }

    fn add(&mut self, name: &str) {
        // `g` itself and the names of its paths are the request, not the person : `g.req.query.find = me` writes the
        // filter, it does not make `g` the person.
        let path = name_path(name, self.aliases);
        if path == "g" || path.starts_with("g.") || !self.declared.contains(name) {
            return;
        }
        if self.person.insert(name.to_owned()) {
            self.changed = true;
        }
    }
}

impl Visit for PersonNames<'_> {
    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let Some(init) = &declarator.init
            && self.reads(&**init)
        {
            let mut names = Vec::new();
            pattern_names(&declarator.name, &mut names);
            for name in names {
                self.add(&name);
            }
        }
        declarator.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assign: &AssignExpr) {
        if self.reads(&*assign.right) {
            let base = match &assign.left {
                AssignTarget::Simple(SimpleAssignTarget::Ident(ident)) => Some(ident.id.sym.to_string()),
                AssignTarget::Simple(SimpleAssignTarget::Member(member)) => base_name(&member.obj).map(str::to_owned),
                _ => None,
            };
            if let Some(base) = base {
                self.add(&base);
            }
        }
        assign.visit_children_with(self);
    }

    fn visit_call_expr(&mut self, call: &CallExpr) {
        if let Callee::Expr(callee) = &call.callee
            && let Expr::Member(member) = unwrap(callee)
        {
            // `filters.push({ user_id: me })` : the list holds what was made of the person.
            if call.args.iter().any(|arg| self.reads(&*arg.expr))
                && let Some(base) = base_name(&member.obj).map(str::to_owned)
            {
                self.add(&base);
            }
            // `Object.assign(scope, { user_id: me })` : what the first argument is merged with.
            let merges = path_of(callee, self.aliases).is_some_and(|callee| {
                callee.split_once('.').is_some_and(|(owner, method)| {
                    ["Object", "_", "lodash"].contains(&owner) && MERGE_METHODS.contains(&method)
                })
            });
            if merges
                && call.args.iter().skip(1).any(|arg| self.reads(&*arg.expr))
                && let Some(base) = call.args.first().and_then(|first| base_name(&first.expr)).map(str::to_owned)
            {
                self.add(&base);
            }
        }
        call.visit_children_with(self);
    }

    fn visit_fn_decl(&mut self, declaration: &FnDecl) {
        if let Some(body) = &declaration.function.body
            && self.reads(body)
        {
            self.add(&declaration.ident.sym);
        }
        declaration.visit_children_with(self);
    }
}

/// Whether a subtree names an identifier which holds the body (`mentionsBodyDerived`).
struct NamesBody<'a> {
    names: &'a HashSet<String>,
    found: bool,
}

impl Visit for NamesBody<'_> {
    fn visit_ident(&mut self, ident: &Ident) {
        if self.names.contains(&*ident.sym) {
            self.found = true;
        }
    }

    fn visit_ident_name(&mut self, ident: &IdentName) {
        if self.names.contains(&*ident.sym) {
            self.found = true;
        }
    }
}

fn mentions_body_derived(node: &Expr, names: &HashSet<String>) -> bool {
    let mut visitor = NamesBody { names, found: false };
    node.visit_with(&mut visitor);
    visitor.found
}

/// The name of a parameter, `None` for a pattern. A default value or `...` keeps the name, as in TypeScript.
fn param_name(pat: &Pat) -> Option<String> {
    match pat {
        Pat::Ident(ident) => Some(ident.id.sym.to_string()),
        Pat::Assign(assign) => match &*assign.left {
            Pat::Ident(ident) => Some(ident.id.sym.to_string()),
            _ => None,
        },
        Pat::Rest(rest) => match &*rest.arg {
            Pat::Ident(ident) => Some(ident.id.sym.to_string()),
            _ => None,
        },
        _ => None,
    }
}

/// The functions of the code by their names, with the names of their parameters.
struct Functions(HashMap<String, Vec<Option<String>>>);

impl Visit for Functions {
    fn visit_fn_decl(&mut self, declaration: &FnDecl) {
        let params = declaration.function.params.iter().map(|param| param_name(&param.pat)).collect();
        self.0.insert(declaration.ident.sym.to_string(), params);
        declaration.visit_children_with(self);
    }

    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let (Pat::Ident(name), Some(init)) = (&declarator.name, &declarator.init) {
            let params = match &**init {
                Expr::Arrow(arrow) => Some(arrow.params.iter().map(param_name).collect()),
                Expr::Fn(function) => {
                    Some(function.function.params.iter().map(|param| param_name(&param.pat)).collect())
                }
                _ => None,
            };
            if let Some(params) = params {
                self.0.insert(name.id.sym.to_string(), params);
            }
        }
        declarator.visit_children_with(self);
    }
}

/// The object a method is called on : `rows` of `rows.forEach(...)` and of `rows?.forEach(...)`.
fn method_object(callee: &Expr) -> Option<&Expr> {
    let member = match callee {
        Expr::Member(member) => member,
        Expr::OptChain(chain) => match &*chain.base {
            OptChainBase::Member(member) => member,
            OptChainBase::Call(_) => return None,
        },
        _ => return None,
    };
    matches!(member.prop, MemberProp::Ident(_) | MemberProp::PrivateName(_)).then_some(&*member.obj)
}

/// One round of the aliases (`collectAliases`).
struct Aliases<'a> {
    walker: &'a mut Walker,
    functions: &'a HashMap<String, Vec<Option<String>>>,
}

impl Aliases<'_> {
    fn reads_body(&self, node: &Expr) -> bool {
        mentions_path(node, "g.req.body", &self.walker.aliases)
            || mentions_body_derived(node, &self.walker.body_derived)
    }

    fn on_call(&mut self, callee: &Expr, args: &[ExprOrSpread]) {
        // stamp(row) / stamp(g.req.body) : the parameter of `stamp` is a row of the body.
        if let Expr::Ident(name) = callee
            && let Some(params) = self.functions.get(&*name.sym)
        {
            for (index, arg) in args.iter().enumerate() {
                if let Some(Some(param)) = params.get(index)
                    && self.reads_body(&arg.expr)
                {
                    self.walker.body_derived.insert(param.clone());
                }
            }
        }
        // rows.forEach((row) => ...) and rows.map((row) => ...)
        if let Some(object) = method_object(callee)
            && self.reads_body(object)
        {
            for arg in args {
                let first = match &*arg.expr {
                    Expr::Arrow(arrow) => arrow.params.first().and_then(param_name),
                    Expr::Fn(function) => function.function.params.first().and_then(|param| param_name(&param.pat)),
                    _ => None,
                };
                if let Some(first) = first {
                    self.walker.body_derived.insert(first);
                }
            }
        }
    }
}

impl Visit for Aliases<'_> {
    fn visit_call_expr(&mut self, call: &CallExpr) {
        if let Callee::Expr(callee) = &call.callee {
            self.on_call(callee, &call.args);
        }
        call.visit_children_with(self);
    }

    fn visit_opt_call(&mut self, call: &OptCall) {
        self.on_call(&call.callee, &call.args);
        call.visit_children_with(self);
    }

    fn visit_var_declarator(&mut self, declarator: &VarDeclarator) {
        if let Some(init) = &declarator.init {
            match &declarator.name {
                Pat::Ident(name) => {
                    if let Some(path) = path_of(init, &self.walker.aliases).filter(|path| path.starts_with("g.")) {
                        self.walker.aliases.insert(name.id.sym.to_string(), path);
                    }
                    if self.reads_body(init) {
                        self.walker.body_derived.insert(name.id.sym.to_string());
                    }
                }
                Pat::Object(pattern) => {
                    if let Some(base) = path_of(init, &self.walker.aliases).filter(|path| path.starts_with("g.")) {
                        for prop in &pattern.props {
                            // The property name when it is an identifier, else the local name ({ 'a': b } → b).
                            let (property, local) = match prop {
                                ObjectPatProp::KeyValue(pair) => {
                                    let local =
                                        param_name(&pair.value).filter(|_| !matches!(&*pair.value, Pat::Rest(_)));
                                    let property = match &pair.key {
                                        PropName::Ident(key) => Some(key.sym.to_string()),
                                        _ => local.clone(),
                                    };
                                    (property, local)
                                }
                                ObjectPatProp::Assign(assign) => {
                                    (Some(assign.key.id.sym.to_string()), Some(assign.key.id.sym.to_string()))
                                }
                                ObjectPatProp::Rest(rest) => {
                                    let name = match &*rest.arg {
                                        Pat::Ident(ident) => Some(ident.id.sym.to_string()),
                                        _ => None,
                                    };
                                    (name.clone(), name)
                                }
                            };
                            if let (Some(property), Some(local)) = (property, local) {
                                self.walker.aliases.insert(local, format!("{base}.{property}"));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        declarator.visit_children_with(self);
    }

    fn visit_for_of_stmt(&mut self, statement: &ForOfStmt) {
        if let ForHead::VarDecl(declaration) = &statement.left
            && let Some(first) = declaration.decls.first()
            && let Pat::Ident(name) = &first.name
            && self.reads_body(&statement.right)
        {
            self.walker.body_derived.insert(name.id.sym.to_string());
        }
        statement.visit_children_with(self);
    }
}

/// Whether the statements of a default clause refuse : a throw, or an error status.
struct Refuses<'a> {
    aliases: &'a HashMap<String, String>,
    found: bool,
}

impl Visit for Refuses<'_> {
    fn visit_throw_stmt(&mut self, statement: &ThrowStmt) {
        self.found = true;
        statement.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assign: &AssignExpr) {
        if sets_error_status(target_path(&assign.left, self.aliases).as_deref(), &assign.right, self.aliases) {
            self.found = true;
        }
        assign.visit_children_with(self);
    }

    fn visit_bin_expr(&mut self, binary: &BinExpr) {
        if sets_error_status(path_of(&binary.left, self.aliases).as_deref(), &binary.right, self.aliases) {
            self.found = true;
        }
        binary.visit_children_with(self);
    }
}

fn prop_name(name: &PropName) -> Option<String> {
    match name {
        PropName::Ident(ident) => Some(ident.sym.to_string()),
        PropName::Str(text) => Some(text_of(text)),
        _ => None,
    }
}

/// `{ find: ... }` (`objectLiteralHasKey`).
fn object_has_key(expr: &Expr, key: &str) -> bool {
    let Expr::Object(object) = unwrap(expr) else { return false };
    object.props.iter().any(|prop| {
        let PropOrSpread::Prop(prop) = prop else { return false };
        let name = match &**prop {
            Prop::KeyValue(pair) => prop_name(&pair.key),
            Prop::Shorthand(ident) => Some(ident.sym.to_string()),
            Prop::Method(method) => prop_name(&method.key),
            Prop::Getter(getter) => prop_name(&getter.key),
            Prop::Setter(setter) => prop_name(&setter.key),
            Prop::Assign(assign) => Some(assign.key.sym.to_string()),
        };
        name.as_deref() == Some(key)
    })
}

/// The walk itself (`walk`).
struct Walk<'a> {
    walker: &'a mut Walker,
    result: &'a mut Analysis,
}

impl Walk<'_> {
    fn on_path(&mut self, path: &str) {
        if let Some(rest) = path.strip_prefix("g.req.auth.") {
            let identity = rest.split('.').next().unwrap_or_default();
            if IDENTITIES.contains(&identity) {
                push_once(&mut self.result.identities, identity);
            }
        }
        if path == "g.req.params.collection" {
            self.result.uses_params_collection = true;
        }
        if path.starts_with("g.req.reqInfo.apiInfo.id") || path == "g.req.reqInfo.apiInfo" {
            self.result.uses_api_id = true;
        }
    }

    fn on_name(&mut self, name: &str) {
        if name == "isApiRequestFromUser" {
            self.result.guards_internal_calls = true;
        }
        let path = name_path(name, &self.walker.aliases);
        self.on_path(&path);
    }

    fn on_literal(&mut self, text: &str) {
        push_once(&mut self.walker.literals, text);
        if is_api_id(text) {
            push_once(&mut self.walker.api_ids, text);
        }
        if UNSCOPABLE_IDS.contains(&text) {
            self.walker.mentions_unscopable = true;
        }
    }

    fn is_body_derived(&self, expr: &Expr) -> bool {
        let inner = unwrap(expr);
        if let Expr::Ident(ident) = inner {
            return self.walker.body_derived.contains(&*ident.sym);
        }
        path_of(inner, &self.walker.aliases).is_some_and(|path| is_at_or_below(&path, "g.req.body"))
    }

    /// Whether a value reads the person behind the request ([`reads_person`]).
    fn person(&self, value: &Expr) -> bool {
        reads_person(value, &self.walker.aliases, &self.walker.person)
    }

    /// A write of a filter : it scopes rows only when the person reaches the value written ; a filter of its own
    /// (`{ status: 'open' }`) next to a read of the person elsewhere scopes nothing. Every write says how the hook
    /// merges, whatever it writes.
    fn found_find(&mut self, query: bool, person: bool) {
        if person {
            let pick = self.picked();
            if query {
                self.result.scopes_query_find = true;
                self.walker.writes.query.push(pick);
            } else {
                self.result.scopes_body_find = true;
                self.walker.writes.body.push(pick);
            }
        }
        self.walker.find_assignments += 1;
    }

    /// A write of the owner on the rows of the body : it stamps when the person reaches the value.
    fn stamp(&mut self, person: bool) {
        if person {
            self.result.stamps_body = true;
            let pick = self.picked();
            self.walker.writes.stamps.push(pick);
        }
    }

    /// A write of the whole body, the filter of count : it scopes when the person reaches the value.
    fn count(&mut self, person: bool) {
        if person {
            self.result.scopes_count_body = true;
            let pick = self.picked();
            self.walker.writes.body.push(pick);
        }
    }

    /// What the code being walked runs for, by the id of the API.
    fn picked(&self) -> Pick {
        self.walker.picks.iter().fold(Pick::Every, |all, (pick, _)| all.and(pick))
    }

    /// A `throw` : the request stops there, for exactly the APIs picked when only the id of the API decides that
    /// it is reached (`default: throw …` after the cases of the APIs a hook scopes).
    fn refuses(&mut self) {
        let picked = self.picked();
        if picked != Pick::Every && self.walker.picks.iter().all(|(_, exact)| *exact) {
            self.walker.writes.refused.push(picked);
        }
    }

    /// Whether a value is the id of the API of the request (`g.req.reqInfo.apiInfo.id`, through the aliases).
    fn is_the_api_id(&self, value: &Expr) -> bool {
        path_of(value, &self.walker.aliases).as_deref() == Some("g.req.reqInfo.apiInfo.id")
    }

    /// The API ids a value stands for : a text, a constant of the enum of the APIs, a list written in the code or a
    /// name given one.
    fn ids_of(&self, value: &Expr) -> Vec<String> {
        match unwrap(value) {
            Expr::Ident(name) => self.walker.api_lists.get(&*name.sym).cloned().unwrap_or_default(),
            Expr::Member(member) => enum_api_id(member).into_iter().collect(),
            Expr::Lit(_) | Expr::Tpl(_) | Expr::Array(_) | Expr::New(_) => api_ids_in(value),
            _ => Vec::new(),
        }
    }

    /// What a condition picks by the id of the API : the APIs it holds for, and the ones it does not hold for
    /// (`apiId === 'SCHEMA_GET_ALL'`, `QUERY_FIND_APIS.has(apiId)`, `[…].includes(apiId)`, `READS.indexOf(apiId) >= 0`,
    /// with `!`, `&&` and `||`). A condition which does not read the id of the API picks nothing.
    /// The third value says whether the condition reads nothing but the id of the API.
    fn api_test(&self, test: &Expr) -> (Pick, Pick, bool) {
        let unknown = (Pick::Every, Pick::Every, false);
        let named = |ids: Vec<String>| {
            if ids.is_empty() {
                (Pick::Every, Pick::Every, false)
            } else {
                (Pick::Only(ids.clone()), Pick::Except(ids), true)
            }
        };
        match unwrap(test) {
            Expr::Unary(unary) if unary.op == UnaryOp::Bang => {
                let (holds, fails, exact) = self.api_test(&unary.arg);
                (fails, holds, exact)
            }
            Expr::Bin(binary) => match binary.op {
                BinaryOp::LogicalAnd | BinaryOp::LogicalOr => {
                    let (left_holds, left_fails, left_exact) = self.api_test(&binary.left);
                    let (right_holds, right_fails, right_exact) = self.api_test(&binary.right);
                    let exact = left_exact && right_exact;
                    if binary.op == BinaryOp::LogicalAnd {
                        (left_holds.and(&right_holds), left_fails.or(&right_fails), exact)
                    } else {
                        (left_holds.or(&right_holds), left_fails.and(&right_fails), exact)
                    }
                }
                BinaryOp::EqEq | BinaryOp::EqEqEq | BinaryOp::NotEq | BinaryOp::NotEqEq => {
                    let ids = if self.is_the_api_id(&binary.left) {
                        self.ids_of(&binary.right)
                    } else if self.is_the_api_id(&binary.right) {
                        self.ids_of(&binary.left)
                    } else {
                        return self.index_test(binary).unwrap_or(unknown);
                    };
                    let (holds, fails, exact) = named(ids);
                    if matches!(binary.op, BinaryOp::NotEq | BinaryOp::NotEqEq) {
                        (fails, holds, exact)
                    } else {
                        (holds, fails, exact)
                    }
                }
                BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                    self.index_test(binary).unwrap_or(unknown)
                }
                _ => unknown,
            },
            Expr::Call(call) => {
                named(self.membership(call, "has").or_else(|| self.membership(call, "includes")).unwrap_or_default())
            }
            _ => unknown,
        }
    }

    /// The ids of `LIST.<method>(apiId)` : `QUERY_FIND_APIS.has(apiId)`, `['SCHEMA_GET_ALL'].includes(apiId)`.
    fn membership(&self, call: &CallExpr, method: &str) -> Option<Vec<String>> {
        let Callee::Expr(callee) = &call.callee else { return None };
        let Expr::Member(member) = unwrap(callee) else { return None };
        let MemberProp::Ident(name) = &member.prop else { return None };
        let first = call.args.first().filter(|first| first.spread.is_none())?;
        (&*name.sym == method && self.is_the_api_id(&first.expr)).then(|| self.ids_of(&member.obj))
    }

    /// `LIST.indexOf(apiId) >= 0`, `> -1`, `!== -1` hold for the ids of the list ; `=== -1`, `< 0` for the others.
    fn index_test(&self, binary: &BinExpr) -> Option<(Pick, Pick, bool)> {
        let Expr::Call(call) = unwrap(&binary.left) else { return None };
        let ids = self.membership(call, "indexOf").filter(|ids| !ids.is_empty())?;
        let number = number_of(&binary.right)?;
        let found = match binary.op {
            BinaryOp::GtEq if number == 0.0 => true,
            BinaryOp::Gt | BinaryOp::NotEq | BinaryOp::NotEqEq if number == -1.0 => true,
            BinaryOp::EqEq | BinaryOp::EqEqEq if number == -1.0 => false,
            BinaryOp::Lt if number == 0.0 => false,
            _ => return None,
        };
        let (holds, fails) = (Pick::Only(ids.clone()), Pick::Except(ids));
        Some(if found { (holds, fails, true) } else { (fails, holds, true) })
    }

    fn on_assignment(&mut self, target: &AssignTarget, right: &Expr) {
        let person = self.person(right);
        if let Some(path) = target_path(target, &self.walker.aliases).filter(|path| path.starts_with("g.")) {
            if is_at_or_below(&path, "g.req.query.find") {
                self.found_find(true, person);
            } else if path == "g.req.query" {
                if object_has_key(right, "find") {
                    self.found_find(true, person);
                }
            } else if is_at_or_below(&path, "g.req.body.find") {
                self.found_find(false, person);
            } else if is_at_or_below(&path, "g.req.body.updateData") {
                self.result.stamps_update_data |= person;
            } else if path == "g.req.body" {
                // g.req.body = merge(g.req.body) is the count filter, g.req.body = { find: ... } the query one.
                if object_has_key(right, "find") {
                    self.found_find(false, person);
                } else if mentions_path(right, "g.req.body", &self.walker.aliases) {
                    self.count(person);
                    self.walker.find_assignments += 1;
                }
            } else if path.starts_with("g.req.body.") {
                self.stamp(person);
            } else if path == "g.res.statusCode" && is_error_status(right, &self.walker.aliases) {
                self.result.has_throw_or_forbidden = true;
            }
            return;
        }
        // row[ownerColumn] = me / row.customer_id = me, where row comes out of the body.
        if let AssignTarget::Simple(SimpleAssignTarget::Member(member)) = target
            && self.is_body_derived(&member.obj)
        {
            self.stamp(person);
        }
    }

    /// Object.assign(g.req.query.find, scope) / _.merge(g.req.body.find, scope) / _.set(g.req, 'query.find', scope) :
    /// the person has to reach what is merged in or set.
    fn on_call(&mut self, callee: &Expr, args: &[ExprOrSpread]) {
        let callee = path_of(callee, &self.walker.aliases).unwrap_or_default();
        let Some(first) = args.first() else { return };
        if first.spread.is_some() {
            return;
        }
        let (owner, method) = callee.split_once('.').unwrap_or_default();
        if ["Object", "_", "lodash"].contains(&owner) && MERGE_METHODS.contains(&method) {
            let person = args[1..].iter().any(|arg| self.person(&arg.expr));
            // A local helper called `merge` is not one of them.
            match path_of(&first.expr, &self.walker.aliases).as_deref() {
                Some("g.req.query.find") => self.found_find(true, person),
                Some("g.req.body.find") => self.found_find(false, person),
                Some("g.req.body") => {
                    self.count(person);
                    self.stamp(person);
                    self.walker.find_assignments += 1;
                }
                Some("g.req.body.updateData") => self.result.stamps_update_data |= person,
                Some(path) if path.starts_with("g.req.body.") => self.stamp(person),
                _ => {
                    if self.is_body_derived(&first.expr) {
                        self.stamp(person);
                    }
                }
            }
        } else if ["_", "lodash"].contains(&owner) && method == "set" && args.len() >= 3 && args[1].spread.is_none() {
            let Expr::Lit(Lit::Str(key)) = &*args[1].expr else { return };
            let person = args[2..].iter().any(|arg| self.person(&arg.expr));
            let base = path_of(&first.expr, &self.walker.aliases).unwrap_or_default();
            let full = format!("{base}.{}", text_of(key));
            if is_at_or_below(&full, "g.req.query.find") {
                self.found_find(true, person);
            } else if is_at_or_below(&full, "g.req.body.find") {
                self.found_find(false, person);
            } else if full.starts_with("g.req.body.") {
                self.stamp(person);
            }
        }
    }

    /// A refusal which is a direct statement of the body of a function, after the branches which return for the
    /// APIs the hook knows, is a fail closed default : whatever was not handled above it is refused (`onFunction`).
    fn on_function_body(&mut self, statements: &[Stmt]) {
        let mut saw_return_branch = false;
        for statement in statements {
            match statement {
                Stmt::If(_) => saw_return_branch = true,
                Stmt::Throw(_) if saw_return_branch => self.walker.has_default_deny = true,
                Stmt::Expr(expression) if saw_return_branch => {
                    let aliases = &self.walker.aliases;
                    let refuses = match &*expression.expr {
                        Expr::Assign(assign) => {
                            sets_error_status(target_path(&assign.left, aliases).as_deref(), &assign.right, aliases)
                        }
                        Expr::Bin(binary) => {
                            sets_error_status(path_of(&binary.left, aliases).as_deref(), &binary.right, aliases)
                        }
                        _ => false,
                    };
                    if refuses {
                        self.walker.has_default_deny = true;
                    }
                }
                _ => {}
            }
        }
    }
}

impl Visit for Walk<'_> {
    fn visit_str(&mut self, text: &Str) {
        let text = text_of(text);
        self.on_literal(&text);
        if text == "$and" {
            self.walker.has_and_operator = true;
        }
    }

    fn visit_tpl(&mut self, template: &Tpl) {
        if let Some(text) = template_text(template) {
            self.on_literal(&text);
        }
        template.visit_children_with(self);
    }

    fn visit_ident(&mut self, ident: &Ident) {
        self.on_name(&ident.sym);
    }

    fn visit_ident_name(&mut self, ident: &IdentName) {
        self.on_name(&ident.sym);
    }

    fn visit_expr(&mut self, expr: &Expr) {
        // A chain of accesses is a path of its own, before what it is made of.
        if !matches!(expr, Expr::Ident(_))
            && let Some(path) = path_of(expr, &self.walker.aliases)
        {
            self.on_path(&path);
        }
        expr.visit_children_with(self);
    }

    fn visit_simple_assign_target(&mut self, target: &SimpleAssignTarget) {
        if !matches!(target, SimpleAssignTarget::Ident(_))
            && let Some(path) = simple_target_path(target, &self.walker.aliases)
        {
            self.on_path(&path);
        }
        target.visit_children_with(self);
    }

    fn visit_member_expr(&mut self, member: &MemberExpr) {
        // T.EAPIId.SCHEMA_GET_ALL, EAPIIdEnum.GEN_GET_ALL ...
        if let MemberProp::Ident(name) = &member.prop
            && is_api_id(&name.sym)
        {
            let owner = path_of(&member.obj, &self.walker.aliases).unwrap_or_default();
            if owner.ends_with("EAPIId") || owner.ends_with("EAPIIdEnum") {
                push_once(&mut self.walker.api_ids, &name.sym);
                if UNSCOPABLE_IDS.contains(&&*name.sym) {
                    self.walker.mentions_unscopable = true;
                }
            }
        }
        member.visit_children_with(self);
    }

    fn visit_assign_expr(&mut self, assign: &AssignExpr) {
        if matches!(assign.op, AssignOp::Assign | AssignOp::NullishAssign | AssignOp::OrAssign | AssignOp::AndAssign) {
            self.on_assignment(&assign.left, &assign.right);
        }
        assign.visit_children_with(self);
    }

    fn visit_call_expr(&mut self, call: &CallExpr) {
        if let Callee::Expr(callee) = &call.callee {
            self.on_call(callee, &call.args);
        }
        call.visit_children_with(self);
    }

    fn visit_opt_call(&mut self, call: &OptCall) {
        self.on_call(&call.callee, &call.args);
        call.visit_children_with(self);
    }

    fn visit_throw_stmt(&mut self, statement: &ThrowStmt) {
        self.result.has_throw_or_forbidden = true;
        self.refuses();
        statement.visit_children_with(self);
    }

    fn visit_switch_stmt(&mut self, statement: &SwitchStmt) {
        for case in statement.cases.iter().filter(|case| case.test.is_none()) {
            let mut refuses = Refuses { aliases: &self.walker.aliases, found: false };
            case.cons.visit_with(&mut refuses);
            if refuses.found {
                self.walker.has_default_deny = true;
            }
        }
        if !self.is_the_api_id(&statement.discriminant) {
            statement.visit_children_with(self);
            return;
        }
        // `switch (apiId)` : the statements of a case run for its ids, and for the ids of the cases which fall into
        // it ; the ones of `default` for the ids no case names.
        statement.discriminant.visit_with(self);
        let named: Vec<String> =
            statement.cases.iter().filter_map(|case| case.test.as_deref()).flat_map(|test| self.ids_of(test)).collect();
        let exact =
            statement.cases.iter().filter_map(|case| case.test.as_deref()).all(|test| !self.ids_of(test).is_empty());
        let mut falling = Pick::Only(Vec::new());
        for case in &statement.cases {
            let this = match case.test.as_deref() {
                Some(test) => {
                    test.visit_with(self);
                    let ids = self.ids_of(test);
                    if ids.is_empty() { Pick::Every } else { Pick::Only(ids) }
                }
                None => Pick::Except(named.clone()),
            };
            falling = falling.or(&this);
            if case.cons.is_empty() {
                continue;
            }
            self.walker.picks.push((falling.clone(), exact));
            case.cons.visit_with(self);
            self.walker.picks.pop();
            if ends_case(&case.cons) {
                falling = Pick::Only(Vec::new());
            }
        }
    }

    fn visit_if_stmt(&mut self, statement: &IfStmt) {
        statement.test.visit_with(self);
        let (holds, fails, exact) = self.api_test(&statement.test);
        self.walker.picks.push((holds, exact));
        statement.cons.visit_with(self);
        self.walker.picks.pop();
        if let Some(alt) = &statement.alt {
            self.walker.picks.push((fails, exact));
            alt.visit_with(self);
            self.walker.picks.pop();
        }
    }

    /// The statements after `if (apiId === 'SCHEMA_GET_BY_ID') return;` run for the other APIs only. A return
    /// before them for another reason (`if (!g.req.isApiRequestFromUser) return;`) leaves what they do as it is,
    /// for the requests which reach them : their writes, and their refusals.
    fn visit_stmts(&mut self, statements: &[Stmt]) {
        let before = self.walker.picks.len();
        for statement in statements {
            statement.visit_with(self);
            let Stmt::If(branch) = statement else { continue };
            let (holds, fails, _) = self.api_test(&branch.test);
            let alt_exits = branch.alt.as_deref().is_some_and(exits);
            if exits(&branch.cons) && !alt_exits {
                self.walker.picks.push((fails, true));
            } else if alt_exits && !exits(&branch.cons) {
                self.walker.picks.push((holds, true));
            }
        }
        self.walker.picks.truncate(before);
    }

    fn visit_fn_decl(&mut self, declaration: &FnDecl) {
        if let Some(body) = &declaration.function.body {
            self.on_function_body(&body.stmts);
        }
        declaration.visit_children_with(self);
    }

    fn visit_fn_expr(&mut self, function: &FnExpr) {
        if let Some(body) = &function.function.body {
            self.on_function_body(&body.stmts);
        }
        function.visit_children_with(self);
    }

    fn visit_arrow_expr(&mut self, arrow: &ArrowExpr) {
        if let ArrowFunctionBody::FunctionBody(body) = &*arrow.body {
            self.on_function_body(&body.stmts);
        }
        arrow.visit_children_with(self);
    }

    fn visit_prop_or_spread(&mut self, prop: &PropOrSpread) {
        if let PropOrSpread::Spread(spread) = prop {
            let aliases = &self.walker.aliases;
            if mentions_path(&spread.expr, "g.req.query.find", aliases)
                || mentions_path(&spread.expr, "g.req.body.find", aliases)
                || mentions_path(&spread.expr, "g.req.body", aliases)
            {
                self.walker.spreads_find = true;
            }
        }
        prop.visit_children_with(self);
    }

    fn visit_prop(&mut self, prop: &Prop) {
        let name = match prop {
            Prop::KeyValue(pair) => prop_name(&pair.key),
            Prop::Shorthand(ident) => Some(ident.sym.to_string()),
            _ => None,
        };
        if name.as_deref() == Some("$and") {
            self.walker.has_and_operator = true;
        }
        if let Prop::KeyValue(pair) = prop {
            match name.as_deref() {
                Some(choice @ ("$or" | "$nor")) => {
                    if self.widens(&pair.value, choice == "$nor") {
                        self.walker.widens_filter = true;
                    }
                }
                Some(operator) if NEGATIONS.contains(&operator) && self.person(&pair.value) => {
                    self.walker.negates_person = true;
                }
                _ => {}
            }
        }
        prop.visit_children_with(self);
    }
}

impl Walk<'_> {
    /// Whether the choices of an `$or` (or of a `$nor`) let rows of others through : the person is one choice and a
    /// filter the code did not write is another (`{ $or: [find, { owner: me }] }`), so any caller sends `find={}` ;
    /// every row but the ones of the person under `$nor`. Choices which all read the person (`owner: me` or
    /// `assignee: me`), or the person beside a filter written in the code (`public: true`), keep to what they say.
    fn widens(&self, value: &Expr, nor: bool) -> bool {
        let Expr::Array(choices) = unwrap(value) else { return false };
        let choices: Vec<&Expr> = choices.elems.iter().flatten().map(|choice| &*choice.expr).collect();
        let person = choices.iter().any(|choice| self.person(choice));
        if nor {
            return person;
        }
        let written = |choice: &Expr| match unwrap(choice) {
            Expr::Object(_) | Expr::Array(_) | Expr::Lit(_) | Expr::Tpl(_) => true,
            Expr::Ident(name) => self.walker.literal_names.contains(&*name.sym),
            _ => false,
        };
        person && choices.iter().any(|choice| !self.person(choice) && !written(choice))
    }
}

impl Walker {
    fn collect_aliases(&mut self, program: &Program) {
        let mut functions = Functions(HashMap::new());
        program.visit_with(&mut functions);
        // Two rounds, so an alias of an alias resolves whichever way the declarations are ordered.
        for _ in 0..2 {
            let mut round = Aliases { walker: self, functions: &functions.0 };
            program.visit_with(&mut round);
        }
    }

    /// The names which hold the person behind the request, or what is made of it, round after round until no round
    /// finds one more ([`PersonNames`]).
    fn collect_person(&mut self, program: &Program) {
        let mut declared = Declared(HashSet::new());
        program.visit_with(&mut declared);
        for _ in 0..16 {
            let mut round =
                PersonNames { aliases: &self.aliases, declared: &declared.0, person: &mut self.person, changed: false };
            program.visit_with(&mut round);
            if !round.changed {
                break;
            }
        }
    }

    fn walk(&mut self, program: &Program, result: &mut Analysis) {
        let mut walk = Walk { walker: self, result };
        program.visit_with(&mut walk);
    }

    fn finish(&self, result: &mut Analysis) {
        result.string_literals.clone_from(&self.literals);
        result.api_ids_mentioned.clone_from(&self.api_ids);
        result.denies_unscopable = self.has_default_deny || (result.has_throw_or_forbidden && self.mentions_unscopable);
        result.merge_style = if self.find_assignments == 0 && !result.scopes_count_body {
            "NONE"
        } else if self.widens_filter {
            "OR"
        } else if self.negates_person {
            "NOT"
        } else if self.has_and_operator {
            "AND"
        } else if self.spreads_find {
            "SPREAD"
        } else {
            "REPLACE"
        };
        self.writes.settle(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_which_scopes_by_the_person() {
        let code = r"
            const me = g.req.auth.authAMDB._id;
            if (g.req.isApiRequestFromUser) {
                g.req.query.find = { ...g.req.query.find, user_id: me };
                g.req.body.find = { $and: [g.req.body.find || {}, { user_id: me }] };
            }
            return;
        ";
        let analysis = analyze(code);
        assert_eq!(analysis.parse_error, None, "a return at the top is no error");
        assert_eq!(analysis.identities, vec!["authAMDB".to_owned()]);
        assert!(analysis.scopes_query_find && analysis.scopes_body_find && analysis.guards_internal_calls);
        assert_eq!(analysis.merge_style, "AND");
        assert_eq!(analysis.verdict(), "SCOPES");
        assert_eq!(analysis.covered_families(), vec!["QUERY_FIND", "BODY_FIND"]);
    }

    /// A hook which reads the person to decide something, and writes a filter of its own, limits nobody to their own
    /// rows : the person has to reach the filter.
    #[test]
    fn a_filter_the_person_does_not_reach_scopes_nothing() {
        let code = r"
            if (g.req.auth.authAMDB?.role !== 'admin') {
                g.req.query.find = { $and: [g.req.query.find || {}, { status: 'active' }] };
                g.req.body.find = { $and: [g.req.body.find || {}, { status: 'active' }] };
                g.req.body.status = 'active';
            }
            console.log(g.req.auth.authAMDB.email);
        ";
        let analysis = analyze(code);
        assert_eq!(analysis.identities, vec!["authAMDB".to_owned()]);
        assert!(!analysis.scopes_query_find && !analysis.scopes_body_find && !analysis.stamps_body);
        assert_eq!(analysis.verdict(), "NOT_A_ROW_SCOPE");
        // How it writes the filter is still said.
        assert_eq!(analysis.merge_style, "AND");
        // The same with the person in one of the filters : that one is scoped, the other is not.
        let code = "g.req.query.find = { $and: [g.req.query.find, { owner: g.req.auth.authAMDB._id }] };\n\
                    g.req.body.find = { $and: [g.req.body.find, { status: 'active' }] };";
        let analysis = analyze(code);
        assert!(analysis.scopes_query_find && !analysis.scopes_body_find);
        assert_eq!(analysis.verdict(), "PARTIAL");
    }

    /// The person reaches a filter through the names it is given, the objects and lists made of it, and the functions
    /// which read it.
    #[test]
    fn the_person_is_followed_through_names_objects_lists_and_functions() {
        let code = r"
            const { _id } = g.req.auth.authAMDB;
            const filters = [];
            filters.push({ owner: _id });
            function scoped(find) { return { $and: [find || {}, ...filters] }; }
            g.req.query.find = scoped(g.req.query.find);
            let scope = {};
            scope.owner = g.req.auth.authCustom.id;
            g.req.body.find = { $and: [g.req.body.find, scope] };
            const stamp = (row) => { row.owner = _id; };
            stamp(g.req.body);
        ";
        let analysis = analyze(code);
        assert!(analysis.scopes_query_find && analysis.scopes_body_find && analysis.stamps_body, "{analysis:?}");
        assert_eq!(analysis.verdict(), "SCOPES");
        // A name of the request is no name of the person : `find` stands for the filter itself.
        let code = "const find = g.req.query.find; find.status = 'open'; g.req.query.find = find;";
        assert!(!analyze(code).scopes_query_find);
        // Object.assign and _.set reach the filter with what they are given.
        assert!(analyze("Object.assign(g.req.query.find, { owner: g.req.auth.authAMDB._id });").scopes_query_find);
        assert!(
            !analyze("Object.assign(g.req.query.find, { status: 'open' }); g.req.auth.authAMDB;").scopes_query_find
        );
        assert!(analyze("_.set(g.req, 'body.find.owner', g.req.auth.authAzure.oid);").scopes_body_find);
        // What is merged into a name of the code holds the person ; a name the code does not declare (`console`,
        // `Object`) never does.
        let code = "const me = g.req.auth.authAMDB._id; const scope = {}; Object.assign(scope, { owner: me });\n\
                    g.req.query.find = { $and: [g.req.query.find, scope] };";
        assert!(analyze(code).scopes_query_find);
        let code = "const me = g.req.auth.authAMDB._id; console.log(me); Object.assign({}, { owner: me });\n\
                    g.req.query.find = Object.assign({}, g.req.query.find, { status: 'open' });\n\
                    console.log(g.req.query.find);";
        assert!(!analyze(code).scopes_query_find);
    }

    /// A filter which lets the rows of others through scopes nothing, the person in it or not : the person as one choice
    /// of an `$or` beside the filter of the caller (any caller sends `find={}`), under `$nor`, or under an operator
    /// which keeps the rows of the others. The choices which all name the person, or name it beside a filter written
    /// in the code, keep to what they say.
    #[test]
    fn a_filter_which_lets_others_through_scopes_nothing() {
        let wide = |code: &str| {
            let analysis = analyze(code);
            (analysis.merge_style, analysis.verdict())
        };
        let me = "const me = g.req.auth.authAMDB.customer_id;\n";
        // The person beside the filter of the caller : find={} and every row comes back.
        let code = format!(
            "{me}const merge = (existing) => ({{ $or: [existing, {{ customer_id: me }}] }});\n\
             g.req.query.find = merge(g.req.query.find); g.req.body.find = merge(g.req.body.find);"
        );
        assert_eq!(wide(&code), ("OR", "NOT_A_ROW_SCOPE"));
        let code = format!(
            "{me}g.req.query.find = {{ $or: [g.req.query.find, {{ customer_id: me }}] }};\n\
             g.req.body.find = {{ $and: [g.req.body.find, {{ customer_id: me }}] }};"
        );
        assert_eq!(wide(&code), ("OR", "NOT_A_ROW_SCOPE"), "one wide filter is enough");
        let code = format!("{me}g.req.query.find = {{ $nor: [{{ customer_id: me }}] }};");
        assert_eq!(wide(&code), ("OR", "NOT_A_ROW_SCOPE"));
        // The rows of everybody else.
        for operator in ["$ne", "$nin", "$not", "$gt", "$lte"] {
            let value = if operator == "$nin" { "[me]" } else { "me" };
            let code = format!(
                "{me}g.req.query.find = {{ $and: [g.req.query.find, {{ customer_id: {{ {operator}: {value} }} }}] }};\n\
                 g.req.body.find = {{ $and: [g.req.body.find, {{ customer_id: {{ {operator}: {value} }} }}] }};"
            );
            assert_eq!(wide(&code), ("NOT", "NOT_A_ROW_SCOPE"), "{operator}");
        }
        // What keeps to the person : every choice names it, or the other one is written in the code.
        let code = format!(
            "{me}const PUBLIC = {{ public: true }};\n\
             g.req.query.find = {{ $and: [g.req.query.find, {{ $or: [{{ customer_id: me }}, {{ assigned_to: me }}] }}] }};\n\
             g.req.body.find = {{ $and: [g.req.body.find, {{ $or: [{{ customer_id: me }}, PUBLIC, {{ shared: true }}] }}] }};"
        );
        assert_eq!(wide(&code), ("AND", "SCOPES"));
        // An operator on something else than the person changes nothing.
        let code = format!(
            "{me}g.req.query.find = {{ $and: [g.req.query.find, {{ customer_id: me, status: {{ $ne: 'deleted' }} }}] }};\n\
             g.req.body.find = {{ $and: [g.req.body.find, {{ customer_id: me }}] }};"
        );
        assert_eq!(wide(&code), ("AND", "SCOPES"));
        // A filter built for g.sys.db is no filter of the request.
        let code = format!("{me}const others = {{ $or: [g.req.query, {{ customer_id: me }}] }};");
        assert_eq!(wide(&code).0, "NONE");
    }

    /// The row scoping hook the report writes reads as scoping every family : the person goes through `me`, `scope`,
    /// `merge` and `stamp`.
    #[test]
    fn the_hook_of_the_report_scopes_every_family() {
        let code = r"
            const OWNER_COLUMN = 'customer_id';
            const IDENTITY_FIELD = 'id';
            async function main(g) {
                if (!g.req.isApiRequestFromUser) return;
                const person = g.req.auth?.authAMDB;
                const me = person ? person[IDENTITY_FIELD] : undefined;
                if (me === undefined || me === null || me === '') throw new Error('A person token is required.');
                const scope = { [OWNER_COLUMN]: me };
                const merge = (existing) => (existing && Object.keys(existing).length ? { $and: [existing, scope] } : { ...scope });
                const stamp = (row) => { if (row && typeof row === 'object') row[OWNER_COLUMN] = me; };
                g.req.query.find = merge(g.req.query.find);
                stamp(g.req.body);
                g.req.body.find = merge(g.req.body.find);
            }
        ";
        let analysis = analyze(code);
        assert!(analysis.scopes_query_find && analysis.scopes_body_find && analysis.stamps_body, "{analysis:?}");
    }

    /// A hook which writes the filter for some APIs only, by their id, scopes those : the other APIs of the families
    /// get nothing from it (get-by-id, update-by-id, update-many … still read and change every row).
    #[test]
    fn a_hook_which_picks_its_apis_scopes_those_only() {
        let scope = "{ $and: [g.req.query.find || {}, { customer_id: me }] }";
        let body = "{ $and: [g.req.body.find || {}, { customer_id: me }] }";
        let hook = |inside: &str| {
            format!(
                "async function main(g) {{\n const me = g.req.auth.authAMDB.customer_id;\n const apiId = g.req.reqInfo.apiInfo.id;\n{inside}\n}}"
            )
        };
        let get_all_and_query = hook(&format!(
            "if (apiId === 'SCHEMA_GET_ALL') g.req.query.find = {scope};\n if (apiId === 'SCHEMA_POST_QUERY') {{ g.req.body.find = {body}; }}"
        ));
        let analysis = analyze(&get_all_and_query);
        assert_eq!(analysis.verdict(), "PARTIAL", "{analysis:?}");
        assert!(analysis.reaches("SCHEMA_GET_ALL") && analysis.reaches("SCHEMA_POST_QUERY"));
        assert!(
            !analysis.reaches("SCHEMA_GET_BY_ID")
                && !analysis.reaches("GEN_GET_ALL")
                && !analysis.reaches("SCHEMA_UPDATE_MANY")
        );
        assert!(analysis.reaches("SCHEMA_MASTER_SAVE"), "nothing is stamped : no API of the stamps is picked");

        // A switch on the id, its cases falling into each other, through the enum of the APIs and a list.
        let switch = hook(&format!(
            "switch (g.req.reqInfo.apiInfo.id) {{\n case T.EAPIId.SCHEMA_GET_ALL:\n case 'SCHEMA_GET_BY_ID':\n  g.req.query.find = {scope};\n  break;\n case 'SCHEMA_POST_QUERY': g.req.body.find = {body}; break;\n default: break;\n }}"
        ));
        let analysis = analyze(&switch);
        assert!(
            analysis.reaches("SCHEMA_GET_ALL")
                && analysis.reaches("SCHEMA_GET_BY_ID")
                && analysis.reaches("SCHEMA_POST_QUERY")
        );
        assert!(!analysis.reaches("SCHEMA_DEL_DELETE_BY_ID") && !analysis.reaches("SCHEMA_POST_COUNT"));
        for listed in [
            "if (['SCHEMA_GET_ALL', 'SCHEMA_GET_BY_ID'].includes(apiId))",
            "if (READS.has(apiId))",
            "if (READS.indexOf(apiId) >= 0)",
            "if (READS.indexOf(apiId) !== -1)",
        ] {
            let code = format!(
                "const READS = new Set(['SCHEMA_GET_ALL', 'SCHEMA_GET_BY_ID']);\n{}",
                hook(&format!("{listed} {{ g.req.query.find = {scope}; g.req.body.find = {body}; }}"))
            );
            let analysis = analyze(&code);
            assert!(analysis.reaches("SCHEMA_GET_BY_ID") && !analysis.reaches("SCHEMA_PUT_UPDATE_BY_ID"), "{listed}");
            assert!(
                !analysis.scopes_body_find,
                "{listed} : the filter of body.find is written for no API which has one"
            );
        }

        // The APIs left out by a return before the scoping are the open ones.
        let left_out = hook(&format!(
            "if (apiId === 'SCHEMA_GET_BY_ID' || apiId === 'GEN_GET_BY_ID') return;\n g.req.query.find = {scope};\n g.req.body.find = {body};"
        ));
        let analysis = analyze(&left_out);
        assert_eq!(analysis.verdict(), "PARTIAL");
        assert!(!analysis.reaches("SCHEMA_GET_BY_ID") && !analysis.reaches("GEN_GET_BY_ID"));
        assert!(analysis.reaches("SCHEMA_GET_ALL") && analysis.reaches("SCHEMA_POST_QUERY"));
        // `else` and `!==` keep the other APIs.
        let otherwise = hook(&format!(
            "if (apiId !== 'SCHEMA_GET_ALL') {{ g.req.query.find = {scope}; }} else {{ g.req.query.limit = 5; }}\n g.req.body.find = {body};"
        ));
        let analysis = analyze(&otherwise);
        assert!(!analysis.reaches("SCHEMA_GET_ALL") && analysis.reaches("SCHEMA_GET_BY_ID"));

        // Picking for another reason, or every API, picks nothing.
        for whole in [
            hook(&format!(
                "if (apiId === 'SCHEMA_POST_BULK_INSERT') g.req.body.checked = true;\n g.req.query.find = {scope};\n g.req.body.find = {body};"
            )),
            hook(&format!(
                "if (apiId === 'SCHEMA_POST_AGGREGATE') throw new Error('no');\n g.req.query.find = {scope};\n g.req.body.find = {body};"
            )),
            hook(&format!(
                "if (apiId === 'SCHEMA_GET_ALL' || g.req.headers.all) g.req.query.find = {scope};\n g.req.query.find = {scope};\n g.req.body.find = {body};"
            )),
            hook(&format!(
                "if (apiId === 'SCHEMA_GET_ALL') {{ g.req.query.find = {scope}; }} else {{ g.req.query.find = {scope}; }}\n g.req.body.find = {body};"
            )),
        ] {
            let analysis = analyze(&whole);
            assert!(analysis.picked_apis.is_empty(), "{whole}\n{analysis:?}");
            assert_eq!(analysis.verdict(), "SCOPES", "{whole}");
        }
    }

    /// The row scoping hook the report writes picks the APIs of each family by their lists : every API of them.
    #[test]
    fn the_hook_the_report_writes_picks_whole_families() {
        let code = r"
            const QUERY_FIND_APIS = new Set<string>(['SCHEMA_GET_ALL', 'SCHEMA_GET_ALL_STREAM', 'SCHEMA_GET_BY_ID', 'SCHEMA_PUT_UPDATE_BY_ID', 'SCHEMA_PUT_REPLACE_BY_ID', 'SCHEMA_DEL_DELETE_BY_ID', 'GEN_GET_ALL', 'GEN_GET_ALL_STREAM', 'GEN_GET_BY_ID', 'GEN_PUT_UPDATE_BY_ID', 'GEN_PUT_REPLACE_BY_ID', 'GEN_DEL_DELETE_BY_ID']);
            const BODY_FIND_APIS = new Set<string>(['SCHEMA_POST_QUERY', 'SCHEMA_POST_QUERY_STREAM', 'SCHEMA_POST_QUERY_DELETE', 'SCHEMA_UPDATE_MANY', 'SCHEMA_POST_DISTINCT_QUERY', 'SCHEMA_ARRAY_OPERATIONS', 'SCHEMA_POST_COUNT', 'GEN_POST_QUERY', 'GEN_POST_QUERY_STREAM', 'GEN_POST_QUERY_DELETE', 'GEN_UPDATE_MANY', 'GEN_POST_DISTINCT_QUERY', 'GEN_ARRAY_OPERATIONS', 'GEN_POST_COUNT']);
            const STAMP_OWNER_APIS = new Set<string>(['SCHEMA_POST_BULK_INSERT', 'SCHEMA_MASTER_SAVE', 'GEN_POST_BULK_INSERT', 'GEN_MASTER_SAVE']);
            async function main(g) {
                if (!g.req.isApiRequestFromUser) return;
                const me = g.req.auth?.authAMDB?.customer_id;
                if (me === undefined) throw new Error('A person token is required.');
                const apiId = g.req.reqInfo?.apiInfo?.id;
                if (QUERY_FIND_APIS.has(apiId)) {
                    g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: me }] };
                    return;
                }
                if (BODY_FIND_APIS.has(apiId)) {
                    g.req.body.find = { $and: [g.req.body.find || {}, { customer_id: me }] };
                    return;
                }
                if (STAMP_OWNER_APIS.has(apiId)) {
                    for (const row of [g.req.body]) row.customer_id = me;
                    return;
                }
                throw new Error('not for row scoped users');
            }
        ";
        let analysis = analyze(code);
        assert!(analysis.scopes_query_find && analysis.scopes_body_find && analysis.stamps_body, "{analysis:?}");
        assert!(analysis.picked_apis.is_empty(), "{analysis:?}");
        assert_eq!(analysis.verdict(), "SCOPES");
        // Get-by-id taken out of its list falls to the refusal at the end : refused, nothing is open.
        let fewer = code.replacen("'SCHEMA_GET_BY_ID', ", "", 1);
        let analysis = analyze(&fewer);
        assert_eq!((analysis.verdict(), analysis.picked_apis.len()), ("SCOPES", 0), "{analysis:?}");
        // Without the refusal, get-by-id runs with the filter its caller sends.
        let analysis = analyze(&fewer.replace("throw new Error('not for row scoped users');", ""));
        assert_eq!(analysis.verdict(), "PARTIAL");
        assert!(
            !analysis.reaches("SCHEMA_GET_BY_ID")
                && analysis.reaches("GEN_GET_BY_ID")
                && analysis.reaches("SCHEMA_POST_QUERY")
        );
        // An allow-list with `default: throw` scopes what it lets through and refuses the rest.
        let allow_list = r"
            async function main(g) {
                const me = g.req.auth.authAMDB.customer_id;
                switch (g.req.reqInfo.apiInfo.id) {
                    case 'SCHEMA_GET_ALL': g.req.query.find = { $and: [g.req.query.find || {}, { customer_id: me }] }; break;
                    case 'SCHEMA_POST_QUERY': g.req.body.find = { $and: [g.req.body.find || {}, { customer_id: me }] }; break;
                    default: throw new Error('not allowed');
                }
            }
        ";
        let analysis = analyze(allow_list);
        assert_eq!((analysis.verdict(), analysis.picked_apis.len()), ("SCOPES", 0), "{analysis:?}");
        assert!(analysis.denies_unscopable);
        // A throw under a condition which reads more than the id of the API refuses nobody for sure.
        let maybe = allow_list.replace(
            "default: throw new Error('not allowed');",
            "default: if (g.req.headers.strict) throw new Error('not allowed');",
        );
        assert_eq!(analyze(&maybe).verdict(), "PARTIAL");
    }

    #[test]
    fn rows_of_the_body_and_their_stamps() {
        let code = "const rows = Array.isArray(g.req.body) ? g.req.body : [g.req.body];
            for (const row of rows) { row[owner] = g.req.auth.authCustom.id; }";
        let analysis = analyze(code);
        assert!(analysis.stamps_body);
        assert_eq!(analysis.covered_families(), vec!["STAMP_OWNER"]);
        let code = "const stamp = (row = {}) => { row.user = g.req.auth.authAWS.sub; }; stamp(g.req.body);";
        assert!(analyze(code).stamps_body, "a parameter with a default value keeps its name");
    }

    #[test]
    fn refusals() {
        let code =
            "switch (g.req.reqInfo.apiInfo.id) { case 'SCHEMA_GET_ALL': break; default: g.res.statusCode = 403; }";
        let analysis = analyze(code);
        assert!(analysis.denies_unscopable && analysis.uses_api_id && analysis.has_throw_or_forbidden);
        assert_eq!(analysis.api_ids_mentioned, vec!["SCHEMA_GET_ALL".to_owned()]);
        assert!(analyze("if (x === T.EAPIId.SCHEMA_POST_AGGREGATE) throw new Error('no');").denies_unscopable);
        assert!(analyze("g.res.statusCode = 403;").has_throw_or_forbidden);
        assert_eq!(analyze("g.res.statusCode = 403;").verdict(), "NOT_A_ROW_SCOPE");
    }

    #[test]
    fn nothing_and_broken_code() {
        assert_eq!(analyze("").merge_style, "NONE");
        assert!(analyze("const a = ;").parse_error.is_some());
        assert!(analyze("function a() {").parse_error.is_some());
        assert_eq!(analyze("const x = await f();").parse_error, None);
        assert_eq!(analyze("function a() { return await f(); }").parse_error, None);
    }

    #[test]
    fn code_which_nests_deep_is_read_where_there_is_room() {
        // On a thread with the stack of a worker of the server : what is read deeper is read on a stack of its own.
        let on_a_worker = |code: String| {
            std::thread::Builder::new()
                .stack_size(2 << 20)
                .spawn(move || analyze(&code))
                .expect("a thread")
                .join()
                .expect("no panic")
        };
        // A text put together from thousands of pieces : read.
        let sum = format!(
            "g.req.query.find = {{ ...g.req.query.find, user_id: g.req.auth.authAMDB._id, name: 'a'{} }};",
            " + 'b'".repeat(4000)
        );
        let analysis = on_a_worker(sum);
        assert_eq!(analysis.parse_error, None);
        assert!(analysis.scopes_query_find);
        // Brackets no compiler takes : an error of the code, and the process goes on.
        for bomb in ["(".repeat(200_000), "[".repeat(200_000), format!("const a = {};", "{a:".repeat(100_000))] {
            let analysis = on_a_worker(bomb);
            assert!(
                analysis
                    .parse_error
                    .as_deref()
                    .is_some_and(|error| error.starts_with("The code nests too deep to be compiled")),
                "{:?}",
                analysis.parse_error
            );
        }
    }
}
