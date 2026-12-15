"""Tests for item3_counts.py on made-up arms (times only, no words)."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import item3_counts as i3  # noqa: E402
from test_item2_counts import nh, timing, write_topic  # noqa: E402

S = 1_000_000


def make(root, name, rows, rules, steps=()):
    """rows: (request, began_s, ended_s); rules: (request, score, segment,
    after_ms); steps: (voice-clock seconds of the step's sound, score)."""
    arm = root / name
    t = []
    for req, b, e in rows:
        at = b
        while at <= e + 1e-9:
            t.append(timing(req, "listening", int(at * S)))
            at += 0.5
        t.append(timing(req, "thinking", int((e + 0.3) * S)))
    write_topic(arm, "voice_timing", t)
    write_topic(arm, "name_step", [(nh(int(at * S)), {"score": sc, "ago_ms": 0})
                                   for at, sc in steps])
    text = ""
    for req, score, seg, after in rules:
        text += (f"2026-12-09T23:50:00+07:00 lamp lamp-voice[1]: lamp-voice second: "
                 f"request {req}: name words: call path=line score={score:.3f} "
                 f"line=greeting_lamp line_words=4 segment={seg} segment_words=2 "
                 f"after_ms={after}\n")
    (arm / "verdicts.txt").write_text(text)
    return arm


def run(*argv):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        i3.main(["item3_counts.py", *argv])
    return out.getvalue()


ROWS = [(1, 100.0, 104.0), (2, 107.0, 110.0), (3, 140.0, 143.0), (4, 145.0, 148.0)]
# 2: heard 3.5 s after line 1 ended; 3: 30 s after; 4: 2.5 s after line 3 ended
RULES = [(2, 0.642, "none", 500), (3, 0.642, "none", 0), (4, 0.642, "greeting_lamp", 500)]


class Item3(unittest.TestCase):
    def test_a_call_while_talk_goes_on_is_closed_and_a_lone_one_kept(self):
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", ROWS, RULES)
            out = run("read", "5", "0.7", d, "a")
        self.assertIn("CELL a N=5 S=0.7 closed=1 rescued=1 unknown=0 kept=1 "
                      "closed_requests=2", out)

    def test_the_gap_and_the_score_bound_it(self):
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", ROWS, RULES)
            out = run("tune", d, "a")
        # no steps: each hearing is taken at its line's start (the strict side),
        # so 4 is 2.0 s after 3 ended and its segment read rescues it at N=2
        self.assertIn("CELL a N=2 S=0.7 closed=0 rescued=1 unknown=0 kept=2", out)
        self.assertIn("CELL a N=5 S=0.7 closed=1", out)
        self.assertEqual(out.count("CELL a "), 9)

    def test_a_score_over_s_is_kept(self):
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", ROWS, [(2, 0.95, "none", 500)])
            out = run("read", "5", "0.9", d, "a")
        self.assertIn("closed=0 rescued=0 unknown=0 kept=1", out)

    def test_a_possible_near_is_unknown_not_closed(self):
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", ROWS, [(2, 0.95, "other", 500)])
            out = run("read", "5", "0.999", d, "a")
        self.assertIn("closed=0 rescued=0 unknown=1 kept=0", out)

    def test_the_hearing_starts_at_its_steps_not_at_the_ruling(self):
        # line 2 begins 3.0 s after line 1 ends; the rule is said 4.5 s in,
        # but the name's steps run from 0.5 s in: the gap is 3.5 s, not 7.5 s.
        rows = [(1, 100.0, 104.0), (2, 107.0, 112.0)]
        rules = [(2, 0.642, "none", 4500)]
        steps = [(100.5, 0.3), (107.5, 0.4), (107.58, 0.568), (107.66, 0.642), (111.4, 0.2)]
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", rows, rules, steps)
            out = run("read", "5", "0.7", d, "a")
        self.assertIn("hearing_from=step:1", out)
        self.assertIn("closed=1", out)

    def test_with_no_step_the_line_start_is_taken(self):
        rows = [(1, 100.0, 104.0), (2, 107.0, 112.0)]
        with tempfile.TemporaryDirectory() as d:
            make(Path(d), "a", rows, [(2, 0.642, "none", 4500)])
            out = run("read", "2", "0.7", d, "a")
        self.assertIn("hearing_from=line_start:1", out)
        self.assertIn("closed=0", out)

    def test_a_closed_call_says_the_line_befores_best_step(self):
        with tempfile.TemporaryDirectory() as d:
            # Line 1 holds a name step of 0.85 (a call maybe missed);
            # line 2's call at 107.5 s is closed and said with it.
            make(Path(d), "a", ROWS, RULES, steps=[(101.0, 0.85), (107.5, 0.642)])
            out = run("read", "5", "0.7", d, "a")
            self.assertIn("CLOSED a request=2 score=0.642 gap_s=3.5 before_best=0.850", out)
            make(Path(d), "b", ROWS, RULES)
            out = run("read", "5", "0.7", d, "b")
            self.assertIn("CLOSED b request=2 score=0.642 gap_s=3.0 before_best=none", out)
            # tune prints no CLOSED rows: only the read side is looked at so.
            self.assertNotIn("CLOSED", run("tune", d, "b"))

    def test_read_takes_only_a_registered_cell(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(SystemExit):
                run("read", "3", "0.7", d, "a")


if __name__ == "__main__":
    unittest.main()
