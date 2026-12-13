"""Speaker helpers with mocked process I/O; AppleScript is compiled, never run."""
from pathlib import Path
import shlex
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch
import speaker_state as speaker


class Speaker(unittest.TestCase):
    def test_strict_numeric_state(self):
        self.assertEqual(speaker.parse('STATE 0 true\n'), ('STATE', 0, True))
        self.assertEqual(speaker.parse('SET 100 false'), ('SET', 100, False))
        for text in ['STATE 101 false', 'STATE -1 false', 'STATE missing value false',
                     'STATE 3 unknown', 'SET 5 false\nextra', 'FAILED']:
            with self.subTest(text=text), self.assertRaises(speaker.Incomplete):
                speaker.parse(text)

    def test_source_reads_both_fields_and_changes_only_output_volume(self):
        source = speaker.script('set', 70, 35)
        self.assertIn('output muted of beforeState', source)
        self.assertIn('output volume of beforeState', source)
        self.assertIn('set volume output volume 35\n', source)
        self.assertNotIn('without output muted', source)
        self.assertNotIn('set volume output muted', source)
        self.assertNotIn('input volume', source)
        self.assertLess(source.index('return showState("KEPT"'), source.index('set volume output volume'))

    def test_untrusted_or_out_of_range_targets_never_execute(self):
        with patch.object(speaker.subprocess, 'run') as execute:
            for value in [-1, 101, True, '35; quit']:
                with self.assertRaises(speaker.Incomplete):
                    speaker.invoke('set', 70, value)
            execute.assert_not_called()

    def test_local_set_requires_exact_readback(self):
        with patch.object(speaker.subprocess, 'run') as execute:
            for output in ['SET 35 true', 'SET 34 false', 'STATE 35 false', 'INCOMPLETE']:
                execute.return_value = subprocess.CompletedProcess([], 0, output, '')
                with self.assertRaises(speaker.Incomplete):
                    speaker.invoke('set', 70, 35)
            execute.return_value = subprocess.CompletedProcess([], 0, 'SET 35 false', '')
            self.assertEqual(speaker.invoke('set', 70, 35), 'SET 35 false')
            self.assertEqual(execute.call_args.kwargs['timeout'], 15)

    def test_changed_volume_or_mute_is_reported_preserved(self):
        with patch.object(speaker.subprocess, 'run') as execute:
            for output in ['KEPT 24 false', 'KEPT 70 true']:
                execute.return_value = subprocess.CompletedProcess([], 0, output, '')
                self.assertEqual(speaker.invoke('set', 70, 35), output)

    def test_remote_quoting_and_bounded_transport(self):
        with patch.object(speaker.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, 'STATE 45 false', '')) as execute:
            self.assertEqual(speaker.invoke('get', host='fixture@host', control_path='/tmp/space here/%C'), 'STATE 45 false')
            command = execute.call_args.args[0]
            self.assertEqual(command[-2], 'fixture@host')
            self.assertEqual(shlex.split(command[-1]), ['osascript', '-e', speaker.script('get')])
            self.assertIn('ServerAliveCountMax=2', command)
            self.assertIn('ControlPath=/tmp/space here/%C', command)

    def test_timeout_and_nonzero_are_incomplete_without_retry(self):
        with patch.object(speaker.subprocess, 'run', side_effect=subprocess.TimeoutExpired('fixture', 15)) as execute:
            with self.assertRaises(speaker.Incomplete):
                speaker.invoke('set', 70, 35)
            self.assertEqual(execute.call_count, 1)
        with patch.object(speaker.subprocess, 'run', return_value=subprocess.CompletedProcess([], 9, 'SET 35 false', '')):
            with self.assertRaises(speaker.Incomplete):
                speaker.invoke('set', 70, 35)

    @unittest.skipUnless(shutil.which('osacompile'), 'Mac AppleScript compiler only')
    def test_actual_applescript_syntax_without_execution(self):
        with tempfile.TemporaryDirectory() as directory:
            for i, source in enumerate([speaker.script('get'), speaker.script('set', 35, 70), speaker.script('set', 70, 35)]):
                result = subprocess.run(['osacompile', '-o', str(Path(directory) / f'{i}.scpt'), '-'],
                                        input=source, text=True, capture_output=True, timeout=15)
                self.assertEqual(result.returncode, 0, result.stderr)


if __name__ == '__main__':
    unittest.main(verbosity=2)
