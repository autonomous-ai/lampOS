'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const E=require('./experience.js');
const {record,envelope,NOW}=require('./fixtures/scorecard.js');
const DAY=86400000;
const iso=at=>new Date(at).toISOString();
const valid=records=>E.validate(envelope(records),['synthetic-lamp','synthetic-other']);
const evaluate=(records,options={})=>E.evaluate(valid(records),{now:NOW,lampIds:['synthetic-lamp'],...options});
const row=(records,id='hey_lamp',options)=>evaluate(records,options).find(item=>item.id===id);
let checks=0;
function test(name,run) {run();checks++;console.log(`PASS ${name}`);}

test('the approved eight rows and targets remain in the same order',()=>{
  assert.deepEqual(E.definitions.map(x=>x.id),['hey_lamp','quiet','answers_right','answers_fast','knows_you','setup','ghosts','ships']);
  assert.deepEqual(E.definitions.map(x=>x.target),[95,1,95,1500,null,100,0,1]);
  assert.ok(evaluate([]).every(x=>x.value===null&&x.status==='no_data'));
  for(const definition of E.definitions)assert.equal(row([record(definition.id)],definition.id).status,'met');
});
test('target boundaries are inclusive and recognition age bands do not mix',()=>{
  assert.equal(row([record('hey_lamp',{passed:285})]).status,'met');
  assert.equal(row([record('hey_lamp',{passed:284})]).status,'below_target');
  assert.equal(row([record('knows_you',{passed:255,ageBand:'day7'})],'knows_you').status,'met');
  assert.equal(row([record('knows_you',{passed:255,ageBand:'day1'})],'knows_you').status,'below_target');
  assert.equal(row([record('knows_you',{ageBand:'unknown'})],'knows_you').status,'measured');
});
test('staleness uses measurement time and the actual review clock',()=>{
  const old=record('hey_lamp',{measuredAt:iso(NOW-7*DAY),windowStart:iso(NOW-8*DAY),windowEnd:iso(NOW-7*DAY)});
  assert.equal(row([old]).status,'met');
  assert.equal(row([old],'hey_lamp',{now:NOW+1}).status,'stale');
  assert.equal(row([record('hey_lamp',{measuredAt:iso(NOW+1)})]).reason,'future');
  assert.equal(row([record('hey_lamp',{clockTrusted:false})]).reason,'clock');
});
test('latest incomplete run shadows old success; candidates cannot replace current',()=>{
  const prior=record('hey_lamp',{id:'prior',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  assert.equal(row([prior,record('hey_lamp',{complete:false})]).value,null);
  const candidate=record('hey_lamp',{channel:'candidate',passed:300});
  assert.equal(row([record('hey_lamp',{id:'installed',passed:200}),candidate]).value,200/3);
  assert.equal(row([candidate]).value,null);
  assert.equal(row([candidate]).history.length,1);
  assert.equal(row([record(),record('hey_lamp',{id:'also-latest',passed:203})]).reason,'ambiguous');
});
test('unknowns, zero denominators and wrong boundaries cannot meet targets',()=>{
  for(const patch of [{passed:290,unknown:10},{complete:false},{opportunities:0,passed:0},{opportunities:299,passed:299}])assert.equal(row([record('hey_lamp',patch)]).value,null);
  for(const method of ['endpoint_decision_to_speaker_write','played_clip_end_to_speaker_write','offline_detector'])assert.equal(row([record('answers_fast',{method})],'answers_fast').reason,'method');
  assert.equal(row([record('hey_lamp',{source:{kind:'offline_eval',sha256:'a'.repeat(64),reference:null}})]).value,null);
  const replay=row([record('hey_lamp',{method:'offline_replay_10w_bar0.9_v1',passed:203})]);
  assert.equal(replay.value,203/3);assert.equal(replay.replay,true);assert.equal(replay.status,'below_target');
  assert.equal(row([record('quiet',{method:'simple_call_detector_lines_bar0.9_v1',events:8,durationSeconds:2840.1})],'quiet').reason,'talk');
});
test('fleet rates pool counts, expose missing lamps, and never average medians',()=>{
  const first=record('setup',{passed:1,opportunities:1});
  const other=record('setup',{lampId:'synthetic-other',passed:8,opportunities:9});
  const scope={lampIds:['synthetic-lamp','synthetic-other']};
  assert.equal(row([first,other],'setup',scope).value,90);
  assert.equal(row([first],'setup',scope).status,'partial');
  assert.equal(row([first,{...other,cohort:'another-suite'}],'setup',scope).reason,'incomparable');
  assert.equal(row([record('answers_fast'),record('answers_fast',{lampId:'synthetic-other'})],'answers_fast',scope).reason,'medians');
});
test('unknown observation windows retain lamp values without establishing a fleet period',()=>{
  const scope={lampIds:['synthetic-lamp','synthetic-other']};
  const current=record('hey_lamp');
  const older=record('hey_lamp',{lampId:'synthetic-other',passed:270,measuredAt:iso(NOW-6*DAY),windowStart:iso(NOW-7*DAY),windowEnd:iso(NOW-6*DAY)});
  assert.equal(row([current,older],'hey_lamp',scope).reason,'incomparable');
  const unknown=[current,older].map(value=>({...value,windowStart:null,windowEnd:null}));
  assert.equal(row(unknown,'hey_lamp',scope).value,null);
  assert.equal(row(unknown,'hey_lamp',scope).reason,'incomparable');
  assert.equal(row(unknown).value,100);
  assert.equal(row(unknown,'hey_lamp',{lampIds:['synthetic-other']}).value,90);
  assert.equal(row([current,unknown[1]],'hey_lamp',scope).reason,'incomparable');
});
test('fleet periods compare timestamp instants rather than their supported spellings',()=>{
  const scope={lampIds:['synthetic-lamp','synthetic-other']};
  const first=record('hey_lamp');
  for(const suffix of ['Z','.0Z','.00Z','.000Z']) {
    const other=record('hey_lamp',{lampId:'synthetic-other',windowStart:first.windowStart.replace('.000Z',suffix),windowEnd:first.windowEnd.replace('.000Z',suffix)});
    const result=row([first,other],'hey_lamp',scope);
    assert.equal(result.value,100);assert.equal(result.status,'met');
  }
  const different=record('hey_lamp',{lampId:'synthetic-other',windowStart:iso(Date.parse(first.windowStart)+1)});
  assert.equal(row([first,different],'hey_lamp',scope).reason,'incomparable');
});
test('metric identity accepts only own members of the closed string enum',()=>{
  for(const metric of ['constructor','toString','__proto__','hasOwnProperty',['ships'],{},null,42]) {
    const value=record('ships',{metric,lampId:'synthetic-lamp'});
    assert.throws(()=>valid([value]),/invalid identity/);
  }
});
test('trends require fixed cohorts, matching populations and chronological evidence',()=>{
  const prior=record('hey_lamp',{id:'prior',passed:270,measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  assert.equal(row([prior,record()]).delta,10);
  assert.equal(row([prior,record()]).trend,'improved');
  assert.equal(row([{...prior,cohort:'old-suite'},record()]).delta,null);
  assert.equal(row([record('quiet',{id:'prior',events:12,measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)}),record('quiet')],'quiet').trend,'improved');
});
test('prior timestamp conflicts cannot reverse a trend and duplicate latest rows are not history',()=>{
  const prior=record('hey_lamp',{id:'prior-a',passed:270,measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  const current=record('hey_lamp',{passed:285});
  const conflicting={...prior,id:'prior-b',passed:300};
  const older={...prior,id:'older',passed:200,measuredAt:iso(NOW-2*DAY),windowStart:iso(NOW-3*DAY),windowEnd:iso(NOW-2*DAY)};
  for(const history of [[prior,conflicting],[{...prior,id:'prior-b'},{...conflicting,id:'prior-a'}]]) {
    const result=row([current,...history,older]);
    assert.equal(result.value,95);assert.equal(result.delta,null);assert.equal(result.trend,'unavailable');
  }
  const duplicateLatest=row([current,{...current,id:'duplicate-latest'},prior]);
  assert.equal(duplicateLatest.previous.length,1);assert.equal(duplicateLatest.previous[0].measuredAt,prior.measuredAt);
  assert.equal(duplicateLatest.delta,5);
  assert.equal(row([current,prior,{...prior,id:'duplicate-prior'}]).delta,5);
});
test('a complete nine-hour night is normalized; gaps and short windows do not pass',()=>{
  const night=record('ghosts',{events:3,windowStart:iso(NOW-9*3600000),durationSeconds:9*3600});
  assert.equal(row([night],'ghosts').value,4);
  assert.equal(row([{...night,durationSeconds:8*3600}],'ghosts').value,null);
  assert.equal(row([{...night,events:0}],'ghosts').status,'met');
  assert.equal(row([record('quiet',{durationSeconds:3599})],'quiet').value,null);
  assert.equal(row([record('quiet',{durationSeconds:3601,events:1})],'quiet').status,'met');
  assert.equal(row([record('ghosts',{durationSeconds:null,events:12})],'ghosts').reason,'exposure');
  assert.equal(valid([record('ghosts',{durationSeconds:null,clockTrusted:false,complete:false,build:'unknown'})]).records[0].durationSeconds,null);
});
test('promotion evidence is global, today-local, and respects a declared working day',()=>{
  assert.equal(row([record('ships')],'ships',{lampIds:['synthetic-other']}).value,1);
  assert.equal(row([record('ships',{events:0,workingDay:false})],'ships').status,'not_due');
  assert.equal(row([record('ships',{events:1,workingDay:false})],'ships').status,'met');
  assert.equal(row([record('ships',{events:0,workingDay:true})],'ships').status,'below_target');
  assert.equal(row([record('ships',{events:0,workingDay:null})],'ships').status,'measured');
  assert.equal(row([record('ships')],'ships',{now:NOW+DAY}).reason,'day');
  assert.throws(()=>valid([record('ships',{day:'2026-11-28'})]));
});
test('samples stay out of real aggregation and repeated IDs cannot change facts',()=>{
  assert.equal(row([record('hey_lamp',{sample:true})]).value,null);
  assert.equal(row([record('hey_lamp',{sample:true})],'hey_lamp',{includeSamples:true}).sample,true);
  assert.equal(valid([record(),record()]).records.length,1);
  assert.throws(()=>valid([record(),record('hey_lamp',{passed:1})]),/conflicting/);
});
test('closed schema rejects text canaries and malformed counts, dates and links',()=>{
  const canary='private spoken words';
  for(const patch of [{transcript:canary},{audio:canary},{passed:NaN},{passed:Infinity},{passed:-1},{unknown:1},{medianMs:2},{measuredAt:'2026-02-30T12:00:00Z'},{channel:'installed'},{lampId:'not-in-inventory'},{source:{kind:'wake_test',sha256:'a'.repeat(64),reference:'https://example.com/?text=private'}}])assert.throws(()=>valid([record('hey_lamp',patch)]));
  const accessor=record();Object.defineProperty(accessor,'build',{get(){throw new Error('getter executed');},enumerable:true});
  assert.throws(()=>valid([accessor]),/unsupported/);
  const hidden=record();Object.defineProperty(hidden,'transcript',{value:canary});assert.throws(()=>valid([hidden]),/unsupported/);
  const symbol=record();symbol[Symbol('private')]=canary;assert.throws(()=>valid([symbol]),/unsupported/);
  assert.throws(()=>E.validate({schema:E.schema,records:new Array(8001)}));
  assert.throws(()=>valid(new Array(2)));
  const extra=[record()];extra.transcript=canary;assert.throws(()=>valid(extra));
  const indexGetter=[record()];Object.defineProperty(indexGetter,'0',{get(){throw new Error('getter executed');},enumerable:true});assert.throws(()=>valid(indexGetter),/plain entries/);
});
test('every existing feature evaluation has exactly one headline owner',()=>{
  const realm=vm.createContext({window:{}});
  for(const file of ['catalog.js','feature_inventory.js','hardware_inventory.js','okr.js'])vm.runInContext(fs.readFileSync(path.join(__dirname,file),'utf8'),realm);
  const all=realm.window.LampOKR.krs;
  assert.equal(all.length,1748);
  for(const kr of all)assert.ok(E.byId[E.owner(kr)],kr.id);
  assert.equal(new Set(all.map(kr=>E.owner(kr))).size,8);
});
console.log(`${checks} scorecard measurement checks passed.`);
