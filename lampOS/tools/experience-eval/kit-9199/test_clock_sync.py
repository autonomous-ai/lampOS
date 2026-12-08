"""Offline clock transport and playback-gate regressions; never contact a lamp."""
from contextlib import ExitStack
import datetime
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

import answer_capture
import run as runner


class ClockSyncTests(unittest.TestCase):
    def setUp(self):
        self.stack = ExitStack()
        self.addCleanup(self.stack.close)
        self.stack.enter_context(patch.object(runner, 'CLOCK_ERROR_S', None))
        self.original_ssh = list(runner.SSH)
        self.master = Mock()
        self.master.poll.return_value = None
        self.master.wait.return_value = 0
        self.elapsed = 1000.0
        self.offset = .4
        self.delays = [.018, .014, .012, .016, .020]
        self.samples = []
        self.paths = []
        self.controls = []
        self.sample_outputs = None
        self.sample_codes = None
        self.sample_error = None
        self.control_error = None
        self.pending_checks = 0
        self.popen = self.stack.enter_context(patch.object(runner.subprocess, 'Popen', side_effect=self.start))
        self.execute = self.stack.enter_context(patch.object(runner.subprocess, 'run', side_effect=self.command))
        self.stack.enter_context(patch.object(runner, 'now', side_effect=lambda: self.elapsed))
        self.stack.enter_context(patch.object(runner.time, 'sleep'))

    def start(self, command, **kwargs):
        self.assertIn('ControlMaster=yes', command)
        self.assertIn('ControlPersist=no', command)
        self.assertIn('-N', command)
        self.assertEqual(command[-1], runner.HOST)
        control = next(x for x in command if x.startswith('ControlPath='))
        path = Path(control.split('=', 1)[1])
        self.assertEqual(stat.S_IMODE(path.parent.stat().st_mode), 0o700)
        self.assertLess(len(os.fsencode(str(path))), 104)
        self.paths.append(path)
        self.elapsed += .62  # The reported cold handshake must not enter a sample.
        return self.master

    def command(self, command, **kwargs):
        self.assertIn('ControlMaster=no', command)
        self.assertIn('ProxyCommand=false', command)
        self.assertIn('ControlPath=' + str(self.paths[-1]), command)
        if '-O' in command:
            operation = command[command.index('-O') + 1]
            self.controls.append(operation)
            if operation == 'exit' and self.control_error:
                raise self.control_error
            code = int(operation == 'check' and self.pending_checks > 0)
            if code:
                self.pending_checks -= 1
            return subprocess.CompletedProcess(command, code, '', '')
        self.assertEqual(command[-1], 'date +%s.%N')
        index = len(self.samples)
        self.samples.append(command)
        delay = self.delays[index % 5]
        remote = self.elapsed + delay / 2 + self.offset
        self.elapsed += delay
        if self.sample_error:
            raise self.sample_error
        output = self.sample_outputs[index] if self.sample_outputs else str(remote)
        code = self.sample_codes[index] if self.sample_codes else 0
        return subprocess.CompletedProcess(command, code, output, 'ignored SSH diagnostic')

    def assert_cleaned(self):
        self.assertEqual(self.controls[-1], 'exit')
        self.master.wait.assert_called()
        for path in self.paths:
            self.assertFalse(path.parent.exists())
        self.assertEqual(runner.SSH, self.original_ssh)

    def test_five_warm_samples_exclude_cold_handshake_and_pick_fastest(self):
        self.pending_checks = 2
        self.assertAlmostEqual(runner.clock_offset(), self.offset)
        self.assertAlmostEqual(runner.CLOCK_ERROR_S, .006)
        self.assertEqual(len(self.samples), 5)
        self.popen.assert_called_once()
        self.assertEqual(self.controls, ['check', 'check', 'check', 'exit'])
        self.assert_cleaned()

    def test_final_batch_has_new_private_master(self):
        runner.clock_offset()
        runner.clock_offset()
        self.assertEqual(self.popen.call_count, 2)
        self.assertEqual(len(self.samples), 10)
        self.assertNotEqual(self.paths[0], self.paths[1])
        self.assert_cleaned()

    def test_slow_warm_samples_still_exceed_limit(self):
        self.delays = [.62] * 5
        runner.clock_offset()
        self.assertAlmostEqual(runner.CLOCK_ERROR_S, .31)
        self.assertGreater(runner.CLOCK_ERROR_S, .1)
        self.assert_cleaned()

    def test_invalid_and_nonfinite_samples_cannot_verify_clock(self):
        self.sample_outputs = ['', 'invalid', 'nan', 'inf', '-inf']
        self.assertEqual(runner.clock_offset(), 0)
        self.assertIsNone(runner.CLOCK_ERROR_S)
        self.assert_cleaned()

    def test_failed_commands_cannot_supply_timestamp(self):
        self.sample_codes = [255] * 5
        self.assertEqual(runner.clock_offset(), 0)
        self.assertIsNone(runner.CLOCK_ERROR_S)
        self.assert_cleaned()

    def test_sample_timeouts_leave_clock_unverified(self):
        self.sample_error = subprocess.TimeoutExpired('fake ssh', 10)
        self.assertEqual(runner.clock_offset(), 0)
        self.assertEqual(len(self.samples), 5)
        self.assertIsNone(runner.CLOCK_ERROR_S)
        self.assert_cleaned()

    def test_interrupt_and_io_failure_close_master(self):
        for error in (KeyboardInterrupt(), OSError('synthetic I/O failure')):
            with self.subTest(error=type(error).__name__):
                self.sample_error = error
                with self.assertRaises(type(error)):
                    runner.clock_offset()
                self.assertIsNone(runner.CLOCK_ERROR_S)
                self.assert_cleaned()

    def test_failed_start_discards_previous_uncertainty(self):
        runner.CLOCK_ERROR_S = .01
        self.master.poll.return_value = 255
        with self.assertRaisesRegex(RuntimeError, 'clock_sync_connection_failed'):
            runner.clock_offset()
        self.assertEqual(self.samples, [])
        self.assertIsNone(runner.CLOCK_ERROR_S)
        self.assert_cleaned()

    def test_startup_timeout_closes_master_before_any_samples(self):
        with patch.object(runner.time, 'monotonic', side_effect=[0, 11]):
            with self.assertRaisesRegex(RuntimeError, 'clock_sync_connection_timeout'):
                runner.clock_offset()
        self.assertEqual(self.samples, [])
        self.assert_cleaned()

    def test_stuck_master_is_terminated_and_reaped(self):
        self.control_error = subprocess.TimeoutExpired('fake exit', 2)
        self.master.wait.side_effect = [subprocess.TimeoutExpired('fake master', 3),
                                        subprocess.TimeoutExpired('fake master', 3), 0]
        runner.clock_offset()
        self.master.terminate.assert_called_once()
        self.master.kill.assert_called_once()
        self.assertEqual(self.master.wait.call_count, 3)
        self.assert_cleaned()


class PlaybackGateTests(unittest.TestCase):
    def run_gate(self, uncertainty):
        with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
            stack.enter_context(patch.object(runner, 'HERE', directory))
            stack.enter_context(patch.object(runner, 'lines', []))
            for name in ('RECORDER', 'DECODER', 'PLAYS_PATH', 'LOG', 'FOLLOW_THREAD', 'FOLLOW_PROCESS'):
                stack.enter_context(patch.object(runner, name, None))
            stack.enter_context(patch.object(runner, 'CLOCK_ERROR_S', uncertainty))
            stack.enter_context(patch.object(runner, 'clock_offset', return_value=.4))
            stack.enter_context(patch.object(runner.sys, 'argv', ['run.py', '--scenes', 'A', '--no-day-zone',
                '--judge-answers', '--empty-room', '--mic-device', '0']))
            stack.enter_context(patch.object(runner.datetime, 'datetime', wraps=datetime.datetime))
            runner.datetime.datetime.now.return_value = datetime.datetime(2026, 12, 1, 23, 30)
            stack.enter_context(patch.object(runner.os.path, 'isfile', return_value=True))
            stack.enter_context(patch.object(runner, 'lamp', side_effect=['17254', '0']))
            scripts = stack.enter_context(patch.object(runner, 'lamp_script', return_value='ok'))
            stack.enter_context(patch.object(runner.subprocess, 'run', side_effect=AssertionError('unmocked I/O')))
            stack.enter_context(patch.object(runner.threading, 'Thread'))
            stack.enter_context(patch.object(runner.time, 'sleep'))
            stack.enter_context(patch.object(runner, 'wait_for', return_value=(None, None)))
            stack.enter_context(patch.object(answer_capture, 'Decoder'))
            recorder = stack.enter_context(patch.object(answer_capture, 'Recorder'))
            stack.enter_context(patch.object(answer_capture, 'score_answers', return_value=None))
            spoken = stack.enter_context(patch.object(runner, 'say', return_value=(100, 101)))
            stack.enter_context(patch('builtins.print'))
            if uncertainty is None or uncertainty > .1:
                with self.assertRaisesRegex(answer_capture.CaptureError, 'clock_sync_unverified'):
                    runner.main()
                spoken.assert_not_called()
                recorder.assert_not_called()
            else:
                self.assertEqual(runner.main(), 2)  # Stop after a mocked, unheard warmup.
                spoken.assert_called_once()
                recorder.return_value.start.assert_called_once()
            self.assertIn(unittest.mock.call('restore.sh'), scripts.call_args_list)

    def test_unverified_and_above_limit_clocks_block_capture_and_playback(self):
        for uncertainty in (None, .100001, .31):
            with self.subTest(uncertainty=uncertainty):
                self.run_gate(uncertainty)

    def test_at_limit_and_warm_samples_allow_mocked_warmup(self):
        for uncertainty in (.1, .006):
            with self.subTest(uncertainty=uncertainty):
                self.run_gate(uncertainty)


if __name__ == '__main__':
    unittest.main()
