import io
from contextlib import ExitStack
import json
from pathlib import Path
import tempfile
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import diagnostic_events as events
import diagnostics
import evaluation
import interleave
import journal_counts
import score
import repeat_trial


def event(t, message, unit='lamp-voice', pid='7'):
    return t, evaluation.Unit(unit, pid), message


def reminder(t, ident=1, delivery=1, state='said; its completion is kept, to be acknowledged'):
    return event(t, f'lamp-voice schedule-consumer: reminder id {ident} delivery {delivery}: {state}')


class EventTests(unittest.TestCase):
    def test_only_accepted_name_events_count_with_boundary_unknowns(self):
        accepted = 'lamp-name: heard its name: score=0.912 began_ms_ago=120 rescued=yes after_speech_ms=20'
        data = [event(12, accepted, 'lamp-name'), event(15, accepted, 'lamp-name'),
                event(10, accepted, 'lamp-name'), event(20, accepted, 'lamp-name'),
                event(11, accepted.replace('heard its name', 'near its name'), 'lamp-name'),
                event(13, accepted, 'lamp-voice'), event(22, accepted, 'lamp-name')]
        row = events.false_wakes(data, 10, 20, .01, complete=True)
        self.assertEqual((row['count'], row['boundary_count'], row['unknown_count']), (2, 2, 2))
        self.assertIsNone(row['rate_per_hour'])
        self.assertEqual(events.false_wakes([], 10, 20, .01, complete=True)['rate_per_hour'], 0)
        self.assertIsNone(events.false_wakes([], 10, 20, .01, complete=False)['rate_per_hour'])

    def test_retained_grammar_discards_content_and_is_idempotent(self):
        messages = [
            ('lamp-name', 'lamp-name: heard its name: score=0.912 began_ms_ago=120'),
            ('lamp-voice', 'lamp-voice schedule-consumer: reminder id 3 delivery 2: due, offered to the voice (attempt 2, late, 3 more as late in the same line, said as a repeat)'),
            ('lamp-voice', 'lamp-voice schedule-consumer: reminder id 3 delivery 2: said; its completion is kept, to be acknowledged'),
        ]
        for unit, message in messages:
            raw = f'1796000000.123 h {unit}[7]: {message}\n'
            kept = journal_counts.sanitize(raw)
            self.assertIsNotNone(kept)
            self.assertEqual(journal_counts.sanitize(kept), kept)
            invalid = journal_counts.sanitize(raw.rstrip()+' PRIVATE_CANARY\n')
            if invalid is not None:
                self.assertNotIn('PRIVATE_CANARY', invalid)
                self.assertIn('continuity observation', invalid)
        for message in ('said PRIVATE_CANARY', 'due, offered to the voice (attempt 2, PRIVATE_CANARY)',
                        'not completed: PRIVATE_CANARY', 'held: PRIVATE_CANARY'):
            self.assertIsNone(events.canonical('lamp-voice', reminder(10, state=message)[2]))

    def test_reminder_ids_deliveries_and_attempts_are_distinct(self):
        data = [reminder(10, state='due, offered to the voice (attempt 1)'),
                reminder(11, state='due, offered to the voice (attempt 1, late)'),
                reminder(12, state='due, offered to the voice (attempt 2)'),
                reminder(13, ident=2), reminder(14, delivery=2), reminder(15), reminder(16),
                event(12, 'lamp-voice second: request 1 piece 0 handed to the speaker: 900 ms of audio')]
        row = events.reminder_completions(data, 1, 1, 9, 20)
        self.assertEqual(row['offered_attempt_count'], 2)
        self.assertEqual(row['completion_lamp_s'], 15)
        self.assertEqual(row['speech_interval_association'], 'unknown')
        self.assertEqual(row['schedule_due_association'], 'unknown')
        self.assertFalse(row['complete'])
        self.assertFalse(events.reminder_completions(data, 3, 1, 9, 20)['completion_observed'])

    def test_nearby_generic_speech_does_not_complete_reminder(self):
        data = [reminder(10, state='due, offered to the voice (attempt 1)'),
                event(11, 'lamp-voice second: request 1 piece 0 handed to the speaker: 900 ms of audio')]
        self.assertFalse(events.reminder_completions(data, 1, 1, 9, 20)['completion_observed'])


class DriverTests(unittest.TestCase):
    def setUp(self):
        proof={'installed':{'sequence':17097,'commit':'a'*40},
               'integration':{'commit':'b'*40,'base':{'sequence':17097}},'status':'verified'}
        guard=patch.object(interleave.build_guard,'verify',return_value=proof)
        guard.start()
        self.addCleanup(guard.stop)
        continuity=patch.object(diagnostics.voice_continuity,'capture',return_value=None)
        continuity.start()
        self.addCleanup(continuity.stop)

    def fake_runner(self):
        clock = [100.0]
        def sleep(seconds): clock[0] += seconds
        def say(text, voice):
            start = clock[0]
            clock[0] += 1
            return start, clock[0]
        return SimpleNamespace(now=lambda: clock[0], time=SimpleNamespace(sleep=sleep), say=Mock(side_effect=say),
                               FOLLOW_PROCESS=SimpleNamespace(poll=lambda: None), actions=Mock())

    def test_no_call_room_talk_retains_only_counts_and_boundaries(self):
        r = self.fake_runner()
        row = diagnostics.no_call_block(r, .1, seconds=3, tail=2)
        self.assertEqual(row['t0'], 125)
        self.assertGreater(row['t1'], row['plays'][-1]['t1'])
        for call in r.say.call_args_list:
            self.assertNotIn('lamp', call.args[0].lower())
        self.assertNotIn('hiking', json.dumps(row))
        self.assertEqual(row['plays'][0]['expect'], 'hold')

    def test_disconnect_aborts_before_playback(self):
        r = self.fake_runner()
        r.FOLLOW_PROCESS.poll = lambda: 1
        with self.assertRaisesRegex(RuntimeError, 'journal_disconnected'):
            diagnostics.no_call_block(r, 0, seconds=1)
        r.say.assert_not_called()

    def test_reader_failure_is_not_a_healthy_silent_journal(self):
        r = self.fake_runner()
        r.FOLLOW_THREAD = SimpleNamespace(is_alive=lambda: False)
        with self.assertRaisesRegex(RuntimeError, 'journal_reader_stopped'): diagnostics.healthy(r)

    def test_timer_identity_filters_raw_response(self):
        raw = json.dumps({'result': {'status': 'committed', 'id': 4, 'delivery': 1, 'due_unix_ms': 1796000000000, 'text': 'PRIVATE_CANARY'}})
        self.assertNotIn('PRIVATE_CANARY', json.dumps(diagnostics.reminder_identity(raw)))
        for data in ({}, {'result': {'id': True}}, {'result': {'id': 1, 'delivery': 1, 'due_unix_ms': -1}}):
            with self.assertRaises(RuntimeError): diagnostics.reminder_identity(json.dumps(data))

    def test_exact_created_timer_is_cancelled_even_when_playback_fails(self):
        r = self.fake_runner()
        r.actions.side_effect = [json.dumps({'result': {'status': 'committed', 'id': 4, 'delivery': 1, 'due_unix_ms': 1796000000000}}),
                                 json.dumps({'result': {'status': 'committed', 'id': 4, 'cancelled': True}})]
        with patch.object(diagnostics, 'room_talk', side_effect=RuntimeError('playback_failed')):
            with self.assertRaisesRegex(RuntimeError, 'playback_failed'): diagnostics.reminder_block(r, 0)
        self.assertEqual(r.actions.call_args_list[-1].args, ('cancel_reminder', {'id': 4}))

    def test_reminder_pause_is_last_audio_end_and_missing_window_is_observed(self):
        r = self.fake_runner()
        r.actions.side_effect = [json.dumps({'result': {'status': 'committed', 'id': 4, 'delivery': 1, 'due_unix_ms': 133000}}),
                                json.dumps({'result': {'status': 'committed', 'id': 4, 'cancelled': True}})]
        block = diagnostics.reminder_block(r, 0)
        self.assertEqual(block['pause_start_mac_s'], block['plays'][-1]['t1'])
        self.assertGreaterEqual(block['t1'], 260)

    def test_default_plan_never_runs_device_or_audio(self):
        with patch('sys.stdout', io.StringIO()) as output, patch.object(diagnostics, 'execute') as execute:
            self.assertEqual(diagnostics.main([]), 0)
        execute.assert_not_called()
        self.assertEqual(json.loads(output.getvalue())['repeat_deadline_s'], 8)

    def test_execution_rejects_missing_room_and_daytime(self):
        with patch('sys.stderr', io.StringIO()), patch.object(diagnostics, 'execute') as execute:
            with self.assertRaises(SystemExit): diagnostics.main(['--execute'])
            with patch.object(diagnostics.datetime, 'datetime') as dt:
                dt.now.return_value = SimpleNamespace(hour=12)
                with self.assertRaises(SystemExit): diagnostics.main(['--execute', '--empty-room'])
        execute.assert_not_called()

    def test_rates_keep_distinct_exposures_and_incomplete_reminder(self):
        blocks = [{'kind': 'false_wakes', 't0': 10, 't1': 20, 'complete': True},
                  {'kind': 'required_repeats', 't0': 30, 't1': 60, 'complete': True,
                   'unknown_count': 0, 'repeat_count': 2, 'exhausted_calls': 1},
                  {'kind': 'reminder_association', 't0': 70, 't1': 90, 'complete': True,
                   'timer': {'id': 1, 'delivery': 1, 'due_unix_ms': 75000}, 'plays': [], 'pause_start_mac_s': 80}]
        rows = diagnostics.score_blocks(blocks, [reminder(80)], 0, .01, True)
        self.assertEqual([row['exposure_s'] for row in rows], [10, 30, 20])
        self.assertEqual(rows[1]['rate_per_hour'], 240)
        self.assertIsNone(rows[2]['rate_per_hour'])
        rows = diagnostics.score_blocks(blocks, [], 0, .01, False)
        self.assertTrue(all(row['rate_per_hour'] is None for row in rows))

    def test_interleave_adds_diagnostics_without_changing_scene_command_or_score(self):
        with tempfile.TemporaryDirectory() as directory:
            here = Path(directory)
            (here/'results').mkdir()
            def fake_run(command, **kwargs):
                if '--output' in command:
                    output = Path(command[command.index('--output')+1])
                    output.write_text(json.dumps({'rows': [], 'status': 'complete'}))
                else:
                    self.assertNotIn('--diagnostic-blocks', command)
                    label = command[command.index('--label')+1]
                    value = score.score_played([], [], 0)
                    value['measurement'] = {'duration_s': 100, 'complete': True}
                    (here/'results'/f'123-{label}-synthetic.json').write_text(json.dumps(value))
            with patch.object(interleave, 'HERE', here), patch.object(interleave.datetime, 'datetime') as dt, \
                 patch.object(interleave, 'transition'), patch.object(interleave, 'run_child', side_effect=fake_run):
                dt.now.return_value = SimpleNamespace(hour=23)
                value = interleave.run_blocks(interleave.plan(1), 0, 'test', here/'out.json', True)
            self.assertEqual(value['status'], 'complete')
            self.assertTrue(all('diagnostics' in b for b in value['blocks']))
            self.assertIsNone(value['comparison']['ratio'])

    def mock_execution(self, stack):
        r = diagnostics.runner
        stack.enter_context(patch.object(r, 'LOG', None))
        stack.enter_context(patch.object(r, 'PLAYS_PATH', None))
        stack.enter_context(patch.object(r, 'lines', []))
        stack.enter_context(patch.object(r, 'CLOCK_ERROR_S', .01))
        stack.enter_context(patch.object(r, 'clock_offset', side_effect=[.1, .15]))
        stack.enter_context(patch.object(r, 'actions', return_value='{"result":{"items":[]}}'))
        stack.enter_context(patch.object(r, 'FOLLOW_THREAD', None))
        stack.enter_context(patch.object(r.threading, 'Thread'))
        stack.enter_context(patch.object(r, 'stop_follow'))
        stack.enter_context(patch.object(diagnostics.time, 'sleep'))
        stack.enter_context(patch.object(diagnostics, 'wait'))
        stack.enter_context(patch.object(diagnostics, 'healthy'))
        stack.enter_context(patch.object(diagnostics, 'service_pids', return_value=[1, 2, 3]))
        stack.enter_context(patch.object(diagnostics.subprocess, 'run', side_effect=AssertionError('unmocked subprocess')))

    def test_diagnostic_failure_never_reuses_scene_timer_watermark(self):
        with tempfile.TemporaryDirectory() as directory:
            here = Path(directory)
            (here/'results').mkdir()
            def fake_run(command, **kwargs):
                self.assertNotIn('input', kwargs, 'broad stale-watermark restore must not run')
                if '--output' in command:
                    raise RuntimeError('diagnostic_failure')
                label = command[command.index('--label')+1]
                result = score.score_played([], [], 0)
                (here/'results'/f'123-{label}-synthetic.json').write_text(json.dumps(result))
            with patch.object(interleave, 'HERE', here), patch.object(interleave.datetime, 'datetime') as dt, \
                 patch.object(interleave, 'transition') as transition, \
                 patch.object(interleave, 'run_child', side_effect=fake_run) as run:
                dt.now.return_value = SimpleNamespace(hour=23)
                value = interleave.run_blocks(interleave.plan(1), 0, 'test', here/'out.json', True)
            self.assertEqual(value['status'], 'failed')
            self.assertEqual(value['comparison']['reason'], 'block_failed')
            self.assertEqual(run.call_count, 2)
            self.assertEqual(transition.call_args_list[-1].args, ('baseline',))

    def test_final_clock_uncertainty_uses_reclassification_copy(self):
        with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
            self.mock_execution(stack)
            first = {'kind': 'false_wakes', 't0': 10, 't1': 20, 'complete': True}
            repeated = {'kind': 'required_repeats', 't0': 30, 't1': 60, 'complete': True,
                        'plays': [], 'attempts': [], 'unknown_count': 0, 'repeat_count': 2, 'exhausted_calls': 1}
            last = {'kind': 'reminder_association', 't0': 70, 't1': 90, 'complete': True,
                    'timer': {'id': 1, 'delivery': 1, 'due_unix_ms': 75000}, 'plays': [], 'pause_start_mac_s': 80}
            stack.enter_context(patch.object(diagnostics, 'no_call_block', return_value=first))
            stack.enter_context(patch.object(repeat_trial, 'run_block', return_value=repeated))
            stack.enter_context(patch.object(diagnostics, 'reminder_block', return_value=last))
            check = stack.enter_context(patch.object(repeat_trial, 'reclassify', return_value={**repeated, 'unknown_count': 1}))
            value = diagnostics.execute(Path(directory)/'out.json')
            self.assertEqual(value['status'], 'complete')
            self.assertAlmostEqual(check.call_args.args[-1], .071)
            self.assertEqual(value['rows'][1]['unknown_count'], 1)
            self.assertIsNone(value['rows'][1]['rate_per_hour'])

    def test_owned_diagnostic_uses_receipt_times_without_direct_playback(self):
        with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
            self.mock_execution(stack)
            stack.enter_context(patch.object(diagnostics.runner.speaker_client, 'enabled', return_value=True))
            played = stack.enter_context(patch.object(diagnostics.runner, 'say', return_value=(100,101)))
            def block(r, offset):
                r.say('PRIVATE_CANARY')
                raise RuntimeError('fixture ends after one play')
            stack.enter_context(patch.object(diagnostics, 'no_call_block', side_effect=block))
            value = diagnostics.execute(Path(directory)/'out.json')
            self.assertEqual(value['playback_attempts'], [dict(t0=100,t1=101,word_count=1,complete=True)])
            played.assert_called_once_with('PRIVATE_CANARY', None)

    def test_failed_playback_keeps_count_only_attempt_and_restores_function(self):
        with tempfile.TemporaryDirectory() as directory, ExitStack() as stack:
            self.mock_execution(stack)
            original = diagnostics.runner.say
            stack.enter_context(patch.object(diagnostics, 'no_call_block',
                                            side_effect=lambda r, o: r.say('PRIVATE_CANARY', 'Samantha')))
            output = Path(directory)/'out.json'
            value = diagnostics.execute(output)
            self.assertEqual(value['status'], 'failed')
            self.assertEqual(value['playback_attempts'][0]['word_count'], 1)
            self.assertFalse(value['playback_attempts'][0]['complete'])
            self.assertIsNotNone(value['playback_attempts'][0]['t1'])
            self.assertIs(diagnostics.runner.say, original)
            self.assertNotIn('PRIVATE_CANARY', output.read_text())


if __name__ == '__main__': unittest.main()
