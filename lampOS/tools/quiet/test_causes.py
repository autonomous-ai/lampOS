"""Tests for causes.py on item2_counts' made-up p2 arm (times only, no
words), with and without a going-on line the model declined."""

import contextlib
import io
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import causes  # noqa: E402
import test_item2_counts as t2  # noqa: E402


def run(root, *arms):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        causes.main(["causes.py", str(root), *arms])
    return out.getvalue()


def decline(arm, request, verdicts):
    """Make `request` a going-on line the model declined: held_back, its
    answer gone, and the journal's line."""
    turns = [(h, p) for h, p in t2.ic.read_bus(arm, "voice_turn")]
    plays = [(h, p) for h, p in t2.ic.read_bus(arm, "voice_playout")
             if p["request"] not in verdicts.get(request, ())]
    t2.write_topic(arm, "voice_turn",
                   [(h, dict(p, verdict="held_back") if p["request"] == request else p)
                    for h, p in turns])
    t2.write_topic(arm, "voice_playout", plays)
    with (arm / "verdicts.txt").open("a") as f:
        f.write("2026-12-10T23:52:00+07:00 lamp lamp-voice[1]: lamp-voice second: "
                f"request {request}: declined by the model: no conversation going on "
                "from it (LAMP_GOING_ON_MAY_DECLINE)\n")


def stamp(arm_at_s):
    """The journal's short-iso-precise stamp of voice-clock second `arm_at_s`."""
    import datetime
    unix = (int(arm_at_s * t2.S) + t2.VOICE_BASE) / 1e6
    zone = datetime.timezone(datetime.timedelta(hours=7))
    return datetime.datetime.fromtimestamp(unix, zone).strftime("%Y-%m-%dT%H:%M:%S.%f%z")


class Causes(unittest.TestCase):
    def test_the_p2_chain_is_one_call_and_three_going_on_answers(self):
        with tempfile.TemporaryDirectory() as d:
            t2.make_arm(Path(d), "p2")
            out = run(Path(d), "p2")
        self.assertIn("CHAIN p2 opener=544 reason=called replies=4 going_on=547,548,550", out)
        self.assertIn("CAUSE p2 request=544 t_s=0.0 verdict=answered declined=no "
                      "reason=called path=line score=0.642", out)
        self.assertIn("SUM p2 answered: called=1 going_on=3 | declined: - "
                      "| going_on_declined=0/3", out)

    def test_a_declined_going_on_line_ends_the_chain(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2", shifted=False)
            # 547 declined: its answer (played as 547) is gone.
            decline(arm, 547, {547: (547,)})
            out = run(Path(d), "p2")
        self.assertIn("request=547 t_s=21.8 verdict=held_back declined=yes reason=going_on", out)
        self.assertIn("CHAIN p2 opener=544 reason=called replies=1 going_on=-", out)
        # 548 begins 40 s after 544's words with 547's gone: no longer going on.
        self.assertIn("request=548 t_s=50.0 verdict=answered declined=no reason=other", out)
        self.assertIn("going_on_declined=1/2", out)

    def test_declines_come_from_the_hand_steps_file_within_the_arms_span(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2", shifted=False)
            decline(arm, 547, {547: (547,)})
            # verdicts.txt never holds it on the lamp: only the file does.
            text = (arm / "verdicts.txt").read_text().splitlines(True)
            (arm / "verdicts.txt").write_text("".join(x for x in text if "declined" not in x))
            f = Path(d) / "declined-talk.txt"
            # 547 in the arm; 548 an hour later (another arm, a reused number).
            f.write_text(f"{stamp(124.5)} 547\n{stamp(3724.5)} 548\n")
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                causes.main(["causes.py", "--declined", str(f), d, "p2"])
            out = buf.getvalue()
            plain = run(Path(d), "p2")
        self.assertIn("ARM p2 lines=6 declined=1 declined_from=file", out)
        self.assertIn("request=547 t_s=21.8 verdict=held_back declined=yes", out)
        self.assertIn("request=548 t_s=50.0 verdict=answered declined=no", out)
        self.assertIn("going_on_declined=1/2", out)
        self.assertIn("declined=0 declined_from=verdicts", plain)

    def test_gaps_are_seconds_after_the_lamps_last_words(self):
        with tempfile.TemporaryDirectory() as d:
            t2.make_arm(Path(d), "p2")
            out = run(Path(d), "p2")
        self.assertIn("request=547 t_s=21.8 verdict=answered declined=no "
                      "reason=going_on path=- score=- gap_s=11.8", out)

    def test_words_are_never_read(self):
        with tempfile.TemporaryDirectory() as d:
            arm = t2.make_arm(Path(d), "p2")
            t2.write_topic(arm, "voice_heard", [(t2.vh(1), {"text": "x"})])
            out = run(Path(d), "p2")
        self.assertNotIn("text", out)


if __name__ == "__main__":
    unittest.main()
