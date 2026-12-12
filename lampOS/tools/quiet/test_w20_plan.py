#!/usr/bin/env python3
"""Tests for w20_plan.py. Run: python3 -I test_w20_plan.py"""

import collections
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import w20_plan  # noqa: E402


class W20Plan(unittest.TestCase):
    def test_the_design_is_whole(self):
        rows = w20_plan.plan()
        self.assertEqual(len(rows), 36)
        cells = collections.Counter((r[1], r[2]) for r in rows)
        self.assertEqual(set(cells.values()), {6})
        # Each voice once per kind and gap.
        self.assertEqual(len({(r[1], r[2], r[3]) for r in rows}), 36)

    def test_s_is_the_callers_own_voice_and_o_cuts_are_used_once(self):
        rows = w20_plan.plan()
        for _, kind, _, v, call, room in rows:
            self.assertEqual(call, f"call_V{v}.wav")
            if kind == "S":
                self.assertEqual(room, f"S_V{v}.wav")
        o = [r[5] for r in rows if r[1] == "O"]
        self.assertEqual(sorted(o), sorted(f"O_{k}.wav" for k in range(1, 19)))

    def test_the_order_is_fixed(self):
        self.assertEqual(w20_plan.plan(), w20_plan.plan())
        self.assertEqual([r[0] for r in w20_plan.plan()], list(range(1, 37)))


if __name__ == "__main__":
    unittest.main()
