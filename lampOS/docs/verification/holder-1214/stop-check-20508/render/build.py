from pathlib import Path as P
import hashlib,subprocess,wave,csv,numpy as np
root=P(__file__).resolve().parents[3]/'m-speaker-change-1214'
kit=root/'candidate1'
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
assert sha(root/'build.py')=='5a1785b6710f6be60bb5ca08721cccd7162ad02a28764be72e2e71f7e0ac00fb'
assert sha(kit/'trials.tsv')=='945184d469f7582fa98ff60f7afd474434a343c8a1efaf67c8ba720fc44aae0c'
with (kit/'trials.tsv').open() as f:row=next(csv.DictReader(f,delimiter='\t'))
assert (row['A'],row['B'])==('0','1')
assert sha(kit/'01a.wav')==row['setup_sha256'] and sha(kit/'01b.wav')==row['probe_sha256']
def part(p):
 x=np.frombuffer(subprocess.check_output(['/usr/local/bin/ffmpeg','-v','error','-i',p,'-ac','1','-ar','16000','-f','s16le','-']),dtype='<i2').astype(float)
 a=np.flatnonzero(abs(x)>max(abs(x))*.01)
 x=x[max(0,a[0]-320):a[-1]+321]
 y=x*(2000/np.sqrt(np.mean(x*x)))
 assert max(abs(y))<32000
 return np.rint(y).astype('<i2')
with wave.open(str(kit/'01a.wav'),'rb') as w:
 assert w.getparams()[:3]==(1,2,16000)
 wake=w.readframes(8382)
 assert wake==part(kit/'raw/0-wake.aiff').tobytes() and len(wake)==16764
 assert w.readframes(1920)==bytes(3840)
for key,voice,text in [('A','Samantha','Tell me a long story about a garden.'),('B','Daniel','Stop.')]:
 raw=P(key+'.aiff')
 if not raw.exists():subprocess.run(['/usr/bin/say','-v',voice,'-r','155','-o',raw,text],check=True)
 body=part(raw)
 if key=='A':assert len(body)>24000
 frames=(wake+bytes(3840) if key=='A' else b'')+body.tobytes()
 dest=P(key+'.wav')
 if not dest.exists():
  with wave.open(str(dest),'wb') as w:
   w.setparams((1,2,16000,0,'NONE','NONE'));w.writeframes(frames)
 with wave.open(str(dest),'rb') as w:
  assert w.getparams()[:3]==(1,2,16000) and w.readframes(w.getnframes())==frames
 print(key,len(frames)//2,sha(dest))
