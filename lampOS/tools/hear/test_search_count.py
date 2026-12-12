#!/usr/bin/env python3
"""Tests for search_count.py: run with `python3 -I test_search_count.py`."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import search_count  # noqa: E402

R = "lamp-voice second: request {r}: name words: {v} path={p} score={s} line={c} line_words={w} segment=none after_ms=0"
H = "lamp-voice second: request {r} heard: words 3, under 0.65: 1{rest}"


def hit(c, s):
    return f"; search 1: best {c} at {s} s"


JOURNAL = [
    # Called calls, hits 0.30-0.35 s after their best step: the lead.
    R.format(r=1, v="call", p="line", s="0.990", c="greeting_lamp", w=2),
    H.format(r=1, rest=hit("0.95", "0.80")),
    R.format(r=3, v="call", p="segment", s="0.970", c="other", w=3),
    H.format(r=3, rest=hit("0.90", "1.15")),
    # Refused, another name, 0.93: a hit in the window at 0.8.
    R.format(r=5, v="no call", p="no_path", s="0.930", c="greeting_another_name", w=2),
    H.format(r=5, rest=hit("0.80", "0.60")),
    # Refused, other, 0.95: a hit far out of the window.
    R.format(r=7, v="no call", p="no_path", s="0.950", c="other", w=1),
    H.format(r=7, rest=hit("0.99", "6.00")),
    # Refused, another name, 0.91: no hit.
    R.format(r=9, v="no call", p="no_path", s="0.910", c="greeting_another_name", w=3),
    H.format(r=9, rest="; search 1: no hit"),
    # Refused under 0.9, unsearched (no search part).
    R.format(r=11, v="no call", p="no_path", s="0.700", c="other", w=1),
    H.format(r=11, rest=""),
    # A question line with a hit (a false find).
    H.format(r=6, rest=hit("0.60", "0.20")),
    H.format(r=8, rest="; search 1: no hit"),
    # Shadow and late lines are not the rule.
    R.format(r=13, v="call", p="late", s="0.990", c="other", w=1),
]

CALLS = [
    {"clip": "a", "request": "1", "question": "2", "best_step_ms": "500"},
    {"clip": "b", "request": "3", "question": "4", "best_step_ms": "800"},
    {"clip": "c", "request": "5", "question": "6", "best_step_ms": "400"},
    {"clip": "d", "request": "7", "question": "8", "best_step_ms": "500"},
    {"clip": "e", "request": "9", "question": "", "best_step_ms": ""},
    {"clip": "f", "request": "11", "question": "", "best_step_ms": ""},
]


class SearchCount(unittest.TestCase):
    def setUp(self):
        self.rules, self.hits = search_count.journal_of(JOURNAL)

    def test_the_journal(self):
        self.assertEqual(self.hits[1], (0.95, 0.80))
        self.assertIsNone(self.hits[9])
        self.assertNotIn(11, self.hits)  # unsearched
        self.assertNotIn(13, self.rules)

    def test_the_lead_is_measured_on_called_calls(self):
        median, spread, n = search_count.lead_of(CALLS, self.rules, self.hits)
        self.assertEqual(n, 2)
        self.assertAlmostEqual(median, 0.325)
        self.assertAlmostEqual(spread, 0.05)

    def test_the_calls_table(self):
        lead = search_count.lead_of(CALLS, self.rules, self.hits)[0]
        rows = {row[0]: row[1:] for row in search_count.calls_table(CALLS, self.rules, self.hits, lead)}
        # n, taken 0.5/0.7/0.9, out of window, no hit, unsearched
        self.assertEqual(rows["refused >= 0.9: greeting_another_name"], (2, 1, 1, 0, 0, 1, 0))
        self.assertEqual(rows["refused >= 0.9: other"], (1, 0, 0, 0, 1, 0, 0))
        self.assertEqual(rows["refused < 0.9"], (1, 0, 0, 0, 0, 0, 1))
        self.assertEqual(rows["control: called calls"], (2, 2, 2, 2, 0, 0, 0))
        # Question lines 2, 4, 6, 8: 6 has a hit at 0.6; 2 and 4 unsearched.
        self.assertEqual(rows["control: question lines"], (4, 1, 0, 0, 0, 1, 2))

    def test_talk_opens_only_outside_the_window_on_lines_not_called(self):
        journal = [
            R.format(r=20, v="no call", p="no_path", s="0.400", c="other", w=5),
            H.format(r=20, rest=hit("0.75", "1.0")),
            R.format(r=21, v="no call", p="no_path", s="0.300", c="other", w=4),
            H.format(r=21, rest=hit("0.95", "0.5")),
            R.format(r=22, v="call", p="line", s="0.990", c="greeting_lamp", w=2),
            H.format(r=22, rest=hit("0.99", "0.3")),
        ]
        rules, hits = search_count.journal_of(journal)
        lines = [
            {"request": "20", "outside": "1", "near_lamp": "0"},
            {"request": "21", "outside": "0", "near_lamp": "1"},  # the window's
            {"request": "22", "outside": "1", "near_lamp": "0"},  # called
        ]
        self.assertEqual(
            search_count.talk_table(lines, rules, hits),
            [(0.5, 1, 0), (0.7, 1, 0), (0.9, 0, 0)],
        )

    def test_a_wide_lead_stops_the_window_test(self):
        journal = JOURNAL + [H.format(r=3, rest=hit("0.90", "1.15"))]
        wide = [dict(CALLS[0]), dict(CALLS[1], best_step_ms="100")]
        rules, hits = search_count.journal_of(journal)
        _, spread, _ = search_count.lead_of(wide, rules, hits)
        self.assertGreater(spread, search_count.SPREAD_MOST)


if __name__ == "__main__":
    unittest.main()
