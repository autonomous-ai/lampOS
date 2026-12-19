"""Deterministic starter logic tests; SDK/network qualification is separate."""
import contextlib
import importlib.util
import io
from pathlib import Path
import types
import unittest
from unittest.mock import patch

import pai


EXAMPLES = Path(__file__).resolve().parents[1]
FACE = {"someone": True, "by": "face", "nobody_s": 0}
AWAY = {"someone": False, "nobody_s": 9999}


class Listener:
    def __init__(self, clock, rows):
        self.clock, self.rows = clock, iter(rows)
        self.dropped, self.closed = 0, False

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.closed = True

    def __iter__(self):
        return self

    def __next__(self):
        row = next(self.rows)
        self.clock.now = row[0]
        self.dropped = row[2] if len(row) > 2 else self.dropped
        if isinstance(row[1], BaseException):
            raise row[1]
        return row[1]


class SpeechTests(unittest.TestCase):
    def setUp(self):
        self.clock = types.SimpleNamespace(now=0)
        self.lamp = pai
        for name in ("connect", "call", "listen"):
            patcher = patch.object(pai, name, autospec=True)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.lamp.connect.side_effect = lambda address: contextlib.nullcontext()
        self.lamp.call.side_effect = lambda service, request, **kw: (
            {"sent": True} if service == "body/mood" else {"outcome": "spoken"})
        self.output = io.StringIO()
        output_patch = patch("sys.stdout", self.output)
        output_patch.start()
        self.addCleanup(output_patch.stop)

    def load(self, name, rows=()):
        spec = importlib.util.spec_from_file_location(name, EXAMPLES / f"{name}.py")
        module = importlib.util.module_from_spec(spec)
        # Import the published module; autospecced patches enforce its call signatures.
        spec.loader.exec_module(module)
        module.time = types.SimpleNamespace(monotonic=lambda: self.clock.now)
        self.listener = Listener(self.clock, rows)
        self.lamp.listen.return_value = self.listener
        return module

    def assert_say(self, text):
        service, request = self.lamp.call.call_args.args
        self.assertEqual(service, "voice/say")
        self.assertEqual(request, {"skill": "kit-demo", "text": text, "exact": True,
                                   "quiet": True, "expires_in_ms": 20000})
        self.assertEqual(self.lamp.call.call_args.kwargs, {"timeout": 30})

    def test_sitting_default_waits_full_fifty_minutes_and_runs_once(self):
        module = self.load("sitting_nudge", [(0, FACE)] + [(t, FACE) for t in range(1, 3003)])
        self.assertEqual(module.main("test"), {"outcome": "spoken"})
        self.assertEqual(self.clock.now, 3002)
        self.assertEqual(self.lamp.call.call_count, 2)
        self.assertEqual(self.lamp.call.call_args_list[0].args,
                         ("body/mood", {"gesture": "nod", "source": "skill:kit-demo",
                                        "priority": "skill", "lively": False}))
        self.assert_say("How about a quick stretch?")
        self.lamp.listen.assert_called_once_with("room/presence", timeout=3, queue_size=1)
        self.assertTrue(self.listener.closed)

    def test_sitting_does_not_count_retained_state_or_nobody_seconds(self):
        for rows in ([(0, FACE), (1, FACE), (2, FACE)], [(0, AWAY), (1, AWAY), (2, AWAY)]):
            with self.subTest(rows=rows):
                self.load("sitting_nudge", rows).main("test", minutes=2 / 60)
                self.lamp.call.assert_not_called()

    def test_sitting_resets_false_missing_gap_and_dropped_messages(self):
        for reset in ((2, AWAY), (2, {}), (2, None), (5, FACE), (2, FACE, 1)):
            with self.subTest(reset=reset):
                rows = [(0, FACE), (1, FACE), reset, (reset[0] + 1, FACE)]
                self.load("sitting_nudge", rows).main("test", minutes=2 / 60)
                self.lamp.call.assert_not_called()

    def test_sitting_counts_on_through_a_pause_and_resets_at_twenty_seconds_of_nobody(self):
        # The eyes end `someone` 3.5 or 5 s after the last sight once they see the room empty; a leaving is
        # nobody_s 20, so a short pause keeps the count and 20 s of nobody begins it again.
        paused = {"someone": False, "nobody_s": 6}
        module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, paused), (3, FACE), (4, FACE)])
        self.assertEqual(module.main("test", minutes=2 / 60), {"outcome": "spoken"})
        self.assertEqual(self.lamp.call.call_count, 2)
        self.lamp.call.reset_mock()
        left = {"someone": False, "nobody_s": 20}
        self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, left), (3, FACE), (4, FACE)]).main(
            "test", minutes=2 / 60)
        self.lamp.call.assert_not_called()
        # Nobody from the start holds nothing.
        self.load("sitting_nudge", [(0, FACE), (1, paused), (2, FACE), (3, FACE)]).main("test", minutes=2 / 60)
        self.lamp.call.assert_not_called()

    def test_sitting_timeout_stops_as_unknown(self):
        module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (4, TimeoutError())])
        module.main("test", minutes=2 / 60)
        self.lamp.call.assert_not_called()
        self.assertIn("unknown", self.output.getvalue())
        self.assertTrue(self.listener.closed)

    def test_sitting_body_refusal_never_speaks(self):
        for reply in ({"error": "no such socket"}, {"sent": False}, {"sent": 1}, None):
            with self.subTest(reply=reply):
                self.lamp.call.side_effect = None
                self.lamp.call.return_value = reply
                self.lamp.call.reset_mock()
                module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, FACE)])
                with self.assertRaises(RuntimeError):
                    module.main("test", minutes=1 / 60)
                self.assertEqual(self.lamp.call.call_count, 1)

    def test_nudge_rechecks_presence_continuity_after_body_reply(self):
        for after in ((3, AWAY), (3, {}), (5, FACE), (3, FACE, 1)):
            with self.subTest(after=after):
                self.lamp.call.reset_mock()
                module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, FACE), after])
                module.main("test", minutes=1 / 60)
                self.assertEqual(self.lamp.call.call_count, 1)
                self.assertEqual(self.lamp.call.call_args.args[0], "body/mood")
                self.assertIn("no speech submitted", self.output.getvalue())

    def test_sitting_say_refusal_is_exposed(self):
        for reply in ({"outcome": "refused", "why": "busy"}, {"error": "unavailable"},
                      {"outcome": "expired"}, {"event": "begun"}, None):
            with self.subTest(reply=reply):
                self.lamp.call.side_effect = lambda service, request, **kw: {"sent": True} if service == "body/mood" else reply
                module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, FACE), (3, FACE)])
                with self.assertRaises(RuntimeError):
                    module.main("test", minutes=1 / 60)


if __name__ == "__main__":
    unittest.main()
