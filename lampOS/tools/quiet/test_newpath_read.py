#!/usr/bin/env python3
"""Tests for newpath_read.py: the class of each talk-leg answer, and the
verdict. Run: python3 -I test_newpath_read.py"""

import io
import os
import sys
import tempfile
import unittest
import contextlib
from contextlib import redirect_stdout

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import newpath_read  # noqa: E402

LEGS = "leg\tstart\tend\ngd\t0\t1800\ngp\t2000\t3800\n"


def run(answers, foreign=None):
    with tempfile.TemporaryDirectory() as d:
        paths = []
        for name, text in (("legs", LEGS), ("answers", answers), ("foreign", foreign)):
            if text is None:
                continue
            p = os.path.join(d, name + ".tsv")
            with open(p, "w") as f:
                f.write(text)
            paths.append(p)
        out = io.StringIO()
        with redirect_stdout(out):
            newpath_read.main(paths)
        return out.getvalue()


HEAD = "t\tleg\twhy\tpath\tc0\n"


class NewPathRead(unittest.TestCase):
    def test_no_answers_is_yes(self):
        out = run(HEAD, "start\tend\n")
        self.assertIn("VERDICT\tYES", out)
        self.assertIn("LEG\tgd\tvalid_min=30.00", out)

    def test_a_new_path_call_is_no(self):
        out = run(HEAD + "100\tgd\tcalled\tline_high\t0\n", "start\tend\n")
        self.assertIn("class=new_path", out)
        self.assertIn("VERDICT\tNO", out)

    def test_a_product_call_is_shown_not_deciding(self):
        out = run(HEAD + "100\tgd\tcalled\tline\t1\n", "start\tend\n")
        self.assertIn("class=product", out)
        self.assertIn("VERDICT\tYES", out)

    def test_another_rigs_ask_places_the_call_by_its_window(self):
        foreign = "start\tend\n2099.6\t2101\n"
        out = run(HEAD + "2100\tgp\tcalled\tline_high\t0\n2103.6\tgp\tcalled\tline_high\t0\n", foreign)
        # 2100 is in [2099.1, 2103.5]: a room call. 2103.6 is past it.
        self.assertEqual(out.count("class=room_call"), 1)
        self.assertEqual(out.count("class=new_path"), 1)
        self.assertIn("VERDICT\tNO", out)

    def test_without_the_asks_it_is_unplaced_and_given_both_ways(self):
        out = run(HEAD + "100\tgd\tcalled\tsegment\t0\n")
        self.assertIn("class=unplaced", out)
        self.assertIn("VERDICT\tYES if the 1 unplaced", out)

    def test_a_follow_up_takes_its_openers_class(self):
        foreign = "start\tend\n99\t100\n"
        out = run(
            HEAD
            + "100\tgd\tcalled\tline\t0\n110\tgd\tgoing_on\t-\t-\n"
            + "500\tgd\tcalled\tline_high\t0\n510\tgd\tgoing_on\t-\t-\n",
            foreign,
        )
        lines = [ln for ln in out.splitlines() if ln.startswith("ANSWER")]
        self.assertEqual([ln.split("class=")[1] for ln in lines], ["room_call", "room_call", "new_path", "new_path"])

    def test_an_orphan_and_its_chain_are_a_no_kept_apart(self):
        # GOAL-RUN 1's gd: request 483 spoke with no verdict, and the
        # meeting's talk carried on in its window (c7646063347).
        out = run(
            HEAD + "334\tgd\torphan\t-\t-\n338\tgd\tgoing_on\t-\t-\n350\tgd\tgoing_on\t-\t-\n",
            "start\tend\n",
        )
        self.assertEqual(out.count("class=orphan"), 3)
        self.assertIn("LEG\tgd\tvalid_min=30.00\tnew_path=0\torphan=3", out)
        self.assertIn("VERDICT\tNO", out)

    def test_a_named_lamp_turn_is_shown_and_a_continuation_left_out(self):
        out = run(
            HEAD + "100\tgd\tlamp_turn\t-\t-\n200\tgd\tcalled\tline\t1\n201\tgd\tcontinuation\t-\t-\n",
            "start\tend\n",
        )
        self.assertIn("class=lamp_turn", out)
        self.assertNotIn("why=continuation", out)
        self.assertIn("VERDICT\tYES", out)

    def test_iso_stamps_are_read_as_times(self):
        legs = "leg\tstart\tend\ngd\t2026-12-12T11:16:51.880+07:00\t2026-12-12T11:47:00.521+07:00\n"
        answers = HEAD + "2026-12-12T11:22:34.333+07:00\tgd\torphan\t-\t0\n"
        with tempfile.TemporaryDirectory() as d:
            paths = []
            for name, text in (("legs", legs), ("answers", answers)):
                p = os.path.join(d, name + ".tsv")
                with open(p, "w") as f:
                    f.write(text)
                paths.append(p)
            out = io.StringIO()
            with redirect_stdout(out):
                newpath_read.main(paths)
        self.assertIn("LEG\tgd\tvalid_min=30.14\tnew_path=0\torphan=1", out.getvalue())

    def test_a_mix_of_seconds_and_stamps_is_refused(self):
        legs = "leg\tstart\tend\ngd\t0\t1800\n"
        answers = HEAD + "2026-12-12T11:22:34.333+07:00\tgd\torphan\t-\t0\n"
        with tempfile.TemporaryDirectory() as d:
            paths = []
            for name, text in (("legs", legs), ("answers", answers)):
                p = os.path.join(d, name + ".tsv")
                with open(p, "w") as f:
                    f.write(text)
                paths.append(p)
            out = io.StringIO()
            with redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                code = newpath_read.main(paths)
        self.assertEqual(code, 2)
        self.assertNotIn("VERDICT", out.getvalue())

    def test_answers_outside_the_valid_spans_are_not_read(self):
        out = run(HEAD + "1900\tgd\tcalled\tline_high\t0\n", "start\tend\n")
        self.assertNotIn("ANSWER", out)
        self.assertIn("VERDICT\tYES", out)


if __name__ == "__main__":
    unittest.main()
