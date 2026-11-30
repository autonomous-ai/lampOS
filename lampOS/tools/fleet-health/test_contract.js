'use strict';
// Source and synthetic aggregates only; no backend, device or private inputs.
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const E=require('./experience.js');
const {record,diagnostic,envelope,NOW}=require('./fixtures/scorecard.js');
const pinned=JSON.parse(fs.readFileSync(path.join(__dirname,'contract.json'),'utf8'));
const valid=records=>E.validate(envelope(records),['synthetic-lamp']);
let checks=0;
function test(name,run){run();checks++;console.log(`PASS ${name}`);}

test('machine-readable contract equals the vocabulary used by the actual validator',()=>{
  assert.deepEqual(pinned,E.contract);
  assert.equal(pinned.measurementSchema,E.schema);
  assert.equal(pinned.schema,'lamp-scorecard-contract/1');
  assert.equal(pinned.limits.records,8000);
  assert.equal(Object.keys(pinned.methods).length,20);
  assert.deepEqual(Object.keys(pinned.diagnostics),[
    'journal_turn_activity_v1','journal_listening_without_answer_v1','journal_face_sightings_v1']);
  assert.ok(Object.isFrozen(E.contract.methods.journal_turn_activity_v1.fields.required));
  const fields=new Set([...pinned.sharedFields,...Object.values(pinned.metricFields).flatMap(s=>[...s.required,...s.optional]),
    ...Object.values(pinned.methods).filter(s=>s.fields!=='metricFields').flatMap(s=>s.fields.required)]);
  assert.deepEqual([...fields].sort(),Object.keys(pinned.fieldTypes).sort());
});
test('every declared legacy method, metric and source remains importable with the recorded qualification boundary',()=>{
  for(const [method,spec] of Object.entries(pinned.methods)) {
    for(const metric of spec.metrics)for(const kind of spec.sourceKinds) {
      const value=spec.fields==='metricFields'?record(metric,{method}):diagnostic(method);
      value.source={...value.source,kind};
      const data=valid([value]),result=E.evaluate(data,{now:NOW,lampIds:['synthetic-lamp']}).find(r=>r.id===metric);
      const qualifies=spec.qualification?.metric===metric && spec.qualification.sourceKind===kind;
      assert.equal(result.value!==null,qualifies===true,`${method}/${metric}/${kind}`);
    }
  }
});
test('each method enforces exactly its shared and metric-specific required fields',()=>{
  for(const [method,spec] of Object.entries(pinned.methods))for(const metric of spec.metrics) {
    const value=spec.fields==='metricFields'?record(metric,{method}):diagnostic(method);
    const fields=spec.fields==='metricFields'?pinned.metricFields[metric]:spec.fields;
    for(const field of [...pinned.sharedFields,...fields.required]) {
      const missing={...value};delete missing[field];assert.throws(()=>valid([missing]),`${method} requires ${field}`);
    }
    for(const field of ['transcript','name','personId','faceIds','embedding','image','audio','notes','labels']) {
      assert.throws(()=>valid([{...value,[field]:'SYNTHETIC_PRIVACY_CANARY'}]),/unsupported/);
    }
  }
});
test('new diagnostic fields reject bad counts, exposure flags, sources, accessors and inherited values',()=>{
  for(const [method,spec] of Object.entries(pinned.diagnostics)) {
    const value=diagnostic(method);
    for(const field of spec.counts)for(const invalid of [-1,0.5,1000000001,Number.MAX_SAFE_INTEGER,Infinity,NaN,'1',null,{}]) {
      assert.throws(()=>valid([{...value,[field]:invalid}]),`${method}/${field}`);
    }
    for(const patch of [{source:{...value.source,name:'SYNTHETIC_PRIVACY_CANARY'}},
      {source:{...value.source,reference:'https://example.com/private'}},
      {source:{...value.source,sha256:'A'.repeat(64)}},{method:'constructor'}])assert.throws(()=>valid([{...value,...patch}]));
    const getter={...value};let invoked=false;
    Object.defineProperty(getter,spec.counts[0],{get(){invoked=true;return 0;},enumerable:true});
    assert.throws(()=>valid([getter]),/unsupported/);assert.equal(invoked,false);
    const inherited={...value};delete inherited[spec.counts[0]];
    Object.setPrototypeOf(inherited,{[spec.counts[0]]:0});assert.throws(()=>valid([inherited]),/inherited/);
    for(const field of ['passed','events','ageBand','exposureWindows','attemptHashes'])assert.throws(()=>valid([{...value,[field]:0}]));
  }
});
test('actual numeric, timestamp, token and record budgets match the pinned limits',()=>{
  const max=pinned.limits.count;
  valid([diagnostic(undefined,{wakes:max,answeredTurns:max,heldBackTurns:max,unknown:max})]);
  valid([diagnostic('journal_face_sightings_v1',{knownSightings:max,unknownSightings:max})]);
  valid([diagnostic('journal_listening_without_answer_v1',{listeningShown:max,listeningWithoutAnswer:max})]);
  const full={windowStart:new Date(NOW-pinned.limits.durationSeconds*1000).toISOString(),durationSeconds:pinned.limits.durationSeconds};
  valid([diagnostic(undefined,full)]);
  assert.throws(()=>valid([diagnostic(undefined,{...full,durationSeconds:pinned.limits.durationSeconds+1})]));
  valid([record('answers_fast',{medianMs:pinned.limits.medianMs})]);
  assert.throws(()=>valid([record('answers_fast',{medianMs:pinned.limits.medianMs+1})]));
  valid([record('hey_lamp',{id:'a'.repeat(160)})]);
  assert.throws(()=>valid([record('hey_lamp',{id:'a'.repeat(161)})]));
  for(const measuredAt of ['1999-12-31T23:59:59Z','2100-01-01T00:00:00Z','2026-11-29T12:00:00.0001Z']) {
    assert.throws(()=>valid([record('hey_lamp',{measuredAt,windowStart:null,windowEnd:null})]));
  }
  assert.equal(valid(Array.from({length:pinned.limits.records},()=>record())).records.length,1);
  assert.throws(()=>valid(Array.from({length:pinned.limits.records+1},()=>record())),/budget/);
});
test('source and shared enums are closed and every diagnostic stays non-headline',()=>{
  for(const method of Object.keys(pinned.diagnostics)) {
    const value=diagnostic(method),spec=pinned.methods[method];
    assert.equal(spec.qualification,null);assert.deepEqual(spec.sourceKinds,['nightly_export']);
    assert.deepEqual(spec.metrics,[value.metric]);
    for(const metric of Object.keys(pinned.metricFields).filter(m=>m!==value.metric))assert.throws(()=>valid([{...value,metric}]));
    for(const kind of pinned.source.kinds.filter(k=>k!=='nightly_export'))assert.throws(()=>valid([{...value,source:{...value.source,kind}}]));
    for(const patch of [{channel:'unknown'},{sample:0},{complete:'true'},{clockTrusted:1},{method:'journal_turn_activity_v2'}])assert.throws(()=>valid([{...value,...patch}]));
  }
  assert.throws(()=>valid([record('knows_you',{ageBand:'day2'})]));
});
console.log(`${checks} machine-readable contract checks passed.`);
