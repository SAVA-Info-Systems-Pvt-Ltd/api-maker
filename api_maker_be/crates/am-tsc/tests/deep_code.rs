//! Code which nests deep : the compiler answers it, where an answer is due, and never ends the process over it.
//!
//! Every test here compiles on a thread with the stack a thread has when nothing says otherwise (2 MiB), the
//! smallest the compiler is called on : what the compiler walks deeper than that it walks on a stack of its own
//! (`src/room.rs`). A count of the room which is too small ends this program with "has overflowed its stack", and
//! no test of it passes.

#![expect(clippy::expect_used, reason = "tests state what they expect")]

/// `work` on a thread with that stack.
fn on_a_worker<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(2 << 20).spawn(work).expect("a thread").join().expect("no panic")
}

fn compiled(code: String) -> Result<String, String> {
    on_a_worker(move || am_tsc::to_javascript(&code).map(|made| made.code))
}

#[test]
fn what_nests_without_brackets_compiles_however_deep() {
    let depth = 4000;
    // One after the other : the code people write when a program writes it for them.
    let sum = compiled(format!("export const a = 'x'{};", " + 'y'".repeat(depth))).expect("a sum");
    assert_eq!(sum.matches("+ 'y'").count(), depth);
    let chains = [
        ("a chain of members", format!("export const a = b{};", ".c".repeat(depth))),
        ("a chain of calls", format!("export const a = b{};", "(1)".repeat(depth))),
        ("a chain of optional members", format!("export const a = b{};", "?.c".repeat(depth))),
        ("a chain of tagged templates", format!("export const a = f{};", "`x`".repeat(depth))),
        ("choices", format!("export const a = {}1;", "b ? c : ".repeat(depth))),
        ("assignments", format!("{}1;", "x = ".repeat(depth))),
        ("else if", format!("if (a) x();{}", " else if (a) x();".repeat(depth))),
        ("not, again and again", format!("export const a = {}1;", "!".repeat(depth))),
        ("awaits", format!("export async function f() {{ return {}1; }}", "await ".repeat(depth))),
        ("arrow functions which give arrow functions", format!("export const a = {}1;", "() => ".repeat(depth))),
    ];
    for (what, code) in chains {
        let made = compiled(code).unwrap_or_else(|error| panic!("{what} : {error}"));
        assert!(made.starts_with("\"use strict\";"), "{what}");
    }
    // What only TypeScript has is taken away, however deep it nests.
    let types = [
        format!("let a: {}number{};", "Array<".repeat(depth), ">".repeat(depth)),
        format!("let a: {}number{};", "Map<string, ".repeat(depth), ">".repeat(depth)),
        format!("let a: number{};", "[]".repeat(depth)),
        format!("let a: {}number;", "() => ".repeat(depth)),
        format!("let a = b{};", " as any".repeat(depth)),
        format!("let a = b{};", "!".repeat(depth)),
    ];
    for code in types {
        let made = compiled(code).expect("types are taken away");
        assert!(made.len() < 64, "{made}");
    }
}

#[test]
fn statements_without_braces_compile_however_deep() {
    // Each inside the one before it : the compiler prints them four columns further in each, so not too many here.
    for piece in ["if (a) ", "for (;;) ", "while (a) "] {
        let made = compiled(format!("{}x();", piece.repeat(1500))).expect("statements");
        assert!(made.contains("x();"), "{piece}");
    }
}

#[test]
fn brackets_compile_as_deep_as_they_are_taken() {
    let most = am_parse::MOST_BRACKETS;
    let of = |open: &str, close: &str, depth: usize| {
        format!("export const a = {}1{};", open.repeat(depth), close.repeat(depth))
    };
    for (open, close) in [
        ("(", ")"),
        ("[", "]"),
        ("{ a: ", " }"),
        ("f(", ")"),
        ("new (", ")"),
        ("(0, ", ")"),
        ("`${", "}`"),
        ("[...", "]"),
    ] {
        let made = compiled(of(open, close, most)).unwrap_or_else(|error| panic!("{open} : {error}"));
        assert!(made.starts_with("\"use strict\";"), "{open}");
        // One more is refused, in words, as the nesting of JSON is.
        let refused = compiled(of(open, close, most + 1)).expect_err("refused");
        assert_eq!(
            refused,
            format!(
                "The code nests too deep to be compiled : {} brackets inside each other, the most is {most}.",
                most + 1
            ),
            "{open}"
        );
    }
    // What stands in braces of its own, each level with what stands before its brace.
    let blocks = [
        ("blocks", "{".to_owned(), "}".to_owned()),
        ("functions", "function f() {".to_owned(), "}".to_owned()),
        ("arrow functions with a body", "(() => {".to_owned(), "})();".to_owned()),
        ("types", "type T = { a: ".to_owned(), " };".to_owned()),
    ];
    for (what, open, close) in blocks {
        let depth = if what == "arrow functions with a body" { most / 2 } else { most };
        let code = if what == "types" {
            format!("let a: {}number{};", "{ a: ".repeat(depth), " }".repeat(depth))
        } else {
            format!("{}{}", open.repeat(depth), close.repeat(depth))
        };
        compiled(code).unwrap_or_else(|error| panic!("{what} : {error}"));
    }
    // What would have ended the process : a few kilobytes.
    for bomb in
        ["(".repeat(200_000), "[".repeat(200_000), "{".repeat(200_000), "`${".repeat(200_000), "f(".repeat(100_000)]
    {
        let refused = compiled(bomb).expect_err("refused");
        assert!(refused.starts_with("The code nests too deep to be compiled : "), "{refused}");
    }
}

#[test]
fn what_no_stack_has_room_for_is_refused_in_words() {
    // A megabyte and a half of `!` : more levels than the tallest stack has room for.
    let refused = compiled("!".repeat(1_500_000)).expect_err("refused");
    assert!(
        refused.starts_with(
            "The code nests too deep to be compiled : about 1500000 levels inside each other, the most is "
        ),
        "{refused}"
    );
}

#[test]
fn marked_code_has_room_too() {
    // The marks put every value two levels deeper : `(__amAt(), value)`.
    let code = format!("module.exports = {{ name: 'a'{} }};", " + b.c".repeat(2000));
    let marked = on_a_worker(move || am_tsc::to_marked_javascript(&code)).expect("compiles");
    assert!(marked.code.contains("__amAt()"), "{}", &marked.code[..200]);
}

#[test]
fn a_name_which_nests_is_no_name() {
    for name in [
        "[".repeat(100_000),
        "{a".repeat(100_000),
        format!("a{}", "=[".repeat(50_000)),
        format!("{}a{}", "[".repeat(300), "]".repeat(300)),
    ] {
        assert!(!on_a_worker(move || am_parse::is_variable_name(&name)));
    }
    // A pattern is no name, however shallow ; a long name is one.
    assert!(!am_parse::is_variable_name("[a]"));
    assert!(am_parse::is_variable_name(&"a".repeat(10_000)));
}

#[test]
fn large_code_which_does_not_nest_compiles_where_it_is_asked() {
    // Fifty thousand statements, ten thousand entries of a list : a few levels deep.
    let statements = "export function f(a: number, b: number): number { return a + b * 2; }\n".repeat(2_000);
    assert!(am_parse::levels(&statements) < 32, "{}", am_parse::levels(&statements));
    let list = format!("export const list = [{}];", "{ id: 1, name: 'a', tags: ['x', 'y'] }, ".repeat(10_000));
    assert!(am_parse::levels(&list) < 32, "{}", am_parse::levels(&list));
    let made = compiled(list).expect("a long list");
    assert_eq!(made.matches("id: 1").count(), 10_000);
}
