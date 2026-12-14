import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {fixed,runEight} from './eight.mjs';
const rows=fixed(process.env);
const old=JSON.parse(readFileSync(process.env.U+'/paired/collection.json'));
assert.equal(rows.map(r=>r.letter).join(''),'ABBABAAB');
for(let i=0;i<8;i+=2){
 const c=rows[i].clip;
 assert.equal(c.target.digest,rows[i+1].clip.target.digest);
 assert.deepEqual(old.plays.filter(p=>p.id===c.id&&!p.skip).map(p=>old.blocks.find(b=>b.block===p.block).arm).sort(),['autonomous','claude']);
}
let t=0,files=[],out=[],last,checks=0;
const track={safe(){},idle:()=>true,empty:()=>true,last:()=>-Infinity,resting:n=>t>=n,prime(){},begin(){},finish:()=>({request:1,completed:true,reply:'PRIVATE'})};
await runEight(process.env,{left:()=>1e7,uncertain:()=>false},track,async clip=>{
 const i=files.length;
 if(!i)assert.equal(t,45000);
 if(i%2)assert.equal(t-last,15000);
 else if(i)assert(t-last>=82000);
 files.push(clip.digest); t+=1000;last=t;
},async()=>({offset_ms:0,rtt_ms:2}),async()=>checks++,async r=>out.push(r),()=>t,()=>t,async n=>{t+=n});
assert.deepEqual(files,rows.flatMap(r=>[r.clip.wake.digest,r.clip.target.digest]));
assert.equal(checks,16);assert.equal(out.length,8);assert(!JSON.stringify(out).includes('PRIVATE'));
console.log('PASS four matched pairs, both original arms, exact order and 15 s wait, no reply text');
for(const row of out){
 assert.equal(row.wake_end_ms-row.wake_start_ms,1000);
 assert.equal(Number(row.start)*1000-row.wake_end_ms,15000);
 assert.equal(row.wake_clock_margin_ms,3);
}
let sync=0,played=0;
await assert.rejects(runEight(process.env,{left:()=>1e7,uncertain:()=>false},track,async()=>{played++;t+=1000},
 async()=>({offset_ms:201*sync++,rtt_ms:2}),async()=>{},async()=>assert.fail(),()=>t,()=>t,async n=>{t+=n}),{code:'ERR_ASSERTION'});
assert.equal(played,1);
console.log('PASS playback intervals in lamp time, clock drift stops before target');
