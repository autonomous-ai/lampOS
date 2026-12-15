"""Clock and lifecycle regressions with no microphone, speaker or lamp access."""
import datetime
import json
import math
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import answer_capture as ac


class CaptureClockTests(unittest.TestCase):
    def verify(self, clock, offset=-50, half_span=.000001):
        middle = 100.0
        moments = [x for _ in range(5) for x in (middle-half_span, middle+half_span)]
        with patch.object(ac.time, 'monotonic', side_effect=moments):
            clock.verify(SimpleNamespace(time=middle-offset))

    def anchored(self):
        clock = ac.CaptureClock()
        self.verify(clock)
        return clock

    def test_50ms_callback_delivery_delay_does_not_move_adc_timestamp(self):
        clock = self.anchored()
        first = clock.stamp(149.9, 150, 10000, 100, 100)
        second = clock.stamp(149.92, 150.02, 10000.07, 100.07, 100.07)
        legacy_delta = (10000.07 - 150.02) - (10000 - 150)
        self.assertGreater(legacy_delta, .02)
        self.assertAlmostEqual(second-first, .02)
        self.assertAlmostEqual(clock.max_callback_delay, .05)
        self.verify(clock)
        self.assertLess(clock.stream_error, .00001)

    def test_large_absolute_stream_origin_is_not_clock_error(self):
        clock = ac.CaptureClock()
        self.verify(clock, offset=-1e6)
        stamp = clock.stamp(1000099.9, 1000100, 10000, 100, 100)
        self.assertAlmostEqual(stamp, 9999.9)

    def test_slow_wall_slew_is_tracked_not_accumulated_as_capture_error(self):
        clock = self.anchored()
        for i in range(1800):
            mono = 100+i
            wall = 10000+i*(1-27e-6)
            stamp = clock.stamp(mono+49.9, mono+50, wall, mono, mono)
            self.assertAlmostEqual(stamp, wall-.1)
        self.assertGreater(clock.max_wall_drift, .04)
        self.assertLess(clock.max_wall_step, .000028)

    def test_real_wall_jump_is_not_reanchored(self):
        for step in (-.05, .05):
            with self.subTest(step=step):
                clock = self.anchored()
                clock.stamp(149.9, 150, 10000, 100, 100)
                with self.assertRaisesRegex(ac.CaptureError, 'capture_clock_changed'):
                    clock.stamp(149.92, 150.02, 10000.02+step, 100.02, 100.02)

    def test_stream_jump_is_rejected_without_reanchoring(self):
        clock = self.anchored()
        with self.assertRaisesRegex(ac.CaptureError, 'capture_clock_changed'):
            self.verify(clock, offset=-50.03)
        self.assertAlmostEqual(clock.anchor, -50)
        self.assertGreater(clock.evidence(False)['max_stream_mapping_error_s'], .03)

    def test_slow_or_nonfinite_calibration_fails_closed(self):
        for span, offset in ((.006, -50), (.000001, float('nan'))):
            with self.subTest(span=span, offset=offset):
                with self.assertRaisesRegex(ac.CaptureError, 'capture_clock_unverified'):
                    self.verify(ac.CaptureClock(), offset=offset, half_span=span)

    def test_paired_read_bound_includes_stream_mapping_error(self):
        clock = self.anchored()
        clock.stream_error = .01
        with self.assertRaisesRegex(ac.CaptureError, 'capture_clock_unverified'):
            clock.stamp(149.9, 150, 10000, 100, 100.021)

    def test_nonfinite_adc_and_backward_paired_time_fail_closed(self):
        for adc, before, after in ((float('nan'), 100, 100), (149.9, 100, 99.9)):
            with self.subTest(adc=adc, before=before):
                with self.assertRaises(ac.CaptureError):
                    self.anchored().stamp(adc, 150, 10000, before, after)

    def test_evidence_is_numeric_bounds_and_fixed_labels(self):
        clock = self.anchored()
        clock.stamp(149.9, 150, 10000, 100, 100)
        evidence = clock.evidence(True)
        self.assertEqual(evidence['budget_s'], .02)
        self.assertEqual(evidence['block_frames'], 320)
        self.assertEqual(evidence['callbacks'], 1)
        self.assertEqual(evidence['stream_checks'], 1)
        json.dumps(evidence, allow_nan=False)


class RecorderLifecycleTests(unittest.TestCase):
    def setUp(self):
        self.stream = None
        self.in_callback = False
        self.clock_shift = 0
        self.callback_failure = False
        owner = self

        class FakeStream:
            def __init__(self, **kwargs):
                self.callback = kwargs['callback']
                owner.assertEqual(kwargs['blocksize'], 320)
                owner.stream = self
                self.aborts = self.closes = self.time_reads = 0

            @property
            def time(self):
                owner.assertFalse(owner.in_callback, 'PortAudio call inside audio callback')
                self.time_reads += 1
                return ac.time.monotonic() + 50 + owner.clock_shift

            def start(self):
                now = ac.time.monotonic()
                owner.in_callback = True
                try:
                    self.callback(b'\0\0'*320, 320,
                                  SimpleNamespace(currentTime=now+50, inputBufferAdcTime=now+49.9),
                                  owner.callback_failure)
                finally:
                    owner.in_callback = False

            def abort(self):
                self.aborts += 1

            def close(self):
                self.closes += 1

        class CallbackAbort(Exception):
            pass

        self.module = patch.dict('sys.modules', sounddevice=SimpleNamespace(
            RawInputStream=FakeStream, CallbackAbort=CallbackAbort))
        self.module.start()
        self.addCleanup(self.module.stop)
        self.night = patch.object(ac.datetime, 'datetime', wraps=datetime.datetime)
        self.night.start().fromtimestamp.return_value = SimpleNamespace(hour=23)
        self.addCleanup(self.night.stop)

    def test_start_check_and_stop_verify_outside_callback_and_keep_evidence(self):
        recorder = ac.Recorder(0)
        recorder.start()
        self.assertTrue(recorder.ready.is_set())
        self.assertEqual(recorder.buffer.size, 640)
        recorder.check()
        recorder.stop()
        recorder.stop()
        self.assertEqual(self.stream.time_reads, 15)
        self.assertEqual(self.stream.aborts, 1)
        self.assertEqual(self.stream.closes, 1)
        self.assertTrue(recorder.buffer.clock_evidence['valid'])
        self.assertEqual(recorder.buffer.clock_evidence['stream_checks'], 3)

    def test_failed_first_callback_closes_stream_and_clears_audio(self):
        self.callback_failure = True
        recorder = ac.Recorder(0)
        with self.assertRaisesRegex(ac.CaptureError, 'capture_not_ready'):
            recorder.start()
        self.assertEqual(recorder.buffer.size, 0)
        self.assertEqual(self.stream.closes, 1)
        self.assertFalse(recorder.buffer.clock_evidence['valid'])

    def test_check_rejects_stream_clock_step_and_finally_closes(self):
        recorder = ac.Recorder(0)
        recorder.start()
        self.clock_shift = .05
        with self.assertRaisesRegex(ac.CaptureError, 'capture_clock_changed'):
            recorder.check()
        recorder.stop()
        self.assertFalse(recorder.buffer.clock_evidence['valid'])
        self.assertEqual(self.stream.closes, 1)

    def test_final_check_marks_data_invalid_before_scoring(self):
        recorder = ac.Recorder(0)
        recorder.start()
        self.clock_shift = .05
        recorder.stop()
        self.assertEqual(recorder.buffer.error, 'capture_clock_changed')
        self.assertFalse(recorder.buffer.clock_evidence['valid'])
        self.assertEqual(self.stream.closes, 1)

    def test_scoring_retains_capture_clock_evidence_without_audio(self):
        recorder = ac.Recorder(0)
        recorder.start()
        recorder.stop()
        result = ac.score_answers([], [], 0, {'lines': []}, recorder.buffer, None)
        self.assertEqual(result['capture_clock'], recorder.buffer.clock_evidence)
        self.assertNotIn('chunks', json.dumps(result))


if __name__ == '__main__':
    unittest.main()
