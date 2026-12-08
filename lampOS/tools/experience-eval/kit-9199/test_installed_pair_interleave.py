import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import build_guard
import installed_pair
import interleave
from test_architecture_report import result
from test_installed_pair import receipt


class InstalledInterleaveTests(unittest.TestCase):
    def session(self):
        session=Mock(spec=installed_pair.Session);session.identity_key='installed_pair'
        proof={'status':'verified','installed':receipt()['build'],'installed_pair':receipt(),'manifest_sha256':'c'*64}
        session.verify.side_effect=lambda arm,phase:{**proof,'arm':arm,'phase':phase,
            'arm_verification':{'status':'verified','loop':'off' if arm=='baseline' else 'on'}}
        session.restore.return_value={**proof,'phase':'after_restore','restoration':'initial_installed_configuration_and_world_state'}
        return session

    def execute(self,session,*,child_failure=False):
        with tempfile.TemporaryDirectory() as directory:
            here=Path(directory);(here/'results').mkdir()
            def child(command,**kwargs):
                self.assertIn('--judge-answers',command)
                self.assertIn('--expected-loop',command)
                if child_failure:raise RuntimeError('synthetic')
                label=command[command.index('--label')+1]
                (here/'results'/f'1-{label}-synthetic.json').write_text(json.dumps(result()))
            with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
                 patch.object(interleave,'run_child',side_effect=child) as playback,patch('sys.stdout',io.StringIO()):
                clock.now.return_value=SimpleNamespace(hour=23)
                value=interleave.run_blocks(interleave.plan(2),0,'test',here/'summary.json',arm_session=session)
            return value,playback.call_count

    def test_same_installed_build_and_show_labels_are_recorded(self):
        session=self.session();value,count=self.execute(session)
        self.assertEqual(count,4);self.assertEqual(value['status'],'complete')
        self.assertEqual(value['architecture']['arm_labels'],{'baseline':'loop off','new':'loop on'})
        self.assertEqual([c.args[0] for c in session.transition.call_args_list],['baseline','new','baseline','new'])
        for block in value['blocks']:
            self.assertEqual(block['builds'],{'installed':receipt()['build'],'installed_pair':receipt()})
        session.restore.assert_called_once();session.close.assert_called_once()
        self.assertIn('same installed build 18000',interleave.report(value))

    def test_refused_initial_probe_releases_controller_without_restart(self):
        session=self.session();session.verify.side_effect=build_guard.Refusal('preflight',{'status':'refused','reason':'preflight'})
        value,count=self.execute(session)
        self.assertEqual(count,0);self.assertEqual(value['measurement_failure'],'mixed_build')
        session.transition.assert_not_called();session.restore.assert_not_called();session.close.assert_called_once()

    def test_partial_transition_attempt_restores_and_closes(self):
        session=self.session();session.transition.side_effect=RuntimeError('partial write')
        value,count=self.execute(session)
        self.assertEqual(count,0);self.assertEqual(value['status'],'failed')
        session.restore.assert_called_once();session.close.assert_called_once()

    def test_measurement_and_restoration_failures_remain_separate(self):
        session=self.session();session.restore.side_effect=RuntimeError('restore')
        value,count=self.execute(session,child_failure=True)
        self.assertEqual(value['measurement_failure'],'block_failed')
        self.assertEqual(value['restoration_failure'],'baseline_restore_failed')
        self.assertIsNone(value['comparison']['keep']);session.close.assert_called_once()

    def test_close_failure_invalidates_result(self):
        session=self.session();session.close.side_effect=build_guard.Refusal('unknown_cleanup')
        value,count=self.execute(session)
        self.assertEqual(value['status'],'failed')
        self.assertEqual(value['restoration_failure'],'installed_loop_controller_cleanup_unverified')

    def test_interrupt_during_restore_still_closes_controller(self):
        session=self.session();session.restore.side_effect=KeyboardInterrupt()
        value,count=self.execute(session)
        self.assertEqual(value['status'],'failed');session.close.assert_called_once()

    def test_plan_is_inert_without_receipt(self):
        with patch('subprocess.Popen',side_effect=AssertionError('I/O')),patch('subprocess.run',side_effect=AssertionError('I/O')), \
             patch('sys.stdout',io.StringIO()) as out:
            self.assertEqual(interleave.main(['--installed-pair','--installed-pair-receipt','/missing/receipt']),0)
        value=json.loads(out.getvalue());self.assertEqual(value['new'],'installed_R_verified_loop_on')
        self.assertTrue(value['receipt_required_at_execution'])

    def test_modes_and_orphan_receipt_rejected_before_io(self):
        for args in (['--installed-pair','--core-loop-pair'],['--installed-pair','--new-arm-receipt','none'],
                     ['--installed-pair-receipt','none']):
            with patch('subprocess.Popen',side_effect=AssertionError('I/O')),patch('sys.stderr',io.StringIO()):
                with self.assertRaises(SystemExit):interleave.main(args)


if __name__=='__main__':unittest.main()
