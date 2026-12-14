import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {homedir} from 'node:os';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {setTimeout as sleep} from 'node:timers/promises';
import {verifyFile} from './clips.mjs';
export function bank(kind){
 const data=JSON.parse(readFileSync(new URL('paths.json',import.meta.url)));
 function file(clip,gain=clip.gain){
  const c={file:join(homedir(),'lamp-voice-data',clip.path),digest:clip.sha256,gain};
  verifyFile(c);return c;
 }
 if(kind==='late'){
  data.late.sources.forEach(x=>file(x,1));
  const c={file:fileURLToPath(new URL('late.aiff',import.meta.url)),digest:data.late.sha256,gain:1};
  verifyFile(c);return [[c]];
 }
 if(kind==='next-line')return data.next_line.map(c=>[file(c)]);
 assert.equal(kind,'quiet');
 const [q,n]=data.quiet;
 return [[file(q.wake,q.gain),file(q.target,q.target_gain)],[file(n)]];
}
export async function paths(kind,g,track,play,clock,save,now=()=>performance.now(),wall=Date.now,pause=sleep){
 const cases=bank(kind);
 const safe=()=>{track.safe();assert(!g.uncertain()&&g.left()>45000)};
 async function wait(test){
  while(true){safe();if(test())return;await pause(50)}
 }
 for(const [i,clips] of cases.entries()){
  const begin=now();
  await wait(()=>now()-begin>=45000&&track.resting(45000)&&track.empty());
  let last;
  for(const [j,c] of clips.entries()){
   const sync=await clock();
   if(j){
    await wait(()=>now()-last>=4000);
    assert(now()-last<=4100);
   }
   safe();assert(track.idle()&&track.empty());
   const t=now(),start=wall();
   await play(c);
   last=now();
   const end=wall();
   assert(end>start&&Math.abs(end-start-(last-t))<100);
   save({i,j,kind,gain:c.gain,sha256:c.digest,start,end,...sync});
  }
  await wait(()=>now()-last>=25000&&track.resting(3000)&&track.empty());
 }
 return cases.length;
}
