import assert from 'node:assert/strict';
import {inventory,verifyFile} from './clips.mjs';
import {driver} from './player.mjs';

export const wakes={
 A:'50c0ed2266e26a84b0fa02857056e525b989c01ffc1a1f1ca75d6b41d4451ad2',
 B:'ce5bd67a7fc2f38dee4546360f29da5daf1f0a9bba899f4935e0b86648fa515d'
};
export function fixed(env) {
 const four=inventory(env).slice(0,4);
 assert.equal(new Set(four.map(c=>c.target.digest)).size,4);
 const wake={A:four[1].wake,B:four[0].wake};
 return ['AB','BA','BA','AB'].flatMap((order,i)=>{
  const c=four[i];
  assert(c.category==='facts' && c.context===null);
  assert.equal(c.wake.digest,wakes['BABA'[i]]);
  return Array.from(order,(letter,j)=>({pair:i+1,position:2*i+j+1,letter,clip:{...c,wake:wake[letter]}}));
 });
}
export async function runEight(env,g,track,play,clock,stable,save,...timers) {
 const rows=fixed(env);
 const d=driver(g,track,async clip=>{verifyFile(clip);await play(clip)},clock,...timers);
 await d.initial();
 for(const {pair,position,letter,clip} of rows){
  await stable();
  const a=await d.run(clip);
  await stable();
  const h=a.heard;
  await save({pair,position,letter,wake_id:wakes[letter].slice(0,8),target_sha:clip.target.digest,
   wake_start_ms:a.wake_start_ms,wake_end_ms:a.wake_end_ms,wake_clock_margin_ms:a.wake_clock_margin_ms,
   start:a.start,end:a.end,offset_ms:a.offset_ms,rtt_ms:a.rtt_ms,waits:a.waits,
   skip:a.skip??null,request:h?.request??null,completed:h?.completed??false});
  assert(!a.skip && a.waits.gap===true);
 }
}
