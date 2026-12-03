"""Deterministic starter logic tests; SDK/network qualification is separate."""
import contextlib
import importlib.util
import io
from pathlib import Path
import types
import unittest
from unittest.mock import patch

import lamp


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
        self.lamp = lamp
        for name in ("connect", "call", "think_fast", "think_slow", "listen"):
            patcher = patch.object(lamp, name, autospec=True)
            patcher.start()
            self.addCleanup(patcher.stop)
        self.lamp.connect.side_effect = lambda address: contextlib.nullcontext()
        self.lamp.call.side_effect = lambda service, request, **kw: (
            {"sent": True} if service == "body/mood" else {"outcome": "spoken"})
        self.lamp.think_fast.return_value = "Welcome back."
        self.lamp.think_slow.return_value = "One useful thought."
        self.output = io.StringIO()
        output_patch = patch("sys.stdout", self.output)
        output_patch.start()
        self.addCleanup(output_patch.stop)

    def load(self, name, rows=(), model_seconds=0):
        spec = importlib.util.spec_from_file_location(name, EXAMPLES / f"{name}.py")
        module = importlib.util.module_from_spec(spec)
        # Import the published module; autospecced patches enforce its call signatures.
        spec.loader.exec_module(module)
        module.time = types.SimpleNamespace(monotonic=lambda: self.clock.now)
        self.listener = Listener(self.clock, rows)
        self.lamp.listen.return_value = self.listener
        clock = self.clock

        class Worker:
            def __init__(self, max_workers):
                assert max_workers == 1

            def __enter__(self):
                return self

            def __exit__(self, *args):
                pass

            def submit(self, fn, *args, **kwargs):
                ready = clock.now + model_seconds
                result = fn(*args, **kwargs)
                return types.SimpleNamespace(done=lambda: clock.now >= ready, result=lambda: result)

        module.ThreadPoolExecutor = Worker
        return module

    def assert_say(self, text, expires_in_ms=5000):
        service, request = self.lamp.call.call_args.args
        self.assertEqual(service, "voice/say")
        self.assertEqual(request, {"skill": "kit-demo", "text": text, "exact": True,
                                   "quiet": True, "expires_in_ms": expires_in_ms})
        self.assertEqual(self.lamp.call.call_args.kwargs, {"timeout": 30})

    def arrival_rows(self, last=5):
        return [(0, FACE), (1, AWAY)] + [(t, FACE) for t in range(2, last + 1)]

    def test_sitting_default_waits_full_fifty_minutes_and_runs_once(self):
        module = self.load("sitting_nudge", [(0, FACE)] + [(t, FACE) for t in range(1, 3003)])
        self.assertEqual(module.main("test"), {"outcome": "spoken"})
        self.assertEqual(self.clock.now, 3002)
        self.assertEqual(self.lamp.call.call_count, 2)
        self.assertEqual(self.lamp.call.call_args_list[0].args,
                         ("body/mood", {"gesture": "nod", "source": "skill:kit-demo",
                                        "priority": "skill", "lively": False}))
        self.assert_say("How about a quick stretch?", expires_in_ms=20000)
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

    def test_arrival_requires_observed_absence_and_face_dwell(self):
        for rows in ([(t, FACE) for t in range(8)],
                     [(0, AWAY)] + [(t, FACE) for t in range(1, 8)],
                     [(0, FACE), (1, AWAY)] + [(t, {"someone": True, "by": "voice"}) for t in range(2, 8)],
                     self.arrival_rows(4)):
            with self.subTest(rows=rows):
                self.load("arrival_greeting", rows).main("test")
                self.lamp.think_fast.assert_not_called()
                self.lamp.call.assert_not_called()

    def test_arrival_model_runs_after_three_seconds_and_speech_uses_next_sample(self):
        requested = []
        self.lamp.think_fast.side_effect = lambda *a, **kw: requested.append(self.clock.now) or "Hello."
        module = self.load("arrival_greeting", self.arrival_rows(8))
        self.assertEqual(module.main("test"), {"outcome": "spoken"})
        self.assertEqual(requested, [5])
        self.assertEqual(self.clock.now, 6)
        self.assertEqual(self.lamp.think_fast.call_args.kwargs, {"timeout": 5})
        self.assertEqual(self.lamp.call.call_count, 1)
        self.assert_say("Hello.")
        self.lamp.listen.assert_called_once_with("room/presence", timeout=3, queue_size=1)

    def test_arrival_does_not_reuse_presence_from_before_model(self):
        for last in ((6, AWAY), (6, {}), (6, {"someone": True, "by": "voice"}),
                     (8, FACE), (6, FACE, 1), (8, TimeoutError())):
            with self.subTest(last=last):
                self.lamp.think_fast.reset_mock()
                self.load("arrival_greeting", self.arrival_rows() + [last]).main("test")
                self.lamp.think_fast.assert_called_once()
                self.lamp.call.assert_not_called()

    def test_arrival_late_model_is_silent_even_with_continuing_presence(self):
        self.load("arrival_greeting", self.arrival_rows(12), model_seconds=6).main("test")
        self.lamp.think_fast.assert_called_once()
        self.lamp.call.assert_not_called()
        self.assertEqual(self.clock.now, 11)

    def test_arrival_resets_eligibility_on_unknown_or_local_loss(self):
        for reset in ((3, {}), (3, FACE, 1), (6, FACE)):
            with self.subTest(reset=reset):
                rows = [(0, FACE), (1, AWAY), (2, FACE), reset]
                rows += [(t, FACE) for t in range(reset[0] + 1, reset[0] + 5)]
                self.load("arrival_greeting", rows).main("test")
                self.lamp.think_fast.assert_not_called()

    def test_blank_and_invalid_model_outputs_never_speak(self):
        for name in ("arrival_greeting", "think_slow_aloud"):
            for text in (None, "", "   ", "é" * 451, "hello\nthere", "hello\x7f", "hello\x85"):
                with self.subTest(name=name, text=repr(text)[:30]):
                    self.lamp.think_fast.return_value = self.lamp.think_slow.return_value = text
                    module = self.load(name, self.arrival_rows(6))
                    if text is None or not text.strip():
                        module.main("test")
                    else:
                        with self.assertRaises(ValueError):
                            module.main("test")
                    self.lamp.call.assert_not_called()

    def test_utf8_limit_is_bytes_and_valid_text_is_not_truncated(self):
        text = "é" * 450
        self.lamp.think_slow.return_value = text
        self.load("think_slow_aloud").main("test", "One task")
        self.assert_say(text)
        self.lamp.think_slow.assert_called_once()
        self.assertEqual(self.lamp.think_slow.call_args.args, ("One task",))

    def test_say_refusal_is_exposed_for_each_starter(self):
        for name in ("sitting_nudge", "arrival_greeting", "think_slow_aloud"):
            for reply in ({"outcome": "refused", "why": "busy"}, {"error": "unavailable"},
                          {"outcome": "expired"}, {"event": "begun"}, None):
                with self.subTest(name=name, reply=reply):
                    self.lamp.call.side_effect = lambda service, request, **kw: {"sent": True} if service == "body/mood" else reply
                    module = self.load(name, self.arrival_rows(6))
                    with self.assertRaises(RuntimeError):
                        module.main("test", minutes=1 / 60) if name == "sitting_nudge" else module.main("test")

    def test_slow_step_prints_only_compact_public_fields(self):
        module = self.load("think_slow_aloud")
        module.on_step({"n": 1, "kind": "call", "tool": "read", "args": "PRIVATE", "result": "SECRET"})
        self.assertIn("n='1' kind='call' tool='read'", self.output.getvalue())
        self.assertNotIn("PRIVATE", self.output.getvalue())
        self.assertNotIn("SECRET", self.output.getvalue())

    def test_slow_timeout_and_interrupt_do_not_claim_cancellation(self):
        for error in (TimeoutError(), KeyboardInterrupt()):
            with self.subTest(error=error):
                self.lamp.think_slow.side_effect = error
                self.load("think_slow_aloud").main("test", "Do a task")
                self.lamp.call.assert_not_called()
                self.assertIn("remote task or submitted speech may continue", self.output.getvalue())

    def test_unset_address_delegates_to_sdk_lamp_environment(self):
        with patch.dict("os.environ", {"LAMP": "lamp-test"}, clear=True):
            self.load("think_slow_aloud").main(task="One task")
        self.lamp.connect.assert_called_once_with(None)

    def test_explicit_address_is_forwarded_to_sdk(self):
        with patch.dict("os.environ", {"LAMP": "environment-lamp"}, clear=True):
            self.load("think_slow_aloud").main("explicit-lamp", task="One task")
        self.lamp.connect.assert_called_once_with("explicit-lamp")

    def test_sitting_cli_says_why_without_a_traceback(self):
        self.lamp.call.side_effect = lambda service, request, **kw: (
            {"sent": True} if service == "body/mood" else {"outcome": "expired"})
        module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, FACE), (3, FACE)])
        with self.assertRaises(SystemExit) as stopped:
            module.cli(["test", "--minutes", str(1 / 60)])
        self.assertEqual(stopped.exception.code,
                         "Stretch invitation was not spoken: {'outcome': 'expired'}")

    def test_sitting_cli_returns_the_spoken_reply(self):
        module = self.load("sitting_nudge", [(0, FACE), (1, FACE), (2, FACE), (3, FACE)])
        self.assertEqual(module.cli(["test", "--minutes", str(1 / 60)]), {"outcome": "spoken"})


if __name__ == "__main__":
    unittest.main()
