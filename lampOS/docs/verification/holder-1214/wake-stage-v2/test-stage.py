import stage as s, tempfile, json
from pathlib import Path as P
from unittest.mock import patch
s.tag='a'*16
s.base=20485
s.timer='fixture.timer'
s.unit='fixture'
for kind in ('active-start','late','quiet','next-line'):
 s.kind=kind
 s.settings=json.loads(P(kind+'.json').read_text())['settings']
 voice,name=s.payload(s.settings,'ExecStart=/usr/bin/lamp-name')
 assert b'--steps 0.1' in name
 assert b'UnsetEnvironment=LAMP_NAME_WORDS_MORE\n' in voice
 assert (b'LAMP_NAME_WORDS_LATE=on' in voice)==(kind=='late')
 assert (b'LAMP_NAME_QUIET=on' in voice)==(kind=='quiet')
 assert (b'LAMP_HEARD_CALL_TAKES_NEXT_LINE=on' in voice)==(kind in ('quiet','next-line'))
for case in ('normal','partial','wrong-file','timer-failed','wrong-base'):
 with tempfile.TemporaryDirectory() as tmp:
  s.d=P(tmp)
  s.files=[s.d/'voice'/'probe',s.d/'name'/'probe']
  events=[]
  s.end=1000
  s.profile=lambda:({'base':20485},[],[b'lamp-name'])
  s.safe=lambda:events.append('safe')
  s.check=lambda:'inv'
  def ctl(*args,**kw):
   events.append(args[0])
   return 'ExecStart=/usr/bin/lamp-name' if args[0]=='cat' else ''
  def run(*args,**kw):
   if args[0]=='date':return '1000'
   assert not any(f.exists() for f in s.files)
   events.append(args[0])
   if case=='timer-failed':raise ValueError()
  s.ctl,s.run,s.show=ctl,run,lambda *a:'active'
  with patch('time.time',return_value=50),patch('time.sleep'):
   try:s.stage()
   except ValueError:assert case=='timer-failed' and not any(f.exists() for f in s.files);continue
   assert events.index('systemd-run')<events.index('restart')
   if case=='partial':s.files[0].unlink()
   if case=='wrong-file':
    s.files[0].unlink();s.files[0].write_text('other')
   if case=='wrong-base':s.profile=lambda:({'base':20508},[],[])
   try:s.restore()
   except ValueError:
    assert case in ('wrong-base','wrong-file') and not (s.d/'done').exists()
    if case=='wrong-file':assert s.files[0].read_text()=='other'
    continue
   assert case in ('normal','partial') and not any(f.exists() for f in s.files)
   n=len(events);s.restore();assert len(events)==n
print('PASS four profiles, armed before restart, restore, partial stage, timer refusal, foreign file and changed build')
import holder
for verb in ('check','off'):
 code=holder.make(verb,'a'*16,'20485','active-start','1797215100')
 compile(code,'remote','exec')
for tag,base in [('X'*16,'20485'),('a'*16,'20165')]:
 try:holder.make('check',tag,base,'active-start','1797215100')
 except ValueError:pass
 else:raise AssertionError()
print('PASS bootstrap compilation and malformed booking refusal')
from importlib import reload
s=reload(s)
with tempfile.TemporaryDirectory() as tmp:
 s.d=P(tmp)
 s.timer='fixture.timer'
 s.create(s.d/'deadline',b'1000')
 for supplied,actual,left,ok in [(1000,1000,181,True),(1600,1000,10,False),(1600,1000,600,False),(1000,1000,150,False),(1000,1000,180,False),(1000,900,400,False)]:
  s.end=supplied
  s.run=lambda *a:str(actual)
  s.show=lambda *a:'active'
  with patch('time.time',return_value=1000-left):
   try:s.deadline_check()
   except ValueError:assert not ok
   else:assert ok
print('PASS bound deadline, wrong supplied and actual deadlines, 10/150/180 refusal and 181 s pass')
