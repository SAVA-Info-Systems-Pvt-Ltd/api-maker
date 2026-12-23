"""Tests of lines.py : python3 -m unittest scripts/release/test_lines.py (from the root of the repository). The lines which
did not change stay where they are, and the code is the same one."""

from __future__ import annotations

import sys
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import lines  # noqa: E402

SOURCE = '''//! Two functions.

/// Says one.
async fn one() -> &'static str {
    let said = "one"; // the first
    said
}

/// Says two.
async fn two() -> char {
    let end = '"';
    end
}
'''


class LinesTests(unittest.TestCase):
    def laid(self, before: str, text: str) -> str:
        """The text as it stands in the copy, which is the same code, and which the next release leaves as it is."""
        made = lines.stay(before, text)
        self.assertEqual(lines.code_of(made), lines.code_of(text))
        self.assertEqual(lines.stay(made, text), made)
        return made

    def line_of(self, text: str, words: str) -> int:
        return next(number for number, line in enumerate(text.split("\n"), 1) if words in line)

    def test_what_is_below_an_added_line_stays(self):
        text = SOURCE.replace("    said\n", '    let said = format!("{said}!");\n    let said = said.leak();\n    said\n')
        made = self.laid(SOURCE, text)
        self.assertNotEqual(self.line_of(text, "async fn two"), self.line_of(SOURCE, "async fn two"))
        for words in ("async fn one", "    said", "async fn two", "let end", "    end"):
            self.assertEqual(self.line_of(made, words), self.line_of(SOURCE, words), words)
        # They stand behind the line above them, without the comment it ended with.
        self.assertIn(
            '    let said = "one";/*⏎*/    let said = format!("{said}!");/*⏎*/    let said = said.leak();\n', made
        )

    def test_what_is_below_a_line_taken_away_stays(self):
        made = self.laid(SOURCE, SOURCE.replace("    said\n", ""))
        self.assertEqual(self.line_of(made, "async fn two"), self.line_of(SOURCE, "async fn two"))

    def test_another_comment_is_no_change(self):
        text = SOURCE.replace("the first", "the first one").replace("    end\n", "    // The end.\n\n    end\n")
        self.assertEqual(lines.stay(SOURCE, text), SOURCE)

    def test_a_doc_comment_stands_with_others_as_the_attribute_it_is(self):
        added = '/// Says "none".\n/// Never.\nfn none() {}\n\n'
        made = self.laid(SOURCE, SOURCE.replace("/// Says two.\n", added + "/// Says two.\n"))
        self.assertEqual(self.line_of(made, "/// Says two."), self.line_of(SOURCE, "/// Says two."))
        self.assertIn('#[doc = r#" Says "none"."#]/*⏎*/#[doc = r" Never."]/*⏎*/fn none() {}\n', made)

    def test_a_literal_of_more_lines_is_not_cut_and_what_is_far_enough_below_it_stays(self):
        text = SOURCE.replace("    said\n", '    print(r#"a\n// "b"\n\nc"#);\n    said\n')
        made = self.laid(SOURCE, text)
        self.assertIn('r#"a\n// "b"\n\nc"#);', made)
        roomy = SOURCE.replace("/// Says two.\n", "// One.\n// Two.\n// Three.\n// Four.\n/// Says two.\n")
        made = self.laid(roomy, roomy.replace("    said\n", '    print(r#"a\n// "b"\n\nc"#);\n    said\n'))
        self.assertEqual(self.line_of(made, "async fn two"), self.line_of(roomy, "async fn two"))

    def test_a_change_of_many_lines_keeps_lines_of_its_own(self):
        more = lines.MOST_JOINED + 1
        text = SOURCE.replace("    said\n", "    step();\n" * more + "    said\n")
        self.assertEqual(self.laid(SOURCE, text), text)
        # The next one stays where that one put it.
        after = text.replace("    end\n", "    step();\n    end\n")
        self.assertEqual(self.line_of(self.laid(text, after), "    end"), self.line_of(text, "    end"))

    def test_what_stands_behind_another_line_stays_when_something_else_changes(self):
        first = SOURCE.replace("    said\n", "    step();\n    said\n")
        made = self.laid(SOURCE, first)
        again = self.laid(made, first.replace("let end", "let the_end").replace("    end\n", "    the_end\n"))
        self.assertEqual(again.split("\n")[: self.line_of(made, "async fn two")], made.split("\n")[: self.line_of(made, "async fn two")])

    def test_a_text_which_is_another_code_is_not_used(self):
        text = SOURCE.replace("    said\n", "    step();\n    said\n")
        with mock.patch.object(lines, "JOINED", " + "):
            self.assertEqual(lines.stay(SOURCE, text), text)


if __name__ == "__main__":
    unittest.main()
