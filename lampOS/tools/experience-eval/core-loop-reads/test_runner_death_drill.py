"""Private host controls only: no SSH, launchd, systemd, artifact or audio execution."""
import importlib.util
import io
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from contextlib import nullcontext, redirect_stdout
from types import SimpleNamespace
from unittest.mock import patch

import runner_death_drill as drill

KIT = Path(os.environ.get('CORE_DRILL_KIT', str(Path(__file__).resolve().parents[1]/'kit-9199')))


class Drill(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix='core-drill-test-')
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def test_pinned_source_freezes_and_each_changed_file_refuses(self):
        source = self.root/'source'
        drill.freeze_kit(KIT,source)
        self.assertEqual(drill.freeze_kit(source,None).keys(),drill.KIT_PINS.keys())
        for name in drill.KIT_PINS:
            original=(source/name).read_bytes()
            (source/name).write_bytes(original+b'\n')
            with self.assertRaises(drill.Incomplete):
                drill.freeze_kit(source,None)
            (source/name).write_bytes(original)

    def test_symlink_and_hardlink_input_refuse(self):
        original=self.root/'original'; original.write_text('fixture')
        link=self.root/'link'; link.symlink_to(original)
        with self.assertRaises(OSError): drill.read_regular(link)
        hard=self.root/'hard'; os.link(original,hard)
        with self.assertRaises(drill.Incomplete): drill.read_regular(hard)

    def test_retained_output_is_never_overwritten(self):
        path=self.root/'receipt'
        drill.new_json(path,{'keep':1})
        with self.assertRaises(FileExistsError): drill.new_json(path,{'keep':2})
        self.assertEqual(json.loads(path.read_text()),{'keep':1})

    def test_generator_uses_ordinary_bounds_and_found_voice(self):
        for op in ('stage_sh','arm_sh B','read_sh','pre_sh','heartbeat_sh'):
            target=self.root/op.replace(' ','-'); target.mkdir()
            upload=target/'upload'; upload.write_text('RECOVERY_GENERATION='+('a'*32)+'\n')
            script=drill.generate(KIT,target,'fixture','lamp-voice active '+('b'*64),upload,op,1234 if op=='heartbeat_sh' else None)
            result=subprocess.run(['bash','-n'],input=script,text=True,capture_output=True)
            self.assertEqual(result.returncode,0,result.stderr)
            if op=='stage_sh':
                self.assertIn('stale 600 s, hard 30 min',script)
                self.assertIn('TimeoutStartSec=200s',script)
                self.assertNotIn('install -m 0755 /tmp/ee9784-lamp-voice',script)
                self.assertIn("echo '[Service]'",script)
                self.assertNotIn('LAMP_NAME_ALONE_LOOKS',script)

    def test_observer_is_read_only_and_rejects_invalid_identity(self):
        script=drill.observation_script('a'*32,1234,'core-loop-test')
        self.assertNotIn('back.sh',script)
        self.assertNotIn('touch ',script)
        self.assertNotIn('systemctl restart',script)
        self.assertIn('stat -c %Y',script)
        self.assertIn('flock -w 1 9',script)
        result=subprocess.run(['bash','-n'],input=script,text=True,capture_output=True)
        self.assertEqual(result.returncode,0,result.stderr)
        for generation,lease in [('x'*32,1),('a'*32,True),('a'*32,-1)]:
            with self.assertRaises(drill.Incomplete): drill.observation_script(generation,lease,'core')

    def test_final_evidence_requires_same_state_and_fresh_typed_input(self):
        state='private synthetic state\n'
        good=dict(version=1,ready=1,code=0,age_us=499999,span_us=2000000)
        def text(value): return 'STATE-BEGIN\n'+state+'STATE-END\n'+json.dumps(value)+'\n'
        self.assertEqual(drill.validate_observation(text(good),state),good)
        with self.assertRaises(drill.Incomplete): drill.validate_observation(text(good),'changed\n')
        for key,value in [('ready',True),('age_us',500000),('age_us',-1),('span_us',2000001),('code',1),('extra',0)]:
            bad={**good,key:value}
            with self.assertRaises(drill.Incomplete): drill.validate_observation(text(bad),state)
        with self.assertRaises(drill.Incomplete): drill.validate_observation(text(good)+'STATE-END\n',state)
        duplicate=text(good).replace('\"version\": 1','\"version\": 9, \"version\": 1')
        with self.assertRaises(drill.Incomplete): drill.validate_observation(duplicate,state)

    def test_kill_targets_only_its_owned_child_with_before_boundary(self):
        other=subprocess.Popen([sys.executable,'-c','import time; time.sleep(30)'])
        child=subprocess.Popen([sys.executable,'-c','import time; time.sleep(30)'])
        try:
            started,ended=drill.kill_owned(child,time.monotonic)
            self.assertEqual(child.returncode,-signal.SIGKILL)
            self.assertGreaterEqual(ended,started)
            self.assertIsNone(other.poll())
            with self.assertRaises(drill.Incomplete): drill.kill_owned(child,time.monotonic)
        finally:
            for p in (child,other):
                if p.poll() is None: p.kill()
                p.wait()

    def test_transport_timeout_reaps_owned_group(self):
        with self.assertRaises(drill.Incomplete):
            drill.bounded([sys.executable,'-c','import time; time.sleep(30)'],timeout=.03)

    def schedule_read(self,replies):
        sent=[]
        queue=iter(replies)
        class FixtureSocket:
            def __enter__(self): return self
            def __exit__(self,*args): return False
            def settimeout(self,seconds): pass
            def connect(self,path): self.path=path
            def sendall(self,data): sent.append(json.loads(data))
            def recv(self,size): return (json.dumps(next(queue))+'\n').encode()
        script=drill.schedule_script('c'*32,7,5).split("<<'SCHEDULE_READ'\n",1)[1].rsplit('SCHEDULE_READ',1)[0]
        output=io.StringIO()
        with patch('socket.socket',return_value=FixtureSocket()), \
             patch.object(sys,'argv',['-', 'c'*32,'7','5']), redirect_stdout(output):
            exec(compile(script,'schedule-observer','exec'),{})
        return output.getvalue(),sent

    def test_schedule_observer_covers_complete_unchanged_pages_without_get(self):
        status={'ok':True,'store_id':'c'*32,'revision':6,'items':2}
        page=lambda items,next_id:dict(ok=True,store_id='c'*32,revision=6,items=items,next_after_id=next_id)
        output,sent=self.schedule_read([status,page([{'id':1}],1),page([{'id':9}],None),status])
        self.assertEqual(output,'{"version":1,"fixture_absent":1}\n')
        self.assertEqual([v['op'] for v in sent],['status','list_set','list_set','status'])
        self.assertEqual(sent[2]['after_id'],1)

    def test_schedule_observer_refuses_present_fixture_or_inconsistent_snapshot(self):
        status={'ok':True,'store_id':'c'*32,'revision':6,'items':1}
        page=dict(ok=True,store_id='c'*32,revision=6,items=[{'id':7}],next_after_id=None)
        with self.assertRaises(ValueError): self.schedule_read([status,page])
        with self.assertRaises(ValueError): self.schedule_read([status,{**page,'revision':7}])
        with self.assertRaises(ValueError): self.schedule_read([status,{**page,'items':[]}])
        with self.assertRaises(ValueError): self.schedule_read([status,{**page,'items':[{'id':9}]},{**status,'revision':7}])

    def observer_fixture(self, *, changed_speaker=False, pending_manager=False, reason='lease_expired'):
        drill.freeze_kit(KIT,self.root/'kit')
        clock=time.monotonic
        drill.new_json(self.root/'config.json',{'started':clock(),'lock_owner':'fixture','target':'fixture'})
        drill.new_json(self.root/'kill-ready.json',{'pid':12345,'generation':'a'*32,'lease':1234,
            'speaker_generation':'b'*32,'fixture_id':1,'fixture_revision':5,'store_id':'c'*32})
        baseline='fixture-state\n'; drill.new_file(self.root/'state-before.txt',baseline)
        original={'volume':70,'muted':False,'device':{'device_id':1,'uid_sha256':'d'*64}}
        current={**original,'muted':True} if changed_speaker else original
        closed={'phase':'closed','active':None,'result':'unchanged','after':original,'owner_group':23456}
        if reason is not None:
            closed['reason']=reason
        fake_speaker=SimpleNamespace(clock=clock,locked=lambda path:nullcontext(),
            state=lambda root,g:({'original':original},closed),
            group_exists=lambda pid:False,unload=lambda root,g:None,
            Backend=lambda:SimpleNamespace(snapshot=lambda:current))
        class OwnedChild:
            pid=12345
            returncode=None
            def poll(self): return self.returncode
            def kill(self): self.returncode=-signal.SIGKILL
            def wait(self,timeout=None): return self.returncode
        child=OwnedChild()
        final=('STATE-BEGIN\n'+baseline+'STATE-END\n'+
               '{"version":1,"ready":1,"code":0,"age_us":1,"span_us":100}\n'+
               '{"version":1,"fixture_absent":1}\n'+
               ('{"version":1,"timer_jobs_idle":0}\n' if pending_manager else '{"version":1,"timer_jobs_idle":1}\n'))
        with patch.object(drill,'load_kit',return_value=(None,None,fake_speaker)), \
             patch.object(drill.subprocess,'Popen',return_value=child), \
             patch.object(drill,'remote',return_value=(0,final.encode(),b'')) as transport:
            rc=drill.observer(self.root)
        self.assertEqual(child.returncode,-signal.SIGKILL)
        self.assertIn("'op':'list_set'",transport.call_args.args[1])
        self.assertIn('timer_jobs_idle',transport.call_args.args[1])
        return rc,json.loads((self.root/'result.json').read_text())

    def test_observer_success_collects_and_persists_all_final_evidence(self):
        rc,result=self.observer_fixture(reason='lease_expired')
        self.assertEqual(rc,0)
        self.assertEqual(result['result'],'PASS')
        self.assertLessEqual(result['elapsed_upper_seconds'],900)
        self.assertTrue((self.root/'death.json').exists())
        evidence=json.loads((self.root/'complete-evidence.json').read_text())
        self.assertEqual(evidence['speaker_reason'],'lease_expired')
        self.assertTrue(result['host_idle_registration_removed_by_observer'])

    def test_observer_requires_lease_expiry_even_when_output_returns_to_baseline(self):
        for reason in ('settings_changed','owner_restart',None):
            with self.subTest(reason=reason):
                self.root=Path(self.tmp.name)/str(reason)
                self.root.mkdir()
                rc,result=self.observer_fixture(reason=reason)
                self.assertEqual(rc,3)
                self.assertEqual(result['result'],'INCOMPLETE')
                self.assertEqual(result['detail'],'speaker closure: '+(reason or 'missing reason'))
                self.assertTrue(result['lock_retained'])
                self.assertFalse((self.root/'complete-evidence.json').exists())

    def test_observer_refuses_changed_final_host_mute(self):
        rc,result=self.observer_fixture(changed_speaker=True)
        self.assertEqual(rc,3)
        self.assertEqual(result['result'],'INCOMPLETE')
        self.assertEqual(result['detail'],'host output changed')
        self.assertTrue(result['lock_retained'])
        self.assertFalse((self.root/'complete-evidence.json').exists())

    def test_observer_refuses_pending_manager_after_all_other_evidence(self):
        rc,result=self.observer_fixture(pending_manager=True)
        self.assertEqual(rc,3)
        self.assertEqual(result['result'],'INCOMPLETE')
        self.assertEqual(result['detail'],'manager observation')
        self.assertTrue(result['lock_retained'])

    def test_option_shaped_or_shell_alias_refuses_before_any_output_or_transport(self):
        for target in ('-oProxyCommand=anything','-v','alias;anything'):
            output=self.root/'refused'
            argv=['drill','launch','--kit','missing','--timer','missing','--voice','missing',
                  '--output',str(output),'--target='+target,'--lock-owner','fixture',
                  '--lamp','lamp-dbda','--slot-confirmed']
            with patch.object(sys,'argv',argv),patch.object(sys,'platform','darwin'):
                with self.assertRaises(drill.Incomplete): drill.main()
            self.assertFalse(output.exists())

    def test_remaining_counts_elapsed_time_and_never_returns_negative_budget(self):
        self.assertEqual(drill.remaining(lambda:10,20,30),10)
        self.assertEqual(drill.remaining(lambda:10,20,3),3)
        with self.assertRaises(drill.Incomplete): drill.remaining(lambda:21,20,30)
        self.assertEqual(drill.PREPARE_SECONDS+drill.RECOVERY_SECONDS+120,1200)


if __name__=='__main__': unittest.main()
