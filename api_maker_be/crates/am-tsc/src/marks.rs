//! Marks in compiled code, for the place of an error.
//!
//! QuickJS, which runs the settings of the accounts in the server (`am-jslib`), notes where its code is only at a
//! call, a `new`, a `throw`, the right side of an operator and a statement which is an expression. An error the
//! engine throws itself anywhere else (a name which is not defined, a property of nothing, inside the object
//! settings are made of) is said at the last of those places before it : often the first line of the file.
//!
//! [`Marks`] puts a call of [`MARK`] (a function which does nothing) before every value the code makes and before
//! every statement, each with the place of what follows it : `name: T.EType.string` becomes
//! `name: (__amAt(), T.EType.string)`. An error is then said where it is thrown, to the line. Marked code is run
//! only to ask where an error is : what an account keeps and runs is the code without marks.

use swc_common::{DUMMY_SP, Span, Spanned, SyntaxContext};
use swc_ecma_ast::{
    ArrowExpr, ArrowFunctionBody, AssignExpr, AssignPat, CallExpr, Callee, ClassProp, CondExpr, Expr, ExprOrSpread,
    ExprStmt, Ident, KeyValueProp, Lit, ModuleItem, ParenExpr, Prop, PropName, ReturnStmt, SeqExpr, Stmt,
    VarDeclarator,
};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

/// The function marked code calls : who runs it gives one which does nothing.
pub const MARK: &str = "__amAt";

/// Puts the marks (see the module).
pub(crate) struct Marks;

/// A call of the mark, at the place of what it stands before.
fn call(span: Span) -> Box<Expr> {
    Box::new(Expr::Call(CallExpr {
        span,
        ctxt: SyntaxContext::empty(),
        callee: Callee::Expr(Box::new(Expr::Ident(Ident::new(MARK.into(), span, SyntaxContext::empty())))),
        args: Vec::new(),
        type_args: None,
    }))
}

/// Marks a value : `(__amAt(), value)`. What can not throw when it is made is left as it is (a text, a number, a
/// function, whose name would also be lost), and so is what the compiler itself added, which has no place.
fn mark(value: &mut Expr) {
    let span = value.span();
    if span.is_dummy() || matches!(value, Expr::Lit(_) | Expr::Fn(_) | Expr::Arrow(_) | Expr::Class(_) | Expr::This(_))
    {
        return;
    }
    let made = std::mem::replace(value, Expr::Invalid(swc_ecma_ast::Invalid { span: DUMMY_SP }));
    *value = Expr::Paren(ParenExpr {
        span,
        expr: Box::new(Expr::Seq(SeqExpr { span, exprs: vec![call(span), Box::new(made)] })),
    });
}

/// Whether a statement is a directive (`"use strict"`) : those stay the first statements of their body.
fn is_directive(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Expr(ExprStmt { expr, .. }) if matches!(**expr, Expr::Lit(Lit::Str(_))))
}

/// The statement which is a mark, for the statement at `span`. None for a statement the compiler added.
fn marker(span: Span) -> Option<Stmt> {
    (!span.is_dummy()).then(|| Stmt::Expr(ExprStmt { span, expr: call(span) }))
}

impl VisitMut for Marks {
    noop_visit_mut_type!();

    fn visit_mut_stmts(&mut self, statements: &mut Vec<Stmt>) {
        statements.visit_mut_children_with(self);
        let directives = statements.iter().take_while(|statement| is_directive(statement)).count();
        let mut marked = Vec::with_capacity(statements.len() * 2);
        for (position, statement) in std::mem::take(statements).into_iter().enumerate() {
            if position >= directives {
                marked.extend(marker(statement.span()));
            }
            marked.push(statement);
        }
        *statements = marked;
    }

    fn visit_mut_module_items(&mut self, items: &mut Vec<ModuleItem>) {
        items.visit_mut_children_with(self);
        let directives = items
            .iter()
            .take_while(|item| matches!(item, ModuleItem::Stmt(statement) if is_directive(statement)))
            .count();
        let mut marked = Vec::with_capacity(items.len() * 2);
        for (position, item) in std::mem::take(items).into_iter().enumerate() {
            if position >= directives && matches!(item, ModuleItem::Stmt(_)) {
                marked.extend(marker(item.span()).map(ModuleItem::Stmt));
            }
            marked.push(item);
        }
        *items = marked;
    }

    fn visit_mut_var_declarator(&mut self, declared: &mut VarDeclarator) {
        declared.visit_mut_children_with(self);
        if let Some(value) = &mut declared.init {
            mark(value);
        }
    }

    fn visit_mut_prop(&mut self, property: &mut Prop) {
        // `{ name }` is `{ name: name }` : the value gets its mark.
        if let Prop::Shorthand(name) = property {
            let value = Box::new(Expr::Ident(name.clone()));
            *property = Prop::KeyValue(KeyValueProp { key: PropName::Ident(name.clone().into()), value });
        }
        property.visit_mut_children_with(self);
    }

    fn visit_mut_key_value_prop(&mut self, property: &mut KeyValueProp) {
        property.visit_mut_children_with(self);
        mark(&mut property.value);
    }

    fn visit_mut_expr_or_spread(&mut self, item: &mut ExprOrSpread) {
        item.visit_mut_children_with(self);
        mark(&mut item.expr);
    }

    fn visit_mut_return_stmt(&mut self, returned: &mut ReturnStmt) {
        returned.visit_mut_children_with(self);
        if let Some(value) = &mut returned.arg {
            mark(value);
        }
    }

    fn visit_mut_assign_expr(&mut self, assigned: &mut AssignExpr) {
        assigned.visit_mut_children_with(self);
        mark(&mut assigned.right);
    }

    fn visit_mut_assign_pat(&mut self, defaulted: &mut AssignPat) {
        defaulted.visit_mut_children_with(self);
        mark(&mut defaulted.right);
    }

    fn visit_mut_cond_expr(&mut self, chosen: &mut CondExpr) {
        chosen.visit_mut_children_with(self);
        mark(&mut chosen.cons);
        mark(&mut chosen.alt);
    }

    fn visit_mut_arrow_expr(&mut self, arrow: &mut ArrowExpr) {
        arrow.visit_mut_children_with(self);
        if let ArrowFunctionBody::Expr(value) = &mut *arrow.body {
            mark(value);
        }
    }

    fn visit_mut_class_prop(&mut self, property: &mut ClassProp) {
        property.visit_mut_children_with(self);
        if let Some(value) = &mut property.value {
            mark(value);
        }
    }
}
