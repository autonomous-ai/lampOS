"""Run under sudo via stdin. No conversation returned. Caller protects state in private folder."""
import subprocess as sp,os,sys,json,time,hashlib,re
from pathlib import Path as P
def cmd(*args):
 return sp.check_output(args,timeout=20,stderr=sp.DEVNULL).decode().strip()
def held():
 assert P('/run/lampos-test-lock/owner').read_text().split('\t')[:2]==['baseline','third-20508 '+slot]
def bus(*args):
 held()
 return cmd('/var/tmp/lamp-bus-lv','--root','/run/lampos-bus',*args)
def latest(topic,age=0):
 raw=bus('latest',topic)
 h,i=json.JSONDecoder().raw_decode(raw)
 assert h['topic']==topic and (not age or 0<=time.time()*1000-h['at_unix_ms']<=age)
 return json.loads(raw[i:].strip())
def snap():
 held()
 b=json.loads(P('/var/lib/lampos-update/state.json').read_text())['installed']
 assert b['sequence']==20508 and b['commit']=='5a98947e21b2153dea2755570707ef2003799cf8'
 assert cmd('sha256sum','/var/tmp/lamp-bus-lv').split()[0]=='0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93'
 def show(k):return cmd('systemctl','show','lamp-voice','-p',k,'--value')
 inv=show('InvocationID')
 assert re.fullmatch('[0-9a-f]{32}',inv) and int(inv,16)
 p=P('/proc')/str(int(show('MainPID')))
 assert show('ActiveState')=='active'
 assert cmd('sha256sum',str(p/'exe')).split()[0]=='84cbbed7f4ed5e4a1c52372fca12ef33a1e1ce379e66c2664d1c6d3ef3e33dfc'
 env=sorted(x for x in (p/'environ').read_bytes().split(b'\0') if x.startswith(b'LAMP_'))
 assert b'LAMP_SIMPLE_CALL=on' in env and b'LAMP_VOICE_ROUTE=second' in env
 assert not any(x.startswith('/run/') for x in show('DropInPaths').split())
 assert latest('voice/mute',4000)['muted'] is False
 assert latest('voice/state',4000)['state']=='resting'
 room=latest('room/presence',15000)
 assert room['someone'] is False or (room['someone'] is True and room.get('by')=='face' and sys.argv[-1]=='pm-face')

 assert show('InvocationID')==inv
 return [p.name,show('NRestarts'),inv,hashlib.sha256(b'\0'.join(env)).hexdigest()]
def light():
 c=latest('light/command');s=latest('light/state')
 assert type(c)==dict and 'colour' in c and len(json.dumps(c))<1024
 return [c,s]
def main():
 global slot
 op,slot=sys.argv[1:3]
 assert slot in ('eleven','set2b') and op in ('before','read','restore','journal')
 if op=='before':
  print(json.dumps(dict(identity=snap(),light=light(),start=int(time.time()))))
  return
 old=json.loads(sys.argv[3])
 assert snap()==old['identity']
 if op=='journal':
  assert 0<time.time()-old['start']<7800
  rows=cmd('journalctl','--no-pager','-o','short-iso-precise','--since=@'+str(int(old['start'])),'_SYSTEMD_INVOCATION_ID='+old['identity'][2])
  for line in rows.splitlines():
   head=re.match(r'^(\S+) \S+ lamp-voice\[(\d+)\]: ',line)
   if not head or not re.fullmatch(r'[0-9T.:+-]+',head[1]) or head[2]!=old['identity'][0]:continue
   m=re.search(r'request (\d+) (heard \d+ words?|chat round 1 first event in \d+ ms)',line)
   if m:print(head[1],'lamp-voice['+head[2]+']:',m[0])
   m=re.search(r'request (\d+): told the words cut short .*?(\(\d+ line\(s\), \d+ words?)',line)
   if m:print(head[1],'lamp-voice['+head[2]+']:', 'request '+m[1]+': told the words cut short masked '+m[2])
  held()
  return
 now=light()
 if op=='restore':
  assert now==json.loads(sys.argv[4])
  if now!=old['light']:
   bus('pub','light/command','latest',json.dumps(old['light'][0],separators=(',',':')),'--type','lamp_msgs/Light')
   time.sleep(3)
  assert light()==old['light'] and snap()==old['identity']
  print('RESTORED')
 else:print(json.dumps(now))
if __name__=='__main__':
 try:main()
 except Exception as e:
  import traceback
  sys.exit('STOP '+','.join(str(x.lineno) for x in traceback.extract_tb(e.__traceback__) if x.filename=='<stdin>'))
