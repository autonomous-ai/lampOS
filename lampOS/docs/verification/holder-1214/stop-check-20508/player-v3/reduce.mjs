import assert from 'node:assert/strict';
const nat=x=>Number.isSafeInteger(x)&&x>=0;
export function reduce(topic,header,v){
 const {seq,at_us:us,at_unix_ms:ms}=header;
 assert(header.topic===topic&&[seq,us,ms].every(nat));
 const row={topic,seq,us,ms};
 if(topic==='name/heard'){
  assert(nat(v.ago_ms)&&Number.isFinite(v.score));
  return {...row,ago:v.ago_ms,score:v.score};
 }
 if(v.request==null)return null;
 assert(nat(v.request));row.id=v.request;
 if(topic==='voice/playout'){
  const {start_us:a,end_us:b,level}=v;
  assert(nat(a)&&nat(b)&&b>a&&Number.isFinite(level));
  return {...row,a,b,positive:level>0};
 }
 assert(['voice/said','voice/heard'].includes(topic)&&typeof v.finished==='boolean'&&typeof v.text==='string');
 const t=v.text.toLowerCase().replace(/[^a-z]+/g,' ').trim();
 const narrative=topic==='voice/said'&&/\bgarden\b/.test(t)&&/\b(once|lived|grew|there was|one day|one morning|long ago|nestled|bloomed|stood|tended)\b/.test(t)&&!(/\b(unable|sorry|cannot|can t|won t|couldn t|not able|refuse|instead)\b/.test(t));
 return {...row,narrative,refusal:/\b(unable|sorry|cannot|can t|won t|couldn t|not able|refuse|instead)\b/.test(t),finished:v.finished,story:/\bstory\b/.test(t)&&/\bgarden\b/.test(t),named:/\bhey lamp\b/.test(t),stop:t==='stop',any:t.length>0};
}
export function story(rows,from,margin) {
 assert(Number.isFinite(margin)&&margin>=0);
 const a=rows.find(r=>r.ms>=from+margin&&r.topic==='voice/heard'&&r.finished&&r.story);
 if(!a||!(a.named||rows.some(r=>r.topic==='name/heard'&&r.ms-r.ago>=from+margin&&r.ms-r.ago<=from+524-margin&&r.ms<=a.ms+500)))return;
 const replies=rows.filter(r=>r.topic==='voice/said'&&r.ms>=from&&r.id===a.id);
 if(replies.some(r=>r.refusal)||!replies.some(r=>r.narrative))return;
 const blocks=rows.filter(r=>r.topic==='voice/playout'&&r.ms>=from&&r.id===a.id);
 let first,last;
 for(const b of blocks){
  if(!b.positive)continue;
  if(!last||b.a-last.b>250000)first=b;
  last=b;
 }
 if(!first)return;
 const wall=b=>b.ms+(b.a-b.us)/1000;
 return {id:a.id,start:wall(first),through:last.ms+(last.b-last.us)/1000};
}
