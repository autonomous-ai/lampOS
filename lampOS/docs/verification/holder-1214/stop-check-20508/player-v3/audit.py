"""Root read only, projected at source. The cursor stays in private local evidence."""
import hashlib,sys,json,subprocess,re,time
from pathlib import Path as P
def command(*args):
 return subprocess.check_output(args,timeout=10,stderr=subprocess.DEVNULL).decode().strip()
def held():
 assert P('/run/lampos-test-lock/owner').read_text().split('\t')[:2]==['baseline','stop10456 1214']
def snap():
 held()
 state=json.loads(P('/var/lib/lampos-update/state.json').read_bytes())['installed']
 assert state['sequence']==20508 and state['commit']=='5a98947e21b2153dea2755570707ef2003799cf8'
 def prop(k):return command('systemctl','show','lamp-voice','-p',k,'--value')
 inv=prop('InvocationID')
 assert re.fullmatch('[a-f0-9]{32}',inv) and prop('ActiveState')=='active'
 pid=int(prop('MainPID'));assert pid>1
 path=P('/proc')/str(pid)
 with (path/'exe').open('rb') as f:assert hashlib.file_digest(f,'sha256').hexdigest()=='84cbbed7f4ed5e4a1c52372fca12ef33a1e1ce379e66c2664d1c6d3ef3e33dfc'
 env=sorted(x for x in (path/'environ').read_bytes().split(b'\0') if x.startswith(b'LAMP_'))
 assert {b'LAMP_SPOKEN_STOP_ENDS=on',b'LAMP_SIMPLE_CALL=on',b'LAMP_VOICE_ROUTE=second'}<=set(env)
 assert not any(x.startswith(b'LAMP_SAME_CALLER=') for x in env)
 assert prop('InvocationID')==inv
 return dict(inv=inv,env=hashlib.sha256(b'\0'.join(env)).hexdigest(),boot=hashlib.sha256(P('/proc/sys/kernel/random/boot_id').read_bytes()).hexdigest())
def project(msg):
 m=re.fullmatch('lamp-voice second: request ([0-9]+): a stop said (over|just after) the lamp.s answer: answered ".+", the model not asked \\(LAMP_SPOKEN_STOP_ENDS\\)',msg)
 if m:return [int(m[1]),'stop_over' if m[2]=='over' else 'stop_after']
 m=re.match('lamp-voice second: request ([0-9]+): (its answer is played|its answer is held back):',msg)
 if m:return [int(m[1]),'play' if m[2].endswith('played') else 'held']
if __name__=='__main__':
 try:
  assert __debug__
  s=snap()
  if len(sys.argv)==1:
   data=json.loads(command('journalctl','--no-pager','-n','1','-o','json','_SYSTEMD_INVOCATION_ID='+s['inv']))
   cursor=data['__CURSOR']
   assert re.fullmatch('[a-zA-Z0-9;=:_-]{1,512}',cursor)
   out=dict(snapshot=s,cursor=cursor,wall=time.time(),mono=time.monotonic())
  else:
   cursor=sys.argv[1]
   assert re.fullmatch('[a-zA-Z0-9;=:_-]{1,512}',cursor)
   lines=command('journalctl','--no-pager','--after-cursor='+cursor,'-o','json','_SYSTEMD_INVOCATION_ID='+s['inv']).splitlines()
   rows=[]
   for line in lines:
    o=json.loads(line)
    if not isinstance(o.get('MESSAGE'),str):continue
    match=project(o['MESSAGE'])
    if match:rows.append([int(o['__REALTIME_TIMESTAMP']),*match])
   out=dict(snapshot=s,codes=rows,read=len(lines),wall=time.time(),mono=time.monotonic())
  held();print(json.dumps(out))
 except Exception:sys.exit(7)
