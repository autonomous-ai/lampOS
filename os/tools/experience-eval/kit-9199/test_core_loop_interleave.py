import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import build_guard
import core_loop_pair
import interleave
from test_architecture_report import result


class CoreLoopInterleaveTests(unittest.TestCase):
    def session(self):
        session=Mock(spec=core_loop_pair.Session)
        session.identity_key='integration'
        proof={'installed':{'sequence':17097,'commit':'a'*40},
               'integration':{'commit':'b'*40,'base':{'sequence':17097}},'status':'verified',
               'manifest_sha256':'c'*64}
        session.verify.side_effect=lambda arm,phase:{**proof,'arm':arm,'phase':phase,
            'arm_verification':{'status':'verified','loop':'off' if arm=='baseline' else 'on'}}
        session.restore.return_value={**proof,'arm':'baseline','phase':'after_restore','restoration':'installed_product'}
        return session

    def execute(self, directory, session, leak=False):
        here=Path(directory);(here/'results').mkdir()
        def child(command,**kwargs):
            self.assertIn('--measure-cpu',command)
            label=command[command.index('--label')+1]
            value=result()
            if leak:value['architecture_timing']={'arm_leaks':1}
            (here/'results'/f'1-{label}-synthetic.json').write_text(json.dumps(value))
        with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
             patch.object(interleave,'run_child',side_effect=child):
            clock.now.return_value=SimpleNamespace(hour=23)
            return interleave.run_blocks(interleave.plan(2),0,'test',here/'summary.json',arm_session=session)

    def test_parent_records_show_labels_and_restoration_proof(self):
        session=self.session()
        with tempfile.TemporaryDirectory() as d:value=self.execute(d,session)
        self.assertEqual(value['status'],'complete')
        self.assertEqual(value['architecture']['arm_labels'],{'baseline':'loop off','new':'loop on'})
        self.assertEqual([c.args[0] for c in session.transition.call_args_list],['baseline','new','baseline','new'])
        session.restore.assert_called_once()
        self.assertEqual(value['build_checks'][-1]['restoration'],'installed_product')
        self.assertEqual(value['blocks'][0]['manifest_sha256'],'c'*64)
        self.assertEqual(value['architecture']['overall'],'INCONCLUSIVE')
        self.assertIsNone(value['comparison']['keep'])
        self.assertEqual(value['comparison']['reason'],'architecture_inconclusive')
        self.assertIn('legacy_comparison',value)

    def test_restore_refusal_is_retained_and_session_fails(self):
        session=self.session()
        session.restore.side_effect=build_guard.Refusal('test_restore',{'reason':'test_restore',
            'status':'refused','phase':'after_restore','installed':None,'integration':None})
        with tempfile.TemporaryDirectory() as d,patch('sys.stdout',io.StringIO()):value=self.execute(d,session)
        self.assertEqual(value['status'],'failed')
        self.assertEqual(value['build_checks'][-1]['reason'],'test_restore')

    def test_policy_clock_in_off_arm_stops_blocks_and_restores(self):
        session=self.session()
        with tempfile.TemporaryDirectory() as d:value=self.execute(d,session,leak=True)
        self.assertEqual(value['status'],'failed')
        self.assertEqual(value['comparison']['reason'],'timing_contract_arm_leak')
        self.assertEqual(len(value['blocks']),1)
        session.restore.assert_called_once()

    def test_plan_mode_is_offline_even_with_missing_manifest(self):
        with patch('subprocess.run',side_effect=AssertionError('unexpected I/O')),patch('sys.stdout',io.StringIO()) as out:
            self.assertEqual(interleave.main(['--core-loop-pair','--diagnostic-blocks']),0)
        self.assertEqual(json.loads(out.getvalue())['new'],'integration_R_verified_loop_on')

    def test_two_experiment_modes_are_mutually_exclusive(self):
        with patch('subprocess.run',side_effect=AssertionError('unexpected I/O')),patch('sys.stderr',io.StringIO()):
            with self.assertRaises(SystemExit):interleave.main(['--core-loop-pair','--new-arm-receipt','none'])


if __name__=='__main__':unittest.main()
