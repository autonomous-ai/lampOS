import argparse
import datetime
import io
import json
import os
import time
from pathlib import Path
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import answer_capture as ac
import run as runner
import score
import journal_counts
from test_score import play, request


class CaptureTests(unittest.TestCase):
    def test_partial_decoder_response_obeys_deadline(self):
        read_fd, write_fd = os.pipe()
        with os.fdopen(read_fd, 'rb', buffering=0) as read, os.fdopen(write_fd, 'wb', buffering=0) as write:
            decoder = object.__new__(ac.Decoder)
            decoder.process = SimpleNamespace(stdout=read)
            write.write(b'{')
            started = time.monotonic()
            with self.assertRaises(ac.CaptureError): decoder._read(.02)
            self.assertLess(time.monotonic() - started, .5)

    def test_nonconsuming_decoder_write_obeys_deadline(self):
        read_fd, write_fd = os.pipe()
        with os.fdopen(read_fd, 'rb', buffering=0), os.fdopen(write_fd, 'wb', buffering=0) as write:
            os.set_blocking(write_fd, False)
            decoder = object.__new__(ac.Decoder)
            decoder.process = SimpleNamespace(stdin=write)
            started = time.monotonic()
            with self.assertRaises(ac.CaptureError): decoder._write(b'x' * 2000000, started + .02)
            self.assertLess(time.monotonic() - started, .5)

    def test_unknown_journal_content_never_reaches_retained_events(self):
        unknown = journal_counts.sanitize('1796000000.1 h lamp-voice[42]: PRIVATE_CANARY\n')
        self.assertNotIn('PRIVATE_CANARY', unknown)
        self.assertIn('continuity observation', unknown)
        line = journal_counts.sanitize("1796000000.1 h lamp-voice[42]: lamp-voice second: request 1: memory scope the room's: PRIVATE_CANARY\n")
        self.assertNotIn('PRIVATE_CANARY', line)
        self.assertIsNotNone(next(iter(score.requests(score.parse([line])).values()))['began'])
        verdict = journal_counts.sanitize('1796000000.2 h lamp-voice[42]: lamp-voice second: request 1: its answer is played: PRIVATE_CANARY\n')
        self.assertNotIn('PRIVATE_CANARY', verdict)
        self.assertIn('played: other', verdict)

    def test_measured_clock_uncertainty_prevents_false_correctness(self):
        events = request(1,111.05,112,audio=116)
        plays = [play(0,100,111),play(1,111,114)]
        decoder = Mock()
        scored = score.score_played(events,plays,0,uncertainty=.09)
        result = ac.score_answers(events,plays,0,scored,Mock(),decoder)
        self.assertEqual(result['counts']['unknown'],2)
        decoder.judge.assert_not_called()

    def pcm(self, seconds):
        return b'\1\0' * round(ac.RATE * seconds)

    def test_extracts_only_requested_interval_and_clears(self):
        b=ac.PCMBuffer(3)
        b.append(self.pcm(1), 100)
        b.append(self.pcm(1), 101)
        audio=b.extract(100.5,101.5)
        self.assertEqual(len(audio),ac.RATE*2)
        retained=b.chunks[0][2]
        b.clear()
        self.assertEqual(b.size,0)
        self.assertFalse(b.chunks)
        self.assertEqual(set(retained),{0})

    def test_bounds_and_discontinuities_fail_closed(self):
        for mode in ('limit','gap','status'):
            with self.subTest(mode=mode):
                b=ac.PCMBuffer(1)
                b.append(self.pcm(.8),100)
                b.append(self.pcm(.4) if mode=='limit' else self.pcm(.1),
                         102 if mode=='gap' else 100.8,mode=='status')
                with self.assertRaises(ac.CaptureError): b.extract(100,100.5)
                self.assertLessEqual(b.size,ac.RATE*2)

    def test_missing_coverage_is_not_padded_with_silence(self):
        b=ac.PCMBuffer(2); b.append(self.pcm(1),100)
        with self.assertRaises(ac.CaptureError): b.extract(99.9,100.5)
        with self.assertRaises(ac.CaptureError): b.extract(100.5,101.1)

    def test_correctness_uses_owned_request_and_only_fixed_results(self):
        events=request(1,101,103,audio=106)
        plays=[play(0,100,104)]
        scored=score.score_played(events,plays,0)
        buffer=ac.PCMBuffer(10); buffer.append(self.pcm(10),100)
        decoder=Mock(); decoder.judge.return_value={'verdict':'correct','reason':'matched_truth',
            'transcript_word_count':3,'audio_seconds':1.5,'decode_s':.1}
        result=ac.score_answers(events,plays,0,scored,buffer,decoder)
        self.assertEqual(result['counts']['correct'],1)
        self.assertEqual(decoder.judge.call_args.args[:3],('A',0,'line'))
        self.assertNotIn('pcm',json.dumps(result))

    def test_prompt_overlap_cannot_be_judged(self):
        events=request(1,101,102,audio=103)
        plays=[play(0,100,104)]
        decoder=Mock()
        result=ac.score_answers(events,plays,0,score.score_played(events,plays,0),Mock(),decoder)
        self.assertEqual(result['lines'][0]['reason'],'overlapping_audio')
        decoder.judge.assert_not_called()

    def test_other_answer_overlap_cannot_be_judged(self):
        events=request(1,101,102,audio=106)+request(2,90,91,audio=106.5)
        plays=[play(0,100,104)]
        decoder=Mock()
        result=ac.score_answers(events,plays,0,score.score_played(events,plays,0),Mock(),decoder)
        self.assertEqual(result['lines'][0]['reason'],'overlapping_audio')
        decoder.judge.assert_not_called()

    def test_missing_reminder_context_is_unknown(self):
        events=request(1,101,102,audio=106)
        plays=[play(0,100,104,'E')]
        decoder=Mock()
        result=ac.score_answers(events,plays,0,score.score_played(events,plays,0),Mock(),decoder)
        self.assertEqual(result['lines'][0]['reason'],'reminder_context_unverified')
        decoder.judge.assert_not_called()

    def test_closed_decoder_result_rejects_transcript_and_private_reason(self):
        good={'verdict':'unknown','reason':'unresolved_truth','transcript_word_count':0,'audio_seconds':1,'decode_s':.1}
        ac.validate_result(good)
        for bad in (dict(good,transcript='private-canary'),dict(good,reason='private-canary'),dict(good,decode_s=float('nan'))):
            with self.assertRaises(ac.CaptureError):ac.validate_result(bad)

    def test_live_capture_gate_runs_before_any_device_command(self):
        cases=[['--judge-answers'],['--judge-answers','--empty-room','--mic-device','0']]
        for args in cases:
            with self.subTest(args=args), patch.object(runner.sys,'argv',['run.py']+args), \
                 patch.object(runner,'lamp') as lamp,patch.object(runner.datetime,'datetime') as clock, \
                 patch('sys.stderr',io.StringIO()):
                clock.now.return_value=SimpleNamespace(hour=12)
                with self.assertRaises(SystemExit):runner.main()
                lamp.assert_not_called()

    def test_cleanup_stops_and_clears_after_runner_failure(self):
        recorder,decoder=Mock(),Mock()
        with patch.object(runner,'RECORDER',recorder),patch.object(runner,'DECODER',decoder), \
             patch.object(runner,'run_main',side_effect=RuntimeError('synthetic failure')):
            with self.assertRaises(RuntimeError):runner.main()
        recorder.stop.assert_called_once()
        recorder.buffer.clear.assert_called_once()
        decoder.close.assert_called_once()


if __name__=='__main__': unittest.main()
