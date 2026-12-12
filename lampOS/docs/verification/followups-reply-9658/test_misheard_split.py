import io
import json
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import misheard_split as m  # noqa: E402


class MisheardSplit(unittest.TestCase):
    def test_a_whole_line_has_no_wrong_words(self):
        self.assertEqual(m.split("What's the weather in Hanoi?", "what's the weather in hanoi"), [])

    def test_a_missing_last_word_is_last_and_missing(self):
        self.assertEqual(m.split("how tall is the eiffel tower", "how tall is the eiffel"),
                         [("last", "missing", "other")])

    def test_a_number_written_as_digits_is_format(self):
        self.assertEqual(m.split("add three eggs", "add 3 eggs"), [("middle", "changed", "number")])

    def test_a_word_heard_as_a_key_term_says_so(self):
        self.assertEqual(m.split("can you post the letter", "can you pause the letter"),
                         [("middle", "changed", "key_term")])

    def test_the_name_misheard_is_name(self):
        self.assertEqual(m.split("hey lamp what time is it", "hey palin what time is it"),
                         [("middle", "changed", "name")])

    def test_the_report_prints_codes_never_words(self):
        rows = [dict(id="q1", question="how tall is the eiffel tower", heard="how tall is the eiffel"),
                dict(id="q2", question="add three eggs", heard="add 3 eggs"),
                dict(id="q3", question="what's new", heard="what's new")]
        f = tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False)
        f.write("".join(json.dumps(r) + "\n" for r in rows))
        f.close()
        self.addCleanup(os.unlink, f.name)
        out = io.StringIO()
        with redirect_stdout(out):
            m.main(f.name)
        text = out.getvalue()
        self.assertIn("3 lines, 1 whole, 2 with a word or more off; 1 differ only in numbers (format), "
                      "1 only by a missing last word", text)
        self.assertIn("| q1 | 1 | last/missing/other |", text)
        for word in ("eiffel", "tower", "eggs", "three"):
            self.assertNotIn(word, text)


if __name__ == "__main__":
    unittest.main()
