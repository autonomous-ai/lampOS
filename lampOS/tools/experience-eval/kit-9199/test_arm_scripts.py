import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

ROOT=Path(__file__).resolve().parent
SYSTEMCTL='''#!/usr/bin/env python3
import os,sys
args=sys.argv[1:]
if args[0]=='is-active':raise SystemExit(0)
u=args[1]; field=args[args.index('-p')+1]
if field=='ExecStart':
 part=u.removeprefix('lamp-')
 root='/opt/lampOS/'+part+'/current' if os.environ['TEST_ARM']=='baseline' or u=='lamp-name' else '/var/lib/lampos-core-loop-1201/'+part
 print('{ path='+root+'/'+u+' ; argv[]=fixed ; }')
elif field=='DropInPaths':
 if os.environ.get('TEST_EXTRA')=='1': print('/run/systemd/system/'+u+'.service.d/extra.conf')
 elif os.environ['TEST_ARM']=='new' and u!='lamp-name':print('/run/systemd/system/'+u+'.service.d/zzz-core-loop.conf')
else:
 print('LAMP_HEARD_CALL_TAKES_NEXT_LINE=on LAMP_REMINDER_WAITS_FOR_POLICY=on LAMP_VOICE_WORLD_CONTEXT=on LAMP_VOICE_ASK_POLICY=on LAMP_VOICE_GOALS=on LAMP_SKILLS_ASK=policy')
'''


class ArmScriptTests(unittest.TestCase):
    def test_both_arms_verify_and_unknown_overrides_refuse(self):
        with tempfile.TemporaryDirectory() as d:
            stub=Path(d)/'systemctl';stub.write_text(SYSTEMCTL);stub.chmod(0o700)
            for arm in ('baseline','new'):
                for extra in ('0','1'):
                    with self.subTest(arm=arm,extra=extra):
                        env=dict(os.environ,PATH=d+os.pathsep+os.environ['PATH'],TEST_ARM=arm,TEST_EXTRA=extra)
                        r=subprocess.run(['bash',str(ROOT/'lamp/verify-core-loop.sh'),arm],env=env,capture_output=True,text=True)
                        self.assertEqual(r.returncode,0 if extra=='0' else 1)
                        self.assertNotIn('/opt/',r.stdout)

    def test_baseline_transition_only_removes_its_runtime_files(self):
        with tempfile.TemporaryDirectory() as d:
            stub=Path(d)/'sudo'
            stub.write_text('#!/usr/bin/env python3\nimport json,os,sys\nwith open(os.environ["TEST_CALLS"],"a") as f:f.write(json.dumps(sys.argv[1:])+"\\n")\n')
            stub.chmod(0o700);calls=Path(d)/'calls.jsonl'
            env=dict(os.environ,PATH=d+os.pathsep+os.environ['PATH'],TEST_CALLS=str(calls))
            subprocess.run(['bash',str(ROOT/'lamp/baseline-core-loop.sh')],env=env,check=True,capture_output=True)
            commands=[json.loads(s) for s in calls.read_text().splitlines()]
            removed=[c[-1] for c in commands if c[1]=='rm']
            self.assertEqual(set(removed),{f'/run/systemd/system/{u}.service.d/zzz-core-loop.conf' for u in ('lamp-voice','lamp-policy','lamp-skills')}|{'/run/systemd/system/lamp-world.service'})
            self.assertFalse(any('-rf' in c for c in commands))


if __name__=='__main__':unittest.main()
