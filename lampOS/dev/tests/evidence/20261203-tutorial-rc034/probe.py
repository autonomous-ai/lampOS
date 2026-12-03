"""Bounded exact-program device run; metadata only, own lock, no retries."""
import contextlib
import datetime as dt
import hashlib
import importlib.metadata as md
import io
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import threading
import time
import urllib.request
import lamp

ROOT = Path('/Volumes/LampSSD/tests/9436-kit-tutorials/lampOS/dev/tutorials')
OUT = Path(os.environ.get('TUTORIAL_OUTPUT', '/Users/autonomous/lamp-tools/lamp-sdk/e2e/tests-tutorial-rc034-1203'))
LOCK = OUT.parent / 'lamp.lock'
EXPECTED_BRIDGE = os.environ.get('EXPECTED_BRIDGE', '147f2417c3')
EXPECTED_CLIENT = os.environ.get('EXPECTED_CLIENT', '0.1.34')
HEAD = 'be1a00ad28a8a922960fe6399ec5cf7c1e66a974'
WINDOW_START = dt.datetime.fromisoformat('2026-12-03T07:05:00+07:00')
WINDOW_END = dt.datetime.fromisoformat('2026-12-03T07:30:00+07:00')
PAGE_TIMEOUTS = {'01':20, '02':20, '03':30, '04':20, '05':75, '06':35, '07':20, '08':25, '09':110}
os.environ['LAMP'] = '127.0.0.1:18765'

def version():
    with urllib.request.urlopen('http://127.0.0.1:18765/version', timeout=5) as r:
        return json.load(r)

def now():
    return dt.datetime.now(dt.timezone.utc).isoformat()

def child(name):
    page = ROOT / name
    source = page.read_bytes()
    expected = subprocess.check_output(['git','-C',str(ROOT),'show',HEAD+':lampOS/dev/tutorials/'+name])
    assert source == expected, 'page differs from recorded head'
    blocks = re.findall(r'^```python\n(.*?)^```', source.decode(), re.M | re.S)
    assert len(blocks) == 1
    row = dict(page=name, page_sha256=hashlib.sha256(source).hexdigest(),
               program_sha256=hashlib.sha256(blocks[0].encode()).hexdigest())
    output = io.StringIO()
    start = time.monotonic()
    row['started_utc'] = now()
    try:
        with contextlib.redirect_stdout(output):
            exec(compile(blocks[0], name, 'exec'), {'__name__': '__main__'})
        row['status'] = 'PASS'
    except Exception as e:
        row.update(status='FAIL', error=type(e).__name__)
        message = str(e)
        row['error_flags'] = {s: s in message for s in
                              ('no such socket', 'dropped', 'timed out', 'held', 'busy')}
    finally:
        lamp.close()
    lines = output.getvalue().splitlines()
    if name[:2] in ('08', '09'):
        row['output'] = [s.split(':', 1)[0] + ': <text discarded>' for s in lines]
        row['output_lengths'] = [len(s) for s in lines]
    else:
        row['output'] = lines
    if name.startswith('05') and 'No transition in the window' in lines:
        row.update(status='NOT_OBSERVED', reason='no natural empty-to-occupied transition; no injection')
    row['elapsed_ms'] = round((time.monotonic()-start)*1000, 3)
    print(json.dumps(row))

def main():
    assert WINDOW_START <= dt.datetime.now(dt.timezone.utc) < WINDOW_END, 'outside assigned run window'
    assert subprocess.check_output(['git', '-C', str(ROOT), 'rev-parse', 'HEAD'], text=True).strip() == HEAD
    assert not subprocess.check_output(['git','-C',str(ROOT),'status','--porcelain','--','.'],text=True), 'tutorial source dirty'
    assert not (OUT/'receipt.json').exists()
    receipt = dict(schema='lamp-tutorial-device/1', tutorial_head=HEAD,
                   client_version=md.version('lampos-kit'), websockets=md.version('websockets'),
                   python=sys.version.split()[0], bridge_before=version(), rows=[], events=[],
                   joint_summaries={}, observer_errors=[], transport='held localhost tunnel',
                   browser='not exercised by this exact-Python batch; earlier browser receipts remain separate',
                   assigned_window={'start':WINDOW_START.isoformat(),'end':WINDOW_END.isoformat()},
                   install_route='GitHub release wheel 0.1.34 per lead; tutorial prose names forthcoming 0.1.35; lead explicitly authorizes 0.1.34 for this run')
    assert receipt['client_version']==EXPECTED_CLIENT
    assert receipt['bridge_before']['bridge_commit']==EXPECTED_BRIDGE
    token='Tests tutorials '+HEAD+' '+now()
    LOCK.mkdir()
    (LOCK/'who').write_text(token+'\n')
    receipt['lock_acquired_utc']=now()
    observer=None
    subscriptions=[]
    phase='setup'
    mutex=threading.Lock()
    start=time.monotonic()
    def observe(topic, msg):
        if not isinstance(msg, dict): return
        with mutex:
            p=phase
            elapsed=round((time.monotonic()-start)*1000, 3)
            if topic=='body/joint_states':
                pairs=list(zip(msg.get('name',[]),msg.get('position',[])))
                summary=receipt['joint_summaries'].setdefault(p, {'samples':0,'joints':{}})
                summary['samples']+=1
                for key,value in pairs:
                    if not isinstance(value,(int,float)): continue
                    j=summary['joints'].setdefault(key, {'min':value,'max':value,'first':value,'last':value})
                    j.update(min=min(j['min'],value),max=max(j['max'],value),last=value)
                return
            if topic=='body/gesture':
                safe={k:msg[k] for k in ('name','state','why','reason') if k in msg}
            elif topic=='light/drawn':
                safe={k:msg[k] for k in ('colour','level','on') if k in msg}
            else:
                safe={k:msg[k] for k in ('request','finished','cut','by','source') if k in msg}
                safe['text_is_requested_hello']=msg.get('text','').strip().casefold()=='hello'
                safe['text_chars']=len(msg.get('text',''))
            if len(receipt['events'])<3000:
                receipt['events'].append(dict(topic=topic,phase=p,elapsed_ms=elapsed,metadata=safe))
    try:
        assert version()==receipt['bridge_before'], 'bridge changed after lock acquisition'
        observer=lamp.Lamp('ws://127.0.0.1:18765',timeout=5)
        for topic in ('body/gesture','body/joint_states','light/drawn','voice/said','voice/line'):
            subscriptions.append(observer.subscribe(topic,lambda m,t=topic: observe(t,m),timeout=3))
        receipt['limits']=observer.latest('body/limits',timeout=2)
        for page in sorted(ROOT.glob('[0-9][0-9]-*.md')):
            phase=page.name[:2]
            remaining = min(540-(time.monotonic()-start), (WINDOW_END-dt.datetime.now(dt.timezone.utc)).total_seconds())
            if remaining < PAGE_TIMEOUTS[phase]+10:
                receipt['rows'].append(dict(page=page.name,status='BLOCKED',reason='insufficient remaining lock/window budget; no attempt'))
                break
            assert version()==receipt['bridge_before'], 'bridge changed between lessons'
            if phase=='06':
                state=observer.latest('body/joint_states',timeout=2)
                at=dict(zip(state.get('name',[]),state.get('position',[]))).get('shoulder') if isinstance(state,dict) else None
                shoulder=next((j for j in receipt['limits'].get('joints',[]) if j.get('name')=='shoulder'),{})
                counted=2048+at*4096/(2*math.pi) if isinstance(at,(int,float)) else None
                stand,folded=shoulder.get('stand'),shoulder.get('folded')
                ready=all(isinstance(v,(int,float)) for v in (counted,stand,folded)) and abs(counted-stand)<abs(stand-folded)/4
                receipt['lesson06_preparation']={'shoulder_counts':counted,'reported_stand':stand,'standing_threshold_met':ready,'physical_space_unobserved':True}
                if not ready:
                    receipt['rows'].append(dict(page=page.name,status='BLOCKED',reason='standing prerequisite not met; no wake or retry'))
                    print('06 BLOCKED: standing prerequisite',flush=True)
                    continue
            try:
                r=subprocess.run([sys.executable,__file__,'--page',page.name],capture_output=True,text=True,timeout=PAGE_TIMEOUTS[phase])
                row=json.loads(r.stdout)
                row['runner_exit']=r.returncode
                row['stderr_chars']=len(r.stderr)
            except subprocess.TimeoutExpired:
                row=dict(page=page.name,status='FAIL',error='HarnessTimeout',timeout_s=PAGE_TIMEOUTS[phase])
            receipt['rows'].append(row)
            print(phase,row['status'],row.get('elapsed_ms'),row.get('error',''),flush=True)
            # Finite observation window after each program; no actuator/model retries.
            threading.Event().wait(10 if phase=='09' else 3 if phase in ('03','06') else 0.2)
        receipt['bridge_after']=version()
        receipt['identity_stable'] = receipt['bridge_after']==receipt['bridge_before']
    except Exception as error:
        receipt['fatal_error'] = type(error).__name__
        receipt['fatal_message_flags'] = {flag:flag in str(error) for flag in ('bridge changed','outside assigned','source dirty')}
        raise
    finally:
        for subscription in subscriptions:
            try: subscription.close()
            except Exception as error: receipt['observer_errors'].append(type(error).__name__)
        if observer is not None:
            try: observer.close()
            except Exception as error: receipt['observer_errors'].append(type(error).__name__)
        receipt['finished_utc']=now()
        receipt['elapsed_s']=round(time.monotonic()-start,3)
        if (LOCK/'who').exists() and (LOCK/'who').read_text().strip()==token:
            (LOCK/'who').unlink()
            LOCK.rmdir()
            receipt['lock_released']=True
        with (OUT/'receipt.json').open('x') as f: json.dump(receipt,f,indent=2);f.write('\n')
    print('receipt saved; own lock released',flush=True)

if __name__=='__main__':
    if len(sys.argv)==3 and sys.argv[1]=='--page': child(sys.argv[2])
    else: main()
