#!/usr/bin/env python3
"""Tests for gate_trade.py. Run: python3 -I test_gate_trade.py"""

import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gate_trade  # noqa: E402

HEAD = "side\tgate\tlen_ms\tface\tgap_ms\n"


def run(text):
    with tempfile.TemporaryDirectory() as d:
        p = os.path.join(d, "lines.tsv")
        with open(p, "w") as f:
            f.write(text)
        out = io.StringIO()
        with redirect_stdout(out):
            gate_trade.main([p])
        return out.getvalue()


class GateTrade(unittest.TestCase):
    ROWS = (
        HEAD
        # Room: one held today, one let out, three unprinted (not turned
        # and long, turned and short, turned and long).
        + "room\theld\t900\tunknown\t1000\n"
        + "room\tlet_out\t900\tturned\t1000\n"
        + "room\tno_own_print\t1500\tnot_turned\t2000\n"
        + "room\tno_own_print\t400\tturned\t3000\n"
        + "room\tcaller_not_come\t1500\tturned\t500\n"
        # Wanted: one let out, one unprinted short and turned.
        + "wanted\tlet_out\t1200\tturned\t800\n"
        + "wanted\tno_own_print\t450\tturned\t900\n"
    )

    def test_today_holds_only_what_the_gate_held(self):
        self.assertIn("RULE\ttoday\troom_held=1/5 (20%)\twanted_lost=0/2 (0%)", run(self.ROWS))

    def test_each_candidate_counts_both_sides(self):
        out = run(self.ROWS)
        self.assertIn("RULE\tunprinted_not_turned\troom_held=2/5 (40%)\twanted_lost=0/2 (0%)", out)
        self.assertIn("RULE\tunprinted_short\troom_held=2/5 (40%)\twanted_lost=1/2 (50%)", out)
        self.assertIn("RULE\tunprinted_either\troom_held=3/5 (60%)\twanted_lost=1/2 (50%)", out)
        self.assertIn("RULE\tunprinted_all\troom_held=4/5 (80%)\twanted_lost=1/2 (50%)", out)

    def test_the_gates_outcomes_are_tabled_per_side(self):
        out = run(self.ROWS)
        self.assertIn("room:no_own_print=2", out)
        self.assertIn("room:caller_not_come=1", out)
        self.assertIn("wanted:let_out=1", out)

    def test_no_wanted_lines_shows_a_dash(self):
        out = run(HEAD + "room\tno_prints\t900\tnot_turned\t100\n")
        self.assertIn("wanted_lost=0/0 (-)", out)


if __name__ == "__main__":
    unittest.main()
