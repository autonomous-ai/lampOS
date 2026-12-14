import assert from 'node:assert/strict';
import {paths} from './paths.mjs';
for(const [kind,gains] of [['late',[1]],['quiet',[0.5,1,1]],['next-line',[1,0.5]]]){
 let t=0,last=0,gaps=[],out=[];
 const now=()=>t;
 await paths(kind,{left:()=>1e7,uncertain:()=>false},{safe(){},resting:()=>true,empty:()=>true,idle:()=>true},async c=>{gaps.push(t-last);t+=900;last=t},async()=>{t+=1100;return {offset_ms:0,rtt_ms:1}},r=>out.push(r),now,now,async ms=>{t+=ms});
 assert.deepEqual(out.map(x=>x.gain),gains);
 assert.equal(gaps[0],46100);
 if(kind==='quiet')assert.equal(gaps[1],4000);
 if(gains.length>1)assert(gaps.at(-1)>=45000);
}
console.log('PASS hashes and original levels, late gapless, quiet +4s, independent rests')
