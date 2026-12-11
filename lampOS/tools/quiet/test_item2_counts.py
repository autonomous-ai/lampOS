"""Tests for item2_counts.py on a made-up arm shaped like Wednesday's p2 chain
(times only, no words): a line-path call, then three going-on answers, two
held lines between."""

import base64
import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
import item2_counts as ic  # noqa: E402

S = 1_000_000
VOICE_BASE = 1_796_805_058_245_000  # µs, Unix minus the voice's at_us
NAME_BEHIND = 21_603_912_000  # lamp-name's at_us base, this much further


def vh(at):
    """A voice topic's header at voice-clock `at`."""
    return {"at_us": at, "at_unix_ms": (at + VOICE_BASE) // 1000}


def nh(at):
    """A lamp-name topic's header for voice-clock `at`: its own at_us base."""
    return {"at_us": at - NAME_BEHIND, "at_unix_ms": (at + VOICE_BASE) // 1000}


def write_topic(arm, topic, rows):
    bus = arm / "bus"
    bus.mkdir(parents=True, exist_ok=True)
    with (bus / f"{topic}.jsonl").open("w") as f:
        f.write(json.dumps({"declaration": {}, "topic": topic}) + "\n")
        for header, payload in rows:
            f.write(json.dumps({
                "header": header,
                "payload_b64": base64.b64encode(json.dumps(payload).encode()).decode(),
            }) + "\n")


def timing(req, state, at, event="state"):
    return (vh(at), {"request": req, "turn": req, "state": state, "event": event,
                            "accepting_input": True, "session_id": "s",
                            "stamp": {"at_us": at, "clock_id": "c", "sequence": at}})


def make_arm(root, name, call_path="line", call_score=0.642, name_in_547=False,
             shifted=True):
    """`shifted`: the answers play under a later request number, as on the
    lamp (544's as 545 with a short piece of its own first, 548's as 549,
    held_back); otherwise each under its own."""
    arm = root / name
    # (request, began_s, ended_s, verdict, [(playout request, start, end)])
    a544 = [(544, 103.5, 104.0), (545, 104.0, 110.0)] if shifted else [(544, 104.0, 110.0)]
    a548 = [(549, 153.0, 158.0)] if shifted else [(548, 153.0, 158.0)]
    lines = [
        (544, 100.0, 103.0, "answered", a544),
        (547, 121.8, 124.0, "answered", [(547, 125.0, 131.0)]),
        (548, 150.0, 152.0, "answered", a548),
        (549, 152.5, 153.0, "held_back", []),
        (550, 177.7, 180.0, "answered", [(550, 181.0, 186.0)]),
        (551, 180.5, 181.0, "held_back", []),
    ]
    t, turns, plays = [], [], []
    for req, b, e, v, p in lines:
        t.append(timing(req, "listening", int(b * S)))
        t.append(timing(req, "thinking", int(e * S)))
        turns.append((vh(int(e * S)), {"request": req, "verdict": v}))
        for preq, ps, pe in p:
            plays.append((vh(int(ps * S)),
                          {"request": preq, "turn": preq, "start_us": int(ps * S),
                           "end_us": int(pe * S), "level": 0.5, "session_id": "s",
                           "stamp": {"at_us": int(ps * S), "clock_id": "c", "sequence": 1}}))
    write_topic(arm, "voice_timing", t)
    write_topic(arm, "voice_turn", turns)
    write_topic(arm, "voice_playout", plays)
    heard = [(nh(int(100.7 * S)), {"score": call_score, "ago_ms": 500})]
    if name_in_547:
        heard.append((nh(int(122.5 * S)), {"score": 0.95, "ago_ms": 200}))
    write_topic(arm, "name_heard", heard)
    (arm / "verdicts.txt").write_text(
        f"2026-12-09T23:50:00+07:00 lamp lamp-voice[1]: lamp-voice second: request 544: "
        f"name words: call path={call_path} score={call_score:.3f} line=greeting_lamp "
        f"line_words=4 segment=none segment_words=0 after_ms=300\n"
        "2026-12-09T23:51:00+07:00 lamp lamp-voice[1]: lamp-voice second: request 548: "
        "name words: no call path=no_path score=0.120 line=other line_words=5 "
        "segment=none segment_words=0 after_ms=0\n")
    return arm


def run(root, *arms):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        ic.main(["item2_counts.py", str(root), *arms])
    return out.getvalue()


class Item2(unittest.TestCase):
    def test_the_p2_chain_is_rebuilt_and_its_check_passes(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "p2")
            out = run(Path(d), "p2")
        self.assertIn("REASONS p2 called=1 going_on=3", out)
        self.assertIn("CHECK p2 OK", out)

    def test_answers_under_their_own_numbers_give_the_same(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "p2", shifted=False)
            out = run(Path(d), "p2")
        self.assertIn("CHECK p2 OK", out)
        self.assertIn("X=0.7 p2 answered_after=2 held=2 held_requests=548,550", out)

    def test_a_weak_call_holds_the_chain_after_its_first_going_on_answer(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "p2")
            out = run(Path(d), "p2")
        for x in ic.XS:
            self.assertIn(f"X={x} p2 answered_after=2 held=2 held_requests=548,550 "
                          f"weak_calls=1/1 weak_by_path=line:1", out)

    def test_a_sure_call_holds_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "x", call_path="sure", call_score=0.999)
            out = run(Path(d), "x")
        for x in ic.XS:
            self.assertIn(f"X={x} x answered_after=4 held=0 held_requests=-", out)

    def test_a_call_over_the_bar_holds_nothing(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "x", call_score=0.95)
            out = run(Path(d), "x")
        self.assertIn("X=0.7 x answered_after=4 held=0", out)
        self.assertIn("X=0.9 x answered_after=4 held=0", out)
        self.assertIn("X=0.999 x answered_after=2 held=2", out)

    def test_the_name_heard_in_a_going_on_line_renews_from_it_only(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "x", name_in_547=True)
            out = run(Path(d), "x")
        self.assertIn("X=0.7 x answered_after=3 held=1 held_requests=550", out)

    def test_the_name_clock_is_moved_onto_the_voices(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "x", name_in_547=True)
            lines, hearings, _ = ic.build_lines(Path(d) / "x")
        self.assertEqual([round(at / S, 3) for at, _ in hearings], [100.2, 122.3])
        vb, vs, nb, ns = ic.CLOCKS["x"]
        self.assertAlmostEqual((vb - nb) / S, -21603.912, places=2)
        self.assertLess(vs, 1000)

    def test_a_mismatch_with_wednesday_is_said(self):
        with tempfile.TemporaryDirectory() as d:
            make_arm(Path(d), "m2")
            out = run(Path(d), "m2")
        self.assertIn("CHECK m2 MISMATCH", out)

    def test_words_are_never_read(self):
        with tempfile.TemporaryDirectory() as d:
            with self.assertRaises(SystemExit):
                ic.read_bus(Path(d), "voice_heard")

class ArmNames(unittest.TestCase):
    def test_an_arm_without_a_bus_is_refused_not_read_as_zero(self):
        import tempfile as _t
        import item2_counts as _ic
        import item3_counts as _i3
        import causes as _c
        import high_hearings as _h
        with _t.TemporaryDirectory() as d:
            for main in (_ic.main, _c.main, _h.main):
                with self.assertRaises(SystemExit) as e:
                    main(["x", d, "w"])
                self.assertIn("refused", str(e.exception))
            with self.assertRaises(SystemExit) as e:
                _i3.main(["x", "read", "10", "0.7", d, "w"])
            self.assertIn("refused", str(e.exception))


if __name__ == "__main__":
    unittest.main()
