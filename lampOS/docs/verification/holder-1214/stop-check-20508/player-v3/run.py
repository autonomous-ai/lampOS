from pathlib import Path as P
import os,re,subprocess,shlex,json,sys,hashlib,time
root=P(__file__).resolve().parent
def verified(p,h):
 m=p/'SHA256SUMS'
 assert not m.is_symlink() and hashlib.sha256(m.read_bytes()).hexdigest()==h
 for l in m.read_text().splitlines():
  digest,n=l.split('  ')
  assert not (p/n).is_symlink() and hashlib.sha256((p/n).read_bytes()).hexdigest()==digest
def main():
 if not __debug__:sys.exit(7)
 os.umask(0o077)
 verified(root,os.environ['P_SHA'])
 verified(root.parent/'render','23e6101ef1b338af1db9dbddb54c0018da0e1398f161feb2e94003e69930ee54')
 verified(root.parent,'dd8a97f65135b522a0292199559db31658f60f479acb1a4c3a2ab3c3cdc3ed1b')
 host=os.environ['LAMP_SSH']
 assert re.fullmatch('[a-zA-Z0-9_][a-zA-Z0-9_.-]*',host)
 mode=sys.argv[1]
 assert mode in ('prepare','play','collect')
 prior=json.loads(P('before.json').read_bytes())
 def read(*args):
  result=subprocess.run(['ssh','-T','-oBatchMode=yes','-oStrictHostKeyChecking=yes','-oConnectTimeout=6',host,shlex.join(['sudo','-n','python3.11','-IB','-',*args])],input=(root/'audit.py').read_bytes(),timeout=35,capture_output=True)
  assert result.returncode==0 and not result.stderr
  return json.loads(result.stdout)
 if mode=='prepare':
  with open('anchor.json','x') as f:json.dump(read(),f)
  return
 a=json.loads(P('anchor.json').read_bytes())
 if mode=='collect':
  v=read(a['cursor'])
  with open('verdicts.json','x') as f:json.dump(v,f)
  assert v['snapshot']==a['snapshot']
  print('stable',v['read'],len(v['codes']))
  return
 assert 'NODE_OPTIONS' not in os.environ and read()['snapshot']==a['snapshot']
 assert 0<=time.time()-a['wall']<210 and prior['counts']['made']>=0
 os.environ['STOP_INV']=a['snapshot']['inv']
 code="import {run} from "+json.dumps((root/'stop.mjs').as_uri())+";run().catch(()=>{console.error('STOP');process.exitCode=7})"
 os.execvp('node',['node','--input-type=module','-e',code])
if __name__=='__main__':main()
