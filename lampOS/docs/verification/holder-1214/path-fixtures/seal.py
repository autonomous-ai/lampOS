import aifc,hashlib,io,json,os,pathlib
P=pathlib.Path
home=P.home()/'lamp-voice-data'
kit=P(os.environ['MIND_KIT'])/'reply-assets/slot-2'
b=home/'heylamp-9697/baseline'
sha=lambda x:hashlib.sha256(x).hexdigest()
def pin(f,h):
 data=f.read_bytes()
 assert sha(data)==h
 return dict(path=str(f.relative_to(home)),sha256=h)
target=pin(kit/'public-facts-002-1.aiff','b1f001533703ba05b7cdbf5ecebca29af16782d88e10b555f08d522befa5e3e3')
wake=pin(kit/'public-facts-004-0.aiff','50c0ed2266e26a84b0fa02857056e525b989c01ffc1a1f1ca75d6b41d4451ad2')
def frames(f):
 raw=f.read_bytes()
 if raw[8:12]==b'AIFC':
  assert raw[24:28]==b'COMM' and raw[50:54]==b'twos'
  raw=raw[:50]+b'NONE'+raw[54:]
 with aifc.open(io.BytesIO(raw),'rb') as a:
  assert (a.getnchannels(),a.getframerate(),a.getsampwidth(),a.getcomptype())==(1,22050,2,b'NONE')
  d=a.readframes(a.getnframes())
  assert len(d)==2*a.getnframes()
  return d
one,two=[frames(home/c['path']) for c in (target,wake)]
late=P('late.aiff')
if not late.exists():
 with late.open('xb') as f:
  with aifc.open(f,'wb') as a:
   a.aiff();a.setparams((1,2,22050,0,b'NONE',b'not compressed'));a.writeframes(one+two)
assert frames(late)==one+two
def original(root,seg,n,i,g,h):
 import csv
 with (b/root/f'plays-{seg}.tsv').open() as f:
  rows=[r for r in csv.DictReader(f,delimiter='\t') if r['n']==str(n)]
 assert [(r['id'],float(r['level'])) for r in rows]==[(i,g)]
 return dict(pin(b/root/'clips'/(i+'.wav'),h),gain=g,n=n,segment=seg)
out=dict(rest_s=45,late=dict(sources=[target,wake],sha256=sha(late.read_bytes()),prefix_frames=len(one)//2,hz=22050,gap_frames=0,gain=1),
quiet=[dict(wake=wake,gain=0.5,gap_ms=4000,target=target,target_gain=1),original('live-run-gr1-400','gyw',311,'0015',1,'4876f790b77e64619168351d6caa797d4100787723aee5e28c72dd794c85bb2d')],
next_line=[original('live-run-gr3pr','jpr',39,'0130-p2',1,'ea111f9992f88743fe9047487b3c4d6da61a5d88f5fe15a7ad3477cecea66889'),original('live-run-gr3pr','jpr',40,'0768-p2',0.5,'dd9c05d660c3336c01de34318c6035b04fb530985320087397e0b2e11793a962')])
p=P('paths.json')
if not p.exists():
 with p.open('x') as f:json.dump(out,f,indent=2)
assert json.loads(p.read_text())==out
print('verified prefix ms',len(one)*500/22050)
