from pathlib import Path
from datetime import datetime
from zoneinfo import ZoneInfo
import json,time,uuid,urllib.request,re,io,contextlib,hashlib
import lamp
BASE=Path('/tmp/9445-live-020');LOCK=Path('/Users/autonomous/lamp-tools/lamp-sdk/e2e/lamp.lock');TOKEN=uuid.uuid4().hex
now=datetime.now(ZoneInfo('Asia/Ho_Chi_Minh'));assert not (now.hour==0 and now.minute>=28) and not(now.hour==1 and now.minute<15),'reserved tester window'
LOCK.mkdir();(LOCK/'who').write_text(f'Tests bounded slow progress {now.isoformat()} {TOKEN}\n')
r={'schema':'lamp-kit-slow/1','started_at':now.isoformat(),'version_before':json.load(urllib.request.urlopen('http://127.0.0.1:18765/version')),'runs':[],'lock_held':True,'privacy':'Only step kinds, state names, durations and answer character counts retained; no answer text'}
def save(): (BASE/'slow.json').write_text(json.dumps(r,indent=2)+'\n')
def version():return json.load(urllib.request.urlopen('http://127.0.0.1:18765/version'))
try:
 page=Path('/Volumes/LampSSD/tests/9436-kit-tutorials/lampOS/dev/tutorials/09-think-slow.md');text=page.read_text();code=re.findall(r'^```python\n(.*?)^```',text,re.M|re.S)[0]
 import os;os.environ['LAMP']='127.0.0.1:18765';out=io.StringIO();started=time.monotonic()
 with contextlib.redirect_stdout(out):exec(compile(code,str(page),'exec'),{'__name__':'__main__'})
 lines=out.getvalue().splitlines();steps=[l.removeprefix('Step: ') for l in lines if l.startswith('Step: ')];final=[l.removeprefix('Final: ') for l in lines if l.startswith('Final: ')]
 r['runs'].append({'api':'exact tutorial09 module API','page_sha256':hashlib.sha256(page.read_bytes()).hexdigest(),'elapsed_ms':round((time.monotonic()-started)*1000,3),'step_kinds':steps,'answer_nonempty':bool(final and final[0].strip()),'answer_characters':len(final[0]) if final else 0,'complete_progress_observed':bool(steps and final)})
 print('exact tutorial09:',r['runs'][-1],flush=True);save()
 callbacks=[];states=[];started=time.monotonic()
 with lamp.connect('127.0.0.1:18765',timeout=5) as client:
  answer=client.think_slow('Reply with exactly one short sentence suggesting a quiet desk stretch. Do not use tools, change files, speak aloud or contact anyone.',on_step=lambda step:callbacks.append({k:step[k] for k in ('n','kind','ok') if k in step}),on_state=lambda state,elapsed:states.append({'state':state,'elapsed_s':round(elapsed,3)}),timeout=30)
 r['runs'].append({'api':'Lamp.think_slow','elapsed_ms':round((time.monotonic()-started)*1000,3),'steps':callbacks,'states':states,'answer_nonempty':isinstance(answer,str) and bool(answer.strip()),'answer_characters':len(answer) if isinstance(answer,str) else 0,'complete_progress_observed':bool(callbacks and answer)})
 print('class slow:',r['runs'][-1],flush=True);save()
 r['passed']=all(x['complete_progress_observed'] for x in r['runs']);r['version_after']=version()
except BaseException as e:
 r['passed']=False;r['error']=f'{type(e).__name__}: {e}';print(r['error'],flush=True)
finally:
 r['finished_at']=datetime.now(ZoneInfo('Asia/Ho_Chi_Minh')).isoformat();save()
 if LOCK.exists() and TOKEN in (LOCK/'who').read_text():(LOCK/'who').unlink();LOCK.rmdir();print('own lock released',flush=True)
