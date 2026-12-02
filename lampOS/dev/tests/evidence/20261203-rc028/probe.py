from pathlib import Path
from datetime import datetime
from zoneinfo import ZoneInfo
import os,json,time,uuid,subprocess,threading,urllib.request,importlib.metadata as metadata,hashlib
import lamp
from lamp import client,wire
BASE=Path('/tmp/tests-rc028');LOCK=Path('/Users/autonomous/lamp-tools/lamp-sdk/e2e/lamp.lock');TOKEN=uuid.uuid4().hex;NAME='tests-rc028-logs';HOST='127.0.0.1:18765'
def now():return datetime.now(ZoneInfo('Asia/Ho_Chi_Minh'))
def version():return json.load(urllib.request.urlopen('http://'+HOST+'/version',timeout=5))
t=now();assert t.hour==3 and t.minute<20,'outside pre-reserved bounded run window'
LOCK.mkdir();(LOCK/'who').write_text(f'Tests RC0.1.28 logs/read APIs {t.isoformat()} {TOKEN}\n')
r={'schema':'lamp-kit-rc028-probe/1','started_at':t.isoformat(),'client':metadata.version('lampos-kit'),'checks':[],'mutations':'own temporary heartbeat app and isolated tests/rc028 nonce topic only; lock held','no_explicit_actuation':True}
def save(): (BASE/'probe.json').write_text(json.dumps(r,indent=2)+'\n')
def check(ids,fn):
 started=time.monotonic();value=fn();r['checks'].append({'row_ids':ids.split(),'elapsed_ms':round((time.monotonic()-started)*1000,3),'result':value});save();print(ids,'PASS',flush=True);return value
counts={};original={}
for name in ('client_message_data','service_call_request','message_data','service_call_response'):
 original[name]=getattr(wire,name);counts[name]=0
 def wrapped(*args,_name=name,**kwargs):
  out=original[_name](*args,**kwargs);counts[_name]+=1;return out
 setattr(wire,name,wrapped)
folder=BASE/'heartbeat';folder.mkdir(exist_ok=True)
(folder/'helper.py').write_text('VALUE="rc028-local-helper"\n')
(folder/'main.py').write_text('import os,time\nfrom helper import VALUE\nprint("RC028_START",os.getpid(),VALUE,flush=True)\nwhile True:\n    time.sleep(1)\n')
owned=False;conn=None
try:
 r['version_before']=version();assert r['version_before']['bridge_commit']=='a2b058ec15' and r['client']=='0.1.28';save()
 def connection():
  global conn
  conn=client.connect('127.0.0.1',18765,timeout=5)
  assert not conn.closed and 'apps/list' in conn.services()
  return {'connected':True,'services':len(conn.services())}
 check('L-lamp.client.connect',connection)
 def direct():
  with lamp.Lamp('ws://'+HOST,timeout=5) as c:assert not c.closed;return {'topics':len(c.topics())}
 check('L-Lamp.__init__',direct)
 before=conn.apps(timeout=5);assert not any(a['name']==NAME for a in before),'app exists; refuse overwrite'
 def payload():
  files,entry,size=client.app_files(folder);assert set(files)=={'main.py','helper.py'} and entry=='main.py'
  n=client.app_name(folder);assert n=='heartbeat'
  return {'file_count':len(files),'entry':entry,'bytes':size,'derived_name':n,'deployed_name_override':NAME}
 check('L-lamp.client.app_files L-lamp.client.app_name',payload)
 owned=True
 deployed=conn.deploy(folder,name=NAME,timeout=5);assert deployed['started']['state']=='running'
 def follow():
  env=os.environ.copy();env['LAMP']=HOST;out=[]
  for args in (['logs',NAME,'-f','--seconds','2'],['logs',NAME,'--seconds','2'],['logs',NAME]):
   started=time.monotonic();p=subprocess.run([str(BASE/'venv/bin/lm'),*args],env=env,capture_output=True,text=True,timeout=7);dt=time.monotonic()-started
   assert p.returncode==0,(args,p.returncode,p.stderr)
   assert 'RC028_START' in p.stdout,(args,'startup missing')
   if '--seconds' in args:assert 1.5<=dt<5,dt
   out.append({'argv':['lm',*args],'exit':p.returncode,'elapsed_s':round(dt,3),'startup_seen':True,'stdout_lines':len(p.stdout.splitlines()),'stderr_bytes':len(p.stderr.encode())})
  return out
 check('C-logs',follow)
 def publish():
  topic='tests/rc028/'+TOKEN;nonce=uuid.uuid4().hex
  assert client.topic_problem(topic) is None and client.topic_problem('invalid//name') is not None
  conn.publish(topic,{'nonce':nonce})
  with conn.listen(topic,seconds=3,timeout=3) as stream:
   conn.publish(topic,{'nonce':nonce})
   got=next(stream);assert got=={'nonce':nonce}
  return {'own_topic':topic,'nonce_readback':True,'invalid_topic_rejected_locally':True}
 check('L-Lamp.publish L-lamp.client.topic_problem',publish)
 def subscription():
  done=threading.Event();sample=[]
  def receive(row):
   if not done.is_set():sample.append(len(row.get('name',[])));done.set()
  c=lamp.connect(HOST,timeout=5)
  with lamp.subscribe('body/joint_states',receive,timeout=3) as sub:assert done.wait(3),'joint callback absent'
  lamp.close();assert c.closed
  return {'joint_count':sample[0],'module_default_closed':True,'callback_received':True}
 check('L-lamp.subscribe L-lamp.close',subscription)
 assert all(counts.values()),counts
 check('L-lamp.wire.client_message_data L-lamp.wire.service_call_request L-lamp.wire.message_data L-lamp.wire.service_call_response',lambda:{'invocations':counts.copy(),'boundary':'observed wrappers in actual own-topic publish/readback and app request/response; no raw wire payload retained'})
 r['passed']=True
except BaseException as e:
 r['passed']=False;r['error']=f'{type(e).__name__}: {e}';raise
finally:
 try:
  if owned and conn:
   result=conn.remove_app(NAME,timeout=5);after=conn.apps(timeout=5)
   r['cleanup']={'removed':bool(result.get('removed')),'own_app_absent':not any(a['name']==NAME for a in after),'other_app_names_preserved':sorted(a['name'] for a in before)==sorted(a['name'] for a in after)}
  if conn:conn.close()
  lamp.close()
  r['version_after']=version()
 finally:
  r['finished_at']=now().isoformat();save()
  if LOCK.exists() and TOKEN in (LOCK/'who').read_text():(LOCK/'who').unlink();LOCK.rmdir();print('own lock released',flush=True)
