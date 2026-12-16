"""Acceptance boundaries, fail-closed parsing, and mocked complete replay/cache tests."""
import argparse
import contextlib
import copy
import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import wake_accept as w


class Gates(unittest.TestCase):
    def test_all_exact_boundaries_pass(self):
        self.assertEqual(w.gate({'quiet_calls': 12, 'calls': 339, 'noncalls': 80, 'ami': 10})['verdict'], 'PASS')

    def test_each_one_beyond_boundary_fails_without_cross_corpus_compensation(self):
        for key, value in [('quiet_calls', 11), ('calls', 338), ('noncalls', 81), ('ami', 11)]:
            values = {'quiet_calls': 41, 'calls': 400, 'noncalls': 0, 'ami': 0}
            values[key] = value
            with self.subTest(key=key):
                result = w.gate(values)
                self.assertEqual(result['verdict'], 'FAIL')
                self.assertFalse(result['checks'][key])

    def test_half_gain_is_applied_separately_and_rounded_down(self):
        self.assertEqual(w.BARS['noncalls_max'], (135 + 25) // 2)
        self.assertEqual(w.BARS['ami_max'], (15 + 6) // 2)

    def test_offline_pass_does_not_claim_live_pass(self):
        self.assertEqual(w.gate(w.EXPECTED['heylamp7'])['verdict'], 'PASS')
        rows = {role: {'metrics': w.EXPECTED['heylamp7'], 'sha256': 'c' * 64} for role in ('installed', 'heylamp7', 'candidate')}
        table = w.render({'models': rows, 'acceptance': {'verdict': 'PASS'}})
        self.assertIn('offline acceptance only', table)
        self.assertIn('>= 9/10; NOT EVALUATED', table)
        self.assertIn('offline far proxy', table)


class Output(unittest.TestCase):
    def parse(self, text, names=('a.pcm',)):
        with tempfile.TemporaryDirectory() as folder:
            p = Path(folder) / 'stdout'
            p.write_text(text)
            return w.parse_output(p, [(Path(name), 160000) for name in names])

    def test_events_and_peak_are_distinct(self):
        r = self.parse('a.pcm\theard\t1\t0.95\na.pcm\theard\t3\t0.96\na.pcm\thighest\t3\t0.96\nb.pcm\thighest\t1\t0.99\n', ('a.pcm', 'b.pcm'))
        self.assertEqual(len(r['a.pcm']['events']), 2)
        self.assertTrue(r['a.pcm']['heard'])
        self.assertFalse(r['b.pcm']['heard'])

    def test_empty_or_partial_output_is_not_zero_wakes(self):
        for text in ['', 'a.pcm\theard\t1\t0.95\n']:
            with self.subTest(text=text), self.assertRaises(ValueError): self.parse(text)

    def test_missing_second_file_fails(self):
        with self.assertRaises(ValueError):
            self.parse('a.pcm\thighest\t1\t0.1\n', ('a.pcm', 'b.pcm'))

    def test_wrong_order_extra_file_and_duplicate_completion_fail(self):
        for text in ['b.pcm\thighest\t1\t0.1\n',
                     'a.pcm\thighest\t1\t0.1\na.pcm\thighest\t1\t0.1\n',
                     'a.pcm\thighest\t1\t0.1\na.pcm\theard\t1\t0.95\n']:
            with self.subTest(text=text), self.assertRaises(ValueError): self.parse(text)

    def test_nonfinite_out_of_range_or_below_bar_hearings_fail(self):
        for time, score in [('nan', '.99'), ('1', 'nan'), ('-1', '.99'), ('20', '.99'), ('1', '1.1'), ('1', '.89')]:
            with self.subTest(time=time, score=score), self.assertRaises(ValueError):
                self.parse(f'a.pcm\theard\t{time}\t{score}\na.pcm\thighest\t1\t.99\n')

    def test_duplicate_hearing_and_unknown_kind_fail(self):
        for text in ['a.pcm\theard\t1\t.99\na.pcm\theard\t1\t.99\na.pcm\thighest\t1\t.99\n',
                     'a.pcm\tstop\t1\t.99\na.pcm\thighest\t1\t.99\n']:
            with self.subTest(text=text), self.assertRaises(ValueError): self.parse(text)

    def test_asset_traversal_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            for name in ['../outside', '/tmp/outside']:
                with self.subTest(name=name), self.assertRaises(ValueError): w.asset(Path(folder), name)


class Pipeline(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.temp = tempfile.TemporaryDirectory()
        cls.root = Path(cls.temp.name)
        cls.assets = cls.root / 'assets'
        (cls.assets / 'clips').mkdir(parents=True)
        (cls.assets / 'models').mkdir()
        clips = []
        for i in range(800):
            name = f'clips/{i:04}.pcm'
            (cls.assets / name).write_bytes(b'\0' * 640)
            clips.append({'id': f'{i:04}', 'path': name, 'samples': 320,
                          'label': 'call' if i < 400 else 'not-call', 'quiet': i < 41,
                          'sha256': w.sha(cls.assets / name)})
        cls.model_hashes = {}
        models = {}
        for role in w.MODEL_SHA:
            name = f'models/{role}.onnx'
            (cls.assets / name).write_bytes(role.encode())
            cls.model_hashes[role] = w.sha(cls.assets / name)
            models[role] = {'path': name, 'sha256': cls.model_hashes[role]}
        with (cls.assets / 'ami.pcm').open('wb') as f: f.truncate(28589568 * 2)
        cls.manifest = {'schema': 'wake-accept-inputs/1', 'clips': clips, 'models': models,
                        'ami': {'path': 'ami.pcm', 'samples': 28589568, 'sha256': w.sha(cls.assets / 'ami.pcm')}}
        w.write_json(cls.assets / 'manifest.json', cls.manifest)
        cls.input_sha = w.sha(cls.assets / 'manifest.json')
        cls.binary = cls.root / 'fake-runner'
        cls.binary.write_bytes(b'never executed; subprocess is mocked')
        cls.binary_sha = w.sha(cls.binary)
        cls.candidate = cls.root / 'seed.onnx'
        cls.candidate.write_bytes(b'candidate')

    @classmethod
    def tearDownClass(cls):
        cls.temp.cleanup()

    def setUp(self):
        self.output_root = Path(tempfile.mkdtemp(dir=self.root))
        self.invocations = []
        self.mode = 'complete'
        self.patchers = [patch.object(w, 'INPUT_SHA', self.input_sha),
                         patch.object(w, 'MODEL_SHA', self.model_hashes),
                         patch.object(w, 'BINARY_SHA', self.binary_sha)]
        for p in self.patchers: p.start()
        self.addCleanup(lambda: [p.stop() for p in reversed(self.patchers)])

    def args(self, name='result'):
        return argparse.Namespace(assets=self.assets, out=self.output_root / name,
            binary=self.binary, candidate=self.candidate, candidate_sha256=None,
            cache=self.output_root / 'cache', jobs=1, timeout=1)

    def detector(self, command, *, stdout, stderr, env, timeout):
        role = (Path(command[2]) / 'name.onnx').read_text()
        self.invocations.append(role)
        self.assertEqual(command[3:7], ['--step-ms', '10', '--wake', '0.03'])
        self.assertEqual({k:v for k,v in env.items() if k.startswith(('LAMP_', 'PAI_'))}, {'LAMP_NAME_INPUT_GAIN':'off'})
        files = list(map(Path, command[7:]))
        if role == 'candidate' and self.mode == 'failed':
            return subprocess.CompletedProcess(command, 7)
        if role == 'candidate' and self.mode == 'timeout':
            raise subprocess.TimeoutExpired(command, timeout)
        values = {'candidate': {'quiet_calls': 12, 'calls': 339, 'noncalls': 80, 'ami': 10}, **w.EXPECTED}[role]
        for path in files:
            if path.name == 'ami.pcm':
                for i in range(values['ami']): stdout.write(f'{path}\theard\t{1+2*i}\t.99\n')
                stdout.write(f'{path}\thighest\t1\t.99\n')
                continue
            i = int(path.stem)
            heard = i < values['quiet_calls'] or (41 <= i < 41 + values['calls'] - values['quiet_calls']) or (400 <= i < 400 + values['noncalls'])
            if heard: stdout.write(f'{path}\theard\t0\t.99\n')
            if not (role == 'candidate' and self.mode == 'truncated' and i == 799):
                stdout.write(f'{path}\thighest\t0\t.99\n')
        return subprocess.CompletedProcess(command, 0)

    def execute(self, args):
        with patch.object(w.subprocess, 'run', side_effect=self.detector), \
             patch.dict(os.environ, {'PAI_NAME_NEAR': 'on', 'PAI_NAME_INPUT_GAIN': 'plus6', 'LAMP_NAME_NEAR': 'on', 'LAMP_NAME_INPUT_GAIN': 'plus6'}), \
             contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
            return w.execute(args)

    def test_complete_pipeline_passes_at_exact_cutoffs_and_keeps_live_unknown(self):
        args = self.args()
        self.assertEqual(self.execute(args), 0)
        report = json.loads((args.out / 'report.json').read_text())
        self.assertEqual(report['models']['candidate']['metrics']['calls'], 339)
        self.assertEqual(report['live_same_pose_far']['status'], 'NOT_EVALUATED')
        self.assertEqual(report['volume45_capture_replay']['status'], 'NOT_RETAINED')
        self.assertEqual(len(self.invocations), 6)

    def test_references_are_reparsed_from_verified_cache_candidate_is_always_fresh(self):
        self.assertEqual(self.execute(self.args('one')), 0)
        self.invocations.clear()
        self.assertEqual(self.execute(self.args('two')), 0)
        self.assertEqual(self.invocations, ['candidate', 'candidate'])
        report = json.loads((self.output_root/'two/report.json').read_text())
        self.assertEqual(report['models']['installed']['source'], 'verified cache')

    def test_corrupt_cached_output_fails_closed(self):
        self.assertEqual(self.execute(self.args('one')), 0)
        path = next((self.output_root/'cache').glob('*/clips.stdout'))
        path.write_text(path.read_text() + 'forged\n')
        args = self.args('two')
        self.assertEqual(self.execute(args), 2)
        self.assertFalse((args.out/'report.json').exists())
        self.assertIn('cache hash mismatch', (args.out/'error.json').read_text())

    def test_wrong_reference_identity_fails_closed(self):
        self.assertEqual(self.execute(self.args('one')), 0)
        path = next((self.output_root/'cache').glob('*/receipt.json'))
        data = json.loads(path.read_text())
        data['identity']['bar'] = .8
        w.write_json(path, data)
        self.assertEqual(self.execute(self.args('two')), 2)

    def test_failed_truncated_or_timed_out_candidate_never_gets_verdict(self):
        for mode in ('failed','truncated','timeout'):
            with self.subTest(mode=mode):
                self.mode = mode
                args = self.args(mode)
                self.assertEqual(self.execute(args), 2)
                self.assertTrue((args.out/'error.json').exists())
                self.assertFalse((args.out/'report.json').exists())
                if mode == 'timeout':
                    self.assertLess(len((args.out/'error.json').read_text()), 1000)
                    receipt=json.loads((args.out/'candidate/runs.json').read_text())
                    self.assertEqual(receipt['clips']['status'], 'timeout')

    def test_wrong_candidate_pin_fails_before_detector(self):
        args = self.args()
        args.candidate_sha256 = '0'*64
        self.assertEqual(self.execute(args), 2)
        self.assertEqual(self.invocations, [])

    def test_wrong_manifest_pin_fails_before_detector(self):
        with patch.object(w, 'INPUT_SHA', '0'*64):
            self.assertEqual(self.execute(self.args()), 2)
        self.assertEqual(self.invocations, [])

    def test_existing_evidence_is_never_overwritten(self):
        args = self.args()
        args.out.mkdir()
        (args.out/'keep').write_text('evidence')
        with self.assertRaises(FileExistsError): self.execute(args)
        self.assertEqual((args.out/'keep').read_text(), 'evidence')

    def test_source_edit_mid_run_fails_closed_and_identity_stays_pinned(self):
        original_sha = w.sha
        changed = [False]
        original_detector = self.detector
        def edit_during_inference(*args, **kwargs):
            result = original_detector(*args, **kwargs)
            changed[0] = True
            return result
        def sha_after_edit(path):
            if Path(path).resolve() == Path(w.__file__).resolve() and changed[0]:
                return '0' * 64
            return original_sha(path)
        args = self.args()
        with patch.object(self, 'detector', side_effect=edit_during_inference), patch.object(w, 'sha', side_effect=sha_after_edit):
            self.assertEqual(self.execute(args), 2)
            self.assertEqual(w.identity(self.assets, 'f' * 64)['suite_sha256'], w.SUITE_SHA)
        self.assertIn('suite source changed during replay', (args.out / 'error.json').read_text())
        self.assertFalse((args.out / 'report.json').exists())

    def test_frontend_snapshot_change_during_run_is_error(self):
        original = self.detector
        def corrupt_frontend(command, **kwargs):
            result = original(command, **kwargs)
            if (Path(command[2]) / 'name.onnx').read_text() == 'candidate':
                (Path(command[2]) / 'embedding_model.onnx').write_bytes(b'changed')
            return result
        args = self.args()
        with patch.object(self, 'detector', side_effect=corrupt_frontend):
            self.assertEqual(self.execute(args), 2)
        self.assertIn('model snapshot changed', (args.out / 'error.json').read_text())
        self.assertFalse((args.out / 'report.json').exists())

    def test_calibration_mismatch_is_error_not_an_adjusted_acceptance_bar(self):
        with self.assertRaises(ValueError):
            w.validate_reference('installed', {'quiet_calls':12,'calls':240,'noncalls':135,'ami':15})

if __name__ == '__main__': unittest.main()
