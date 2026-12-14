import assert from 'node:assert/strict';
const nat=n=>Number.isSafeInteger(n)&&n>=0;
export function events(save) {
 const last=new Map();
 function receive(topic,line){
  const i=line.indexOf(' ');
  assert(i>0);
  const h=JSON.parse(line.slice(0,i)),v=JSON.parse(line.slice(i+1));
  assert(h.topic===topic&&h.boot&&nat(h.seq)&&nat(h.at_unix_ms));
  const prior=last.get(topic);
  const row={topic,ms:h.at_unix_ms,seq:h.seq,gap:prior?prior.boot!==h.boot||prior.seq+1!==h.seq:null};
  last.set(topic,h);
  if(['name/heard','name/step','name/quiet'].includes(topic)){
   assert(Number.isFinite(v.score)&&v.score>=0&&v.score<=1&&nat(v.ago_ms));
   Object.assign(row,{score:v.score,ago_ms:v.ago_ms,sound_ms:h.at_unix_ms-v.ago_ms});
  }else{
   assert(['voice/heard','voice/turn','voice/playout'].includes(topic));
   assert(nat(v.request)||topic==='voice/heard'&&v.request==null);
   row.request=v.request??null;
   if(topic==='voice/heard'){
    assert(typeof v.text==='string'&&typeof v.finished==='boolean');
    row.finished=v.finished;
    row.words=v.text.trim()?v.text.trim().split(/\s+/).length:0;
   }else if(topic==='voice/turn'){
    assert(['answered','held_back'].includes(v.verdict));row.verdict=v.verdict;
   }else{
    assert(Number.isFinite(v.level));row.positive=v.level>0;
   }
  }
  save(row);
 }
 return {receive};
}
// Only continuous tap evidence supports a negative. Playback start is not a first-sound anchor.
export function summarize(rows,topic,from,to,coverage,firstSound=null){
 assert(['name/heard','name/step','name/quiet'].includes(topic)&&nat(from)&&nat(to)&&from<to);
 const stream=rows.filter(r=>r.topic===topic);
 const hits=stream.filter(r=>r.sound_ms>=from&&r.sound_ms<to);
 const complete=coverage?.continuous===true&&coverage.start<=from&&coverage.end>=to&&!stream.some(r=>r.gap);
 return {status:hits.length?'observed':complete?'no_event':'unknown',complete,
  peak:hits.length?Math.max(...hits.map(r=>r.score)):null,
  onset_ms:hits.length&&nat(firstSound)?Math.min(...hits.map(r=>r.sound_ms))-firstSound:null};
}
