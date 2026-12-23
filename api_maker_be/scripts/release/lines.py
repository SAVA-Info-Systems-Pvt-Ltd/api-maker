"""Where the lines of a Rust source stand in the copy a release compiles (scripts/release/snapshot.py).

A function of a program holds the numbers of its lines, for what it says when it panics (every `async fn` does). One line
more near the top of a file moves every function below it, so rustc compiles them all again, and each copy of them in
other files : three to four times what the change itself is (am-core, 23 Dec 2026).

So in the copy the lines which did not change stay where they were : lines taken away leave empty ones, and lines added
where there is no empty one stand behind the line above them, after the comment JOINED. That is the same code for the
compiler, which is checked here, word for word : a text which would be another one is not used. The price : the number a
panic says is the one of the copy, off by the lines which were added or taken away above it since the copy was made.
"""

import difflib
import re

# Between two lines of a source which stand on one line of the copy.
JOINED = "/*⏎*/"
# A change which adds more lines than this moves what is below it : its own functions keep lines of their own.
MOST_JOINED = 30

# What a line can not be cut in (literals), and what says nothing to the compiler (comments, but for the doc comments).
PARTS = re.compile(
    r"""(?P<doc> ///(?!/)[^\n]* | //![^\n]* )
      | (?P<comment> //[^\n]* )
      | (?P<block> /\* )
      | (?P<literal>
            \b[bc]?r(?P<hashes>\#*)" .*? "(?P=hashes)
          | " (?: [^"\\] | \\. )* "
          | ' (?: [^'\\\n] | \\ (?: x[0-9a-fA-F]{2} | u\{[0-9a-fA-F_]*\} | . ) ) '
        )""",
    re.VERBOSE | re.DOTALL,
)
BLOCK = re.compile(r"/\*|\*/")
# A doc comment written as what it is short for.
DOC = re.compile(r'(\s*)#(!?)\[doc = r(#*)"(.*)"\3\]')


def parts_of(text):
    """(kind, start, end) of the comments and the literals of a source : comment, doc, literal (a doc comment of the form
    /** */ too : it is left as it is)."""
    at = 0
    while found := PARTS.search(text, at):
        kind, start, at = found.lastgroup, found.start(), found.end()
        if kind == "block":
            depth = 1
            while depth and (edge := BLOCK.search(text, at)):
                depth += 1 if edge.group() == "/*" else -1
                at = edge.end()
            kind = "literal" if re.match(r"/\*(\*(?![*/])|!)", text[start : start + 4]) else "comment"
        yield kind, start, at


def raw(text):
    """<text> as a raw string of Rust."""
    hashes = "#" * max((len(run) for run in re.findall(r'"#*', text)), default=0)
    return f'r{hashes}"{text}"{hashes}'


def code_of(text):
    """What the compiler reads of a source : its words and its literals, without comments."""
    words, at = [], 0
    for kind, start, end in parts_of(text):
        words += text[at:start].split()
        if kind == "literal":
            words.append(text[start:end])
        elif kind == "doc":
            words += ["#![doc" if text[start + 2] == "!" else "#[doc", "=", raw(text[start + 3 : end]), "]"]
        at = end
    return words + text[at:].split()


class Line:
    """A line of a source : its text, where the comment it ends with begins (None : it has none), whether that is a doc
    comment, and whether it ends inside a literal or a comment, so that the next one can not stand behind it."""

    def __init__(self, text):
        self.text, self.comment, self.is_doc, self.goes_on = text, None, False, False

    def code(self):
        """Its text, without the comment it ends with."""
        return self.text if self.is_doc or self.comment is None else self.text[: self.comment].rstrip()

    def says_nothing(self):
        return not self.goes_on and not self.code().strip()

    def before_another(self):
        """Its text, for another one to stand behind it."""
        if not self.is_doc:
            return self.code()
        sign, said = self.text[self.comment + 2], self.text[self.comment + 3 :]
        return f"{self.text[: self.comment]}#{'!' if sign == '!' else ''}[doc = {raw(said)}]"


def lines_of(text):
    lines = [Line(line) for line in text.split("\n")]
    starts = [0]
    for line in lines:
        starts.append(starts[-1] + len(line.text) + 1)
    number = 0
    for kind, start, end in parts_of(text):
        while starts[number + 1] <= start:
            number += 1
        if text.startswith("//", start):
            lines[number].comment, lines[number].is_doc = start - starts[number], kind == "doc"
            continue
        while starts[number + 1] <= end:
            lines[number].goes_on = True
            number += 1
    return lines


def stay(before, text):
    """<text>, the lines of it which <before> has standing where they do there."""
    if before == text or code_of(before) == code_of(text):
        return before
    there, numbers = [], []
    for number, line in enumerate(lines_of(before)):
        for piece in line.code().split(JOINED):
            there.append(DOC.sub(lambda doc: f"{doc[1]}//{doc[2] or '/'}{doc[4]}", piece))
            numbers.append(number)
    lines = lines_of(text)
    stands = [None] * len(lines)
    same = difflib.SequenceMatcher(None, there, [line.code() for line in lines], False)
    for old, new, size in same.get_matching_blocks():
        stands[new : new + size] = numbers[old : old + size]

    made, last, moved, room, at = [], None, 0, 0, 0
    while at < len(lines):
        line = lines[at]
        if stands[at] is None:
            if at == 0 or stands[at - 1] is not None:
                # A change begins : the lines it has, and the empty ones there are for it before the next one which stays.
                end = next((later for later in range(at, len(lines)) if stands[later] is not None), len(lines))
                need = sum(not lines[each].says_nothing() for each in range(at, end))
                room = stands[end] + moved - len(made) if end < len(lines) else len(lines)
                if need - max(room, 0) > MOST_JOINED:
                    moved += need - room
                    room = need
            # Comments and empty lines only where there is a line for each one which follows.
            wanted = end - at if line.says_nothing() else need
            place = len(made) if room >= wanted and room > 0 else len(made) - 1
            need -= not line.says_nothing()
        else:
            place = stands[at] + moved
        if place >= len(made):
            made += [""] * (place - len(made)) + [line.text]
            last, room = line, room - 1
        elif not line.says_nothing():
            if made and last.says_nothing():
                made[-1] = line.text
            elif made and not lines[at - 1].goes_on:
                made[-1] = made[-1][: len(made[-1]) - len(last.text)] + last.before_another() + JOINED + line.text
            else:
                made.append(line.text)
                room -= 1
            last = line
        at += 1
    laid = "\n".join(made)
    return laid if code_of(laid) == code_of(text) else text
