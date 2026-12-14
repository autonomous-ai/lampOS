import assert from 'node:assert/strict';
import {events,summarize} from './events.mjs';
const rows=[],e=events(r=>rows.push(r));
const send=(topic,seq,v)=>e.receive(topic,JSON.stringify({topic,seq,boot:1,at_unix_ms:10000})+' '+JSON.stringify(v));
const step='name/step',cover={continuous:true,start:0,end:20000};
assert.equal(summarize(rows,step,9000,11000,null).status,'unknown');
assert.equal(summarize(rows,step,9000,11000,cover).status,'no_event');
send(step,2,{score:0.8,ago_ms:500});
assert.equal(summarize(rows,step,9000,11000,cover).onset_ms,null);
send(step,4,{score:0.9,ago_ms:200});
assert.deepEqual(summarize(rows,step,9000,11000,cover,9300),{status:'observed',complete:false,peak:0.9,onset_ms:200});
send('voice/heard',1,{request:1,text:'PRIVATE example',finished:true});
send('voice/turn',2,{request:1,verdict:'held_back'});
send('voice/playout',3,{request:2,level:1});
assert.equal(rows[2].words,2);
assert(!JSON.stringify(rows).includes('PRIVATE'));
assert.throws(()=>send('voice/turn',3,{request:2,verdict:'PRIVATE'}));
console.log('PASS numeric projections, gaps, event/unknown/no event, distinct first sound, text exclusion')
