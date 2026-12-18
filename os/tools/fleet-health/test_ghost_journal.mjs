import assert from 'node:assert/strict';
import {createGhostReducer} from './ghost_journal.mjs';

const START=Date.parse('2026-11-29T00:00:00Z')*1000;
const CANARY='PRIVATE_SOURCE_CANARY_DO_NOT_COPY';
const face=(height='0.21')=>`lamp-eyes: someone at the lamp (face, ${height} of the picture tall)`;
const voice='lamp-eyes: someone at the lamp (voice)';
const nothing='lamp-eyes: someone at the lamp (nothing)';
const at=(seconds,message=face(),extra={})=>({atUs:START+seconds*1e6,unit:'lamp-eyes',message,...extra});
const reduce=entries=>{const reducer=createGhostReducer();for(const entry of entries)reducer.entry(entry);return reducer.finish();};
let checks=0;
function test(name,run) {run();checks++;console.log(`PASS ${name}`);}
function unqualified(result) {
  assert.deepEqual(result.fields,{method:'journal_presence_markers_v1',events:result.diagnostics.clusters,
    durationSeconds:null,unknown:1,complete:false});
  assert.notEqual(result.fields.method,'labelled_empty_room_episodes_v1');
}

test('empty input and quiet unrelated logs never qualify a zero',()=>{
  for(const result of [reduce([]),reduce([at(0,'lamp-eyes: 100 frames, looked at 20, a face in 0, 0 unreadable, 10 ms a look')])]) {
    unqualified(result);assert.equal(result.fields.events,0);
  }
});
test('exact face, voice and nothing markers retain only closed aggregate fields',()=>{
  const result=reduce([at(0,face('0.00')),at(1,face('1.00')),at(2,voice),at(3,nothing)]);
  assert.deepEqual(result.diagnostics,{markers:4,clusters:1,faceMarkers:2,voiceMarkers:1,unknownCauseMarkers:1,
    duplicates:0,malformedMarkers:0,timestampReversals:0,invalidTimestamps:0,ignoredEntries:0,
    counting:'consecutive_rising_markers_60s',counterState:'exact'});
  unqualified(result);
});
test('the 60-second boundary is inclusive and one microsecond over is separate',()=>{
  assert.equal(reduce([at(0),at(60)]).fields.events,1);
  assert.equal(reduce([at(0),at(60,voice,{atUs:START+60_000_001})]).fields.events,2);
});
test('consecutive 0, 50 and 100-second appearances merge transitively',()=>{
  const result=reduce([at(0),at(50),at(100)]);
  assert.equal(result.diagnostics.markers,3);assert.equal(result.fields.events,1);
});
test('duplicates use timestamp, kind and height, without counting another marker',()=>{
  const result=reduce([at(0),at(0,face(),{pid:CANARY}),at(0,face('0.22')),at(0,voice),
    at(0,nothing),at(0,'unrelated'),at(0,voice),at(0,nothing),at(0,face('0.22')),at(1)]);
  assert.equal(result.diagnostics.markers,5);assert.equal(result.diagnostics.duplicates,4);
  assert.equal(result.diagnostics.ignoredEntries,1);assert.equal(result.fields.events,1);
});
test('malformed near markers and unknown causes never become presence',()=>{
  const malformed=[face('0.2'),face('0.210'),face('1.01'),face('-0.01'),face('NaN'),face('0.21')+' extra',
    voice+'\n',voice.replace(' (','  ('),'lamp-eyes: someone at the lamp',
    `lamp-eyes: someone at the lamp (${CANARY})`,face('9'.repeat(10000))];
  const result=reduce(malformed.map(message=>at(0,message)));
  assert.equal(result.diagnostics.malformedMarkers,malformed.length);
  assert.equal(result.diagnostics.markers,0);unqualified(result);
});
test('frame, activity, welcome-back and wrong-unit lines do not add episodes',()=>{
  const result=reduce([
    at(0,'lamp-eyes: 100 frames, looked at 20, a face in 20, 0 unreadable, 10 ms a look'),
    at(1,'lamp-eyes: sitter 1.10 as tall as sat, 0.00 of its height lower, pitch 0.60 (sat 0.50), AtDesk'),
    at(2,'lamp-eyes: sitter not seen for 2 s, AtDesk'),
    at(3,'lamp-skills: welcome-back Triggered: a face appeared',{unit:'lamp-skills'}),
    at(4,face(),{unit:'lamp-body'}),at(5,voice,{unit:'lamp-eyes.service'}),at(6,null)
  ]);
  assert.equal(result.diagnostics.ignoredEntries,7);assert.equal(result.fields.events,0);unqualified(result);
});
test('timestamp reversals start separate segments without sorting or hiding markers',()=>{
  const result=reduce([at(100),at(150,voice),at(125),at(130,nothing),at(0)]);
  assert.equal(result.diagnostics.timestampReversals,2);assert.equal(result.fields.events,3);
  assert.equal(result.diagnostics.markers,5);unqualified(result);
});
test('an older repeated timestamp is retained after the bounded deduplication group ends',()=>{
  const result=reduce([at(0),at(1),at(0),at(0)]);
  assert.equal(result.diagnostics.markers,3);assert.equal(result.diagnostics.duplicates,1);
  assert.equal(result.diagnostics.timestampReversals,1);assert.equal(result.fields.events,2);
});
test('invalid marker timestamps are counted without guessing their cluster',()=>{
  const invalid=[null,undefined,-1,NaN,Infinity,START+0.5,Number.MAX_SAFE_INTEGER+1,String(START),BigInt(START)];
  const result=reduce(invalid.map(atUs=>at(0,face(),{atUs})));
  assert.equal(result.diagnostics.invalidTimestamps,invalid.length);
  assert.equal(result.diagnostics.markers,0);unqualified(result);
});
test('private text, paths, names, tracks and PIDs are never retained or echoed',()=>{
  const reducer=createGhostReducer();
  const entry=at(0,face(),{name:CANARY,path:`/private/${CANARY}`,track:CANARY});
  Object.defineProperty(entry,'pid',{get(){throw new Error('PID must not be read');}});
  reducer.entry(entry);
  reducer.entry(at(1,`lamp-eyes: someone at the lamp (${CANARY})`));
  reducer.entry(at(2,`lamp-eyes: ${CANARY}`));
  const result=reducer.finish();
  assert.ok(!JSON.stringify(result).includes(CANARY));
  assert.ok(!JSON.stringify(result).includes('lamp-eyes:'));
  assert.deepEqual(Object.keys(result),['diagnostics','fields']);
  for(const [key,value] of Object.entries(result.diagnostics)) {
    if(key==='counting')assert.equal(value,'consecutive_rising_markers_60s');
    else if(key==='counterState')assert.ok(['exact','saturated'].includes(value));
    else assert.ok(Number.isSafeInteger(value)&&value>=0);
  }
  unqualified(result);
});
test('finish snapshots do not expose mutable reducer state',()=>{
  const reducer=createGhostReducer();reducer.entry(at(0));
  const before=reducer.finish();before.diagnostics.clusters=999;before.fields.events=999;
  assert.equal(reducer.finish().fields.events,1);
  reducer.entry(at(61));assert.equal(reducer.finish().fields.events,2);
});
test('a million same-time inputs keep only the fixed height and cause key space',()=>{
  const reducer=createGhostReducer(),total=1_000_000;
  for(let index=0;index<total;index++)reducer.entry(at(0,face(((index%101)/100).toFixed(2))));
  const result=reducer.finish();
  assert.equal(result.diagnostics.markers,101);assert.equal(result.diagnostics.duplicates,total-101);
  assert.equal(result.fields.events,1);assert.ok(JSON.stringify(result).length<1000);unqualified(result);
});
test('a long unique timestamp stream retains aggregate counts without timestamp history',()=>{
  const reducer=createGhostReducer(),total=200_000;
  for(let index=0;index<total;index++)reducer.entry(at(index*61));
  const result=reducer.finish();
  assert.equal(result.diagnostics.markers,total);assert.equal(result.fields.events,total);
  assert.ok(JSON.stringify(result).length<1000);unqualified(result);
});
test('a moved lamp logs as pai-eyes, and its markers count as a lamp not yet moved counts lamp-eyes',()=>{
  const old=[at(0),at(30,voice),at(100,nothing),at(101,'lamp-eyes: someone at the lamp (bad)'),
    at(102,'lamp-eyes: 100 frames, looked at 20, a face in 0, 0 unreadable, 10 ms a look')];
  const moved=old.map(entry=>({...entry,unit:'pai-eyes',message:entry.message.replace(/^lamp-eyes/,'pai-eyes')}));
  const result=reduce(moved);
  assert.deepEqual(result,reduce(old));
  assert.equal(result.diagnostics.markers,3);assert.equal(result.fields.events,2);
  assert.equal(result.diagnostics.malformedMarkers,1);assert.equal(result.diagnostics.ignoredEntries,1);
  assert.equal(reduce([at(0,face().replace(/^lamp-eyes/,'pai-eyes'),{unit:'pai-skills'})]).diagnostics.ignoredEntries,1);
});
console.log(`${checks} ghost journal checks passed.`);
