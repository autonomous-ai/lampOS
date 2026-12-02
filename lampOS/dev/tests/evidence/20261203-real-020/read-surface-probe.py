from pathlib import Path
import lamp,time,json,threading,urllib.request,base64
BASE=Path('/tmp/9445-live-020');r={'schema':'lamp-kit-read-surfaces/1','version_before':json.load(urllib.request.urlopen('http://127.0.0.1:18765/version')),'checks':[],'mutations':False}
def check(name,result):r['checks'].append({'name':name,'result':result});(BASE/'read-surfaces.json').write_text(json.dumps(r,indent=2)+'\n');print(name,'PASS',flush=True)
try:
 client=lamp.connect('127.0.0.1:18765',timeout=5);assert not client.closed
 with client as entered:
  assert entered is client and client.protocol=='foxglove.websocket.v1';check('Lamp enter/protocol/closed',{'entered_self':True,'open':True,'protocol':client.protocol})
  info=client.server_info;assert info.get('name')=='lamp-bridge';check('Lamp.server_info',{'name':info['name'],'capabilities':info.get('capabilities',[])})
  topics=client.topics();services=client.services();assert any(t['topic']=='body/joint_states' for t in topics) and 'apps/list' in services;check('Lamp.topics/services',{'topics':len(topics),'services':len(services)})
  latest=client.latest('body/joint_states',timeout=2);assert len(latest['position'])==5;check('Lamp.latest',{'joints':5})
  with client.listen('body/joint_states',timeout=2,queue_size=1) as listener:
   assert iter(listener) is listener;first=next(listener);assert len(first['position'])==5
   # Deliberate bounded consumer delay verifies real queue overflow, not a tool polling wait.
   threading.Event().wait(0.6)
   dropped=listener.dropped;assert dropped>0;next(listener);check('Listener enter/iter/next/dropped',{'joints':5,'dropped':dropped,'delay_s':0.6})
  listener.close()
  try:next(listener);raise AssertionError('closed listener yielded')
  except StopIteration:pass
  check('Listener exit/close',{'iteration_stopped':True})
  gate=threading.Event();finished=threading.Event();counts=[]
  def consume(message):
   counts.append(len(message['position']));gate.set();finished.wait(0.6)
  with client.subscribe('body/joint_states',consume,queue_size=1,timeout=2) as subscription:
   assert gate.wait(2);time.sleep(0.6);dropped=subscription.dropped;assert dropped>0;finished.set()
   check('Lamp.subscribe/Subscription enter/dropped',{'callback_joints':counts[0],'dropped':dropped})
  subscription.close();count=len(counts);time.sleep(0.25);assert len(counts)==count;check('Subscription exit/close',{'callbacks_stopped':True})
  apps=client.call('apps/list',{},timeout=5);assert isinstance(apps,list);check('Lamp.call readonly',{'service':'apps/list','list_response':True})
  for topic in ('camera/jpeg','mic1/audio','mic2/audio'):
   if not any(t['topic']==topic for t in topics):check(topic,{'advertised':False});continue
   start=time.monotonic()
   try:
    with client.listen(topic,timeout=2,queue_size=2) as stream:
     data=next(stream)
     if topic=='camera/jpeg':
      raw=base64.b64decode(data['data'],validate=True);assert data['format']=='jpeg' and raw.startswith(b'\xff\xd8') and raw.endswith(b'\xff\xd9');result={'jpeg_bytes':len(raw),'jpeg_markers_valid':True}
     else:
      raw=base64.b64decode(data['pcm_b64'],validate=True);a=data['audio'];assert a['sample_format']=='S16LE' and len(raw)>0;result={'pcm_bytes':len(raw),'sample_rate':a['sample_rate'],'channels':a['channels'],'format':a['sample_format']}
     del raw,data
     result['first_event_ms']=round((time.monotonic()-start)*1000,3);check(topic,result)
   except lamp.Timeout: r['checks'].append({'name':topic,'result':{'advertised':True,'timed_out_s':2}});print(topic,'TIMEOUT',flush=True)
 assert client.closed;client.close();assert client.closed;check('Lamp exit/close/closed',{'closed':True,'idempotent_close':True})
 r['passed']=True
except BaseException as e:r['passed']=False;r['error']=f'{type(e).__name__}: {e}';raise
finally:
 r['version_after']=json.load(urllib.request.urlopen('http://127.0.0.1:18765/version'));(BASE/'read-surfaces.json').write_text(json.dumps(r,indent=2)+'\n')
