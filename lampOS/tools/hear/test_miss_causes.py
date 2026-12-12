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
        self.rules, self.kept, self.paired = miss_causes.journal_of(JOURNAL)

    def rows(self, now, before):
        got = miss_causes.rows_of(now, before, self.rules, self.kept, self.paired)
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
        self.assertEqual(rows["b"][8], "refused_words_no_path_greeting_another_name")
        self.assertEqual(rows["c"][3], "missed")
        self.assertEqual(rows["c"][8], "under_0.9_no_path_other")
        self.assertEqual(rows["d"][3:5], ("recovered", "carried"))
        self.assertEqual(rows["e"][3:5], ("heard", "line"))
        self.assertEqual(rows["f"][8], "no_rule_line")
        self.assertEqual(rows["g"][8], "called_not_answered")
        # Kept as a bare call, no question after it; not played before.
        self.assertEqual(rows["h"][1], "")
        self.assertEqual(rows["h"][8], "kept_bare_no_question")

    def test_only_the_bare_call_question_line_pairs(self):
        # A heard call's question (not a bare one) says nothing of request 9.
        journal = JOURNAL + [
            "lamp-voice second: request 12: begun 3800 ms after a call lamp-name heard that no line took, the first line with words since: the call's question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)"
        ]
        rules, kept, paired = miss_causes.journal_of(journal)
        self.assertEqual(miss_causes.cause_of(9, rules, kept, paired), "kept_bare_no_question")
        self.assertEqual(paired, {4: 5})

    def test_every_refusal_is_named_by_its_own_path(self):
        # Reviewer 1's P1: `ok_lamp` and `no_line` are refusals too.
        journal = [
            J.format(r=1, v="no call", p="ok_lamp", s="0.970", c="ok_lamp", w=2),
            J.format(r=2, v="no call", p="no_line", s="0.950", c="other", w=0),
            J.format(r=3, v="no call", p="ok_lamp", s="0.700", c="ok_lamp", w=2),
            J.format(r=4, v="no call", p="no_line", s="0.600", c="other", w=0),
            J.format(r=5, v="call", p="segment", s="0.960", c="other", w=3),
        ]
        rules, kept, paired = miss_causes.journal_of(journal)
        causes = [miss_causes.cause_of(r, rules, kept, paired) for r in range(1, 6)]
        self.assertEqual(
            causes,
            [
                "refused_words_ok_lamp_ok_lamp",
                "refused_words_no_line_other",
                "under_0.9_ok_lamp_ok_lamp",
                "under_0.9_no_line_other",
                "called_not_answered",
            ],
        )

    def test_no_steps_is_its_own_cause(self):
        # Reviewer 1's P2: `path=no_steps:` has no score; it is the model's side.
        journal = [
            "lamp-voice second: request 7: name words: no call path=no_steps: lamp-name said a hearing at its start and no step was read"
        ]
        rules, kept, paired = miss_causes.journal_of(journal)
        self.assertEqual(miss_causes.cause_of(7, rules, kept, paired), "no_steps")
        self.assertEqual(miss_causes.cause_of(8, rules, kept, paired), "no_rule_line")

    def test_a_kept_calls_question_after_a_gap_request_is_still_its(self):
        # Reviewer 1's P2: the question is whichever request takes it, not
        # always the next; one past the carry's 15 s, or after the next kept
        # call, is not this call's.
        journal = [
            "lamp-voice second: request 20: name words: a bare call refused on its 1 word(s) at 0.930, no line with words before it kept: not answered",
            J.format(r=20, v="no call", p="no_path", s="0.930", c="other", w=1),
            "lamp-voice second: request 22: the question of a refused bare call, begun 6200 ms after it (#9697)",
            "lamp-voice second: request 30: name words: a bare call refused on its 1 word(s) at 0.930, no line with words before it kept: not answered",
            "lamp-voice second: request 31: the question of a refused bare call, begun 16000 ms after it (#9697)",
            "lamp-voice second: request 40: name words: a bare call refused on its 1 word(s) at 0.930, no line with words before it kept: not answered",
            "lamp-voice second: request 41: name words: a bare call refused on its 1 word(s) at 0.930, no line with words before it kept: not answered",
            "lamp-voice second: request 43: the question of a refused bare call, begun 2000 ms after it (#9697)",
        ]
        rules, kept, paired = miss_causes.journal_of(journal)
        # 40 was overtaken by 41 before any question: only the newest waits.
        self.assertEqual(paired, {20: 22, 41: 43})
        self.assertEqual(miss_causes.path_of(20, rules, kept, paired), "carried")
        self.assertEqual(miss_causes.cause_of(30, rules, kept, paired), "no_rule_line")
        self.assertNotIn(30, paired)
        self.assertNotIn(40, paired)

    def test_shadow_and_late_lines_are_not_the_rule(self):
        self.assertNotIn(10, self.rules)
        self.assertNotIn(11, self.rules)


if __name__ == "__main__":
    unittest.main()
