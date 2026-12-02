from pathlib import Path
from datetime import datetime
from zoneinfo import ZoneInfo
import json,subprocess,os,time,uuid,urllib.request
base=Path('/tmp/9445-live-020');lock=Path('/Users/autonomous/lamp-tools/lamp-sdk/e2e/lamp.lock');token=uuid.uuid4().hex;now=datetime.now(ZoneInfo('Asia/Ho_Chi_Minh'))
assert not(now.hour==0 and now.minute>=28) and not(now.hour==1 and now.minute<15)
lock.mkdir();(lock/'who').write_text(f'Tests one CLI slow progress check {now.isoformat()} {token}\n')
r={'version_before':json.load(urllib.request.urlopen('http://127.0.0.1:18765/version')),'started_at':now.isoformat(),'lock_held':True}
try:
 cmd=['/tmp/9445-live-020/venv/bin/lm','slow','Reply with one short sentence about resting your eyes. Do not use tools, change files, speak aloud or contact anyone.','--lamp','127.0.0.1:18765','--timeout','30','--json'];r['command']=cmd
 start=time.monotonic();p=subprocess.run(cmd,capture_output=True,text=True,timeout=40);r['exit']=p.returncode;r['elapsed_ms']=round((time.monotonic()-start)*1000,3)
 events=[json.loads(x) for x in p.stdout.splitlines()];r['states']=[x for x in events if 'state' in x];r['step_kinds']=[x['step'].get('kind') for x in events if 'step' in x];answers=[x['answer'] for x in events if 'answer' in x];r['answer_nonempty']=bool(answers and isinstance(answers[-1],str) and answers[-1].strip());r['answer_characters']=len(answers[-1]) if answers else 0;r['stderr_characters']=len(p.stderr)
 r['passed_state_and_completion']=p.returncode==0 and bool(r['states']) and r['answer_nonempty'];r['version_after']=json.load(urllib.request.urlopen('http://127.0.0.1:18765/version'));print(json.dumps(r),flush=True)
finally:
 (base/'cli-slow.json').write_text(json.dumps(r,indent=2)+'\n')
 if lock.exists() and token in (lock/'who').read_text():(lock/'who').unlink();lock.rmdir()
