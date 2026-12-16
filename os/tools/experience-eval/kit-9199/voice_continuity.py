"""Count/time-only evidence for the bounded missing-reminder rule."""
import json
import math
import re
import subprocess

import build_guard
import run as runner

TIMING_COMMIT = 'de022871a396a49e148feb1ee935e49df79b87de'
PROBE = '''import hashlib,json,os,subprocess,time
from pathlib import Path
def field(name):
    return subprocess.run(['systemctl','show','lamp-voice','-p',name,'--value'],capture_output=True,text=True,timeout=10,check=True).stdout.strip()
def sha(path):
    h=hashlib.sha256()
    with open(path,'rb') as f:
        for block in iter(lambda:f.read(1048576),b''):h.update(block)
    return h.hexdigest()
pid=field('MainPID'); started=field('ExecMainStartTimestampMonotonic')
boot=Path('/proc/sys/kernel/random/boot_id').read_text().strip().replace('-','')
installed=json.loads(Path('/var/lib/lampos-update/state.json').read_text())['installed']
exe='/proc/'+pid+'/exe';target=os.readlink(exe)
normal='/opt/lampOS/voice/current/lamp-voice'
integration='/var/lib/lampos-core-loop-1201/voice/lamp-voice'
source='installed' if target==os.path.realpath(normal) else 'integration' if target==os.path.realpath(integration) else 'other'
observed=sha(exe);normal_hash=sha(normal)
active=field('ActiveState')=='active'
stable=(pid==field('MainPID') and started==field('ExecMainStartTimestampMonotonic')
        and installed==json.loads(Path('/var/lib/lampos-update/state.json').read_text())['installed'])
print(json.dumps({'boot':boot,'pid':pid,'started_us':started,'at':time.time(),'active':active and stable,
 'installed':{'sequence':installed['sequence'],'commit':installed['commit']},
 'source':source,'sha256':observed,'installed_sha256':normal_hash}))
'''


def supports(commit):
    if not build_guard.digest(commit,40):
        return False
    try:
        return subprocess.run(['git','-C',str(build_guard.REPO),'merge-base','--is-ancestor',TIMING_COMMIT,commit],
                              stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=15).returncode == 0
    except (OSError,subprocess.SubprocessError):
        return False


def capture():
    """Only called inside authorized played runs; failures cannot prove continuity."""
    try:
        response=subprocess.run(runner.SSH+['sudo -n python3 -'],input=PROBE,capture_output=True,
                                text=True,timeout=60,check=True)
        data=json.loads(response.stdout)
        if not (isinstance(data,dict) and data.get('active') is True
                and isinstance(data.get('boot'),str) and re.fullmatch('[0-9a-f]{32}',data['boot'])
                and isinstance(data.get('pid'),str) and re.fullmatch('[1-9][0-9]*',data['pid'])
                and isinstance(data.get('started_us'),str) and re.fullmatch('[1-9][0-9]*',data['started_us'])
                and type(data.get('at')) in (int,float) and math.isfinite(data['at'])):
            return None
        installed=build_guard.build(data.get('installed'))
        capable=False
        if data.get('source')=='installed' and build_guard.digest(data.get('sha256'),64) and data['sha256']==data.get('installed_sha256'):
            capable=supports(installed['commit'])
        elif data.get('source')=='integration':
            receipt=build_guard.load_receipt(build_guard.MANIFEST,build_guard.REPO)
            capable=(receipt['base']==installed and data.get('sha256')==receipt['sha256']['lamp-voice']
                     and supports(installed['commit']) and supports(receipt['commit']))
        return {'boot':data['boot'],'pid':data['pid'],'started_us':int(data['started_us']),
                'at':data['at'],'timing_capable':capable}
    except (ValueError,TypeError,KeyError,OSError,subprocess.SubprocessError,build_guard.Refusal):
        return None


def span(before,after,*,complete):
    valid=(complete and isinstance(before,dict) and isinstance(after,dict)
           and all(before.get(k)==after.get(k) for k in ('boot','pid','started_us'))
           and before.get('timing_capable') is True and after.get('timing_capable') is True
           and after['at']>before['at'])
    if not valid:
        return {'complete':False}
    return {'boot':before['boot'],'pid':before['pid'],'start':before['at'],'end':after['at'],'complete':True}
