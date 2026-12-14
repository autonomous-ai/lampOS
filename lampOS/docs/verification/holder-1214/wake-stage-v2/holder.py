"""Mac 2 only. Requires reviewed SHA, an already held unique booking, and explicit operation."""
import datetime as dt,hashlib,os,re,sys,subprocess,json
from pathlib import Path as P
root=P(__file__).resolve().parent
def need(condition):
 if not condition:raise ValueError()
def sha(f):return hashlib.sha256(f.read_bytes()).hexdigest()
def verify():
 m=root/'SHA256SUMS'
 need(not m.is_symlink() and sha(m)==os.environ['WAKE_SHA'])
 seen=set()
 for line in m.read_text().splitlines():
  h,n=line.split('  ')
  need(re.fullmatch('[a-zA-Z0-9.-]+',n) and not (root/n).is_symlink() and sha(root/n)==h)
  seen.add(n)
 need(seen==set(os.listdir(root))-{'SHA256SUMS'})
def make(op,tag,base,kind,end):
 need(op in ('on','check','off') and re.fullmatch('[a-f0-9]{16}',tag))
 need(base in ('20485','20508') and kind in ('active-start','late','quiet','next-line'))
 need(re.fullmatch('[0-9]{10}',end))
 if op=='on':
  start,stop=('08:50','09:27') if kind=='active-start' else ('09:50','10:17')
  stamp=lambda t:int(dt.datetime.fromisoformat('2026-12-14T'+t+':00+07:00').timestamp())
  need(stamp(start)<=dt.datetime.now().timestamp()<int(end)-300 and int(end)<=stamp(stop))
 data={n:(root/n).read_bytes() for n in ['stage.py',kind+'.json']}
 return f"""import os,sys,pathlib
P=pathlib.Path
os.umask(0o077)
if P('/run/lampos-test-lock/owner').read_text().split('\\t')[:2]!=['baseline','wake-1214 {tag}']:sys.exit(7)
d=P('/run/wake-1214-{tag}')
if '{op}'=='on':d.mkdir(mode=0o700)
if d.is_symlink() or d.stat().st_uid or d.stat().st_mode&0o777!=0o700:sys.exit(7)
for n,b in {data!r}.items():
 p=d/n
 if '{op}'=='on':
  with p.open('xb') as f:f.write(b)
 if p.is_symlink() or p.read_bytes()!=b:sys.exit(7)
os.execv('/usr/bin/python3',['python3','-IB',str(d/'stage.py'),'{op}','{tag}','{base}','{kind}','{end}'])
"""
def main():
 verify()
 host=os.environ['LAMP_SSH']
 need(re.fullmatch('[a-zA-Z0-9_][a-zA-Z0-9_.-]*',host))
 data=make(*sys.argv[1:])
 r=subprocess.run(['ssh','-T','-oBatchMode=yes','-oStrictHostKeyChecking=yes','-oConnectTimeout=7',
 '-oServerAliveInterval=5','-oServerAliveCountMax=3',host,'sudo -n /usr/bin/python3 -IB -'],input=data,text=True,capture_output=True,timeout=230)
 need(r.returncode==0 and not r.stderr)
 result=r.stdout.strip()
 need(result=='RESTORED' if sys.argv[1]=='off' else re.fullmatch('[a-f0-9]{32}',result))
 print(result)
if __name__=='__main__':
 try:main()
 except Exception:sys.exit('STOP, retain lock for verification')
