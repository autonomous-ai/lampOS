import copy
import hashlib
import io
import json
from pathlib import Path
import subprocess
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import build_guard as guard
import interleave
import score


def manifest():
    return {'schema':'core-loop-build/1','branch':guard.BRANCH,'commit':guard.MINIMUM_COMMIT,
            'base':{'sequence':17097,'commit':'a'*40},
            'sha256':{name:str(i+1)*64 for i,name in enumerate(guard.NAMES)}}


def snapshot(arm='new'):
    integration=manifest()
    installed_hashes={n:'9'*64 for n in guard.NAMES}
    return {'installed':integration['base'].copy(),'staged':integration['sha256'].copy(),
            'installed_sha256':installed_hashes,
            'running':{n:{'pid':i+100,'active':True,'source':'integration' if arm=='new' else 'installed',
                          'sha256':integration['sha256'][n] if arm=='new' else installed_hashes[n]}
                       for i,n in enumerate(guard.NAMES)}}


class GuardTests(unittest.TestCase):
    def test_equal_build_and_four_running_hashes_pass(self):
        for arm in ('baseline','new'):
            with self.subTest(arm=arm):
                value=guard.verify_snapshot(snapshot(arm),manifest(),arm,'before_playback')
                self.assertEqual(value['status'],'verified')
                self.assertEqual(value['installed'],value['integration']['base'])
                self.assertEqual(set(value['running']),set(guard.NAMES))

    def test_wrong_sequence_or_same_sequence_wrong_commit_refused(self):
        for field,new in [('sequence',17098),('commit','b'*40),('sequence',17096)]:
            data=snapshot();data['installed'][field]=new
            with self.subTest(field=field,new=new),self.assertRaises(guard.Refusal) as caught:
                guard.verify_snapshot(data,manifest(),'new','before_transition')
            self.assertEqual(caught.exception.evidence['installed'],data['installed'])
            self.assertEqual(caught.exception.evidence['integration'],manifest())

    def test_each_staged_binary_must_match_even_before_baseline(self):
        for name in guard.NAMES:
            data=snapshot();data['staged'][name]='f'*64
            with self.subTest(name=name),self.assertRaisesRegex(guard.Refusal,name+'_staged_sha256_mismatch'):
                guard.verify_snapshot(data,manifest(),'baseline','before_transition')

    def test_each_running_binary_must_match_including_world(self):
        for name in guard.NAMES:
            for field,value in [('sha256','f'*64),('source','installed'),('active',False),('pid',0)]:
                data=snapshot();data['running'][name][field]=value
                with self.subTest(name=name,field=field),self.assertRaises(guard.Refusal):
                    guard.verify_snapshot(data,manifest(),'new','before_playback')

    def test_receipt_requires_all_four_hashes_and_current_base(self):
        mutations=[lambda m:m['sha256'].pop('lamp-skills'),lambda m:m.update(branch='wrong'),
                   lambda m:m['base'].update(sequence=17096),lambda m:m['base'].update(sequence=True),
                   lambda m:m.update(commit='77ca969'),lambda m:m['sha256'].update({'lamp-world':'PRIVATE_CANARY'})]
        for mutate in mutations:
            value=manifest();mutate(value)
            with self.assertRaises(guard.Refusal):guard.receipt(value)

    def test_session_receipt_cannot_change_even_to_matching_later_build(self):
        later=manifest();later['base']['sequence']=17098
        data=snapshot();data['installed']['sequence']=17098
        with self.assertRaisesRegex(guard.Refusal,'receipt_changed'):
            guard.verify_snapshot(data,later,'baseline','before_transition',manifest())

    def test_baseline_accepts_absent_world_but_never_integration_running(self):
        data=snapshot('baseline')
        data['running']['lamp-world']={'pid':0,'active':False,'sha256':None,'source':'none'}
        self.assertEqual(guard.verify_snapshot(data,manifest(),'baseline','before_playback')['status'],'verified')
        data['running']['lamp-voice']['source']='integration'
        with self.assertRaisesRegex(guard.Refusal,'wrong_source'):
            guard.verify_snapshot(data,manifest(),'baseline','before_playback')

    def test_verified_evidence_excludes_untrusted_extra_strings(self):
        data=snapshot();data['private']='PRIVATE_CANARY'
        data['running']['lamp-voice']['private']='PRIVATE_CANARY'
        result=guard.verify_snapshot(data,manifest(),'new','before_playback')
        self.assertNotIn('PRIVATE_CANARY',json.dumps(result))

    def test_missing_receipt_never_contacts_lamp(self):
        with tempfile.TemporaryDirectory() as directory,patch.object(guard.subprocess,'run') as run:
            with self.assertRaisesRegex(guard.Refusal,'receipt_unavailable'):
                guard.verify('new','before_playback',manifest=Path(directory)/'missing')
        run.assert_not_called()

    def test_mocked_lamp_probe_uses_read_only_stdin_and_validates_json(self):
        with patch.object(guard,'load_receipt',return_value=manifest()), \
             patch.object(guard.subprocess,'run',return_value=SimpleNamespace(stdout=json.dumps(snapshot()))) as run:
            self.assertEqual(guard.verify('new','before_playback')['status'],'verified')
        self.assertEqual(run.call_args.args[0][-1],'sudo -n python3 -')
        self.assertEqual(run.call_args.kwargs['input'],guard.PROBE)
        compile(guard.PROBE,'lamp-build-probe','exec')

    def test_probe_failure_does_not_leak_remote_stderr(self):
        with patch.object(guard,'load_receipt',return_value=manifest()), \
             patch.object(guard.subprocess,'run',side_effect=subprocess.CalledProcessError(1,[],stderr='PRIVATE_CANARY')):
            with self.assertRaises(guard.Refusal) as caught:guard.verify('new','before_playback')
        self.assertNotIn('PRIVATE_CANARY',json.dumps(caught.exception.evidence))
        self.assertIn('probe_failed',guard.refusal_line(caught.exception.evidence))

    def test_partial_probe_failure_keeps_installed_identity_and_known_hashes(self):
        data=snapshot();data['probe_error']='PRIVATE_CANARY'
        with self.assertRaises(guard.Refusal) as caught:
            guard.verify_snapshot(data,manifest(),'new','before_playback')
        evidence=caught.exception.evidence
        self.assertEqual(evidence['installed'],manifest()['base'])
        self.assertEqual(evidence['staged_sha256'],manifest()['sha256'])
        self.assertEqual(evidence['reason'],'lamp_build_probe_failed')
        self.assertNotIn('PRIVATE_CANARY',json.dumps(evidence))

    def test_remote_probe_emits_safe_partial_result_after_unit_query_failure(self):
        # Execute only the probe source against mocked files/processes, never a lamp.
        namespace={}
        with patch('pathlib.Path.read_text',return_value=json.dumps({'installed':manifest()['base']})), \
             patch('os.path.isfile',return_value=False), \
             patch('subprocess.run',side_effect=RuntimeError('PRIVATE_CANARY')), \
             patch('sys.stdout',io.StringIO()) as output:
            exec(compile(guard.PROBE,'mocked-probe','exec'),namespace)
        data=json.loads(output.getvalue())
        self.assertEqual(data['installed'],manifest()['base'])
        self.assertEqual(data['probe_error'],'lamp_build_probe_failed')
        self.assertNotIn('PRIVATE_CANARY',output.getvalue())

    def test_git_ancestry_checks_minimum_and_recorded_base(self):
        with patch.object(guard.subprocess,'run',return_value=SimpleNamespace(returncode=0)) as run:
            guard.ancestry(manifest(),Path('/source'))
        self.assertEqual([c.args[0][-2] for c in run.call_args_list],[guard.MINIMUM_COMMIT,'a'*40])
        with patch.object(guard.subprocess,'run',return_value=SimpleNamespace(returncode=1)):
            with self.assertRaisesRegex(guard.Refusal,'ancestry_unverified'):guard.ancestry(manifest(),Path('/source'))

    def test_receipt_writer_hashes_artifacts_and_will_not_overwrite(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory)
            for name in guard.NAMES:(root/name).write_bytes(name.encode())
            def fake_git(command,**kwargs):
                if command[-2:]==['branch','--show-current']:out=guard.BRANCH
                elif command[-2:]==['status','--porcelain']:out=''
                elif command[-2:]==['rev-parse','HEAD']:out=guard.MINIMUM_COMMIT
                else:out=''
                return SimpleNamespace(stdout=out,returncode=0)
            with patch.object(guard.subprocess,'run',side_effect=fake_git):
                output=root/'receipt.json'
                receipt=guard.write_receipt(root,root,17097,'a'*40,output)
                self.assertEqual(receipt['sha256']['lamp-world'],hashlib.sha256(b'lamp-world').hexdigest())
                original=output.read_bytes()
                with self.assertRaises(FileExistsError):guard.write_receipt(root,root,17097,'a'*40,output)
                self.assertEqual(output.read_bytes(),original)


class InterleaveGuardTests(unittest.TestCase):
    def test_timeout_interrupts_child_and_allows_its_finally_cleanup(self):
        from unittest.mock import Mock
        process=Mock(pid=123)
        process.wait.side_effect=[subprocess.TimeoutExpired('test',6000),0]
        with patch.object(interleave.subprocess,'Popen',return_value=process) as popen, \
             patch.object(interleave.os,'killpg') as signal_group:
            with self.assertRaises(subprocess.TimeoutExpired):interleave.run_child(['test'],timeout=6000)
        self.assertTrue(popen.call_args.kwargs['start_new_session'])
        self.assertEqual(signal_group.call_args.args,(123,interleave.signal.SIGINT))
        self.assertEqual([c.kwargs['timeout'] for c in process.wait.call_args_list],[6000,300])

    def test_forced_termination_never_claims_timer_cleanup(self):
        from unittest.mock import Mock
        process=Mock(pid=123)
        process.wait.side_effect=[subprocess.TimeoutExpired('test',6000),subprocess.TimeoutExpired('test',300),0]
        with patch.object(interleave.subprocess,'Popen',return_value=process),patch.object(interleave.os,'killpg'):
            with self.assertRaisesRegex(interleave.ChildCleanupUnverified,'cleanup_unverified'):
                interleave.run_child(['test'],timeout=6000)

    def test_scene_preflight_refusal_does_not_use_a_stale_timer_watermark(self):
        with tempfile.TemporaryDirectory() as directory,patch.object(interleave.datetime,'datetime') as clock, \
             patch.object(interleave,'transition') as transition, \
             patch.object(guard,'verify',return_value=guard.verify_snapshot(snapshot('baseline'),manifest(),'baseline','before_playback')), \
             patch.object(interleave,'run_child',side_effect=subprocess.CalledProcessError(4,['run.sh'])) as run:
            clock.now.return_value=SimpleNamespace(hour=23)
            value=interleave.run_blocks(interleave.plan(1),0,'test',Path(directory)/'out.json')
        self.assertEqual(value['status'],'failed')
        self.assertEqual(run.call_count,1)
        self.assertNotIn('input',run.call_args.kwargs)
        self.assertEqual(transition.call_args_list[-1].args,('baseline',))

    def test_mismatch_before_first_transition_refuses_all_playback_and_writes_builds(self):
        with tempfile.TemporaryDirectory() as directory,patch.object(interleave.datetime,'datetime') as clock, \
             patch.object(interleave,'transition') as transition,patch.object(interleave,'run_child') as run, \
             patch('sys.stdout',io.StringIO()) as output:
            clock.now.return_value=SimpleNamespace(hour=23)
            evidence={'arm':'baseline','phase':'before_transition','status':'refused','reason':'installed_build_does_not_equal_integration_base',
                      'installed':{'sequence':17098,'commit':'b'*40},'integration':manifest()}
            with patch.object(guard,'verify',side_effect=guard.Refusal(evidence['reason'],evidence)):
                path=Path(directory)/'out.json'
                value=interleave.run_blocks(interleave.plan(1),0,'test',path)
            self.assertEqual(value['comparison']['reason'],'mixed_build')
            self.assertEqual(json.loads(path.read_text())['build_checks'][0],evidence)
            self.assertIn('REFUSE mixed or unverified build',output.getvalue())
        transition.assert_not_called();run.assert_not_called()

    def test_recheck_each_arm_diagnostics_and_end_and_pin_receipt(self):
        with tempfile.TemporaryDirectory() as directory:
            here=Path(directory);(here/'results').mkdir()
            calls=[]
            def verify(arm,phase,expected):
                calls.append((arm,phase))
                if len(calls)>1:self.assertEqual(expected,manifest())
                return guard.verify_snapshot(snapshot(arm),manifest(),arm,phase)
            def run(command,**kwargs):
                if '--output' in command:
                    Path(command[command.index('--output')+1]).write_text('{"rows":[]}')
                else:
                    label=command[command.index('--label')+1]
                    value=score.score_played([],[],0)
                    (here/'results'/f'123-{label}-synthetic.json').write_text(json.dumps(value))
            with patch.object(interleave,'HERE',here),patch.object(interleave.datetime,'datetime') as clock, \
                 patch.object(interleave,'transition'),patch.object(guard,'verify',side_effect=verify), \
                 patch.object(interleave,'run_child',side_effect=run):
                clock.now.return_value=SimpleNamespace(hour=23)
                value=interleave.run_blocks(interleave.plan(2),0,'test',here/'out.json',True)
            self.assertEqual(value['status'],'complete')
            self.assertEqual(calls,[(arm,phase) for arm in ('baseline','new','baseline','new')
                                   for phase in ('before_transition','before_playback','before_diagnostics','after_block')])
            self.assertEqual(len(value['build_checks']),16)
            self.assertTrue(all(b['builds']['installed']==manifest()['base'] for b in value['blocks']))

    def test_running_hash_failure_after_transition_restores_without_scene_cleanup(self):
        with tempfile.TemporaryDirectory() as directory,patch.object(interleave.datetime,'datetime') as clock, \
             patch.object(interleave,'transition') as transition,patch.object(interleave,'run_child') as run, \
             patch('sys.stdout',io.StringIO()):
            clock.now.return_value=SimpleNamespace(hour=23)
            good=guard.verify_snapshot(snapshot(),manifest(),'new','before_transition')
            evidence={**good,'status':'refused','reason':'lamp-world_running_sha256_mismatch'}
            with patch.object(guard,'verify',side_effect=[good,guard.Refusal(evidence['reason'],evidence)]):
                value=interleave.run_blocks([{'block':0,'pair':0,'arm':'new'}],0,'test',Path(directory)/'out.json')
            self.assertEqual(value['comparison']['reason'],'mixed_build')
        self.assertEqual([c.args for c in transition.call_args_list],[('new',),('baseline',)])
        run.assert_not_called()


if __name__=='__main__':unittest.main()
