//! JSX compiled to string templates.
//!
//! An element of HTML is text with holes : `<li class="item"><a href={url}>{name}</a></li>` is the texts
//! `<li class="item"><a href="`, `">`, `</a></li>` around two values. That is what it is compiled to, once, when the
//! file is saved : the texts go into an array at the top of the file, and the element is a call which writes the
//! values into the holes (`__amj.t(__amS0, [__amj.u("href", url), __amj.c(name)])`). Elements inside elements are
//! one template. A render makes no tree of elements and walks none : it joins texts.
//!
//! What a value becomes is said by the function of the runtime its hole calls (`am-ssr`, `runtime.js`, `__amj`) :
//!
//! - `c(value)` : a child. A text is escaped, a number written, `null`, `undefined`, `true` and `false` are nothing, a
//!   list is its items, HTML (`raw()`, an element) is itself, a promise is what it gives (async components).
//! - `a(name, value)` : an attribute. `null`, `undefined` and `false` leave it out, `true` writes its name alone,
//!   `class` takes a list or an object of names, `style` an object of properties, a function is left out.
//! - `u(name, value)` : an attribute which is an address : as `a`, with the base path in front of an address of the
//!   website (`/about`), and `javascript:` refused.
//! - `r(value, tag)` : the content of `<script>` and `<style>`, not escaped, which can not end its element.
//! - `k(component, props)` : a component : a function called with its props, or a tag held in a variable.
//! - `e(tag, props, children)` : an element whose attributes are spread (`<div {...props}>`).
//! - `h(text)` : an element without holes, made once.
//! - `t(texts, values)` : the texts with the values in their holes ; a promise when a value is one.
//! - `f(method, action)` : the CSRF field of a form whose method or action is a value.
//!
//! What the server writes when the answer leaves is written as a marker ([`am_code::ssr::html::BASE`],
//! [`am_code::ssr::html::CSRF`], [`am_code::ssr::html::NONCE`]) : the base path in front of an address of the website, a hidden
//! field with the CSRF token as the first child of every `<form method="post">` of the website, the nonce of the CSP
//! on every `<script>`.

use swc_common::errors::HANDLER;
use swc_common::{DUMMY_SP, Span, SyntaxContext};
use swc_ecma_ast::{
    ArrayLit, BindingIdent, CallExpr, Callee, Decl, Expr, ExprOrSpread, Ident, IdentName, JSXAttrName, JSXAttrOrSpread,
    JSXAttrValue, JSXElement, JSXElementChild, JSXElementName, JSXExpr, JSXFragment, JSXMemberExpr, JSXObject,
    KeyValueProp, Lit, MemberExpr, MemberProp, ModuleItem, ObjectLit, Program, Prop, PropName, PropOrSpread,
    SpreadElement, Stmt, Str, VarDecl, VarDeclKind, VarDeclarator,
};
use swc_ecma_visit::{VisitMut, VisitMutWith, noop_visit_mut_type};

use am_code::ssr::RUNTIME;
use am_code::ssr::html::{self, BASE, CSRF, NONCE};
/// What the arrays of texts of the templates are named at the top of a file : `__amS0`, `__amS1`...
const STATICS: &str = "__amS";

/// The pass (see the module) : every JSX element and fragment of a file, compiled.
#[derive(Default)]
pub(crate) struct Templates {
    /// The arrays of texts and the elements without holes, in their order : declared at the top of the file.
    statics: Vec<Expr>,
}

impl Templates {
    /// Compiles the JSX of a program, and declares what its templates are made of at its top.
    pub(crate) fn run(program: &mut Program) {
        let mut pass = Self::default();
        program.visit_mut_with(&mut pass);
        if pass.statics.is_empty() {
            return;
        }
        let declarators = pass
            .statics
            .into_iter()
            .enumerate()
            .map(|(index, value)| VarDeclarator {
                span: DUMMY_SP,
                name: BindingIdent::from(ident(&format!("{STATICS}{index}"), DUMMY_SP)).into(),
                init: Some(Box::new(value)),
                definite: false,
            })
            .collect();
        let declaration = Stmt::Decl(Decl::Var(Box::new(VarDecl {
            span: DUMMY_SP,
            ctxt: SyntaxContext::empty(),
            kind: VarDeclKind::Const,
            declare: false,
            decls: declarators,
        })));
        match program {
            Program::Module(module) => {
                let at = directives(module.body.iter().map(|item| match item {
                    ModuleItem::Stmt(statement) => Some(statement),
                    ModuleItem::ModuleDecl(_) => None,
                }));
                module.body.insert(at, ModuleItem::Stmt(declaration));
            }
            Program::Script(script) => {
                let at = directives(script.body.iter().map(Some));
                script.body.insert(at, declaration);
            }
        }
    }

    /// The expression a JSX element or fragment is compiled to.
    fn root(&mut self, node: Node) -> Expr {
        let span = node.span();
        let mut template = Template::default();
        match node {
            Node::Element(element) => self.element(*element, &mut template),
            Node::Fragment(fragment) => self.children(fragment.children, &mut template, &Content::Html),
        }
        self.finish(template, span)
    }

    /// The expression of a template : the element made once when it has no holes, else the call which fills them.
    fn finish(&mut self, template: Template, span: Span) -> Expr {
        let Template { mut texts, values } = template;
        if values.is_empty() {
            let text = texts.pop().unwrap_or_default();
            let index = self.statics.len();
            self.statics.push(call("h", vec![string(&text)], DUMMY_SP));
            return Expr::Ident(ident(&format!("{STATICS}{index}"), span));
        }
        let index = self.statics.len();
        let array = ArrayLit {
            span: DUMMY_SP,
            elems: texts.iter().map(|text| Some(ExprOrSpread { spread: None, expr: Box::new(string(text)) })).collect(),
        };
        self.statics.push(Expr::Array(array));
        let holes = ArrayLit {
            span: DUMMY_SP,
            elems: values.into_iter().map(|value| Some(ExprOrSpread { spread: None, expr: Box::new(value) })).collect(),
        };
        call("t", vec![Expr::Ident(ident(&format!("{STATICS}{index}"), DUMMY_SP)), Expr::Array(holes)], span)
    }

    /// An element, into the template it is part of.
    fn element(&mut self, element: JSXElement, template: &mut Template) {
        let span = element.span;
        let Some(tag) = intrinsic(&element.opening.name) else {
            let component = self.component(element);
            template.value(call("c", vec![component], span));
            return;
        };
        if element.opening.attrs.iter().any(|attribute| matches!(attribute, JSXAttrOrSpread::SpreadElement(_))) {
            let spread = self.spread_element(&tag, element);
            template.value(call("c", vec![spread], span));
            return;
        }
        let JSXElement { opening, children, .. } = element;
        let mut inner_html: Option<Box<Expr>> = None;
        let mut content: Option<Box<Expr>> = None;
        let mut form = Form::default();
        let mut has_nonce = false;
        template.text("<");
        template.text(&tag);
        for attribute in opening.attrs {
            let JSXAttrOrSpread::JSXAttr(attribute) = attribute else { continue };
            let written = attribute_name_of(&attribute.name);
            if matches!(written.as_str(), "key" | "ref" | "__self" | "__source") {
                continue;
            }
            if written == "dangerouslySetInnerHTML" {
                inner_html = attribute.value.and_then(|value| self.attribute_value(value)).map(Value::into_expr);
                continue;
            }
            // The text of a `<textarea>` is its content in HTML, its value in React.
            if tag == "textarea" && matches!(written.as_str(), "value" | "defaultValue") {
                content = attribute.value.and_then(|value| self.attribute_value(value)).map(Value::into_expr);
                continue;
            }
            let name = html::attribute_name(&written).to_owned();
            if name == "nonce" {
                has_nonce = true;
            }
            match attribute.value {
                None => {
                    template.text(" ");
                    template.text(&name);
                    form.said(&name, Some(""));
                }
                Some(value) => match self.attribute_value(value) {
                    None => {}
                    Some(value) => Self::attribute(&name, value, attribute.span, template, &mut form),
                },
            }
        }
        if tag == "script" && !has_nonce {
            template.text(" nonce=\"");
            template.text(NONCE);
            template.text("\"");
        }
        template.text(">");
        if tag == "form" {
            form.field(template);
        }
        if html::is_void(&tag) {
            if !children.iter().all(is_blank) || inner_html.is_some() {
                error(span, &format!("<{tag}> is a void element : it can not have children."));
            }
            return;
        }
        if let Some(inner) = inner_html {
            if !children.iter().all(is_blank) {
                error(span, "An element with dangerouslySetInnerHTML can not have children too.");
            }
            template.value(call("c", vec![call("i", vec![*inner], span)], span));
        } else if let Some(content) = content {
            template.value(call("c", vec![*content], span));
        } else {
            let kind = if html::is_raw_text(&tag) { Content::Raw(tag.clone()) } else { Content::Html };
            self.children(children, template, &kind);
        }
        template.text("</");
        template.text(&tag);
        template.text(">");
    }

    /// An attribute of an element of HTML, into its template.
    fn attribute(name: &str, value: Value, span: Span, template: &mut Template, form: &mut Form) {
        let address = html::is_address(name);
        match value {
            Value::Text(text) => {
                form.said(name, Some(&text));
                if address && html::runs_script(&text) {
                    error(
                        span,
                        &format!("A `javascript:` address is refused in `{name}` : listen to the event in a script."),
                    );
                    return;
                }
                template.text(" ");
                template.text(name);
                template.text("=\"");
                if address && html::is_of_the_website(&text) {
                    template.text(BASE);
                }
                template.text(&html::escape(&text));
                template.text("\"");
            }
            Value::Flag(true) => {
                form.said(name, Some(""));
                template.text(" ");
                template.text(name);
            }
            Value::Flag(false) | Value::Nothing => {}
            Value::Number(number) => {
                form.said(name, Some(&number));
                template.text(" ");
                template.text(name);
                template.text("=\"");
                template.text(&html::escape(&number));
                template.text("\"");
            }
            Value::Expr(expr) => {
                form.dynamic(name, &expr);
                let helper = if address { "u" } else { "a" };
                template.value(call(helper, vec![string(name), *expr], span));
            }
        }
    }

    /// What the value of an attribute is, known when it is a text, a flag, a number or nothing.
    fn attribute_value(&mut self, value: JSXAttrValue) -> Option<Value> {
        match value {
            JSXAttrValue::Str(text) => Some(Value::Text(text.value.to_string_lossy().into_owned())),
            JSXAttrValue::JSXExprContainer(container) => match container.expr {
                JSXExpr::JSXEmptyExpr(_) => None,
                JSXExpr::Expr(mut expr) => {
                    expr.visit_mut_with(self);
                    Some(known(*expr))
                }
            },
            JSXAttrValue::JSXElement(element) => Some(Value::Expr(Box::new(self.root(Node::Element(element))))),
            JSXAttrValue::JSXFragment(fragment) => Some(Value::Expr(Box::new(self.root(Node::Fragment(fragment))))),
        }
    }

    /// The children of an element, into its template.
    fn children(&mut self, children: Vec<JSXElementChild>, template: &mut Template, content: &Content) {
        for child in children {
            match child {
                JSXElementChild::JSXText(text) => {
                    let text = html::jsx_text(&text.value.to_string_lossy());
                    if text.is_empty() {
                        continue;
                    }
                    match content {
                        Content::Html => template.text(&html::escape(&text)),
                        Content::Raw(tag) => raw_text(tag, &text, DUMMY_SP, template),
                    }
                }
                JSXElementChild::JSXExprContainer(container) => match container.expr {
                    JSXExpr::JSXEmptyExpr(_) => {}
                    JSXExpr::Expr(mut expr) => {
                        let span = container.span;
                        if let Some(text) = text_of(&expr) {
                            // `{' '}`, `{"text"}`, `` {`text`} `` : known now.
                            match content {
                                Content::Html => template.text(&html::escape(&text)),
                                Content::Raw(tag) => raw_text(tag, &text, span, template),
                            }
                            continue;
                        }
                        match *expr {
                            Expr::JSXElement(element) if matches!(content, Content::Html) => {
                                self.element(*element, template);
                            }
                            Expr::JSXFragment(fragment) if matches!(content, Content::Html) => {
                                self.children(fragment.children, template, &Content::Html);
                            }
                            _ => {
                                expr.visit_mut_with(self);
                                let value = match content {
                                    Content::Html => call("c", vec![*expr], span),
                                    Content::Raw(tag) => call("r", vec![*expr, string(tag)], span),
                                };
                                template.value(value);
                            }
                        }
                    }
                },
                JSXElementChild::JSXSpreadChild(spread) => {
                    let mut expr = spread.expr;
                    expr.visit_mut_with(self);
                    template.value(call("c", vec![*expr], spread.span));
                }
                JSXElementChild::JSXElement(element) => match content {
                    Content::Html => self.element(*element, template),
                    Content::Raw(tag) => error(element.span, &format!("<{tag}> holds text, not elements.")),
                },
                JSXElementChild::JSXFragment(fragment) => match content {
                    Content::Html => self.children(fragment.children, template, &Content::Html),
                    Content::Raw(tag) => error(fragment.span, &format!("<{tag}> holds text, not elements.")),
                },
            }
        }
    }

    /// A component : `k(Component, { ...props, children })`.
    fn component(&mut self, element: JSXElement) -> Expr {
        let span = element.span;
        let callee = component_callee(&element.opening.name);
        let mut props = self.props(element.opening.attrs);
        if let Some(children) = self.children_prop(element.children) {
            props.push(PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
                key: PropName::Ident(IdentName::new("children".into(), DUMMY_SP)),
                value: children,
            }))));
        }
        call("k", vec![callee, Expr::Object(ObjectLit { span: DUMMY_SP, props })], span)
    }

    /// An element of HTML with spread attributes : `e("div", { ...props }, children)`.
    fn spread_element(&mut self, tag: &str, element: JSXElement) -> Expr {
        let span = element.span;
        if html::is_void(tag) && !element.children.iter().all(is_blank) {
            error(span, &format!("<{tag}> is a void element : it can not have children."));
        }
        let props = self.props(element.opening.attrs);
        let mut inner = Template::default();
        let kind = if html::is_raw_text(tag) { Content::Raw(tag.to_owned()) } else { Content::Html };
        self.children(element.children, &mut inner, &kind);
        let children = self.finish(inner, DUMMY_SP);
        call("e", vec![string(tag), Expr::Object(ObjectLit { span: DUMMY_SP, props }), children], span)
    }

    /// The props of a component or of a spread element, as an object : the names as they are written.
    fn props(&mut self, attributes: Vec<JSXAttrOrSpread>) -> Vec<PropOrSpread> {
        let mut props = Vec::with_capacity(attributes.len());
        for attribute in attributes {
            match attribute {
                JSXAttrOrSpread::SpreadElement(SpreadElement { dot3_token, mut expr }) => {
                    expr.visit_mut_with(self);
                    props.push(PropOrSpread::Spread(SpreadElement { dot3_token, expr }));
                }
                JSXAttrOrSpread::JSXAttr(attribute) => {
                    let name = attribute_name_of(&attribute.name);
                    if matches!(name.as_str(), "key" | "ref" | "__self" | "__source") {
                        continue;
                    }
                    let value: Box<Expr> = match attribute.value {
                        None => Box::new(Expr::Lit(Lit::Bool(true.into()))),
                        Some(JSXAttrValue::Str(text)) => Box::new(string(&text.value.to_string_lossy())),
                        Some(JSXAttrValue::JSXExprContainer(container)) => match container.expr {
                            JSXExpr::JSXEmptyExpr(_) => continue,
                            JSXExpr::Expr(mut expr) => {
                                expr.visit_mut_with(self);
                                expr
                            }
                        },
                        Some(JSXAttrValue::JSXElement(element)) => Box::new(self.root(Node::Element(element))),
                        Some(JSXAttrValue::JSXFragment(fragment)) => Box::new(self.root(Node::Fragment(fragment))),
                    };
                    props.push(PropOrSpread::Prop(Box::new(Prop::KeyValue(KeyValueProp {
                        key: PropName::Str(Str { span: DUMMY_SP, value: name.as_str().into(), raw: None }),
                        value,
                    }))));
                }
            }
        }
        props
    }

    /// The `children` of a component : nothing, the value of its only `{child}` as it is (a list, a function), or the
    /// HTML of its children.
    fn children_prop(&mut self, children: Vec<JSXElementChild>) -> Option<Box<Expr>> {
        let children: Vec<JSXElementChild> = children.into_iter().filter(|child| !is_blank(child)).collect();
        if children.is_empty() {
            return None;
        }
        if children.len() == 1
            && let Some(JSXElementChild::JSXExprContainer(container)) = children.first()
            && let JSXExpr::Expr(expr) = &container.expr
            && !matches!(**expr, Expr::JSXElement(_) | Expr::JSXFragment(_))
        {
            let Some(JSXElementChild::JSXExprContainer(container)) = children.into_iter().next() else {
                return None;
            };
            let JSXExpr::Expr(mut expr) = container.expr else { return None };
            expr.visit_mut_with(self);
            return Some(expr);
        }
        let mut template = Template::default();
        self.children(children, &mut template, &Content::Html);
        Some(Box::new(self.finish(template, DUMMY_SP)))
    }
}

impl VisitMut for Templates {
    noop_visit_mut_type!();

    fn visit_mut_expr(&mut self, expr: &mut Expr) {
        match expr {
            Expr::JSXElement(_) | Expr::JSXFragment(_) => {
                let taken = std::mem::replace(expr, Expr::Invalid(swc_ecma_ast::Invalid { span: DUMMY_SP }));
                let node = match taken {
                    Expr::JSXElement(element) => Node::Element(element),
                    Expr::JSXFragment(fragment) => Node::Fragment(fragment),
                    _ => return,
                };
                *expr = self.root(node);
            }
            _ => expr.visit_mut_children_with(self),
        }
    }
}

/// A JSX element or fragment which is compiled.
enum Node {
    Element(Box<JSXElement>),
    Fragment(JSXFragment),
}

impl Node {
    fn span(&self) -> Span {
        match self {
            Self::Element(element) => element.span,
            Self::Fragment(fragment) => fragment.span,
        }
    }
}

/// What the children of an element are : HTML, or the text of `<script>` and `<style>`.
enum Content {
    Html,
    Raw(String),
}

/// The value of an attribute, as far as it is known when the file is compiled.
enum Value {
    Text(String),
    Flag(bool),
    Number(String),
    Nothing,
    Expr(Box<Expr>),
}

impl Value {
    /// The value as an expression again.
    fn into_expr(self) -> Box<Expr> {
        Box::new(match self {
            Self::Text(text) => string(&text),
            Self::Flag(flag) => Expr::Lit(Lit::Bool(flag.into())),
            Self::Number(number) => Expr::Lit(Lit::Num(swc_ecma_ast::Number {
                span: DUMMY_SP,
                value: number.parse().unwrap_or(f64::NAN),
                raw: None,
            })),
            Self::Nothing => Expr::Lit(Lit::Null(swc_ecma_ast::Null { span: DUMMY_SP })),
            Self::Expr(expr) => return expr,
        })
    }
}

/// The text an expression is, when it is a text written as one : a string, or a template without values.
fn text_of(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Lit(Lit::Str(text)) => Some(text.value.to_string_lossy().into_owned()),
        Expr::Tpl(template) if template.exprs.is_empty() && template.quasis.len() == 1 => {
            template.quasis.first()?.cooked.as_ref().map(|cooked| cooked.to_string_lossy().into_owned())
        }
        _ => None,
    }
}

/// What an expression is, when it is a literal.
fn known(expr: Expr) -> Value {
    match expr {
        Expr::Lit(Lit::Str(text)) => Value::Text(text.value.to_string_lossy().into_owned()),
        Expr::Lit(Lit::Bool(flag)) => Value::Flag(flag.value),
        Expr::Lit(Lit::Null(_)) => Value::Nothing,
        Expr::Lit(Lit::Num(number)) if number.value.is_finite() => Value::Number(js_number(number.value)),
        Expr::Tpl(template) if template.exprs.is_empty() && template.quasis.len() == 1 => {
            match template.quasis.first().and_then(|quasi| quasi.cooked.as_ref()) {
                Some(cooked) => Value::Text(cooked.to_string_lossy().into_owned()),
                None => Value::Expr(Box::new(Expr::Tpl(template))),
            }
        }
        Expr::Ident(name) if &*name.sym == "undefined" => Value::Nothing,
        other => Value::Expr(Box::new(other)),
    }
}

/// A number as JavaScript writes it (`String(1)` is `1`, not `1.0`).
fn js_number(number: f64) -> String {
    ryu_js::Buffer::new().format(number).to_owned()
}

/// What a form says of its method and its address, for the field of its CSRF token.
#[derive(Default)]
struct Form {
    /// The method : known, unknown until the page renders (`None` inside), or not said (`None`).
    method: Option<Option<String>>,
    action: Option<Option<String>>,
    method_expr: Option<Box<Expr>>,
    action_expr: Option<Box<Expr>>,
}

impl Form {
    fn said(&mut self, name: &str, value: Option<&str>) {
        match name {
            "method" => self.method = Some(value.map(str::to_owned)),
            "action" => self.action = Some(value.map(str::to_owned)),
            _ => {}
        }
    }

    fn dynamic(&mut self, name: &str, expr: &Expr) {
        match name {
            "method" => {
                self.method = Some(None);
                self.method_expr = Some(Box::new(expr.clone()));
            }
            "action" => {
                self.action = Some(None);
                self.action_expr = Some(Box::new(expr.clone()));
            }
            _ => {}
        }
    }

    /// The hidden field of the CSRF token, as the first child of a form which posts to the website.
    fn field(&mut self, template: &mut Template) {
        let method_known = match &self.method {
            None => Some(false),
            Some(Some(method)) => Some(method.eq_ignore_ascii_case("post")),
            Some(None) => None,
        };
        let action_known = match &self.action {
            None => Some(true),
            Some(Some(action)) => Some(!is_elsewhere(action)),
            Some(None) => None,
        };
        match (method_known, action_known) {
            (Some(false), _) | (_, Some(false)) => {}
            (Some(true), Some(true)) => {
                template.text("<input type=\"hidden\" name=\"_csrf\" value=\"");
                template.text(CSRF);
                template.text("\">");
            }
            _ => {
                let method = self.method_expr.take().map_or_else(|| string("post"), |expr| *expr);
                let action = self.action_expr.take().map_or_else(undefined, |expr| *expr);
                template.value(call("f", vec![method, action], DUMMY_SP));
            }
        }
    }
}

/// Whether the address of a form is another website's : the token of a visitor never goes there.
fn is_elsewhere(action: &str) -> bool {
    let action = action.trim();
    action.starts_with("//") || action.contains("://")
}

/// Text written into `<script>` or `<style>` : as it is, unless it would end the element.
fn raw_text(tag: &str, text: &str, span: Span, template: &mut Template) {
    if text.to_ascii_lowercase().contains(&format!("</{tag}")) {
        error(span, &format!("The text of <{tag}> can not hold `</{tag}` : it would end the element there."));
        return;
    }
    template.text(text);
}

/// A template : texts, with a value between each two.
#[derive(Default)]
struct Template {
    texts: Vec<String>,
    values: Vec<Expr>,
}

impl Template {
    fn text(&mut self, text: &str) {
        match self.texts.last_mut() {
            Some(last) => last.push_str(text),
            None => self.texts.push(text.to_owned()),
        }
    }

    fn value(&mut self, value: Expr) {
        if self.texts.is_empty() {
            self.texts.push(String::new());
        }
        self.values.push(value);
        self.texts.push(String::new());
    }
}

/// Whether a child of an element writes nothing : text which is only space between lines, or `{/* a comment */}`.
fn is_blank(child: &JSXElementChild) -> bool {
    match child {
        JSXElementChild::JSXText(text) => html::jsx_text(&text.value.to_string_lossy()).is_empty(),
        JSXElementChild::JSXExprContainer(container) => matches!(container.expr, JSXExpr::JSXEmptyExpr(_)),
        _ => false,
    }
}

/// The tag of an element of HTML (`div`, `my-widget`, `svg:rect`), `None` for a component (`Card`, `ui.Card`).
fn intrinsic(name: &JSXElementName) -> Option<String> {
    match name {
        JSXElementName::Ident(name) => {
            let text: &str = &name.sym;
            let first = text.chars().next()?;
            (first.is_ascii_lowercase() || text.contains('-')).then(|| text.to_owned())
        }
        JSXElementName::JSXNamespacedName(name) => Some(format!("{}:{}", name.ns.sym, name.name.sym)),
        JSXElementName::JSXMemberExpr(_) => None,
    }
}

/// The function of a component : its name, or the member it is (`ui.Card`).
fn component_callee(name: &JSXElementName) -> Expr {
    match name {
        JSXElementName::Ident(name) => Expr::Ident(name.clone()),
        JSXElementName::JSXMemberExpr(member) => member_expr(member),
        JSXElementName::JSXNamespacedName(name) => string(&format!("{}:{}", name.ns.sym, name.name.sym)),
    }
}

fn member_expr(member: &JSXMemberExpr) -> Expr {
    let object = match &member.obj {
        JSXObject::Ident(name) if &*name.sym == "this" => Expr::This(swc_ecma_ast::ThisExpr { span: name.span }),
        JSXObject::Ident(name) => Expr::Ident(name.clone()),
        JSXObject::JSXMemberExpr(inner) => member_expr(inner),
    };
    Expr::Member(MemberExpr { span: member.span, obj: Box::new(object), prop: MemberProp::Ident(member.prop.clone()) })
}

/// The name of an attribute as it is written (`className`, `x-on:click`).
fn attribute_name_of(name: &JSXAttrName) -> String {
    match name {
        JSXAttrName::Ident(name) => name.sym.to_string(),
        JSXAttrName::JSXNamespacedName(name) => format!("{}:{}", name.ns.sym, name.name.sym),
    }
}

/// How many of the first statements are directives (`"use strict"`) : the declarations of the templates go after.
fn directives<'a>(statements: impl Iterator<Item = Option<&'a Stmt>>) -> usize {
    statements
        .take_while(|statement| {
            matches!(statement, Some(Stmt::Expr(statement)) if matches!(*statement.expr, Expr::Lit(Lit::Str(_))))
        })
        .count()
}

/// A call of a function of the runtime : `__amj.<name>(args)`.
fn call(name: &str, args: Vec<Expr>, span: Span) -> Expr {
    let callee = Expr::Member(MemberExpr {
        span: DUMMY_SP,
        obj: Box::new(Expr::Ident(ident(RUNTIME, DUMMY_SP))),
        prop: MemberProp::Ident(IdentName::new(name.into(), DUMMY_SP)),
    });
    Expr::Call(CallExpr {
        span,
        ctxt: SyntaxContext::empty(),
        callee: Callee::Expr(Box::new(callee)),
        args: args.into_iter().map(|expr| ExprOrSpread { spread: None, expr: Box::new(expr) }).collect(),
        type_args: None,
    })
}

fn ident(name: &str, span: Span) -> Ident {
    Ident::new(name.into(), span, SyntaxContext::empty())
}

fn string(text: &str) -> Expr {
    Expr::Lit(Lit::Str(Str { span: DUMMY_SP, value: text.into(), raw: None }))
}

fn undefined() -> Expr {
    Expr::Ident(ident("undefined", DUMMY_SP))
}

/// Says a mistake of the code, at its place : the file does not compile.
fn error(span: Span, message: &str) {
    if HANDLER.is_set() {
        HANDLER.with(|handler| handler.struct_span_err(span, message).emit());
    }
}
