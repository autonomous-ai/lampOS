"""Pure mocked repeat-block tests; no runner import or live I/O."""
import json
import threading
import unittest
from types import SimpleNamespace
from unittest.mock import Mock

import evaluation
import repeat_trial
import scenes


def event(t, message, pid="71", unit="lamp-voice"):
    return t, evaluation.Unit(unit, pid), "lamp-voice second: " + message


def start(t, request=1, pid="71"):
    return event(t, f"request {request}: memory scope the room's: counts only", pid)


def audio(t, request=1, pid="71", duration=100):
    return event(t, f"request {request} piece 1 handed to the speaker: {duration} ms of audio", pid)


class FakeRunner:
    """Journal timestamps and delivery times can be varied independently."""
    def __init__(self, scripts=(), *, offset=0, disconnect=None, existing=()):
        self.clock = 100.0
        self.offset = offset
        self.disconnect = disconnect
        self.scripts = list(scripts)
        self.lines = list(existing)
        self.pending = []
        self.lock = threading.Condition()
        self.now = Mock(side_effect=lambda: self.clock)
        self.say = Mock(side_effect=self._say)
        self.wait_for = Mock(side_effect=self._wait)
        self.FOLLOW_PROCESS = SimpleNamespace(poll=Mock(side_effect=self._poll))
        self.RECORDER = Mock()
        self.DECODER = Mock()

    def _poll(self):
        return 1 if self.disconnect is not None and self.clock >= self.disconnect else None

    def mark(self):
        return len(self.lines)

    def queue(self, ev, delivery=None):
        self.pending.append((ev[0] - self.offset if delivery is None else delivery, ev))

    def advance(self, until):
        self.clock = until
        ready = [(delivery, ev) for delivery, ev in self.pending if delivery <= until]
        self.pending = [(delivery, ev) for delivery, ev in self.pending if delivery > until]
        self.lines.extend(ev for _, ev in sorted(ready, key=lambda pair: pair[0]))

    def _say(self, text, voice):
        t0, t1 = self.clock, self.clock + 1
        index = self.say.call_count - 1
        if index < len(self.scripts):
            self.scripts[index](self, t0, t1, index)
        self.advance(t1)
        return t0, t1

    def _wait(self, predicate, begin, timeout):
        assert 0 < timeout <= repeat_trial.POLL_S
        self.advance(self.clock + timeout)
        for index in range(begin, len(self.lines)):
            if predicate(self.lines[index]):
                return index, self.lines[index]
        return None, None


def reply(delay=1, *, pid="71", request=None, start_delay=.25, delivery_delay=0):
    def script(runner, t0, t1, index):
        q = index + 1 if request is None else request
        runner.queue(start(t0 + start_delay + runner.offset, q, pid))
        ev = audio(t1 + delay + runner.offset, q, pid)
        runner.queue(ev, t1 + delay + delivery_delay)
    return script


class RepeatTrialTests(unittest.TestCase):
    def run_one(self, scripts=(), **kwargs):
        runner = FakeRunner(scripts)
        return runner, repeat_trial.run_block(runner, 0, count=1, **kwargs)

    def test_zero_one_two_issued_repeats(self):
        for repeats in range(3):
            with self.subTest(repeats=repeats):
                scripts = [lambda *args: None] * repeats + [reply()]
                runner, result = self.run_one(scripts)
                self.assertEqual(result["repeat_count"], repeats)
                self.assertEqual(len(result["plays"]), repeats + 1)
                self.assertEqual(sum(a["repeat_issued"] for a in result["attempts"]), repeats)
                self.assertEqual(result["exhausted_calls"], 0)
                self.assertTrue(result["complete"])
                self.assertEqual(result["unknown_count"], 0)
                self.assertEqual(runner.say.call_count, repeats + 1)

    def test_silence_exhausts_two_repeats(self):
        runner, result = self.run_one()
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual(result["exhausted_calls"], 1)
        self.assertEqual(result["unknown_count"], 0)
        self.assertEqual(runner.say.call_count, 3)
        self.assertTrue(result["complete"])
        for previous, current in zip(result["plays"], result["plays"][1:]):
            self.assertAlmostEqual(current["t0"] - previous["t1"], 8)

    def test_deadline_is_inclusive_but_classification_is_unknown(self):
        _, result = self.run_one([reply(8)])
        self.assertEqual(result["repeat_count"], 0)
        self.assertEqual(result["attempts"][0]["answered"], 1)
        self.assertEqual(result["unknown_count"], 1)

    def test_exact_deadline_with_zero_uncertainty_remains_boundary_unknown(self):
        _, result = self.run_one([reply(8)], uncertainty=0)
        self.assertEqual(result["repeat_count"], 0)
        self.assertEqual(result["unknown_count"], 1)

    def test_just_late_requires_repeat_even_inside_uncertainty(self):
        _, result = self.run_one([reply(8.0005), reply()])
        self.assertEqual(result["repeat_count"], 1)
        self.assertEqual(result["attempts"][0]["repeat_required"], 1)
        self.assertEqual(result["attempts"][0]["unknown"], 1)

    def test_just_before_deadline_is_answered_but_unknown(self):
        _, result = self.run_one([reply(7.9995)])
        self.assertEqual(result["repeat_count"], 0)
        self.assertEqual(result["unknown_count"], 1)

    def test_clearly_late_reply_does_not_cancel_or_answer_next_attempt(self):
        _, result = self.run_one([reply(8.1)])
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual([a["answered"] for a in result["attempts"]], [0, 0, 0])
        self.assertEqual(result["exhausted_calls"], 1)

    def test_backdated_delivery_does_not_revise_repeat_decision(self):
        _, result = self.run_one([reply(7, delivery_delay=2), reply()])
        self.assertEqual(result["repeat_count"], 1)
        self.assertEqual(result["attempts"][0]["repeat_required"], 1)
        self.assertEqual(result["attempts"][0]["unknown"], 1)

    def test_early_reply_and_clock_offset(self):
        runner = FakeRunner([reply(.25)], offset=27.125)
        result = repeat_trial.run_block(runner, runner.offset, count=1)
        self.assertEqual(result["repeat_count"], 0)
        self.assertEqual(result["unknown_count"], 0)

    def test_output_during_playback_counts(self):
        _, result = self.run_one([reply(-.5)])
        self.assertEqual(result["repeat_count"], 0)

    def test_held_or_played_verdict_and_first_audio_metric_are_not_speech(self):
        def verdicts(runner, t0, t1, index):
            runner.queue(start(t0 + .2, index + 1))
            for message in ("its answer is held back: held", "its answer is played: call"):
                runner.queue(event(t1 + .1, f"request {index + 1}: {message}"))
            runner.queue(event(t1 + .2, f"request {index + 1} first answer audio 100 ms"))
        _, result = self.run_one([verdicts] * 3)
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual(result["exhausted_calls"], 1)

    def test_zero_duration_piece_is_not_audible(self):
        def empty_piece(runner, t0, t1, index):
            runner.queue(start(t0 + .2))
            runner.queue(audio(t1 + .2, duration=0))
        _, result = self.run_one([empty_piece])
        self.assertEqual(result["repeat_count"], 2)

    def test_unrelated_and_unvalidated_speaker_lines_never_count(self):
        def unrelated(runner, t0, t1, index):
            runner.queue((t1 + 1, "lamp-actions", "handed to the speaker"))
            runner.queue(event(t1 + 2, "diagnostic request 4 piece 1 handed to the speaker: 100 ms of audio"))
            runner.queue((t1 + 3, evaluation.Unit("lamp-actions", "71"), audio(t1 + 3)[2]))
        _, result = self.run_one([unrelated] * 3)
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual(result["unknown_count"], 0)

    def test_prior_request_audio_is_not_credited(self):
        def prior(runner, t0, t1, index):
            runner.queue(audio(t1 + 1, 99))
        runner = FakeRunner([prior] * 3, existing=[start(90, 99)])
        result = repeat_trial.run_block(runner, 0, count=1)
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual(result["unknown_count"], 0)

    def test_request_ids_are_scoped_to_process(self):
        def mismatched_pid(runner, t0, t1, index):
            runner.queue(start(t0 + .2, 1, "old"))
            runner.queue(audio(t1 + 1, 1, "new"))
        _, result = self.run_one([mismatched_pid])
        self.assertEqual(result["repeat_count"], 2)
        self.assertGreaterEqual(result["unknown_count"], 1)

    def test_new_process_can_reuse_old_request_number(self):
        runner = FakeRunner([reply(pid="new", request=1)], existing=[start(90, 1, "old")])
        result = repeat_trial.run_block(runner, 0, count=1)
        self.assertEqual(result["repeat_count"], 0)

    def test_missing_start_or_process_is_unknown(self):
        def missing_start(runner, t0, t1, index):
            runner.queue(audio(t1 + 1, index + 1))
        for script in (missing_start, reply(pid=None)):
            with self.subTest(script=script):
                _, result = self.run_one([script], max_repeats=0)
                self.assertEqual(result["unknown_count"], 1)
                self.assertEqual(result["attempts"][0]["answered"], 0)

    def test_missing_start_with_old_heard_event_and_current_audio_is_unknown(self):
        def missing_start(runner, t0, t1, index):
            runner.queue(audio(t1 + 1))
        runner = FakeRunner([missing_start], existing=[event(90, "request 1 heard 5 words")])
        result = repeat_trial.run_block(runner, 0, count=1, max_repeats=0)
        self.assertEqual(result["unknown_count"], 1)
        self.assertEqual(result["attempts"][0]["answered"], 0)

    def test_near_play_start_is_unknown_and_cannot_cancel_repeat(self):
        for delta in (-.0005, 0, .0005):
            with self.subTest(delta=delta):
                _, result = self.run_one([reply(start_delay=delta), reply()])
                self.assertEqual(result["repeat_count"], 1)
                self.assertEqual(result["attempts"][0]["unknown"], 1)

    def test_late_start_with_prior_input_end_is_not_current_answer(self):
        def stale_input(runner, t0, t1, index):
            runner.queue(start(t0 + .2, index + 1))
            runner.queue(event(t0 + .3, f"request {index + 1} heard 5 words, the last 2000 ms after the line ended"))
            runner.queue(audio(t1 + 1, index + 1))
        _, result = self.run_one([stale_input] * 3)
        self.assertEqual(result["repeat_count"], 2)
        self.assertEqual(result["unknown_count"], 3)

    def test_after_playback_start_without_input_evidence_is_unknown(self):
        _, result = self.run_one([reply(start_delay=1.2)], max_repeats=0)
        self.assertEqual(result["unknown_count"], 1)
        self.assertEqual(result["attempts"][0]["answered"], 0)

    def test_repeat_caps_zero_and_one(self):
        for cap in (0, 1):
            runner, result = self.run_one(max_repeats=cap)
            self.assertEqual(runner.say.call_count, cap + 1)
            self.assertEqual(result["repeat_count"], cap)
            self.assertEqual(result["exhausted_calls"], 1)

    def test_default_five_calls_use_original_text_and_same_repeat_voice(self):
        runner = FakeRunner()
        result = repeat_trial.run_block(runner, 0)
        self.assertEqual(result["repeat_count"], 10)
        self.assertEqual(result["exhausted_calls"], 5)
        expected = [(text, scenes.VOICES[i % len(scenes.VOICES)])
                    for i, text in enumerate(scenes.CALLS[:5]) for _ in range(3)]
        self.assertEqual([call.args for call in runner.say.call_args_list], expected)

    def test_disconnect_before_during_and_after_a_repeat(self):
        for at, plays, repeats in ((100, 0, 0), (101, 0, 0), (108, 1, 0), (114, 2, 1)):
            with self.subTest(at=at):
                runner = FakeRunner(disconnect=at)
                result = repeat_trial.run_block(runner, 0, count=1)
                self.assertFalse(result["complete"])
                self.assertEqual(len(result["plays"]), plays)
                self.assertEqual(result["repeat_count"], repeats)
                self.assertLessEqual(result["t1"], at + repeat_trial.POLL_S + 1e-6)
                if plays:
                    self.assertEqual(result["attempts"][-1]["unknown"], 1)

    def test_missing_follow_process_aborts(self):
        runner = FakeRunner()
        runner.FOLLOW_PROCESS = None
        result = repeat_trial.run_block(runner, 0, count=1)
        self.assertFalse(result["complete"])
        runner.say.assert_not_called()

    def test_deadline_disconnect_does_not_issue_repeat(self):
        runner = FakeRunner(disconnect=112)
        result = repeat_trial.run_block(runner, 0, count=1)
        self.assertFalse(result["complete"])
        self.assertEqual(result["repeat_count"], 0)

    def test_nonadvancing_wait_aborts_instead_of_busy_loop(self):
        runner = FakeRunner()
        runner.wait_for = Mock(return_value=(None, None))
        result = repeat_trial.run_block(runner, 0, count=1)
        self.assertFalse(result["complete"])
        self.assertEqual(runner.wait_for.call_count, 1)

    def test_results_are_count_time_only_and_asr_is_never_called(self):
        runner, result = self.run_one([reply()])
        encoded = json.dumps(result, allow_nan=False)
        for private in scenes.CALLS + scenes.VOICES:
            self.assertNotIn(private, encoded)
        for collection in (result["plays"], result["attempts"]):
            for record in collection:
                self.assertTrue(all(type(value) in (int, float) for value in record.values()))
        self.assertEqual(result["kind"], "required_repeats")
        self.assertAlmostEqual(result["duration_s"], result["t1"] - result["t0"])
        self.assertFalse(runner.RECORDER.mock_calls)
        self.assertFalse(runner.DECODER.mock_calls)

    def test_final_uncertainty_can_grow_without_revising_actions(self):
        runner, original = self.run_one([reply(7.9)])
        self.assertEqual(original["unknown_count"], 0)
        updated = repeat_trial.reclassify(original, runner.lines, 0, .2)
        self.assertEqual(updated["unknown_count"], 1)
        self.assertEqual(original["unknown_count"], 0)
        self.assertEqual(updated["repeat_count"], original["repeat_count"])
        for field in ("answered", "repeat_required", "repeat_issued", "complete"):
            self.assertEqual(updated["attempts"][0][field], original["attempts"][0][field])

    def test_final_uncertainty_at_request_start_is_unknown(self):
        runner, original = self.run_one([reply(start_delay=.1)])
        updated = repeat_trial.reclassify(original, runner.lines, 0, .2)
        self.assertEqual(updated["unknown_count"], 1)
        self.assertEqual(updated["repeat_count"], 0)

    def test_journal_delivery_after_block_makes_frozen_failure_unknown(self):
        runner, original = self.run_one([reply(7, delivery_delay=2)], max_repeats=0)
        self.assertEqual(original["unknown_count"], 0)
        runner.advance(runner.clock + 2)
        updated = repeat_trial.reclassify(original, runner.lines, 0, .001)
        self.assertEqual(updated["unknown_count"], 1)
        self.assertEqual(updated["attempts"][0]["repeat_required"], 1)
        self.assertEqual(updated["attempts"][0]["answered"], 0)
        self.assertEqual(updated["repeat_count"], 0)
        self.assertEqual(updated["exhausted_calls"], 1)

    def test_reclassification_never_erases_existing_unknown(self):
        runner, original = self.run_one([reply(7.9995)])
        updated = repeat_trial.reclassify(original, runner.lines, 0, 0)
        self.assertEqual(updated["unknown_count"], 1)

    def test_final_offset_change_does_not_revise_repeat_count(self):
        runner, original = self.run_one([reply(8.1), reply()])
        updated = repeat_trial.reclassify(original, runner.lines, .2, .001)
        self.assertEqual(updated["repeat_count"], 1)
        self.assertEqual(updated["attempts"][0]["unknown"], 1)

    def test_reclassify_rejects_invalid_calibration(self):
        runner, original = self.run_one([reply()])
        for offset, uncertainty in ((float("nan"), .001), (0, -1), (0, float("inf"))):
            with self.subTest(offset=offset, uncertainty=uncertainty), self.assertRaises(ValueError):
                repeat_trial.reclassify(original, runner.lines, offset, uncertainty)

    def test_invalid_options_fail_before_playback(self):
        for kwargs in ({"count": 0}, {"count": True}, {"count": len(scenes.CALLS) + 1},
                       {"count": 1.5}, {"max_repeats": -1}, {"max_repeats": 3},
                       {"max_repeats": True}, {"uncertainty": -1},
                       {"uncertainty": float("nan")}, {"uncertainty": float("inf")}):
            runner = FakeRunner()
            with self.subTest(kwargs=kwargs), self.assertRaises(ValueError):
                repeat_trial.run_block(runner, 0, **kwargs)
            runner.say.assert_not_called()
        for offset in (float("inf"), float("nan")):
            with self.assertRaises(ValueError):
                repeat_trial.run_block(FakeRunner(), offset)


if __name__ == "__main__":
    unittest.main()
