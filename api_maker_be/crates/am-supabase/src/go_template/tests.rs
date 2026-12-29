//! Templates as Go fills them : what each word does, where a value stands in a page, and what is no template.

use serde_json::json;

use super::*;

fn data() -> Map<String, Value> {
    json!({
        "Email": "a+b@x.test", "Token": "123456", "SiteURL": "http://localhost:3000", "TokenHash": "ab/c",
        "RedirectTo": "http://localhost:3000/x?a=1&b=2", "Deep": "myapp://callback?x=1", "Bad": "javascript:alert(1)",
        "Data": { "name": "O'Brien <b>", "language": "de", "count": 5, "large": 1_234_567, "half": 1.5, "flag": true,
            "tags": ["x", "y"], "nested": { "a": { "b": "deep" } }, "empty": "", "none": null, "color": "red" }
    })
    .as_object()
    .cloned()
    .unwrap()
}

fn text(template: &str) -> String {
    Template::parse(template)
        .unwrap_or_else(|why| panic!("{template} : {why}"))
        .render(Kind::Text, &data())
        .unwrap_or_else(|why| panic!("{template} : {why}"))
}

fn page(template: &str) -> String {
    Template::parse(template).unwrap().render(Kind::Html, &data()).unwrap()
}

fn fault(template: &str) -> String {
    match Template::parse(template) {
        Err(why) => why,
        Ok(template) => template.render(Kind::Text, &data()).expect_err("it is refused"),
    }
}

#[test]
fn values_are_filled_in() {
    assert_eq!(text("{{ .Token }}|{{.Token}}|{{ .Data.nested.a.b }}|{{ $.Token }}"), "123456|123456|deep|123456");
    assert_eq!(
        text("[{{ .Nothing }}{{ .Data.nothing.at.all }}{{ .Data.none }}]"),
        "[]",
        "what is not there is left out"
    );
    assert_eq!(text("{{ .Data.count }} {{ .Data.large }} {{ .Data.half }} {{ .Data.flag }}"), "5 1234567 1.5 true");
    assert_eq!(text("{{ .Data.tags }} {{ .Data.nested }}"), "[x y] map[a:map[b:deep]]");
    assert_eq!(text("{{ \"a\\u00e9\\\"\" }}{{ `raw \\n` }}{{ 'a' }} {{ 0x10 }} {{ -2.50 }}"), "aé\"raw \\n97 16 -2.5");
    assert_eq!(text("a }} b { c"), "a }} b { c", "no template");
}

#[test]
fn spaces_and_comments_go_where_they_are_told() {
    assert_eq!(text("a  {{- .Token -}}  b"), "a123456b");
    assert_eq!(text("a {{/* a note */}} b{{- /* one */ -}} c"), "a  bc");
    assert_eq!(text("{{ \"}}\" }}"), "}}", "braces in a text close nothing");
    assert_eq!(text("{{- 5 }} {{ -5 }}"), "5 -5");
}

#[test]
fn conditions_choose() {
    let language =
        "{{ if eq .Data.language \"en\" }}Hi{{ else if eq .Data.language \"fr\" \"de\" }}Hallo{{ else }}?{{ end }}";
    assert_eq!(text(language), "Hallo");
    assert_eq!(
        text("{{ if .Data.empty }}a{{ else }}b{{ end }}{{ if .Data.tags }}c{{ end }}{{ if .Nothing }}d{{ end }}"),
        "bc"
    );
    assert_eq!(text("{{ if and .Data.flag (gt .Data.count 3) (not .Data.empty) }}yes{{ end }}"), "yes");
    assert_eq!(text("{{ or .Data.empty .Nothing \"default\" }}|{{ and 1 0 2 }}"), "default|0");
    assert_eq!(
        text("{{ if eq .Nothing \"x\" }}a{{ else }}b{{ end }}{{ if ne .Data.count 5 }}c{{ else }}d{{ end }}"),
        "bd"
    );
    assert_eq!(text("{{ le 1 1 }}{{ lt 2 1 }}{{ ge \"b\" \"a\" }}{{ eq .Data.none nil }}"), "truefalsetruetrue");
    assert_eq!(
        text(
            "{{ with .Data.nested.a }}{{ .b }}{{ $.Token }}{{ end }}{{ with .Nothing }}x{{ else with .Token }}{{ . }}{{ end }}"
        ),
        "deep123456123456"
    );
}

#[test]
fn lists_are_gone_through() {
    assert_eq!(text("{{ range .Data.tags }}<{{ . }}>{{ end }}"), "<x><y>");
    assert_eq!(
        text("{{ range $at, $tag := .Data.tags }}{{ if $at }}, {{ end }}{{ $at }}={{ $tag }}{{ end }}"),
        "0=x, 1=y"
    );
    assert_eq!(text("{{ range $key, $value := .Data.nested }}{{ $key }}{{ $value.b }}{{ end }}"), "adeep");
    assert_eq!(text("{{ range .Nothing }}x{{ else }}none{{ end }}"), "none");
    assert_eq!(
        text("{{ range 4 }}{{ if eq . 1 }}{{ continue }}{{ end }}{{ if eq . 3 }}{{ break }}{{ end }}{{ . }}{{ end }}"),
        "02"
    );
}

#[test]
fn variables_and_templates_are_known_where_they_are_made() {
    assert_eq!(text("{{ $a := 1 }}{{ if true }}{{ $a = 2 }}{{ $b := 3 }}{{ $b }}{{ end }}{{ $a }}"), "32");
    assert!(fault("{{ if true }}{{ $b := 3 }}{{ end }}{{ $b }}").contains("undefined variable"));
    assert_eq!(
        text(
            "{{ define \"who\" }}<{{ .name }}>{{ end }}{{ template \"who\" .Data }}{{ block \"one\" . }}{{ .Token }}{{ end }}"
        ),
        "<O'Brien <b>>123456"
    );
    assert!(fault("{{ define \"a\" }}{{ template \"a\" }}{{ end }}{{ template \"a\" }}").contains("depth"));
}

#[test]
fn functions_are_the_ones_of_go() {
    assert_eq!(
        text("{{ len .Token }}{{ len .Data.tags }}{{ index .Data.tags 1 }}{{ index .Data \"language\" }}"),
        "62yde"
    );
    assert_eq!(text("{{ slice .Token 2 4 }}{{ slice .Token 4 }}"), "3456");
    assert_eq!(
        text("{{ printf \"%s-%03d-%.2f-%5s|%-4s|%q %v%%\" .Token .Data.count .Data.half \"ab\" \"c\" \"d\" true }}"),
        "123456-005-1.50-   ab|c   |\"d\" true%"
    );
    assert_eq!(text("{{ .Token | printf \"%s!\" | len }}{{ print 1 2 \"a\" 3 }}"), "71 2a3");
    assert_eq!(
        text("{{ urlquery .Email }} {{ html \"<a>\" }} {{ (index .Data.nested \"a\").b }}"),
        "a%2Bb%40x.test &lt;a&gt; deep"
    );
    assert_eq!(
        text("{{ printf \"%s %v\" .Nothing .Nothing }} {{ .Nothing | urlquery }}"),
        "%!s(<nil>) <nil> %3Cno+value%3E"
    );
    assert_eq!(text("{{ printf \"%d %s\" \"x\" }}{{ printf \"%z\" 1 }}"), "%!d(string=x) %!s(MISSING)%!z(float64=1)");
}

#[test]
fn a_page_writes_a_value_by_its_place() {
    assert_eq!(page("<p>{{ .Data.name }} {{ .Email }}</p>"), "<p>O&#39;Brien &lt;b&gt; a&#43;b@x.test</p>");
    assert_eq!(page("<a href=\"{{ .RedirectTo }}\">"), "<a href=\"http://localhost:3000/x?a=1&amp;b=2\">");
    assert_eq!(
        page(
            "<a href=\"{{ .SiteURL }}/auth/confirm?token_hash={{ .TokenHash }}&next={{ .RedirectTo }}\">{{ .Token }}</a>"
        ),
        "<a href=\"http://localhost:3000/auth/confirm?token_hash=ab%2fc&next=http%3a%2f%2flocalhost%3a3000%2fx%3fa%3d1%26b%3d2\">123456</a>"
    );
    assert_eq!(page("<a class='x' href={{ .Email }} >"), "<a class='x' href=a&#43;b@x.test >");
    assert_eq!(page("<a href={{ .Nothing }}>{{ .Nothing | html }}"), "<a href=ZgotmplZ>&lt;no value&gt;");
    assert_eq!(page("<a href={{ .RedirectTo }}>"), "<a href=http://localhost:3000/x?a&#61;1&amp;b&#61;2>");
    assert_eq!(
        page("<img alt=\"{{ .Data.name }}\" src='{{ .Bad }}'>"),
        "<img alt=\"O&#39;Brien &lt;b&gt;\" src='#ZgotmplZ'>"
    );
    assert_eq!(page("<a href=\"{{ .Deep }}\">"), "<a href=\"myapp://callback?x=1\">", "a link of an app stays one");
    assert_eq!(
        page("<p style=\"color: {{ .Data.color }}; x: {{ .Bad }}\">{{ .Token }}"),
        "<p style=\"color: red; x: ZgotmplZ\">123456"
    );
    assert_eq!(
        page("<style>p { color: {{ .Data.color }} }</style><b>{{ .Data.name }}"),
        "<style>p { color: red }</style><b>O&#39;Brien &lt;b&gt;"
    );
    assert_eq!(
        page("<p style=\"background: url('{{ .SiteURL }}/a.png?x={{ .Email }}'); font: '{{ .Email }}'\">"),
        "<p style=\"background: url('http://localhost:3000/a.png?x=a%2bb%40x.test'); font: 'a\\2b b@x.test'\">"
    );
    assert_eq!(
        page(
            "<script type=\"application/ld+json\">{\"url\": \"{{ .SiteURL }}\", \"n\": {{ .Data.count }}, \"who\": {{ .Data.name }}, \"x\": {{ .Nothing }}}</script>{{ .Email }}"
        ),
        "<script type=\"application/ld+json\">{\"url\": \"http:\\/\\/localhost:3000\", \"n\":  5 , \"who\": \"O'Brien \\u003cb\\u003e\", \"x\":  null }</script>a&#43;b@x.test"
    );
    assert_eq!(page("<!-- <a href=\" --><i>{{ .Data.name }}</i>"), "<!-- <a href=\" --><i>O&#39;Brien &lt;b&gt;</i>");
    assert_eq!(
        page("a < b {{ .Email | html }} <br/>{{ .Email }}"),
        "a < b a&#43;b@x.test <br/>a&#43;b@x.test",
        "escaped once"
    );
    assert_eq!(
        page("<td background=\"{{ .SiteURL }}\" data-x=\"{{ .Email }}\">"),
        "<td background=\"http://localhost:3000\" data-x=\"a&#43;b@x.test\">"
    );
}

#[test]
fn what_is_no_template_says_why() {
    for (template, why) in [
        ("{{ .Token ", "unclosed action"),
        ("{{ if .Token }}", "unexpected EOF"),
        ("{{ end }}", "unexpected {{end}}"),
        ("{{ else }}", "unexpected {{else}}"),
        ("{{ nothing .Token }}", "function \"nothing\" not defined"),
        ("{{ }}", "missing value for command"),
        ("{{ \"a }}", "unclosed action"),
        ("{{ /* a }}", "unclosed comment"),
        ("{{ .Token.x }}", "can't evaluate field x in type string"),
        ("{{ if eq .Token 5 }}{{ end }}", "incompatible types for comparison"),
        ("{{ .Token .Email }}", "can't give argument to non-function"),
        ("{{ break }}", "outside"),
        ("{{ (.Token }}", "unclosed left paren"),
        ("{{ template \"x\" }}", "not defined"),
        ("{{ index .Data.tags 7 }}", "out of range"),
        ("{{ 1x }}", "bad number syntax"),
    ] {
        assert!(fault(template).contains(why), "{template} : {}", fault(template));
    }
}

#[test]
fn a_subject_is_one_line() {
    let named = json!({ "Data": { "name": "a\r\nBcc: all" } });
    let template = Template::parse("Hello {{ .Data.name }}").unwrap();
    assert_eq!(template.render(Kind::Text, named.as_object().unwrap()).unwrap(), "Hello aBcc: all");
}
