"""Operator supplies pre-reviewed package digest and live booking. No automatic release."""
import os,sys,subprocess,shlex,re,hashlib,json
from pathlib import Path as P
here=P(__file__).resolve().parent
def need(ok):
 if not ok:raise ValueError()
def verify():
 def digest(f):return hashlib.sha256(f.read_bytes()).hexdigest()
 m=here/'SHA256SUMS'
 need(not m.is_symlink() and digest(m)==os.environ['PLAYER_SHA'])
 names={'SHA256SUMS'}
 for line in m.read_text().splitlines():
  h,n=line.split('  ')
  need(re.fullmatch('[a-zA-Z0-9.-]+',n) and n not in names and not (here/n).is_symlink() and digest(here/n)==h)
  names.add(n)
 need(names==set(os.listdir(here)))
 need(os.environ['WAKE_SHA']=='688e2c51e90e346bd91697b109a4c8d4868730aeb00052169ddfaefa0c5de5ea')
def main():
 os.umask(0o077)
 verify()
 op,tag,base,kind,end,inv=sys.argv[1:]
 need(op in ('play','collect') and re.fullmatch('[0-9a-f]{16}',tag) and re.fullmatch('[0-9a-f]{32}',inv))
 need(base in ('20485','20508') and kind in ('quiet','late','next-line') and re.fullmatch('[0-9]{10}',end))
 host=os.environ['LAMP_SSH']
 need(re.fullmatch('[a-zA-Z0-9_][a-zA-Z0-9_.-]*',host))
 if op=='play':
  need('NODE_OPTIONS' not in os.environ)
  code="import {active} from "+json.dumps((here/'active.mjs').as_uri())+";active(process.argv.slice(1),process.env).catch(()=>{console.error('STOP');process.exitCode=7})"
  os.execvp('node',['node','--input-type=module','-e',code,tag,base,kind,end,inv])
 # Before off, reduce messages from this invocation to counts and allowlisted codes.
 cmd="""set -euo pipefail
test "$(cut -f1,2 /run/lampos-test-lock/owner)" = "baseline\twake-1214 %s"
test "$(systemctl show lamp-voice -p InvocationID --value)" = "%s"
journalctl --no-pager -o json _SYSTEMD_INVOCATION_ID=%s | /usr/bin/python3 -IB -c %s
"""%(tag,inv,inv,shlex.quote((here/'project.py').read_text()))
 with open('codes-'+tag+'.jsonl','xb') as f:
  subprocess.run(['ssh','-T','-oBatchMode=yes','-oStrictHostKeyChecking=yes','-oConnectTimeout=5',host,'sudo -n /bin/bash -s'],input=cmd.encode(),stdout=f,stderr=subprocess.DEVNULL,timeout=30,check=True)
if __name__=='__main__':
 try:main()
 except Exception:sys.exit('STOP. Keep lock for restore verification.')
