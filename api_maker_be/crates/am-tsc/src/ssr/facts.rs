//! What a file of a website says of itself, read from its code without running it : what it exports, the modules it
//! imports, and its settings (`export const config = { ... }`).
//!
//! The server decides with these before any code of the page runs : which methods an endpoint answers, whether a
//! page takes a form, who may open it, how long it is kept. The settings are the parts of the object which are
//! written as values (texts, numbers, flags, lists and objects of those) : a part which is code (`access: (ctx) =>
//! ...`) is named in [`Facts::dynamic`], and decided by the runtime when the page renders.

use serde_json::{Map, Number, Value};
use swc_ecma_ast::{
    CallExpr, Callee, Decl, DefaultDecl, ExportSpecifier, Expr, Lit, ModuleDecl, ModuleExportName, ModuleItem, Pat,
    Program, Prop, PropName, PropOrSpread, UnaryOp,
};
use swc_ecma_visit::{Visit, VisitWith, noop_visit_type};

use am_code::ssr::Facts;

/// Reads the facts of a program.
pub(crate) fn of(program: &Program) -> Facts {
    let mut facts = Facts::default();
    if let Program::Module(module) = program {
        for item in &module.body {
            let ModuleItem::ModuleDecl(declaration) = item else { continue };
            match declaration {
                ModuleDecl::Import(import) if !import.type_only => {
                    facts.imports.push(import.src.value.to_string_lossy().into_owned());
                }
                ModuleDecl::ExportDecl(export) => match &export.decl {
                    Decl::Fn(function) => facts.exports.push(function.ident.sym.to_string()),
                    Decl::Class(class) => facts.exports.push(class.ident.sym.to_string()),
                    Decl::Var(variables) => {
                        for declarator in &variables.decls {
                            let Pat::Ident(name) = &declarator.name else { continue };
                            let name = name.id.sym.to_string();
                            if name == "config"
                                && let Some(init) = &declarator.init
                            {
                                let mut dynamic = Vec::new();
                                facts.config = Some(value_of(init, "", &mut dynamic));
                                facts.dynamic = dynamic;
                            }
                            facts.exports.push(name);
                        }
                    }
                    _ => {}
                },
                ModuleDecl::ExportNamed(named) => {
                    if let Some(source) = &named.src {
                        facts.imports.push(source.value.to_string_lossy().into_owned());
                    }
                    for specifier in &named.specifiers {
                        let name = match specifier {
                            ExportSpecifier::Named(named) => named.exported.as_ref().unwrap_or(&named.orig),
                            ExportSpecifier::Default(default) => {
                                facts.exports.push(default.exported.sym.to_string());
                                continue;
                            }
                            ExportSpecifier::Namespace(namespace) => &namespace.name,
                        };
                        facts.exports.push(export_name(name));
                    }
                }
                ModuleDecl::ExportDefaultDecl(default) => {
                    if !matches!(default.decl, DefaultDecl::TsInterfaceDecl(_)) {
                        facts.exports.push("default".to_owned());
                    }
                }
                ModuleDecl::ExportDefaultExpr(default) => {
                    facts.exports.push("default".to_owned());
                    let mut value = &*default.expr;
                    while let Expr::Paren(inner) = value {
                        value = &inner.expr;
                    }
                    // `defineSite({ ... })` : the object it is handed.
                    if let Expr::Call(call) = value
                        && call.args.len() == 1
                        && call.args[0].spread.is_none()
                    {
                        value = &call.args[0].expr;
                    }
                    if matches!(value, Expr::Object(_)) {
                        let mut dynamic = Vec::new();
                        facts.default = Some(value_of(value, "", &mut dynamic));
                        facts.default_dynamic = dynamic;
                    }
                }
                ModuleDecl::ExportAll(all) => facts.imports.push(all.src.value.to_string_lossy().into_owned()),
                _ => {}
            }
        }
    }
    // `require('x')` and `import('x')` anywhere.
    let mut required = Required(Vec::new());
    program.visit_with(&mut required);
    for module in required.0 {
        if !facts.imports.contains(&module) {
            facts.imports.push(module);
        }
    }
    facts.exports.dedup();
    facts
}

fn export_name(name: &ModuleExportName) -> String {
    match name {
        ModuleExportName::Ident(name) => name.sym.to_string(),
        ModuleExportName::Str(text) => text.value.to_string_lossy().into_owned(),
    }
}

/// The value an expression of the settings is, as JSON : what is code is left out and named in `dynamic`.
fn value_of(expr: &Expr, path: &str, dynamic: &mut Vec<String>) -> Value {
    match expr {
        Expr::Lit(Lit::Str(text)) => Value::String(text.value.to_string_lossy().into_owned()),
        Expr::Lit(Lit::Bool(flag)) => Value::Bool(flag.value),
        Expr::Lit(Lit::Null(_)) => Value::Null,
        Expr::Lit(Lit::Num(number)) => Number::from_f64(number.value).map_or(Value::Null, Value::Number),
        Expr::Unary(unary) if unary.op == UnaryOp::Minus => match &*unary.arg {
            Expr::Lit(Lit::Num(number)) => Number::from_f64(-number.value).map_or(Value::Null, Value::Number),
            _ => code(path, dynamic),
        },
        Expr::Tpl(template) if template.exprs.is_empty() => template
            .quasis
            .first()
            .and_then(|quasi| quasi.cooked.as_ref())
            .map_or_else(|| code(path, dynamic), |cooked| Value::String(cooked.to_string_lossy().into_owned())),
        Expr::Paren(inner) => value_of(&inner.expr, path, dynamic),
        Expr::Array(array) => Value::Array(
            array
                .elems
                .iter()
                .enumerate()
                .map(|(index, item)| match item {
                    Some(item) if item.spread.is_none() => value_of(&item.expr, &format!("{path}[{index}]"), dynamic),
                    _ => code(&format!("{path}[{index}]"), dynamic),
                })
                .collect(),
        ),
        Expr::Object(object) => {
            let mut map = Map::new();
            for property in &object.props {
                let PropOrSpread::Prop(property) = property else {
                    dynamic.push(join(path, "..."));
                    continue;
                };
                match &**property {
                    Prop::KeyValue(pair) => {
                        let Some(key) = key_of(&pair.key) else {
                            dynamic.push(join(path, "[key]"));
                            continue;
                        };
                        let inner = join(path, &key);
                        if is_code(&pair.value) {
                            dynamic.push(inner);
                            continue;
                        }
                        map.insert(key, value_of(&pair.value, &inner, dynamic));
                    }
                    Prop::Shorthand(name) => dynamic.push(join(path, &name.sym)),
                    Prop::Method(method) => {
                        if let Some(key) = key_of(&method.key) {
                            dynamic.push(join(path, &key));
                        }
                    }
                    Prop::Getter(getter) => {
                        if let Some(key) = key_of(&getter.key) {
                            dynamic.push(join(path, &key));
                        }
                    }
                    _ => {}
                }
            }
            Value::Object(map)
        }
        Expr::Ident(name) if &*name.sym == "undefined" => Value::Null,
        _ => code(path, dynamic),
    }
}

/// Whether a value of the settings is code, which only the runtime can read.
fn is_code(expr: &Expr) -> bool {
    match expr {
        Expr::Paren(inner) => is_code(&inner.expr),
        Expr::Lit(_) | Expr::Array(_) | Expr::Object(_) => false,
        Expr::Tpl(template) => !template.exprs.is_empty(),
        Expr::Unary(unary) => !(unary.op == UnaryOp::Minus && matches!(*unary.arg, Expr::Lit(Lit::Num(_)))),
        Expr::Ident(name) => &*name.sym != "undefined",
        _ => true,
    }
}

fn code(path: &str, dynamic: &mut Vec<String>) -> Value {
    dynamic.push(if path.is_empty() { "(config)".to_owned() } else { path.to_owned() });
    Value::Null
}

fn key_of(key: &PropName) -> Option<String> {
    match key {
        PropName::Ident(name) => Some(name.sym.to_string()),
        PropName::Str(text) => Some(text.value.to_string_lossy().into_owned()),
        PropName::Num(number) => Some(number.value.to_string()),
        _ => None,
    }
}

fn join(path: &str, key: &str) -> String {
    if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") }
}

/// The modules `require('x')` and `import('x')` name.
struct Required(Vec<String>);

impl Visit for Required {
    noop_visit_type!();

    fn visit_call_expr(&mut self, call: &CallExpr) {
        call.visit_children_with(self);
        let named = match &call.callee {
            Callee::Expr(callee) => matches!(&**callee, Expr::Ident(name) if &*name.sym == "require"),
            Callee::Import(_) => true,
            Callee::Super(_) => false,
        };
        if !named {
            return;
        }
        if let Some(argument) = call.args.first()
            && argument.spread.is_none()
            && let Expr::Lit(Lit::Str(module)) = &*argument.expr
        {
            let module = module.value.to_string_lossy().into_owned();
            if !self.0.contains(&module) {
                self.0.push(module);
            }
        }
    }
}
