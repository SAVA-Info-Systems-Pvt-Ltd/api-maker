use rquickjs::{Context, Function, Runtime};

use super::*;

fn page(code: &str) -> Compiled {
    compile("pages/index.tsx", code).unwrap_or_else(|error| panic!("{error}\n--- for ---\n{code}"))
}

/// The compiled code without its line breaks and indentation, every text between double quotes : what is looked
/// for in it does not depend on how the printer lays it out.
fn js(code: &str) -> String {
    let compiled = page(code).code;
    let mut out = String::with_capacity(compiled.len());
    let mut characters = compiled.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => {
                while characters.peek().is_some_and(|next| *next == ' ') {
                    characters.next();
                }
            }
            // A text between single quotes, written between double quotes.
            '\'' => {
                out.push('"');
                while let Some(inner) = characters.next() {
                    match inner {
                        '\\' => {
                            out.push('\\');
                            if let Some(escaped) = characters.next() {
                                out.push(escaped);
                            }
                        }
                        '\'' => break,
                        '"' => out.push_str("\\\""),
                        other => out.push(other),
                    }
                }
                out.push('"');
            }
            '"' => {
                out.push('"');
                while let Some(inner) = characters.next() {
                    out.push(inner);
                    match inner {
                        '\\' => {
                            if let Some(escaped) = characters.next() {
                                out.push(escaped);
                            }
                        }
                        '"' => break,
                        _ => {}
                    }
                }
            }
            other => out.push(other),
        }
    }
    out
}

/// The runtime of the templates, as small as a test needs it : the one of the engine is `am-ssr/assets/runtime.js`.
const RUNTIME: &str = r#"
const escape = (v) => String(v).replace(/[&<>"'\0]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;', '\0': '\uFFFD' })[c]);
class Html { constructor(h) { this.h = h; } }
const c = (v) => v == null || v === false || v === true ? '' : v instanceof Html ? v.h : Array.isArray(v) ? v.map(c).join('') : escape(v);
const a = (n, v) => v == null || v === false || typeof v === 'function' ? '' : v === true ? ' ' + n : ' ' + n + '="' + escape(v) + '"';
const __amj = {
    h: (s) => new Html(s),
    t: (s, d) => { let o = s[0]; for (let i = 0; i < d.length; i++) o += d[i] + s[i + 1]; return new Html(o); },
    c, a,
    u: (n, v) => typeof v === 'string' && v[0] === '/' && v[1] !== '/' ? ' ' + n + '="\0B' + escape(v) + '"' : a(n, v),
    r: (v, tag) => String(v).replace(new RegExp('</' + tag, 'gi'), '<\\/' + tag),
    k: (k, p) => typeof k === 'function' ? k(p) : __amj.e(k, p, new Html(c(p.children))),
    e: (tag, p, ch) => { let o = '<' + tag; for (const n in p) if (n !== 'children') o += a(n === 'className' ? 'class' : n, p[n]); return new Html(o + '>' + c(ch) + '</' + tag + '>'); },
    i: (o) => new Html(o && o.__html || ''),
    f: (m, act) => String(m).toLowerCase() === 'post' ? '<input type="hidden" name="_csrf" value="\0C">' : '',
};
globalThis.__amj = __amj;
"#;

/// The HTML the default export of a page gives for `props`, rendered by QuickJS with the compiled code, the markers
/// written as `{B}`, `{C}` and `{N}`. `components` are modules the page imports by their names.
fn render_with(code: &str, props: &str, components: &[(&str, &str)]) -> String {
    let made = page(code);
    let runtime = Runtime::new().expect("an engine");
    let context = Context::full(&runtime).expect("a context");
    context.with(|ctx| {
        let _: () = ctx.eval(RUNTIME).expect("the runtime");
        let mut modules = String::from("const MODULES = {};\n");
        for (name, source) in components {
            let compiled = compile("components/x.tsx", source).expect("a component compiles");
            modules.push_str(&format!(
                "MODULES[{name:?}] = (function () {{ const exports = {{}}; (function (exports, require, module, __amj) {{\n{}\n}})(exports, (m) => MODULES[m], {{ exports }}, __amj); return exports; }})();\n",
                compiled.code
            ));
        }
        let program = format!(
            "{modules}(function () {{ const exports = {{}}; (function (exports, require, module, __amj) {{\n{}\n}})(exports, (m) => MODULES[m], {{ exports }}, __amj); return (props) => {{ const out = exports.default(props); return out instanceof Html ? out.h : String(out); }}; }})()",
            made.code
        );
        let render: Function<'_> = ctx.eval(program).unwrap_or_else(|error| {
            let caught = ctx.catch();
            panic!("{error} : {caught:?}\n{}", made.code)
        });
        let props: rquickjs::Value<'_> = ctx.json_parse(props).expect("props");
        let html: String = render.call((props,)).unwrap_or_else(|error| {
            let caught = ctx.catch();
            panic!("{error} : {caught:?}\n{}", made.code)
        });
        html.replace("\0B", "{B}").replace("\0C", "{C}").replace("\0N", "{N}")
    })
}

fn render(code: &str, props: &str) -> String {
    render_with(code, props, &[])
}

#[test]
fn an_element_without_values_is_made_once_at_the_top_of_the_file() {
    let code = js("export default () => <div class=\"box\"><p>Hello</p></div>;");
    assert!(code.contains(r#"const __amS0 = __amj.h("<div class=\"box\"><p>Hello</p></div>");"#), "{code}");
    assert!(code.contains("=>__amS0"), "{code}");
}

#[test]
fn values_go_into_the_holes_of_one_template() {
    let source =
        "export default (p: { name: string, n: number }) => <ul><li class=\"a\">{p.name}</li><li>{p.n}</li></ul>;";
    let code = js(source);
    assert!(code.contains(r#"const __amS0 = ["<ul><li class=\"a\">","</li><li>","</li></ul>"];"#), "{code}");
    assert!(code.contains("__amj.t(__amS0, [__amj.c(p.name),__amj.c(p.n)])"), "{code}");
    assert_eq!(
        render(source, r#"{"name":"<b>Ann</b>","n":3}"#),
        r#"<ul><li class="a">&lt;b&gt;Ann&lt;/b&gt;</li><li>3</li></ul>"#
    );
}

#[test]
fn texts_are_escaped_when_the_file_is_compiled() {
    let html =
        render("export default () => <p title=\"a &quot;b&quot; <c>\">Tom &amp; 'Jerry' &lt;3 &nbsp;&copy;</p>;", "{}");
    // JSX decodes the references, HTML escapes again what it gives a meaning to.
    assert_eq!(html, "<p title=\"a &quot;b&quot; &lt;c&gt;\">Tom &amp; &#39;Jerry&#39; &lt;3 \u{a0}©</p>");
}

#[test]
fn white_space_of_jsx_is_read_as_react_reads_it() {
    let html = render("export default () => (\n  <p>\n    Hello\n    world {'!'}{` `}<b>x</b>\n  </p>\n);", "{}");
    assert_eq!(html, "<p>Hello world ! <b>x</b></p>");
}

#[test]
fn attributes_are_written_as_html_names_them() {
    let html = render(
        "export default (p: any) => <label className=\"x\" htmlFor=\"y\" data-id={p.id} hidden disabled={false} tabIndex={2} title={null} aria-label={p.label} onClick={() => 1}>a</label>;",
        r#"{"id":7,"label":"\"quoted\""}"#,
    );
    assert_eq!(
        html,
        r#"<label class="x" for="y" data-id="7" hidden tabIndex="2" aria-label="&quot;quoted&quot;">a</label>"#
    );
}

#[test]
fn addresses_of_the_website_get_the_base_path() {
    let html = render(
        "export default (p: any) => <nav><a href=\"/about\">A</a><a href=\"https://x.dev/\">B</a><a href={'/p/' + p.id}>C</a><img src=\"//cdn.dev/a.png\"/><a href=\"#top\">D</a></nav>;",
        r#"{"id":5}"#,
    );
    assert_eq!(
        html,
        r##"<nav><a href="{B}/about">A</a><a href="https://x.dev/">B</a><a href="{B}/p/5">C</a><img src="//cdn.dev/a.png"><a href="#top">D</a></nav>"##
    );
}

#[test]
fn a_javascript_address_does_not_compile() {
    let error =
        compile("pages/a.tsx", "export default () => <a href=\"javascript:alert(1)\">x</a>;").expect_err("refused");
    assert!(error.contains("`javascript:` address is refused"), "{error}");
    assert!(error.contains("pages/a.tsx"), "the error names the file : {error}");
}

#[test]
fn void_elements_have_no_end_and_no_children() {
    let html = render(
        "export default () => <div><br/><input name=\"q\" required /><img src=\"/a.png\" alt=\"\" /></div>;",
        "{}",
    );
    assert_eq!(html, r#"<div><br><input name="q" required><img src="{B}/a.png" alt=""></div>"#);
    let error = compile("pages/b.tsx", "export default () => <br>text</br>;").expect_err("refused");
    assert!(error.contains("<br> is a void element"), "{error}");
}

#[test]
fn components_are_called_with_their_props_and_children() {
    let card = "export function Card(p: any) { return <section class={p.featured ? 'card featured' : 'card'}><h2>{p.title}</h2>{p.children}</section>; }";
    let page = "import { Card } from '../components/Card';\nexport default (p: any) => <main><Card title=\"T\" featured key={1}><b>{p.x}</b></Card><Card {...p.rest} /></main>;";
    let code = js(page);
    assert!(code.contains("__amj.k(_Card.Card, {"), "{code}");
    assert!(!code.contains("\"key\""), "keys are React's : {code}");
    let html = render_with(page, r#"{"x":"<i>","rest":{"title":"R"}}"#, &[("../components/Card", card)]);
    assert_eq!(
        html,
        r#"<main><section class="card featured"><h2>T</h2><b>&lt;i&gt;</b></section><section class="card"><h2>R</h2></section></main>"#
    );
}

#[test]
fn the_only_child_of_a_component_is_handed_over_as_it_is() {
    let list = "export function List(p: any) { return <ul>{p.items.map(p.children)}</ul>; }";
    let page = "import { List } from './List';\nexport default (p: any) => <List items={p.items}>{(item: string) => <li>{item}</li>}</List>;";
    assert_eq!(render_with(page, r#"{"items":["a","b"]}"#, &[("./List", list)]), "<ul><li>a</li><li>b</li></ul>");
}

#[test]
fn a_tag_held_in_a_variable_is_a_component_for_the_runtime() {
    let source = "export default (p: any) => { const Tag = p.level; return <Tag class=\"t\">{p.text}</Tag>; };";
    assert!(js(source).contains("__amj.k(Tag, {"));
    assert_eq!(render(source, r#"{"level":"h2","text":"Hi"}"#), r#"<h2 class="t">Hi</h2>"#);
}

#[test]
fn fragments_are_their_children() {
    let html = render("export default (p: any) => <><h1>A</h1>{p.b}<p>C</p></>;", r#"{"b":"&"}"#);
    assert_eq!(html, "<h1>A</h1>&amp;<p>C</p>");
}

#[test]
fn scripts_get_the_nonce_and_their_text_is_not_escaped() {
    let html = render(
        "export default (p: any) => <head><script>{`if (a < b && c) go();`}</script><script src=\"/app.js\" defer /><script type=\"application/ld+json\">{JSON.stringify(p.data)}</script></head>;",
        r#"{"data":{"name":"</script><b>"}}"#,
    );
    assert_eq!(
        html,
        r#"<head><script nonce="{N}">if (a < b && c) go();</script><script src="{B}/app.js" defer nonce="{N}"></script><script type="application/ld+json" nonce="{N}">{"name":"<\/script><b>"}</script></head>"#
    );
    let error = compile("pages/c.tsx", "export default () => <script>{'</script><b>'}</script>;").expect_err("refused");
    assert!(error.contains("can not hold `</script`"), "{error}");
}

#[test]
fn forms_which_post_to_the_website_carry_the_csrf_token() {
    assert_eq!(
        render("export default () => <form method=\"post\"><input name=\"a\"/></form>;", "{}"),
        r#"<form method="post"><input type="hidden" name="_csrf" value="{C}"><input name="a"></form>"#
    );
    assert!(render("export default () => <form method=\"POST\" action=\"/login\"></form>;", "{}").contains("_csrf"));
    for other in [
        "<form></form>",
        "<form method=\"get\"></form>",
        "<form method=\"post\" action=\"https://pay.example/checkout\"></form>",
    ] {
        let html = render(&format!("export default () => {other};"), "{}");
        assert!(!html.contains("_csrf"), "{other} : {html}");
    }
    let dynamic = "export default (p: any) => <form method={p.m}></form>;";
    assert!(js(dynamic).contains("__amj.f(p.m, undefined)"));
    assert!(render(dynamic, r#"{"m":"post"}"#).contains("_csrf"));
    assert!(!render(dynamic, r#"{"m":"get"}"#).contains("_csrf"));
}

#[test]
fn a_textarea_writes_its_value_as_its_content() {
    let html = render("export default (p: any) => <textarea name=\"t\" value={p.text} />;", r#"{"text":"a < b"}"#);
    assert_eq!(html, r#"<textarea name="t">a &lt; b</textarea>"#);
}

#[test]
fn html_which_is_asked_for_by_name_is_not_escaped() {
    let html = render(
        "export default (p: any) => <div dangerouslySetInnerHTML={{ __html: p.html }} />;",
        r#"{"html":"<b>bold</b>"}"#,
    );
    assert_eq!(html, "<div><b>bold</b></div>");
}

#[test]
fn spread_attributes_are_written_when_the_page_renders() {
    let source = "export default (p: any) => <input type=\"text\" {...p.attrs} required />;";
    assert!(js(source).contains(r#"__amj.e("input", {"#));
    assert!(js(source).contains("...p.attrs"));
}

#[test]
fn jsx_inside_values_is_compiled_too() {
    let source =
        "export default (p: any) => <ul>{p.items.map((i: any) => <li>{i.name}</li>)}{p.on ? <b>on</b> : null}</ul>;";
    let code = js(source);
    assert!(!code.contains("createElement"), "{code}");
    assert_eq!(
        render(source, r#"{"items":[{"name":"a"},{"name":"b"}],"on":true}"#),
        "<ul><li>a</li><li>b</li><b>on</b></ul>"
    );
    assert_eq!(render(source, r#"{"items":[],"on":false}"#), "<ul></ul>");
}

#[test]
fn a_typescript_file_reads_angle_brackets_as_a_cast() {
    let made = compile(
        "lib/util.ts",
        "export const n = <number>(<unknown>'5');\nexport function twice(x: number) { return x * 2; }",
    )
    .expect("compiles");
    assert!(made.code.contains("function twice(x)"), "{}", made.code);
    assert_eq!(made.facts.exports, vec!["n".to_owned(), "twice".to_owned()]);
}

#[test]
fn the_source_map_names_the_file() {
    let made = page("export default () => <p>a</p>;");
    assert!(made.map.contains(r#""sources":["pages/index.tsx"]"#), "{}", made.map);
}

#[test]
fn a_page_says_what_it_exports_imports_and_is() {
    let made = page(
        r#"import { Layout } from '../components/Layout';
import type { PageConfig } from 'am-ssr';
import { raw } from 'am-ssr';
const helpers = require('../lib/helpers');
export const config: PageConfig = {
    title: `Products`,
    access: { groups: ['admin', 'staff'], check: (ctx: any) => ctx.user != null },
    cache: { maxAge: 60, scope: 'public', tags: ['products'] },
    limit: -5,
    features: [1, true, null, 'x'],
};
export async function loader() { return { html: raw('<b>'), helpers }; }
export async function action() { return {}; }
const head = () => null;
export { head };
export default function Page() { return <Layout>x</Layout>; }
"#,
    );
    let facts = made.facts;
    assert_eq!(facts.exports, ["config", "loader", "action", "head", "default"].map(str::to_owned).to_vec());
    assert_eq!(facts.imports, ["../components/Layout", "am-ssr", "../lib/helpers"].map(str::to_owned).to_vec());
    assert_eq!(
        facts.config,
        Some(serde_json::json!({
            "title": "Products",
            "access": { "groups": ["admin", "staff"] },
            "cache": { "maxAge": 60.0, "scope": "public", "tags": ["products"] },
            "limit": -5.0,
            "features": [1.0, true, null, "x"],
        }))
    );
    assert_eq!(facts.dynamic, vec!["access.check".to_owned()]);
}

#[test]
fn an_endpoint_says_the_methods_it_answers() {
    let made = compile(
        "pages/api/items.ts",
        "export async function GET() { return []; }\nexport const POST = async () => ({});\nexport { GET as HEAD };",
    )
    .expect("compiles");
    assert_eq!(made.facts.exports, ["GET", "POST", "HEAD"].map(str::to_owned).to_vec());
    assert_eq!(made.facts.config, None);
}

#[test]
fn which_files_are_code() {
    for path in ["pages/index.tsx", "lib/a.ts", "public/app.js", "x.jsx", "site.config.ts"] {
        assert!(is_code(path), "{path}");
    }
    for path in ["public/style.css", "README.md", "types/global.d.ts", "data.json", "public/logo.png"] {
        assert!(!is_code(path), "{path}");
    }
}

#[test]
fn a_syntax_error_names_the_file_and_the_place() {
    let error = compile("pages/broken.tsx", "export default () => <div><p></div>;").expect_err("refused");
    assert!(error.contains("pages/broken.tsx"), "{error}");
}

#[test]
fn the_settings_of_a_website_are_its_default_export() {
    let made = compile(
        "site.config.ts",
        "import { defineSite } from 'am-ssr';\nexport default defineSite({ title: 'Shop', data: { read: ['mongodb/shop/products'] }, check: () => true });",
    )
    .expect("compiles");
    assert_eq!(
        made.facts.default,
        Some(serde_json::json!({ "title": "Shop", "data": { "read": ["mongodb/shop/products"] } }))
    );
    assert_eq!(made.facts.default_dynamic, vec!["check".to_owned()]);
    let plain = compile("site.config.ts", "export default { title: 'Plain' };").expect("compiles");
    assert_eq!(plain.facts.default, Some(serde_json::json!({ "title": "Plain" })));
    let code = compile("x.ts", "export default function () { return 1; }").expect("compiles");
    assert_eq!(code.facts.default, None);
}
