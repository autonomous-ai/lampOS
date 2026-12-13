import test from 'node:test';
import assert from 'node:assert/strict';
import {mkdirSync,mkdtempSync,writeFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {prepare,score,stats,stagesOf} from './scorer.mjs';

test('median and nearest-rank tail retain slow fallback and skip only missing times', () => {
  assert.deepEqual(stats([3300, null, 1900]), {n:2,median_ms:2600,p90_ms:3300});
  assert.equal(stats([]).median_ms,null);
  assert.equal(stats([10,9,8,7,6,5,4,3,2,1]).p90_ms,9);
});

test('stage projection drops all text, rejects a nonnumeric timing', () => {
  assert.deepEqual(stagesOf('{"a":{"turn":2,"decided_at_us":10,"text":"discard"}}'),
    [{turn:2,decided_at_us:10}]);
  assert.throws(() => stagesOf('{"a":{"turn":1,"decided_at_us":"bad"}}'));
});

function topic(dir, name, type, cadence, events) {
  const topic = 'voice/'+name;
  const kind = name === 'timing' ? 'latest' : 'event';
  const declaration = {type:'lamp_msgs/Voice'+type,kind,version:1,...cadence};
  const rows = [{topic,declaration}];
  for (const [at_us, payload] of events) {
    const seq = rows.length;
    const header = {boot:'ab'.repeat(8),topic,source:'voice',enc:'json',kind,type:declaration.type,
      at_us,at_unix_ms:1800000000000+(at_us-30000000)/1000,seq};
    if (name !== 'turn') Object.assign(payload, {stamp:{at_us,clock_id:'clock',sequence:seq},
      session_id:'session', turn:payload.request});
    rows.push({header,payload_b64:Buffer.from(JSON.stringify(payload)).toString('base64')});
  }
  writeFileSync(join(dir,'bus','voice_'+name+'.jsonl'),rows.map(r=>JSON.stringify(r)).join('\n')+'\n');
}

test('real #9658 reader separates cue and answer, missing stage and missing reply', t => {
  const dir = mkdtempSync(join(tmpdir(),'mind-test-'));
  t.after(()=>rmSync(dir,{recursive:true}));
  const reader = prepare(dir);
  mkdirSync(join(dir,'bus'));
  topic(dir,'turn','Turn',{},[[34400000,{request:1,verdict:'answered'}],
    [94400000,{request:2,verdict:'answered'}]]);
  topic(dir,'timing','Timing',{period_ms:100,lifespan_ms:500},[]);
  const playout = (request,start_us) => [start_us-40000,{request,start_us,end_us:start_us+20000,level:0.2}];
  topic(dir,'playout','Playout',{period_ms:20,lifespan_ms:200},
    [playout(1,35200000),playout(1,36200000),playout(2,95200000)]);
  const plays = [0,1,2].map(i=>({block:1,id:'A'+i,last:2650,
    start:String(1800000000+i*60),end:String(1800000004+i*60)}));
  const rows = score(dir,reader,plays,[{turn:1,decided_at_us:34400100,words_ms:200,
    chat_first_ms:900,cue_ms:800,first_answer_audio_ms:1800}]);
  assert.deepEqual(rows.map(r=>r.sound_ms),[2550,2550,null]);
  assert.deepEqual(rows.map(r=>r.answer_ms),[3550,null,null]);
  assert.deepEqual(rows.map(r=>r.words_to_chat_ms),[700,null,null]);
});
