#!/usr/bin/env python3
"""Tests for miss_causes.py: run with `python3 -I test_miss_causes.py`."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import miss_causes  # noqa: E402

J = "lamp-voice second: request {r}: name words: {v} path={p} score={s} line={c} line_words={w} segment=none after_ms=0"
JOURNAL = [
    J.format(r=1, v="call", p="line_high", s="0.950", c="other", w=3),
    J.format(r=2, v="no call", p="no_path", s="0.931", c="greeting_another_name", w=2),
    J.format(r=3, v="no call", p="no_path", s="0.861", c="other", w=1),
    "lamp-voice second: request 4: name words: a bare call refused on its 1 word(s) at 0.920, 30000 ms since the last line with words: not answered",
    J.format(r=4, v="no call", p="no_path", s="0.920", c="other", w=1),
    "lamp-voice second: request 5: the question of a refused bare call, begun 3800 ms after it (#9697)",
    J.format(r=6, v="call", p="line", s="0.990", c="greeting_lamp", w=2),
    J.format(r=8, v="call", p="segment", s="0.970", c="other", w=4),
    "lamp-voice second: request 9: name words: a bare call refused on its 2 word(s) at 0.940, no line with words before it kept: not answered",
    J.format(r=9, v="no call", p="no_path", s="0.940", c="other", w=2),
    J.format(r=10, v="call", p="line", s="0.990", c="greeting_lamp", w=2) + " shadow ",
    J.format(r=11, v="no call", p="late", s="0.990", c="other", w=2),
]


def table(*rows):
    return {clip: {"clip": clip, "request": str(r), "heard": str(h)} for clip, r, h in rows}


class MissCauses(unittest.TestCase):
    def setUp(self):
        self.rules, self.kept, self.questions = miss_causes.journal_of(JOURNAL)

    def rows(self, now, before):
        got = miss_causes.rows_of(now, before, self.rules, self.kept, self.questions)
        return {row[0]: row for row in got}

    def test_changes_and_causes(self):
        now = table(
            ("a", 1, 1), ("b", 2, 0), ("c", 3, 0), ("d", 4, 1), ("e", 6, 1),
            ("f", 7, 0), ("g", 8, 0), ("h", 9, 0),
        )
        before = table(
            ("a", 1, 0), ("b", 2, 1), ("c", 3, 0), ("d", 4, 0), ("e", 6, 1),
            ("f", 7, 0), ("g", 8, 1),
        )
        rows = self.rows(now, before)
        self.assertEqual(rows["a"][3:5], ("recovered", "line_high"))
        self.assertEqual(rows["b"][3], "lost")
        self.assertEqual(rows["b"][8], "refused_words_greeting_another_name")
        self.assertEqual(rows["c"][3], "missed")
        self.assertEqual(rows["c"][8], "under_0.9_other")
        self.assertEqual(rows["d"][3:5], ("recovered", "carried"))
        self.assertEqual(rows["e"][3:5], ("heard", "line"))
        self.assertEqual(rows["f"][8], "no_rule_line")
        self.assertEqual(rows["g"][8], "called_not_answered")
        # Kept as a bare call, no question after it; not played before.
        self.assertEqual(rows["h"][1], "")
        self.assertEqual(rows["h"][8], "kept_bare_no_question")

    def test_a_question_far_later_is_not_this_calls(self):
        journal = JOURNAL + [
            "lamp-voice second: request 40: the question of a refused bare call, begun 3800 ms after it (#9697)"
        ]
        rules, kept, questions = miss_causes.journal_of(journal)
        self.assertEqual(miss_causes.cause_of(9, rules, kept, questions), "kept_bare_no_question")

    def test_shadow_and_late_lines_are_not_the_rule(self):
        self.assertNotIn(10, self.rules)
        self.assertNotIn(11, self.rules)


if __name__ == "__main__":
    unittest.main()
