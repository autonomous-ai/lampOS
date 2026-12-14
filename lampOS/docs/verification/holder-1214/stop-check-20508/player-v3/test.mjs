import assert from 'node:assert/strict';
import {reduce,story} from './reduce.mjs';
const heard={topic:'voice/heard',at_unix_ms:1000,at_us:1000000,seq:1};
const a=reduce(heard.topic,heard,{request:7,finished:true,text:'PRIVATE garden story'});
assert(!JSON.stringify(a).includes('PRIVATE'));
const rows=[a];
for(let i=0;i<103;i++){
 const h={...heard,topic:'voice/playout',at_unix_ms:1500+i*20,at_us:1500000+i*20000,seq:i+1};
 rows.push(reduce(h.topic,h,{request:7,start_us:h.at_us+50000,end_us:h.at_us+70000,level:1}));
}
assert(!story(rows,900,5));
rows.unshift({topic:'name/heard',ms:1020,ago:800});
const reply=text=>reduce('voice/said',{...heard,topic:'voice/said',at_unix_ms:1490},{request:7,text,finished:true});
rows.push(reply('Once there was a garden.'));
assert(!story(rows,900,5));
rows[0]={topic:'name/heard',ms:1020,ago:100};
rows[rows.length-1]=reply('I cannot tell that garden story.');
assert(!story(rows,900,5));
rows[rows.length-1]=reply('Once there was a house.');
assert(!story(rows,900,5));
rows[rows.length-1]=reply('Once there was a garden.');
assert(!story(rows,900,25));
assert.deepEqual(story(rows,900,5),{id:7,start:1550,through:3610});
assert(!story(rows,950,5));
rows.splice(12,20);
assert(story(rows,900,5).start>1550);
assert(reduce(heard.topic,heard,{request:8,text:'Stop.',finished:true}).stop);
assert(!reduce(heard.topic,heard,{request:8,text:'Stop it.',finished:true}).stop);
console.log('PASS no text, fresh named opening, measured playout, gaps, exact stop')
