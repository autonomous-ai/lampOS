from pathlib import Path
from datetime import datetime
from zoneinfo import ZoneInfo
import json,os,time,uuid,subprocess,sys,traceback,urllib.request
import lamp
BASE=Path('/tmp/9445-live-020');LOCK=Path('/Users/autonomous/lamp-tools/lamp-sdk/e2e/lamp.lock');NAME='tests-coverage-020';TOKEN=uuid.uuid4().hex
now=datetime.now(ZoneInfo('Asia/Ho_Chi_Minh'))
assert not (now.hour==0 and now.minute>=29) and not (now.hour==1 and now.minute<15),'reserved tester window'
LOCK.mkdir();(LOCK/'who').write_text(f'Tests class-app lifecycle {now.isoformat()} {TOKEN}\n')
report={'schema':'lamp-kit-class-app/1','started_at':now.isoformat(),'version':json.load(urllib.request.urlopen('http://127.0.0.1:18765/version')),'app_name':NAME,'checks':[],'mutations':'own temporary read-only heartbeat app only; lock held','no_actuation':True}
folder=BASE/'heartbeat';folder.mkdir(exist_ok=True)
(folder/'helper.py').write_text('VALUE = "local-helper-ok"\n')
(folder/'main.py').write_text('''import json,time,lamp,websockets.sync.client\nfrom helper import VALUE\nwith lamp.connect() as client:\n    topics = len(client.topics())\nprint(json.dumps({"kind":"startup","helper":VALUE,"topics":topics,"lamp_import":True,"websockets_import":True}), flush=True)\nfor n in range(60):\n    print(json.dumps({"kind":"heartbeat","n":n}), flush=True)\n    time.sleep(0.5)\n''')
def save(): (BASE/'app-lifecycle.json').write_text(json.dumps(report,indent=2)+'\n')
def check(label,fn):
 t=time.monotonic();value=fn();report['checks'].append({'name':label,'elapsed_ms':round((time.monotonic()-t)*1000,3),'result':value});save();print(label,'PASS',flush=True);return value
owned=False
try:
 with lamp.connect('127.0.0.1:18765',timeout=5) as client:
  before=client.apps(timeout=5);assert not any(a['name']==NAME for a in before),'name already exists; do not overwrite'
  try:
   owned=True
   deployed=check('Lamp.deploy folder',lambda:client.deploy(folder,name=NAME,timeout=5));assert deployed['files']==2 and deployed['started']['state']=='running'
   def ready():
    with client.logs(NAME,follow=True,timeout=5) as stream:
     for item in stream:
      if item.get('stream')=='stdout':
       row=json.loads(item['line'])
       if row.get('kind')=='startup':assert row['helper']=='local-helper-ok' and row['topics']>0;return row
    raise AssertionError('startup missing')
   check('Lamp.logs follow startup/imports',ready)
   apps=check('Lamp.apps running',lambda:[a for a in client.apps(timeout=5) if a['name']==NAME]);assert len(apps)==1 and apps[0]['state']=='running'
   lines=check('Lamp.logs kept history',lambda:list(client.logs(NAME,timeout=5)));assert any('startup' in x.get('line','') for x in lines)
   env=os.environ.copy();env['LAMP']='127.0.0.1:18765'
   cli=subprocess.run([str(Path(sys.executable).parent/'lm'),'logs',NAME],capture_output=True,text=True,env=env,timeout=10);assert cli.returncode==0 and 'startup' in cli.stdout
   check('lm logs startup backlog',lambda:{'exit':cli.returncode,'startup_seen':True,'lines':len(cli.stdout.splitlines())})
   stop=check('Lamp.stop_app',lambda:client.stop_app(NAME,timeout=5));assert stop['state']=='stopped'
   assert next(a for a in client.apps(timeout=5) if a['name']==NAME)['state']=='stopped'
   restart=check('Lamp.start_app',lambda:client.start_app(NAME,timeout=5));assert restart['state']=='running'
   check('Lamp.logs after restart',ready)
  finally:
   if owned:
    check('Lamp.remove_app cleanup',lambda:client.remove_app(NAME,timeout=5));owned=False
    remaining=client.apps(timeout=5);assert not any(a['name']==NAME for a in remaining)
    report['cleanup']={'own_app_absent':True,'other_app_names_preserved':sorted(a['name'] for a in before)==sorted(a['name'] for a in remaining)}
 report['passed']=True
except BaseException as e:
 report['passed']=False;report['error']=f'{type(e).__name__}: {e}';raise
finally:
 report['finished_at']=datetime.now(ZoneInfo('Asia/Ho_Chi_Minh')).isoformat();save()
 if LOCK.exists() and TOKEN in (LOCK/'who').read_text(): (LOCK/'who').unlink();LOCK.rmdir();print('own lock released',flush=True)
