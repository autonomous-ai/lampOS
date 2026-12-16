"""Tests for replay_chain.py on item2_counts' made-up p2 arm (times only,
no words): 544 a line-path call, then 547, 548 and 550 going on, 548's and
550's words answered under the held 549 and 551 (the carry's shape)."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import replay_chain as rc  # noqa: E402
import test_item2_counts as t2  # noqa: E402

D = rc.D_STAGE1
Q = 1 - D


def run(root, hours, arm):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        rc.main(["replay_chain.py", str(root), str(hours), arm])
    return out.getvalue()


def line_of(out, label):
    return next(x for x in out.splitlines() if f" {label} " in x)


def expected(line):
    return float(line.split("expected_replies=")[1].split()[0])


def with_a_line_before(arm):
    """A held line ended 4 s before 544's hearing: item 3 then closes 544
    (line path, 0.642 < 0.7, another line ended within 10 s)."""
    S = t2.S
    timing = list(t2.ic.read_bus(arm, "voice_timing"))
    turns = list(t2.ic.read_bus(arm, "voice_turn"))
    timing += [t2.timing(540, "listening", int(94.0 * S)),
               t2.timing(540, "listening", int(96.0 * S)),
               t2.timing(540, "thinking", int(96.2 * S))]
    turns.append((t2.vh(int(96.2 * S)), {"request": 540, "verdict": "held_back"}))
    t2.write_topic(arm, "voice_timing", timing)
    t2.write_topic(arm, "voice_turn", turns)


class Replay(unittest.TestCase):
    def test_without_the_carry_only_the_first_going_on_line_can_be_declined(self):
        with tempfile.TemporaryDirectory() as d:
            t2.make_arm(Path(d), "p2")
            out = run(Path(d), 0.9745, "p2")
        self.assertIn("carried=548,550", out)
        self.assertIn("item3_closes=-", out)
        got = expected(line_of(out, f"item1 carry=off d={D:.3f}"))
        self.assertAlmostEqual(got, round(D * 1 + Q * 4, 2), places=2)
        self.assertAlmostEqual(expected(line_of(out, "item1 carry=off d=0.000")), 4.0)
        self.assertAlmostEqual(expected(line_of(out, "item1 carry=off d=1.000")), 1.0)

    def test_with_the_carry_the_chain_ends_at_its_first_decline(self):
        with tempfile.TemporaryDirectory() as d:
            t2.make_arm(Path(d), "p2")
            out = run(Path(d), 0.9745, "p2")
        got = expected(line_of(out, f"item1 carry=on d={D:.3f}"))
        self.assertAlmostEqual(got, round(1 + Q + Q ** 2 + Q ** 3, 2), places=2)

    def test_item3_closing_the_opener_leaves_no_chain(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")
            with_a_line_before(arm)
            out = run(Path(d), 0.9745, "p2")
        self.assertIn("item3_closes=544", out)
        self.assertIn("REPLAY p2 item3 expected_replies=0.00 an_hour=0.00", out)
        self.assertAlmostEqual(expected(line_of(out, f"item1+item3 carry=off d={D:.3f}")), 0.0)

    def test_words_are_never_read(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")
            t2.write_topic(arm, "voice_heard", [(t2.vh(1), {"text": "x"})])
            out = run(Path(d), 0.9745, "p2")
        self.assertNotIn("text", out)


if __name__ == "__main__":
    unittest.main()
