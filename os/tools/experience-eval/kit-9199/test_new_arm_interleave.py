"""Orchestration checks: mocked lamps, no audio or device access."""
import io
import json
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import build_guard
import interleave
import score


def candidate():
    return {'schema':'voice-arm/1','repo':'autonomous-ai/physical-ai','pr':9216,
            'artifact_id':123,'commit':'b'*40,'base':{'sequence':17097,'commit':'a'*40},
            'sha256':{'lamp-voice':'c'*64},'switches':{'LAMP_ENDPOINT_CALLED_QUESTION':'on'}}


def session():
    value=Mock(candidate=candidate())
    value.verify.side_effect=lambda arm,phase: {'arm':arm,'phase':phase,'status':'verified',
                                               'installed':candidate()['base'],'candidate':candidate()}
    return value


class NewArmTests(unittest.TestCase):
    def run_fake(self, arm, *, diagnostic=True, failure=None):
        with tempfile.TemporaryDirectory() as directory:
            here=Path(directory);(here/'results').mkdir()
            def child(command,**kwargs):
                if failure: raise failure
                if '--output' in command:
                    Path(command[command.index('--output')+1]).write_text('{"rows":[]}')
                else:
                    label=command[command.index('--label')+1]
                    data=score.score_played([],[],0)
                    (here/'results'/f'123-{label}-synthetic.json').write_text(json.dumps(data))
            with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
                 patch.object(interleave,'transition') as legacy, \
                 patch.object(interleave.build_guard,'verify') as legacy_guard, \
                 patch.object(interleave,'run_child',side_effect=child) as played, \
                 patch('sys.stdout',io.StringIO()):
                clock.now.return_value=SimpleNamespace(hour=23)
                result=interleave.run_blocks(interleave.plan(1),0,'test',here/'out.json',diagnostic,arm_session=arm)
                saved=json.loads((here/'out.json').read_text())
                report=(here/'out.txt').read_text()
            legacy.assert_not_called();legacy_guard.assert_not_called()
            self.assertEqual(saved,result)
            return result,report,played

    def test_candidate_is_recorded_and_each_phase_guarded_then_restored(self):
        arm=session();value,report,_=self.run_fake(arm)
        self.assertEqual(value['status'],'complete')
        self.assertEqual([c.args for c in arm.transition.call_args_list],[('baseline',),('new',),('baseline',)])
        expected=[(a,p) for a in ('baseline','new') for p in
                  ('before_transition','before_playback','before_diagnostics','after_block')]
        self.assertEqual([c.args for c in arm.verify.call_args_list],expected+[('baseline','after_restore')])
        self.assertTrue(all(b['builds']['candidate']==candidate() for b in value['blocks']))
        self.assertIn('LAMP_ENDPOINT_CALLED_QUESTION',report)
        self.assertNotIn('integration ',report)

    def test_preflight_failure_never_transitions_or_plays(self):
        arm=session()
        evidence={'status':'refused','reason':'base_mismatch','candidate':candidate(),
                  'installed':{'sequence':17098,'commit':'d'*40}}
        arm.verify.side_effect=build_guard.Refusal('base_mismatch',evidence)
        value,report,played=self.run_fake(arm)
        self.assertEqual(value['status'],'failed');arm.transition.assert_not_called();played.assert_not_called()
        self.assertEqual(value['build_checks'],[evidence])
        self.assertIn('candidate_base=17097',report)

    def test_partial_transition_failure_still_restores_and_verifies(self):
        arm=session();arm.transition.side_effect=[RuntimeError('partial mutation'),None]
        value,_,played=self.run_fake(arm)
        self.assertEqual(value['status'],'failed');played.assert_not_called()
        self.assertEqual([c.args for c in arm.transition.call_args_list],[('baseline',),('baseline',)])
        self.assertEqual(arm.verify.call_args_list[-1].args,('baseline','after_restore'))

    def test_child_interrupt_restores_product_without_reusing_timer_watermark(self):
        arm=session();value,_,_=self.run_fake(arm,failure=KeyboardInterrupt())
        self.assertEqual(value['comparison']['reason'],'interrupted')
        self.assertEqual(arm.transition.call_args_list[-1].args,('baseline',))
        self.assertEqual(arm.verify.call_args_list[-1].args,('baseline','after_restore'))

    def test_restore_verification_failure_never_reports_success(self):
        arm=session();normal=arm.verify.side_effect
        def verify(a,p):
            if p=='after_restore':
                raise build_guard.Refusal('runtime_override_present',
                    {'arm':a,'phase':p,'status':'refused','reason':'runtime_override_present',
                     'candidate':candidate(),'installed':candidate()['base']})
            return normal(a,p)
        arm.verify.side_effect=verify
        value,_,_=self.run_fake(arm)
        self.assertEqual(value['comparison']['reason'],'baseline_restore_failed')
        self.assertEqual(value['status'],'failed')
        self.assertIsNone(value['comparison']['ratio'])

    def test_transition_and_restore_refusals_are_retained_and_restore_rechecked(self):
        arm=session()
        first={'arm':'baseline','phase':'transition','status':'refused','reason':'partial_apply',
               'installed':candidate()['base'],'candidate':candidate()}
        second={**first,'reason':'receipt_changed_after_restore','baseline_verified':True}
        arm.transition.side_effect=[build_guard.Refusal(first['reason'],first),
                                    build_guard.Refusal(second['reason'],second)]
        value,_,played=self.run_fake(arm)
        played.assert_not_called()
        self.assertEqual(value['comparison']['reason'],'baseline_restore_failed')
        self.assertIn(first,value['build_checks']);self.assertIn(second,value['build_checks'])
        self.assertEqual(arm.verify.call_args_list[-1].args,('baseline','after_restore'))
        self.assertEqual(value['build_checks'][-1]['status'],'verified')

    def test_receipt_plan_is_local_and_default_stays_arm_R(self):
        arm=session();module=SimpleNamespace(Session=Mock(return_value=arm))
        with patch.dict('sys.modules',voice_arm=module),patch('sys.stdout',io.StringIO()) as output, \
             patch.object(interleave,'run_blocks') as blocks:
            self.assertEqual(interleave.main(['--new-arm-receipt','candidate.json']),0)
        blocks.assert_not_called();arm.verify.assert_not_called();arm.transition.assert_not_called()
        self.assertEqual(json.loads(output.getvalue())['candidate'],candidate())
        with patch('sys.stdout',io.StringIO()) as output:
            self.assertEqual(interleave.main([]),0)
        self.assertEqual(json.loads(output.getvalue())['new'],'core_loop_arm_R')
        self.assertEqual(module.Session.call_count,1)

    def test_invalid_receipt_exits_before_live_calls(self):
        module=SimpleNamespace(Session=Mock(side_effect=build_guard.Refusal('invalid_receipt')))
        with patch.dict('sys.modules',voice_arm=module),patch('sys.stderr',io.StringIO()), \
             patch.object(interleave,'run_blocks') as blocks:
            with self.assertRaises(SystemExit):interleave.main(['--new-arm-receipt','bad'])
        blocks.assert_not_called()


if __name__=='__main__': unittest.main()
