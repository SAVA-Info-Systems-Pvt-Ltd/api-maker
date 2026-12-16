//! Room on the stack for code which nests deep.
//!
//! The compiler reads code and rewrites it by walking it : a bracket inside another, a `!` before another, a `+`
//! after another is one more call inside the calls before it, on the stack of the thread. Code which nests a few
//! thousand times ends the stack of a worker (2 MiB), and with it the process : a panic is caught, the end of a
//! stack is not. Four kilobytes of `(` would do, and so does code somebody wrote in good faith (a text put together
//! from three thousand pieces with `+`).
//!
//! So code is compiled where there is room for it. [`nesting`] says how deep a text can nest at most, without walking
//! it, and [`with_room`] runs the compiler on a thread whose stack is tall enough for that ; code which would need
//! more than [`MOST_STACK`] is refused, in words. The compiler runs in the program `am_tools` (`am-tsc`) ; the parser
//! the server reads code with walks it the same way (`lean`, the security report), with the same room.
//!
//! Brackets inside brackets are refused beyond [`MOST_BRACKETS`], as lists inside lists are in JSON
//! ([`am_value::json::MAX_DEPTH`]) : nobody writes them, the compiler takes the most stack for them, and it prints
//! each level four columns further in (twenty thousand `[` are 1.6 GB of JavaScript).

/// What a stack is given for each level code can nest, in bytes. Measured on 2026-10-10 in a build which is not
/// optimised, the compiler took 1.5 kB a level at its worst (an arrow function which gives an arrow function), and
/// less than 0.8 kB for everything else which nests without brackets : `crates/am-tsc/tests/deep_code.rs` compiles
/// each of them. That build was of cranelift : the same build of LLVM (the tests with
/// `CARGO_PROFILE_DEV_CODEGEN_BACKEND=llvm`, a
/// `fast` server of stable Rust) takes more, and overflowed 4 kB a level and 8 kB a bracket (2026-10-18). It passes
/// with half again as much : this is twice, for room.
const PER_LEVEL: usize = 8 * 1024;
/// What a stack is given for each bracket inside another, in bytes, on top of its levels : the compiler took up to
/// 6 kB for one (an arrow function with a body in braces inside another), more in the build of LLVM above.
const PER_BRACKET: usize = 16 * 1024;
/// The levels and the brackets the thread which asks has room for itself : code which nests no deeper is compiled
/// where it is asked.
const HERE: usize = 256;
const BRACKETS_HERE: usize = 16;
/// What a stack has besides the levels of its code.
const FLOOR: usize = 1 << 20;
/// The tallest stack code is compiled on : what can nest deeper is refused. Nothing of a stack is used before it is
/// reached, so a tall one costs nothing while code does not nest that deep.
pub const MOST_STACK: usize = 1 << 30;
/// The most brackets inside each other (`(`, `[`, `{`, the `${` of a template) code is compiled with.
pub const MOST_BRACKETS: usize = 512;

/// How deep code can nest ([`nesting`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nesting {
    /// The most tokens which can stand inside each other.
    pub levels: usize,
    /// The most brackets which stand inside each other.
    pub brackets: usize,
}

/// What is open, and counts what stands in it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Open {
    Round,
    Square,
    Curly,
    /// The `${` of a template : its `}` gives the template the word again.
    Template,
}

/// What stands in something open since the last token after which code starts anew.
#[derive(Clone, Copy)]
struct Run {
    open: Open,
    tokens: usize,
    /// The `<` which are not closed : between `<` and `>` a comma may stand inside what nests (`A<B, A<B, …>>`).
    angles: usize,
    /// A statement which takes another one without braces started (`if (a) if (b) …`) : it goes on over a comma.
    statement: bool,
}

impl Run {
    const fn of(open: Open) -> Self {
        Self { open, tokens: 0, angles: 0, statement: false }
    }
}

/// The walk of [`levels`] : where it is, and what it counted.
struct Walk<'a> {
    bytes: &'a [u8],
    at: usize,
    runs: Vec<Run>,
    /// The tokens of every run which is open : how deep the token under the walk can stand.
    total: usize,
    most: usize,
    /// The most brackets which were open at a time.
    brackets: usize,
    /// Whether a `/` here can only open a regular expression : the token before takes a value after it.
    regex_next: bool,
    /// Up to here the walk does not know how the compiler reads the code (a `/` which divides, or opens a regular
    /// expression) : nothing starts anew, nothing is skipped, and nothing which was open before is closed.
    unsure_until: usize,
    /// What was open where the walk stopped being sure.
    unsure_floor: usize,
    /// The line a `/` was last looked at on : where it ends, and whether a template or a comment of several lines
    /// may begin on it. Looked at once a line, however many `/` it has.
    line: (usize, bool),
}

/// How deep `code` can nest, at most : every token counts as one level inside the tokens before it, in what is open
/// (brackets, the `${` of a template), until a token after which code starts anew : a comma, a semicolon. A list of a
/// hundred thousand numbers is a few levels deep by this count, a hundred thousand `(` are a hundred thousand.
///
/// The count is not less than the compiler nests, and often more : a `;` or a `,` starts anew only where the walk
/// is sure to read as the compiler reads (not in a text, a comment or a regular expression, and not where a `/` may
/// open one or divide), a comma not between a `<` and its `>` nor after an `if` without braces, a semicolon not
/// before an `else`. Where the walk is not sure it counts on.
#[must_use]
pub fn levels(code: &str) -> usize {
    nesting(code).levels
}

/// [`levels`], and how many brackets stand inside each other.
#[must_use]
pub fn nesting(code: &str) -> Nesting {
    let mut walk = Walk {
        bytes: code.as_bytes(),
        at: 0,
        runs: vec![Run::of(Open::Curly)],
        total: 0,
        most: 0,
        brackets: 0,
        regex_next: true,
        unsure_until: 0,
        unsure_floor: 0,
        line: (0, false),
    };
    walk.code();
    Nesting { levels: walk.most, brackets: walk.brackets }
}

impl Walk<'_> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.at + ahead).copied()
    }

    /// One more token in what is open.
    fn token(&mut self) {
        if let Some(run) = self.runs.last_mut() {
            run.tokens += 1;
        }
        self.total += 1;
        self.most = self.most.max(self.total);
    }

    fn is_sure(&self) -> bool {
        self.at >= self.unsure_until
    }

    /// The walk is not sure before `until`.
    fn unsure(&mut self, until: usize) {
        if self.is_sure() {
            self.unsure_floor = self.runs.len();
        }
        self.unsure_until = self.unsure_until.max(until);
    }

    /// What follows starts anew in what is open : it stands beside what came before, not inside it.
    fn anew(&mut self) {
        if let Some(run) = self.runs.last_mut() {
            self.total -= run.tokens;
            *run = Run::of(run.open);
        }
    }

    fn open(&mut self, open: Open) {
        self.token();
        self.runs.push(Run::of(open));
        self.brackets = self.brackets.max(self.runs.len() - 1);
    }

    /// Closes what is open, when it is what `open` closes : whether it was. What closes something else is code the
    /// compiler refuses, or code the walk reads another way : it stays open, and nothing starts anew after it.
    fn close(&mut self, open: Open) -> bool {
        let below_floor = !self.is_sure() && self.runs.len() <= self.unsure_floor;
        match self.runs.last() {
            Some(run) if run.open == open && self.runs.len() > 1 && !below_floor => {
                self.total -= run.tokens;
                self.runs.pop();
                true
            }
            _ => {
                self.token();
                self.unsure(usize::MAX);
                false
            }
        }
    }

    /// Code, to its end.
    fn code(&mut self) {
        while let Some(byte) = self.peek(0) {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c => self.at += 1,
                b'/' if self.is_sure() && self.peek(1) == Some(b'/') => self.line_comment(),
                b'/' if self.is_sure() && self.peek(1) == Some(b'*') => self.block_comment(),
                b'/' => self.slash(),
                b'\'' | b'"' if self.is_sure() => self.text(byte),
                b'`' if self.is_sure() => {
                    self.at += 1;
                    self.template();
                }
                b'(' | b'[' | b'{' => {
                    self.open(match byte {
                        b'(' => Open::Round,
                        b'[' => Open::Square,
                        _ => Open::Curly,
                    });
                    self.at += 1;
                    self.regex_next = true;
                }
                b')' | b']' => {
                    self.close(if byte == b')' { Open::Round } else { Open::Square });
                    self.at += 1;
                    self.regex_next = false;
                }
                b'}' => {
                    self.at += 1;
                    if self.is_sure()
                        && self.runs.len() > 1
                        && self.runs.last().is_some_and(|run| run.open == Open::Template)
                    {
                        self.close(Open::Template);
                        self.template();
                    } else {
                        // What stands after a `}` and begins with a word which goes on with nothing is a statement,
                        // or a member, of its own : `function a() {} function b() {}`, the methods of a class.
                        if self.close(Open::Curly) && self.is_sure() && self.word_of_its_own_follows() {
                            self.anew();
                        }
                        // The end of a block, after which a `/` opens a regular expression, or of an object, which
                        // it divides.
                        self.regex_next = false;
                    }
                }
                b',' => {
                    if self.is_sure() && self.runs.last().is_some_and(|run| run.angles == 0 && !run.statement) {
                        self.anew();
                    } else {
                        self.token();
                    }
                    self.at += 1;
                    self.regex_next = true;
                }
                b';' => {
                    self.at += 1;
                    if self.is_sure() && !self.else_follows() {
                        self.anew();
                    } else {
                        self.token();
                    }
                    self.regex_next = true;
                }
                b'<' => {
                    self.token();
                    // `<=` compares ; any other `<` may open the types of a call.
                    if self.peek(1) != Some(b'=')
                        && let Some(run) = self.runs.last_mut()
                    {
                        run.angles += 1;
                    }
                    self.at += 1;
                    self.regex_next = true;
                }
                b'>' => {
                    self.token();
                    if let Some(run) = self.runs.last_mut() {
                        run.angles = run.angles.saturating_sub(1);
                    }
                    self.at += 1;
                    // The end of the types of a call (`f<T> / 2`), or a comparison (`a > /b/`).
                    self.regex_next = false;
                }
                b'=' | b':' | b'?' | b'&' | b'|' | b'^' | b'~' | b'%' | b'*' => {
                    self.token();
                    self.at += 1;
                    self.regex_next = true;
                }
                _ if is_word(byte) => {
                    let start = self.at;
                    while self.peek(0).is_some_and(is_word) {
                        self.at += 1;
                    }
                    self.token();
                    if matches!(&self.bytes[start..self.at], b"if" | b"else" | b"for" | b"while" | b"do" | b"with")
                        && let Some(run) = self.runs.last_mut()
                    {
                        run.statement = true;
                    }
                    // A name, a number, or a word of the language after which a value follows (`return /a/`) : the
                    // walk does not tell them apart.
                    self.regex_next = false;
                }
                // `+ - ! . @ # \`, a quote where the walk is not sure, and what is no code at all. After `++` and
                // after the `!` of TypeScript a `/` divides.
                _ => {
                    self.token();
                    self.at += 1;
                    self.regex_next = false;
                }
            }
        }
    }

    /// Whether the next token is a word which does not go on with what stands before it : not `else`, `catch`,
    /// `finally` and the `while` of a `do`, which belong to the statement before them, and not a word which stands
    /// between two values or two types (`instanceof`, `as`, `extends`…).
    fn word_of_its_own_follows(&self) -> bool {
        let mut at = self.at;
        while matches!(self.bytes.get(at), Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)) {
            at += 1;
        }
        let start = at;
        while self.bytes.get(at).copied().is_some_and(is_word) {
            at += 1;
        }
        let word = self.bytes.get(start..at).unwrap_or_default();
        // A letter which is no letter of ASCII may be a space of another kind : the walk does not know what follows.
        if word.is_empty() || word.iter().any(|byte| *byte >= 0x80) {
            return false;
        }
        !matches!(
            word,
            b"else"
                | b"catch"
                | b"finally"
                | b"while"
                | b"instanceof"
                | b"in"
                | b"of"
                | b"as"
                | b"satisfies"
                | b"extends"
                | b"implements"
                | b"is"
                | b"from"
        )
    }

    /// Whether the next word is `else` : the `if` before the semicolon goes on.
    fn else_follows(&self) -> bool {
        let mut at = self.at;
        loop {
            match self.bytes.get(at) {
                Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) => at += 1,
                // A comment between the two : the walk does not look through it.
                Some(b'/') => return matches!(self.bytes.get(at + 1), Some(b'/' | b'*')),
                Some(b'e') => {
                    return self.bytes.get(at..at + 4) == Some(b"else")
                        && !self.bytes.get(at + 4).copied().is_some_and(is_word);
                }
                // A letter which is no letter of ASCII may be a space of another kind : the walk does not know.
                Some(byte) => return *byte >= 0x80,
                None => return false,
            }
        }
    }

    /// Where the line the walk is on ends.
    fn line_end(&self, from: usize) -> usize {
        let rest = self.bytes.get(from..).unwrap_or_default();
        rest.iter().position(|byte| matches!(byte, b'\n' | b'\r')).map_or(self.bytes.len(), |length| from + length)
    }

    fn line_comment(&mut self) {
        while let Some(byte) = self.peek(0) {
            // The line also ends at U+2028 and U+2029 (`e2 80 a8`, `e2 80 a9`).
            if byte == b'\n'
                || byte == b'\r'
                || (byte == 0xe2 && self.peek(1) == Some(0x80) && matches!(self.peek(2), Some(0xa8 | 0xa9)))
            {
                return;
            }
            self.at += 1;
        }
    }

    fn block_comment(&mut self) {
        self.at += 2;
        while let Some(byte) = self.peek(0) {
            if byte == b'*' && self.peek(1) == Some(b'/') {
                self.at += 2;
                return;
            }
            self.at += 1;
        }
    }

    /// A text between quotes : one token. A text which does not end on its line is no text for the compiler.
    fn text(&mut self, quote: u8) {
        self.token();
        self.at += 1;
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'\\' => {
                    // What follows is part of the text, a line break too (`\` before CR LF hides both).
                    if self.peek(0) == Some(b'\r') && self.peek(1) == Some(b'\n') {
                        self.at += 1;
                    }
                    self.at += 1;
                }
                b'\n' | b'\r' => {
                    self.unsure(usize::MAX);
                    break;
                }
                _ if byte == quote => break,
                _ => {}
            }
        }
        self.regex_next = false;
    }

    /// The text of a template, from after its `` ` `` or after the `}` of a `${` : to its end, or to the next `${`,
    /// whose code the walk goes on with.
    fn template(&mut self) {
        self.token();
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'\\' => self.at += 1,
                b'`' => {
                    self.regex_next = false;
                    return;
                }
                b'$' if self.peek(0) == Some(b'{') => {
                    self.at += 1;
                    self.open(Open::Template);
                    self.regex_next = true;
                    return;
                }
                _ => {}
            }
        }
        // A template which does not end.
        self.unsure(usize::MAX);
    }

    /// A `/` which opens no comment.
    ///
    /// Where only a value can follow, it opens a regular expression : the walk goes on after it. Elsewhere it
    /// divides, or opens a regular expression after all (`if (a) /b/.test(c)`) : when its line has no `/` which could
    /// close one, it divides. When it has, the walk is not sure up to where both readings are code again : that `/`,
    /// or the end of the line when a quote stands before it or another `/` after it (a text or a comment may go
    /// on from there), or the end of the code when a template or a comment of several lines may have begun.
    fn slash(&mut self) {
        self.token();
        let end = self.regex_end();
        if self.is_sure() && self.regex_next {
            match end {
                Some(end) => {
                    self.at = end;
                    while self.peek(0).is_some_and(is_word) {
                        self.at += 1;
                    }
                    self.regex_next = false;
                }
                // No regular expression ends on this line : the compiler refuses the code.
                None => {
                    self.unsure(usize::MAX);
                    self.at += 1;
                }
            }
            return;
        }
        // Not sure to the end of the code already : nothing to find out.
        if self.unsure_until == usize::MAX {
            self.at += 1;
            self.regex_next = false;
            return;
        }
        let Some(end) = end else {
            // Nothing could close a regular expression : a division, after which a value follows.
            self.at += 1;
            self.regex_next = self.is_sure();
            return;
        };
        if self.at >= self.line.0 {
            let line_end = self.line_end(self.at);
            let line = self.bytes.get(self.at..line_end).unwrap_or_default();
            self.line = (line_end, line.contains(&b'`') || line.windows(2).any(|pair| pair == b"/*"));
        }
        let (line_end, several_lines) = self.line;
        let span = self.bytes.get(self.at..end).unwrap_or_default();
        let until = if several_lines {
            usize::MAX
        } else if span.iter().any(|byte| matches!(byte, b'\'' | b'"')) || self.bytes.get(end) == Some(&b'/') {
            // A text may go on over the end of its line, after a `\`.
            let mut until = line_end;
            while until > 0 && until < self.bytes.len() && self.bytes.get(until - 1) == Some(&b'\\') {
                let next = until
                    + if self.bytes.get(until) == Some(&b'\r') && self.bytes.get(until + 1) == Some(&b'\n') {
                        2
                    } else {
                        1
                    };
                until = self.line_end(next);
            }
            until
        } else {
            end
        };
        self.unsure(until);
        self.at += 1;
        self.regex_next = false;
    }

    /// Where the regular expression which opens here ends, after its closing `/` : `None` when its line ends first.
    fn regex_end(&self) -> Option<usize> {
        let mut at = self.at + 1;
        let mut in_class = false;
        loop {
            match *self.bytes.get(at)? {
                b'\n' | b'\r' => return None,
                b'\\' => at += 1,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => return Some(at + 1),
                _ => {}
            }
            at += 1;
        }
    }
}

/// A byte of a name or of a number : letters, digits, `_`, `$`, and every byte of a letter which is no ASCII.
const fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$' || byte >= 0x80
}

/// Runs `work`, which compiles `code`, where the stack has room for it : here when the code nests little, else on a
/// thread of its own with a stack as tall as the code can nest.
///
/// # Errors
///
/// For code whose brackets nest deeper than [`MOST_BRACKETS`], or which can nest deeper than a stack of
/// [`MOST_STACK`] has room for, and when the system gives no thread.
pub fn with_room<T: Send>(code: &str, work: impl FnOnce() -> T + Send) -> Result<T, String> {
    with_room_for(code, 1, work)
}

/// [`with_room`], with `times` the room : for work which makes the code deeper before it walks it (the marks of
/// `am_tsc::to_marked_javascript`), or which walks it with larger steps than the compiler does.
///
/// # Errors
///
/// As [`with_room`].
pub fn with_room_for<T: Send>(code: &str, times: usize, work: impl FnOnce() -> T + Send) -> Result<T, String> {
    room_for(nesting(code), times.max(1), work)
}

fn room_for<T: Send>(nesting: Nesting, times: usize, work: impl FnOnce() -> T + Send) -> Result<T, String> {
    if nesting.brackets > MOST_BRACKETS {
        return Err(format!(
            "The code nests too deep to be compiled : {} brackets inside each other, the most is {MOST_BRACKETS}.",
            nesting.brackets
        ));
    }
    let (levels, brackets) = (nesting.levels.saturating_mul(times), nesting.brackets.saturating_mul(times));
    if levels <= HERE && brackets <= BRACKETS_HERE {
        return Ok(work());
    }
    let stack =
        FLOOR.saturating_add(levels.saturating_mul(PER_LEVEL)).saturating_add(brackets.saturating_mul(PER_BRACKET));
    if stack > MOST_STACK {
        let most = (MOST_STACK - FLOOR) / PER_LEVEL / times.max(1);
        return Err(format!(
            "The code nests too deep to be compiled : about {} levels inside each other, the most is {most}.",
            nesting.levels
        ));
    }
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .name("am-tsc-deep".to_owned())
            .stack_size(stack)
            .spawn_scoped(scope, work)
            .map_err(|error| format!("The code nests deep (about {levels} levels), and the system gives no thread to compile it on : {error}"))?;
        // A panic of the work is the panic of who asked for it.
        thread.join().map_err(|panic| std::panic::resume_unwind(panic))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stands_side_by_side_is_a_few_levels() {
        // A list, however long, is as deep as its deepest item.
        let list = format!("const list = [{}];", "1, ".repeat(100_000));
        assert!(levels(&list) < 10, "{}", levels(&list));
        let statements = "let a = f(1, 2);\n".repeat(50_000);
        assert!(levels(&statements) < 10, "{}", levels(&statements));
        let object = format!("module.exports = {{ {} }};", "name: { first: 'a', last: [1, 2] }, ".repeat(20_000));
        assert!(levels(&object) < 16, "{}", levels(&object));
        // What stands in a text, a comment or a regular expression is no code.
        let quiet = format!(
            "const a = '{}'; // {}\n/* {} */ const b = /{}/g, c = `{}`;",
            "(".repeat(9000),
            "[".repeat(9000),
            "{".repeat(9000),
            "\\(".repeat(9000),
            "((".repeat(9000)
        );
        assert!(levels(&quiet) < 12, "{}", levels(&quiet));
        // Functions and classes one after the other, and the methods of a class, without a semicolon between them.
        let functions = "export function f(a: number, b: number): number { return a + b * 2 }\n".repeat(20_000);
        assert!(levels(&functions) < 24, "{}", levels(&functions));
        let class =
            format!("class A {{ {} }}", "get a() { return 1 } static async b(c: string) { await c } ".repeat(10_000));
        assert!(levels(&class) < 24, "{}", levels(&class));
        let blocks =
            "if (a) { b() } else { c() }\nfor (const d of e) { f(d) }\ntry { g() } catch { h() } finally { i() }\n"
                .repeat(10_000);
        assert!(levels(&blocks) < 40, "{}", levels(&blocks));
        // A division is a division where nothing could close a regular expression.
        let sums = "total = count / 2;\nlet half = (a + b) / 2,\n    third = c / 3;\n".repeat(20_000);
        assert!(levels(&sums) < 12, "{}", levels(&sums));
        // Two on a line may be a regular expression : the walk is sure again after the second.
        let ratios = "ratio = a / b + c / d;\n".repeat(20_000);
        assert!(levels(&ratios) < 16, "{}", levels(&ratios));
    }

    #[test]
    fn what_stands_inside_each_other_is_counted() {
        let deep = |piece: &str, close: &str, depth: usize| {
            format!("const a = {}1{};", piece.repeat(depth), close.repeat(depth))
        };
        for (piece, close) in [
            ("(", ")"),
            ("[", "]"),
            ("{a:", "}"),
            ("f(", ")"),
            ("!", ""),
            ("-", ""),
            ("typeof ", ""),
            ("await ", ""),
            ("() => ", ""),
            ("`${", "}`"),
            ("a ? b : ", ""),
            ("x = ", ""),
        ] {
            assert!(levels(&deep(piece, close, 5000)) >= 5000, "{piece} : {}", levels(&deep(piece, close, 5000)));
        }
        // After another : a sum, a chain of members and of calls, the types of TypeScript, statements without braces.
        for code in [
            format!("const a = 1{};", " + 1".repeat(5000)),
            format!("const a = b{};", ".c".repeat(5000)),
            format!("const a = b{};", "(1)".repeat(5000)),
            format!("const a = b{};", "[0]".repeat(5000)),
            format!("const a = b{};", "!".repeat(5000)),
            format!("let a: {}number{};", "Array<".repeat(5000), ">".repeat(5000)),
            format!("let a: {}number{};", "Map<string, ".repeat(5000), ">".repeat(5000)),
            format!("let a: number{};", "[]".repeat(5000)),
            format!("{}x();", "if (a) ".repeat(5000)),
            format!("{}x();", "for (;;) ".repeat(5000)),
            format!("{}x();", "label: ".repeat(5000)),
            format!("if (a) x();{}", " else if (a) x();".repeat(5000)),
            format!("if (a) {{ x(); }}{}", " else if (a) { x(); }".repeat(5000)),
            // What goes on over a comma : a statement without braces.
            format!("{}x(), {}1{};", "if (a) ".repeat(2500), "(".repeat(2500), ")".repeat(2500)),
            // What goes on after a `}` : the `else` of an `if`, a type which is chosen by another.
            format!("if (a) {{ x() }}{}", " else if (a) { x() }".repeat(5000)),
            format!("type A = {}never;", "{ a: 1 } extends B ? C : ".repeat(5000)),
            format!("x = {}1;", "{} instanceof A && ".repeat(5000)),
            format!("do {{ }} while (a) {}", "do { } while (a) ".repeat(5000)),
        ] {
            assert!(levels(&code) >= 5000, "{} : {}", &code[..40], levels(&code));
        }
    }

    #[test]
    fn where_the_walk_is_not_sure_it_counts_on() {
        // A `/` which may divide or open a regular expression : what stands after it is counted either way.
        let division = format!("x = {{}} / {}1{} / 1;", "(".repeat(5000), ")".repeat(5000));
        assert!(levels(&division) >= 5000, "{}", levels(&division));
        let after_call = format!("x = f() /{}1{}/ 1;", "(".repeat(5000), ")".repeat(5000));
        assert!(levels(&after_call) >= 5000, "{}", levels(&after_call));
        // A regular expression the walk may take for a division : what follows it is not taken for its text, its
        // comment or its other half.
        for regex in ["/ /", "/'/", "/\"/", "/`/", "/a/*", "/[/*]/", "/)/", "/}/", "/]/"] {
            let code = format!("if (x) {regex}.test(y) + {}1{} / 1 // '`", "(".repeat(5000), ")".repeat(5000));
            assert!(levels(&code) >= 5000, "{regex} : {}", levels(&code));
        }
        // A `;` or a `,` in a regular expression the walk took for a division, in a text, in a comment : nothing anew.
        let regexes = format!("if (a) /;/.test(b); {}", "else if (a) /;/.test(b); ".repeat(5000));
        assert!(levels(&regexes) >= 5000, "{}", levels(&regexes));
        let quotes = format!("x = 1{};", " / \"/;\" + 1".repeat(5000));
        assert!(levels(&quotes) >= 5000, "{}", levels(&quotes));
        let continued = format!("x = 1{};", " / '/\\\n;' + 1".repeat(5000));
        assert!(levels(&continued) >= 5000, "{}", levels(&continued));
        let commented = format!("x = 1{};", " + /* ; , */ 1".repeat(5000));
        assert!(levels(&commented) >= 5000, "{}", levels(&commented));
        let in_text = format!("x = 1{};", " + ';,' + `;,${1};,` + 1".repeat(5000));
        assert!(levels(&in_text) >= 5000, "{}", levels(&in_text));
        let in_class = format!("x = 1{};", " / [/* ] ; */ 1] + 1".repeat(5000));
        assert!(levels(&in_class) >= 5000, "{}", levels(&in_class));
        // A comma between a `<` and its `>` may stand inside what nests.
        let types = format!("let a: {}number{};", "A<B, ".repeat(5000), ">".repeat(5000));
        assert!(levels(&types) >= 5000, "{}", levels(&types));
        // What the compiler refuses is counted to its end : a bracket which closes another, a text which does not end.
        for broken in [
            format!("f(]; {}", "x = !".repeat(5000)),
            format!("a = 'no end\n; {}", "!".repeat(5000)),
            format!("a = `${{b]`; {}", "!".repeat(5000)),
        ] {
            assert!(levels(&broken) >= 5000, "{} : {}", &broken[..12], levels(&broken));
        }
        // A template which does not end is text to its end : nothing nests in it.
        assert!(levels(&format!("a = `no end ; {}", "!(".repeat(5000))) < 8);
        // Nothing at all, and what is no code.
        assert_eq!(levels(""), 0);
        assert!(levels("\u{feff}\u{2028}é}])>,;'") < 12);
    }

    #[test]
    fn work_runs_where_there_is_room() {
        // Little nesting : where it is asked.
        let here = std::thread::current().id();
        assert_eq!(with_room("let a = 1;", || std::thread::current().id()), Ok(here));
        // Much : on a thread of its own, whose answer comes back.
        for deep in
            [format!("const a = {}1;", "!".repeat(2000)), format!("const a = {}1{};", "(".repeat(100), ")".repeat(100))]
        {
            let ran =
                with_room(&deep, || (std::thread::current().id(), std::thread::current().name().map(str::to_owned)));
            assert!(matches!(&ran, Ok((thread, Some(name))) if *thread != here && name == "am-tsc-deep"), "{ran:?}");
        }
        // Too much : refused, in words. Brackets as lists in JSON are, anything else by the room a stack has.
        let brackets = |depth: usize| format!("const a = {}1{};", "[".repeat(depth), "]".repeat(depth));
        assert_eq!(with_room(&brackets(MOST_BRACKETS), || 7), Ok(7));
        assert_eq!(
            with_room(&brackets(MOST_BRACKETS + 1), || ()),
            Err("The code nests too deep to be compiled : 513 brackets inside each other, the most is 512.".to_owned())
        );
        let most = (MOST_STACK - FLOOR) / PER_LEVEL;
        let refused = with_room(&"!".repeat(most + 1), || ()).expect_err("refused");
        assert_eq!(
            refused,
            format!(
                "The code nests too deep to be compiled : about {} levels inside each other, the most is {most}.",
                most + 1
            )
        );
    }

    #[test]
    fn brackets_are_counted_where_they_are_open() {
        let of = |code: &str| nesting(code).brackets;
        assert_eq!(of("f(a, [b, { c: `${d(1)}` }]);"), 5);
        assert_eq!(of("a(); b[0]; { c }"), 1);
        assert_eq!(of("a = '((((' + `[[`; b = /[(\\[{]/.source; // ((((\n/* {{{ */"), 0);
        assert_eq!(of(""), 0);
        // Ten thousand lists side by side are one deep ; one in the other, ten thousand.
        assert_eq!(of(&"[1],".repeat(10_000)), 1);
        assert_eq!(of(&"[".repeat(10_000)), 10_000);
    }

    #[test]
    fn a_panic_of_the_work_is_the_panic_of_who_asked() {
        let deep = "!".repeat(1000);
        let caught = std::panic::catch_unwind(|| with_room(&deep, || panic!("on purpose")));
        let panic = caught.expect_err("the panic comes back");
        assert_eq!(panic.downcast_ref::<&str>(), Some(&"on purpose"));
    }
}
