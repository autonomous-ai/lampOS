"""On-device. Fixed released-build wake profiles, a per-call runtime unit and timer."""
from pathlib import Path as P
import fcntl,hashlib,json,os,re,subprocess,sys,time
bases={20485:'2943c98d6f09f04d291baa3c511ef3416cfe6e76',20508:'5a98947e21b2153dea2755570707ef2003799cf8'}
def need(ok):
 if not ok:raise ValueError()
def run(*args,timeout=15):
 return subprocess.check_output(args,timeout=timeout,stderr=subprocess.DEVNULL).decode().strip()
def ctl(*a):return run('systemctl',*a,timeout=55)
def show(unit,k):return ctl('show',unit,'-p',k,'--value')
def pid(unit):
 n=show(unit,'MainPID')
 need(n.isdigit() and int(n)>1 and show(unit,'ActiveState')=='active')
 return P('/proc')/n
def profile():
 v,n=pid('lamp-voice'),pid('lamp-name')
 env=sorted(x for x in (v/'environ').read_bytes().split(b'\0') if x.startswith(b'LAMP_'))
 need(b'LAMP_SIMPLE_CALL=on' in env and b'LAMP_VOICE_ROUTE=second' in env)
 cmd=(n/'cmdline').read_bytes().split(b'\0')[:-1]
 state=json.loads(P('/var/lib/lampos-update/state.json').read_text())['installed']
 need(state['sequence']==base and state['commit']==bases[base])
 return dict(base=base,voice=run('sha256sum',v/'exe').split()[0],name=run('sha256sum',n/'exe').split()[0],
             env=hashlib.sha256(b'\0'.join(env)).hexdigest(),cmd=hashlib.sha256(b'\0'.join(cmd)).hexdigest()),env,cmd
def held():
 need(P('/run/lampos-test-lock/owner').read_text().split('\t')[:2]==['baseline','wake-1214 '+tag])
def safe():
 held()
 need(run('sha256sum','/var/tmp/lamp-bus-lv').split()[0]=='0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93')
 for topic,key,value in [('voice/mute','muted',False),('voice/state','state','resting')]:
  raw=run('/var/tmp/lamp-bus-lv','--root','/run/lampos-bus','latest',topic)
  raw=raw.strip();h,i=json.JSONDecoder().raw_decode(raw);v=json.loads(raw[i:].strip())
  need(0<=time.time()*1000-h['at_unix_ms']<=3000 and type(v[key])==type(value) and v[key]==value)
def create(p,data):
 with p.open('xb') as f:f.write(data)
def payload(settings,start):
 need(start.startswith('ExecStart=/') and '--steps' not in start and '\n' not in start)
 voice=['[Service]']
 for k,v in settings.items():
  need(re.fullmatch('LAMP_[A-Z_]+',k) and (v is None or re.fullmatch('[a-z0-9.,-]+',v)))
  voice.append('UnsetEnvironment='+k if v is None else 'Environment='+k+'='+v)
 return [('\n'.join(voice)+'\n').encode(),('[Service]\nExecStart=\n'+start+' --steps 0.1\n').encode()]
def deadline_check():
 bound=json.loads((d/'deadline').read_bytes())
 need(type(bound)==int and end==bound)
 need(show(timer,'ActiveState')=='active')
 need(int(run('date','-d',show(timer,'NextElapseUSecRealtime'),'+%s'))==bound)
 need(bound-time.time()>180)
def check():
 held()
 expected=json.loads((d/'before').read_text())
 s,env,cmd=profile()
 need(all(s[k]==expected[k] for k in ['base','name','voice']))
 need(cmd[-2:]==[b'--steps',b'0.1'] and hashlib.sha256(b'\0'.join(cmd[:-2])).hexdigest()==expected['cmd'])
 for k,v in settings.items():
  matches=[x for x in env if x.startswith(k.encode()+b'=')]
  need(matches==([] if v is None else [(k+'='+v).encode()]))
 need(show(timer,'ActiveState')=='active')
 inv=show('lamp-voice','InvocationID')
 need(re.fullmatch('[0-9a-f]{32}',inv))
 if (d/'on').exists():need(json.loads((d/'on').read_text())==[s,inv,show('lamp-name','InvocationID')])
 else:
  lines=run('journalctl','--no-pager','-o','cat','_SYSTEMD_INVOCATION_ID='+inv)
  need('a hearing of the name is a call by the words rule' in lines)
  need(not re.search('LAMP_NAME_[A-Z_]+ is refused',lines))
  create(d/'on',json.dumps([s,inv,show('lamp-name','InvocationID')]).encode())
 deadline_check()
 return inv
def restore():
 if not (d/'armed').exists() or (d/'done').exists():return
 for i,f in enumerate(files):
  if f.exists() or f.is_symlink():
   need(not f.is_symlink() and f.samefile(d/str(i)) and f.read_bytes()==(d/(str(i)+'.copy')).read_bytes())
   f.unlink()
 ctl('daemon-reload')
 ctl('restart','lamp-voice','lamp-name')
 time.sleep(6)
 need(profile()[0]==json.loads((d/'before').read_text()))
 create(d/'done',b'1')
def stage():
 safe()
 p,env,cmd=profile()
 need(not any(x.startswith(b'--steps') for x in cmd))
 need(all(not f.exists() and not f.is_symlink() for f in files))
 starts=[s for s in ctl('cat','lamp-name').splitlines() if s.startswith('ExecStart=/')]
 need(len(starts)==1)
 payloads=payload(settings,starts[0])
 create(d/'before',json.dumps(p).encode())
 for i,data in enumerate(payloads):
  create(d/str(i),data);create(d/(str(i)+'.copy'),data)
 need(300<end-time.time()<=2400)
 create(d/'deadline',json.dumps(end).encode())
 run('systemd-run','--quiet','--unit='+unit,'--on-calendar=@'+str(end),'--timer-property=AccuracySec=1s',
     '/usr/bin/python3','-IB',str(d/'stage.py'),'back',tag,str(base),kind,str(end))
 need(show(timer,'ActiveState')=='active')
 need(int(run('date','-d',show(timer,'NextElapseUSecRealtime'),'+%s'))==end)
 safe()
 need(end-time.time()>270 and profile()[0]==p)
 create(d/'armed',b'1')
 for i,f in enumerate(files):
  f.parent.mkdir(mode=0o755,exist_ok=True)
  os.link(d/str(i),f)
 ctl('daemon-reload')
 safe()
 ctl('restart','lamp-voice','lamp-name')
 time.sleep(10)
 return check()
def main():
 global tag,base,kind,end,d,files,unit,timer,settings
 op,tag,num,kind,deadline=sys.argv[1:]
 need(re.fullmatch('[a-f0-9]{16}',tag))
 base=int(num); end=int(deadline)
 need(base in bases and kind in ('active-start','late','quiet','next-line'))
 unit='wake-1214-'+tag
 d=P('/run')/unit
 need(P(__file__).resolve()==d/'stage.py' and d.stat().st_uid==0 and d.stat().st_mode&0o777==0o700)
 timer=unit+'.timer'
 files=[P('/run/systemd/system')/(u+'.service.d')/('zz-'+unit+'.conf') for u in ('lamp-voice','lamp-name')]
 settings=json.loads((d/(kind+'.json')).read_text())['settings']
 with (d/'lock').open('a') as lock:
  fcntl.flock(lock,fcntl.LOCK_EX)
  if op=='back':
   restore();return
  held()
  if op=='on':
   need(not (d/'armed').exists() and not (d/'before').exists())
   try:print(stage())
   except Exception:
    if (d/'armed').exists():safe()
    restore()
    raise
  elif op=='off':
   if (d/'armed').exists() and not (d/'done').exists():safe()
   restore()
   need((d/'done').exists() and profile()[0]==json.loads((d/'before').read_text()))
   need(all(not f.exists() and not f.is_symlink() for f in files))
   safe()
   if show(timer,'ActiveState')=='active':ctl('stop',timer)
   need(show(timer,'ActiveState')=='inactive')
   print('RESTORED')
  elif op=='check':
   deadline_check()
   print(check())
  else:raise ValueError()
if __name__=='__main__':
 try:main()
 except Exception as e:
  print('STOP',type(e).__name__,sys.exc_info()[2].tb_lineno)
  sys.exit(7)
