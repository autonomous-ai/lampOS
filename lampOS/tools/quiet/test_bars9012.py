#!/usr/bin/env python3
"""Tests for bars9012.py. Run: python3 -I test_bars9012.py"""

import io
import os
import sys
import tempfile
import unittest
import contextlib
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import bars9012  # noqa: E402

TH = "build\ttrial\tkind\tcall_start\tsaid_end\troom_start\troom_end\n"
LH = "build\tt\toutcome\tprinted\tcosine\n"


def run(trials, lines):
    with tempfile.TemporaryDirectory() as d:
        paths = []
        for name, text in (("trials", trials), ("lines", lines)):
            p = os.path.join(d, name + ".tsv")
            with open(p, "w") as f:
                f.write(text)
            paths.append(p)
        out = io.StringIO()
        with redirect_stdout(out):
            bars9012.main(paths)
        return out.getvalue()


class Bars9012(unittest.TestCase):
    def test_room_lines_left_alone_and_follow_ups_answered(self):
        trials = (
            TH
            + "G\t1\tO\t0\t5\t7\t15\n"
            + "G\t2\tF\t100\t105\t107\t110\n"
            + "G\t3\tF\t200\t205\t211\t214\n"
        )
        lines = (
            LH
            # Trial 1: three room lines, one answered.
            + "G\t8\theld\ty\t0.1\nG\t10\tanswered\ty\t0.35\nG\t12\theld\tn\t-\n"
            # Trials 2 and 3: the follow-ups, one answered, one held.
            + "G\t107.5\tanswered\ty\t0.6\nG\t211.2\theld\tn\t-\n"
        )
        out = run(trials, lines)
        self.assertIn("G\tbar1_left_alone\t2/3\t66.7%", out)
        self.assertIn("unprinted 1/1\tFAIL", out)
        self.assertIn("G\tbar2_answered\t1/2\t50.0%", out)
        self.assertIn("G\tBOTH\tFAIL", out)

    def test_a_chain_after_the_room_talk_counts_against_its_trial(self):
        trials = TH + "P\t1\tO\t0\t5\t7\t10\nP\t2\tO\t100\t105\t107\t110\n"
        # One room line held, then an answer at 20 s, after the room span
        # and before the next call: the chain's line counts.
        lines = LH + "P\t8\theld\tn\t-\nP\t20\tanswered\tn\t-\nP\t50\theld\tn\t-\nP\t108\theld\tn\t-\n"
        out = run(trials, lines)
        self.assertIn("P\tbar1_left_alone\t2/3\t66.7%", out)

    def test_a_void_trial_is_not_read_and_both_bars_can_pass(self):
        trials = (
            TH
            + "G\t1\tO\t0\t5\t7\t10\n"
            + "G\t2\tF\t100\t-\t107\t110\n"
            + "G\t3\tF\t200\t205\t207\t210\n"
        )
        lines = LH + "G\t8\theld\ty\t0.1\nG\t108\theld\ty\t0.7\nG\t207.5\tanswered\ty\t0.7\n"
        out = run(trials, lines)
        self.assertIn("G\tbar1_left_alone\t1/1\t100.0%", out)
        self.assertIn("G\tbar2_answered\t1/1\t100.0%", out)
        self.assertIn("G\tBOTH\tPASS", out)

    def test_a_follow_up_never_cut_as_a_line_is_not_answered(self):
        # Reviewer 3's P2 on #10370: F2's follow-up has no line at all.
        trials = (
            TH
            + "P\t1\tF\t0\t5\t7\t10\n"
            + "P\t2\tF\t100\t105\t107\t110\n"
            + "P\t3\tO\t200\t205\t207\t210\n"
        )
        lines = LH + "P\t7.5\tanswered\ty\t0.7\nP\t208\theld\ty\t0.1\n"
        out = run(trials, lines)
        self.assertIn("P\tbar2_answered\t1/2\t50.0%", out)
        self.assertIn("P\tBOTH\tFAIL", out)

    def test_a_follow_up_cut_in_two_lines_is_one_trial(self):
        trials = TH + "G\t1\tF\t0\t5\t7\t11\n"
        lines = LH + "G\t7.2\theld\tn\t-\nG\t9\tanswered\ty\t0.6\n"
        self.assertIn("G\tbar2_answered\t1/1\t100.0%", run(trials, lines))

    def test_a_mix_of_seconds_and_stamps_is_refused(self):
        trials = TH + "G\t1\tO\t0\t5\t7\t10\n"
        lines = LH + "G\t2026-12-12T11:22:34+07:00\theld\ty\t0.1\n"
        with contextlib.redirect_stderr(io.StringIO()):
            out = run(trials, lines)
        self.assertEqual(out, "")

    def test_s_trials_are_shown_never_barred(self):
        trials = TH + "G\t1\tS\t0\t5\t7\t10\n"
        out = run(trials, LH + "G\t8\tanswered\ty\t0.8\n")
        self.assertIn("G\ts_left_alone\t0/1\t0.0%", out)
        self.assertNotIn("PASS", out)
        self.assertNotIn("FAIL", out)

    def test_an_orphan_counts_as_spoken(self):
        trials = TH + "G\t1\tO\t0\t5\t7\t10\n"
        out = run(trials, LH + "G\t8\torphan\tn\t-\n")
        self.assertIn("G\tbar1_left_alone\t0/1", out)


    def test_an_orphan_follow_up_is_not_an_answer(self):
        trials = TH + "G\t1\tF\t0\t5\t7\t10\nG\t2\tO\t100\t105\t107\t110\n"
        for printed in ("y", "n"):
            with self.subTest(printed=printed):
                lines = LH + f"G\t8\torphan\t{printed}\t-\nG\t108\theld\ty\t-\n"
                out = run(trials, lines)
                self.assertIn("G\tbar2_answered\t0/1", out)
                self.assertIn("G\tBOTH\tFAIL", out)
                self.assertIn("unprinted 0/1" if printed == "n" else "unprinted 0/0", out)

    def test_follow_up_credit_requires_answered_with_speech(self):
        trials = TH + "G\t1\tF\t0\t5\t7\t10\n"
        for outcome, credit in (("answered", 1), ("held", 0), (None, 0)):
            with self.subTest(outcome=outcome):
                lines = LH if outcome is None else LH + f"G\t8\t{outcome}\tn\t-\n"
                out = run(trials, lines)
                self.assertIn(f"G\tbar2_answered\t{credit}/1", out)
                self.assertIn(f"unprinted {credit}/{int(outcome is not None)}", out)
        # Two cut lines still give one follow-up credit.
        out = run(trials, LH + "G\t8\torphan\tn\t-\nG\t9\tanswered\tn\t-\n")
        self.assertIn("G\tbar2_answered\t1/1", out)
        self.assertIn("unprinted 1/1", out)

    def test_orphan_room_speech_and_its_chain_still_cost(self):
        for kind in ("O", "S"):
            with self.subTest(kind=kind):
                trials = TH + f"G\t1\t{kind}\t0\t5\t7\t10\n"
                out = run(trials, LH + "G\t8\torphan\tn\t-\nG\t20\torphan\tn\t-\n")
                label = "bar1_left_alone" if kind == "O" else "s_left_alone"
                self.assertIn(f"G\t{label}\t0/2", out)
                self.assertIn("unprinted 0/2", out)

    def test_a_void_follow_up_stays_out_of_the_denominator(self):
        trials = TH + "G\t1\tF\t0\t-\t7\t10\nG\t2\tF\t100\t105\t107\t110\n"
        for outcome in ("answered", "orphan"):
            with self.subTest(outcome=outcome):
                lines = LH + f"G\t8\t{outcome}\tn\t-\nG\t108\theld\tn\t-\n"
                out = run(trials, lines)
                self.assertIn("G\tbar2_answered\t0/1", out)
                self.assertIn("unprinted 0/1", out)

    def test_unknown_outcomes_are_refused_before_any_verdict(self):
        trials = TH + "G\t1\tO\t0\t5\t7\t10\nG\t2\tF\t100\t105\t107\t110\n"
        for outcome in ("Answered", "ORPHAN", "answered ", "spoke", ""):
            with self.subTest(outcome=outcome), tempfile.TemporaryDirectory() as d:
                tp, lp = os.path.join(d, "trials.tsv"), os.path.join(d, "lines.tsv")
                with open(tp, "w") as f:
                    f.write(trials)
                with open(lp, "w") as f:
                    f.write(LH + f"G\t8\t{outcome}\tn\t-\nG\t108\tanswered\ty\t-\n")
                out, err = io.StringIO(), io.StringIO()
                with redirect_stdout(out), contextlib.redirect_stderr(err):
                    rc = bars9012.main([tp, lp])
                self.assertEqual(rc, 2)
                self.assertEqual(out.getvalue(), "")
                self.assertIn("unknown line outcome", err.getvalue())

    def test_unknown_trial_kinds_are_refused_before_any_verdict(self):
        for kind in ("o", "F ", "other", ""):
            with self.subTest(kind=kind), tempfile.TemporaryDirectory() as d:
                tp, lp = os.path.join(d, "trials.tsv"), os.path.join(d, "lines.tsv")
                with open(tp, "w") as f:
                    f.write(TH + f"G\t1\t{kind}\t0\t5\t7\t10\n")
                with open(lp, "w") as f:
                    f.write(LH + "G\t8\theld\tn\t-\n")
                out, err = io.StringIO(), io.StringIO()
                with redirect_stdout(out), contextlib.redirect_stderr(err):
                    rc = bars9012.main([tp, lp])
                self.assertEqual(rc, 2)
                self.assertEqual(out.getvalue(), "")
                self.assertIn("unknown trial kind", err.getvalue())

if __name__ == "__main__":
    unittest.main()
