"""Tests for addressed_signs.py on item2_counts' made-up p2 arm (times
only, no words), with attention/addressed rows for its going-on lines."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import addressed_signs as ads  # noqa: E402
import test_item2_counts as t2  # noqa: E402


def row(req, near, share, like=None, rise=None):
    p = {"session": 1, "request": req, "began_us": 0, "ended_us": None,
         "rise_db": rise, "near": near, "looks": 4, "facing_height": 0.0,
         "facing_share": share, "facing_close": None if share is None else share >= 0.5,
         "name_score": 0.0, "addressed": False}
    if like is not None:
        p["like_asker"] = like
    return (t2.vh(1), p)


def run(root, *arms):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        ads.main(["addressed_signs.py", str(root), *arms])
    return out.getvalue()


class Signs(unittest.TestCase):
    def test_going_on_lines_are_joined_and_counted_in_buckets(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")
            t2.write_topic(arm, "attention_addressed", [
                row(544, True, 0.8, rise=14.0),  # the call: not a going-on line
                row(547, False, 0.0, like=0.82, rise=4.0),
                row(548, False, None, rise=None),
                row(550, True, 0.6, like=0.2, rise=9.0),
            ])
            out = run(Path(d), "p2")
        self.assertIn("ARM p2 source=addressed addressed_rows=4 going_on=3 joined=3", out)
        self.assertIn("SIGN p2 going_on_answered n=3 near: no=2 yes=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 facing_share: 0=1 >=0.5=1 none=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 like_asker: <0.3=1 >=0.7=1 none=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 rise_db: 6-12=1 <6=1 none=1", out)
        self.assertIn("SIGN p2 going_on_other n=0 near: -", out)

    def test_an_arm_without_the_topic_says_so(self):
        with tempfile.TemporaryDirectory() as d:
            t2.make_arm(Path(d), "p2")
            out = run(Path(d), "p2")
        self.assertIn("ARM p2 source=none addressed_rows=0 going_on=3 joined=0", out)

    def test_without_the_topic_the_signs_come_from_levels_and_looks(self):
        S = t2.S
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")

            def ears(at, level, floor=-60.0, own=False):
                return (t2.nh(int(at * S)), {"level_db": level, "floor_db": floor,
                                             "own_voice": own})

            def look(at, *heights):
                return (t2.nh(int(at * S)), {"faces": [
                    {"id": "f1", "xmin": 0.1, "ymin": 0.1, "xmax": 0.3, "ymax": 0.1 + h,
                     "confidence": 0.9, "facing": True} for h in heights]})
            # 547 (121.8-124.0): a rise of 20 dB, two of three looks close
            # and turned (one 1 s before it began). 548 (150-152): 10 dB and
            # the lamp's own voice at 30 dB (left out); one look only.
            t2.write_topic(arm, "ears_level", [
                ears(122.0, -40.0), ears(123.0, -45.0),
                ears(150.5, -50.0), ears(151.0, -30.0, own=True)])
            t2.write_topic(arm, "humans_faces_tracked", [
                look(120.8, 0.2), look(122.5, 0.3), look(123.5),
                look(151.0, 0.1)])
            out = run(Path(d), "p2")
        self.assertIn("ARM p2 source=computed", out)
        self.assertIn("SIGN p2 going_on_answered n=3 near: no=1 none=1 yes=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 rise_db: 6-12=1 >=12=1 none=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 facing_close: none=2 yes=1", out)
        self.assertIn("SIGN p2 going_on_answered n=3 like_asker: none=3", out)

    def test_words_are_never_read(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")
            t2.write_topic(arm, "voice_heard", [(t2.vh(1), {"text": "x"})])
            out = run(Path(d), "p2")
        self.assertNotIn("text", out)


if __name__ == "__main__":
    unittest.main()
