"""Read-only. stdout is a private invocation receipt, no transcript."""
import hashlib,json,os,re,subprocess as sp,time,sys,shlex
from pathlib import Path as P
def snapshot(tag):
 def cmd(*args):return sp.check_output(args,stderr=sp.DEVNULL,timeout=7).decode().strip()
 def prop(k):return cmd('systemctl','show','lamp-voice','-p',k,'--value')
 assert P('/run/lampos-test-lock/owner').read_text().split('\t')[:2]==['baseline','wake-1214 '+tag]
 b=json.loads(P('/var/lib/lampos-update/state.json').read_text())['installed']
 assert b['sequence']==20508 and b['commit']=='5a98947e21b2153dea2755570707ef2003799cf8'
 assert cmd('systemctl','show','lamp-update','-p','ActiveState','--value')=='inactive'
 inv=prop('InvocationID')
 assert re.fullmatch('[a-f0-9]{32}',inv) and int(inv,16) and prop('ActiveState')=='active'
 p=P('/proc')/str(int(prop('MainPID')))
 assert cmd('sha256sum',str(p/'exe')).split()[0]=='84cbbed7f4ed5e4a1c52372fca12ef33a1e1ce379e66c2664d1c6d3ef3e33dfc'
 assert not any(x.startswith('/run/') for x in prop('DropInPaths').split())
 env=(p/'environ').read_bytes().split(b'\0')
 assert b'LAMP_VOICE_ROUTE=second' in env and b'LAMP_SIMPLE_CALL=on' in env
 assert cmd('sha256sum','/var/tmp/lamp-bus-lv').split()[0]=='0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93'
 for topic,key,value in [('voice/mute','muted',False),('voice/state','state','resting')]:
  raw=cmd('/var/tmp/lamp-bus-lv','--root','/run/lampos-bus','latest',topic)
  h,i=json.JSONDecoder().raw_decode(raw)
  assert h['topic']==topic and 0<=time.time()*1000-h['at_unix_ms']<=4000
  v=json.loads(raw[i:].strip())
  assert type(v[key])==type(value) and v[key]==value
 assert prop('InvocationID')==inv
 print(inv)
if __name__=='__main__':
 try:
  if not __debug__:sys.exit(7)
  tag=sys.argv[1]
  assert re.fullmatch('[0-9a-f]{16}',tag)
  if sys.argv[0]=='-':snapshot(tag)
  else:
   host=os.environ['LAMP_SSH']
   assert re.fullmatch('[a-zA-Z0-9_][a-zA-Z0-9_.-]*',host)
   p=sp.run(['ssh','-T','-oBatchMode=yes','-oStrictHostKeyChecking=yes','-oConnectTimeout=5',host,'sudo -n python3 -IB - '+tag],input=P(__file__).read_bytes(),capture_output=True,timeout=16)
   assert p.returncode==0 and not p.stderr and re.fullmatch(rb'[a-f0-9]{32}\n',p.stdout)
   print(p.stdout.decode().strip())
 except Exception:sys.exit('STOP')
