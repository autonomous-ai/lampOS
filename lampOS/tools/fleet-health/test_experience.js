'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const E=require('./experience.js');
const {record,diagnostic,envelope,NOW}=require('./fixtures/scorecard.js');
const DAY=86400000;
const iso=at=>new Date(at).toISOString();
const valid=records=>E.validate(envelope(records),['synthetic-lamp','synthetic-other']);
const evaluate=(records,options={})=>E.evaluate(valid(records),{now:NOW,lampIds:['synthetic-lamp'],...options});
const row=(records,id='hey_lamp',options)=>evaluate(records,options).find(item=>item.id===id);
const usageMetrics=['cut_ins','stops','repeats','pull_aways','false_starts','engagement'];
const usageRows=(records,options={})=>E.evaluateDiagnostics(valid(records),{lampIds:['synthetic-lamp'],...options});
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
test('latest qualified evidence survives incomplete runs; candidates cannot replace current',()=>{
  const prior=record('hey_lamp',{id:'prior',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  const result=row([prior,record('hey_lamp',{complete:false})]);
  assert.equal(result.value,100);assert.equal(result.measuredAt,prior.measuredAt);
  assert.equal(result.diagnostics[0].records[0].complete,false);
  const candidate=record('hey_lamp',{channel:'candidate',passed:300});
  assert.equal(row([record('hey_lamp',{id:'installed',passed:200}),candidate]).value,200/3);
  assert.equal(row([candidate]).value,null);
  assert.equal(row([candidate]).history.length,1);
  assert.equal(row([record(),record('hey_lamp',{id:'also-latest',passed:203})]).reason,'ambiguous');
});
test('synthetic lamp-dbda replay stays 67.7 percent beside a newer journal diagnostic',()=>{
  const replay=record('hey_lamp',{id:'synthetic-dbda-replay',lampId:'lamp-dbda',sample:true,passed:203,
    method:'offline_replay_10w_bar0.9_v1',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  const journal=record('hey_lamp',{id:'synthetic-dbda-diagnostic',lampId:'lamp-dbda',sample:true,method:'offline_detector',
    source:{kind:'nightly_export',sha256:'b'.repeat(64),reference:null},passed:0,opportunities:0,complete:false});
  const result=E.evaluate(E.validate(envelope([replay,journal]),['lamp-dbda']),{lampIds:['lamp-dbda'],now:NOW,includeSamples:true})[0];
  assert.equal(result.value.toFixed(1),'67.7');assert.equal(result.replay,true);
  assert.equal(result.measuredAt,replay.measuredAt);assert.equal(result.status,'below_target');
  assert.equal(result.diagnostics[0].records[0].id,journal.id);
});
test('incomplete, undated, untrusted, future and wrong-boundary evidence never refresh a headline',()=>{
  const old=record('hey_lamp',{id:'qualified',measuredAt:iso(NOW-8*DAY),windowStart:iso(NOW-9*DAY),windowEnd:iso(NOW-8*DAY)});
  for(const patch of [{complete:false},{passed:299,unknown:1},{measuredAt:null,clockTrusted:false},
    {clockTrusted:false},{measuredAt:iso(NOW+DAY)},{method:'offline_detector'}]) {
    const result=row([old,record('hey_lamp',patch)]);
    assert.equal(result.value,100);assert.equal(result.measuredAt,old.measuredAt);
    assert.equal(result.status,'stale');assert.equal(result.diagnostics.length,1);
    assert.equal(result.previous.length,0);
  }
  const diagnosticOnly=row([record('hey_lamp',{complete:false})]);
  assert.equal(diagnosticOnly.value,null);assert.equal(diagnosticOnly.measuredAt,null);
  assert.equal(diagnosticOnly.reportingLamps,0);assert.equal(diagnosticOnly.reason,'incomplete');
});
test('qualified means eligible, so a new zero replaces a passing headline and trends down',()=>{
  const old=record('hey_lamp',{id:'passing',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  const result=row([old,record('hey_lamp',{passed:0})]);
  assert.equal(result.value,0);assert.equal(result.status,'below_target');assert.equal(result.delta,-100);
  assert.equal(result.measuredAt,iso(NOW));assert.equal(result.diagnostics.length,0);
});
test('qualified ties remain ambiguous and diagnostic ties never choose a winner',()=>{
  const old=record('hey_lamp',{id:'older',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  assert.equal(row([old,record(),record('hey_lamp',{id:'conflict',passed:0})]).reason,'ambiguous');
  const diagnostic=record('hey_lamp',{id:'diagnostic-a',complete:false});
  const result=row([record(),diagnostic,{...diagnostic,id:'diagnostic-b',passed:0}]);
  assert.equal(result.value,100);assert.equal(result.diagnostics[0].ambiguous,true);
  assert.equal(result.diagnostics[0].records.length,2);
  assert.equal(row([record(),diagnostic,{...diagnostic,id:'duplicate'}]).diagnostics[0].records.length,1);
  assert.equal(row([diagnostic,{...diagnostic,id:'conflict',passed:0}]).reason,'ambiguous');
});
test('diagnostics preserve comparable trends, qualified fleet coverage and sample/candidate exclusions',()=>{
  const scope={lampIds:['synthetic-lamp','synthetic-other']};
  const old=record('hey_lamp',{id:'prior',passed:270,measuredAt:iso(NOW-2*DAY),windowStart:iso(NOW-3*DAY),windowEnd:iso(NOW-2*DAY)});
  const current=record('hey_lamp',{id:'qualified',passed:285,measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY)});
  const diagnostic=record('hey_lamp',{id:'diagnostic',complete:false});
  const other={...current,lampId:'synthetic-other'};
  const result=row([old,current,diagnostic,{...old,lampId:'synthetic-other'},other,{...diagnostic,lampId:'synthetic-other'}],'hey_lamp',scope);
  assert.equal(result.value,95);assert.equal(result.delta,5);assert.equal(result.reportingLamps,2);
  assert.equal(result.diagnostics.length,2);
  const partial=row([current,{...diagnostic,lampId:'synthetic-other'}],'hey_lamp',scope);
  assert.equal(partial.value,95);assert.equal(partial.reportingLamps,1);assert.equal(partial.status,'partial');
  assert.equal(row([current,{...diagnostic,channel:'candidate'}]).diagnostics.length,0);
  assert.equal(row([current,{...diagnostic,sample:true}]).diagnostics.length,0);
  const middle={...diagnostic,measuredAt:iso(NOW-DAY/2),windowStart:null,windowEnd:null};
  assert.equal(row([old,current,middle]).delta,5);
});
test('three journal methods retain bounded counts but can never qualify any headline',()=>{
  for(const method of ['journal_turn_activity_v1','journal_listening_without_answer_v1','journal_face_sightings_v1']) {
    const value=diagnostic(method),result=row([value],value.metric);
    assert.equal(result.value,null);assert.equal(result.reason,'method');assert.equal(result.reportingLamps,0);
    assert.equal(result.diagnostics.length,1);
    assert.throws(()=>valid([{...value,source:{...value.source,kind:'wake_test'}}]),/source kind/);
    assert.throws(()=>valid([{...value,metric:'hey_lamp'}]));
    assert.throws(()=>valid([{...value,passed:1}]),/not applicable/);
  }
  const activity=E.diagnosticInfo(valid([diagnostic()]).records[0],NOW);
  assert.deepEqual(activity.rates,{wakes:6,answeredTurns:4,heldBackTurns:2});
  const listening=E.diagnosticInfo(valid([diagnostic('journal_listening_without_answer_v1')]).records[0],NOW);
  assert.deepEqual(listening.rates,{listeningWithoutAnswer:2});
  assert.equal(E.diagnosticInfo(valid([diagnostic('journal_face_sightings_v1')]).records[0],NOW).rates,null);
});
test('null or unverified exposure and incomplete or untrusted records cannot create diagnostic rates',()=>{
  for(const method of ['journal_turn_activity_v1','journal_listening_without_answer_v1'])for(const patch of [
    {durationSeconds:null,exposureVerified:false},{exposureVerified:false},{durationSeconds:0},
    {clockTrusted:false},{measuredAt:null,clockTrusted:false},{measuredAt:iso(NOW+1)},
    {complete:false},{unknown:1},{windowStart:null,windowEnd:null,exposureVerified:false}
  ])assert.equal(E.diagnosticInfo(valid([diagnostic(method,patch)]).records[0],NOW).rates,null);
  for(const patch of [{durationSeconds:null},{windowStart:null,windowEnd:null},{exposureVerified:'yes'},
    {durationSeconds:-1},{durationSeconds:Infinity},{durationSeconds:43201}])assert.throws(()=>valid([diagnostic(undefined,patch)]));
  assert.throws(()=>valid([diagnostic('journal_listening_without_answer_v1',{listeningWithoutAnswer:7})]),/conserve/);
  assert.throws(()=>valid([diagnostic('journal_listening_without_answer_v1',{listeningWithoutAnswer:6,unknown:1})]),/conserve/);
  const tiny=E.diagnosticInfo(valid([diagnostic(undefined,{durationSeconds:Number.MIN_VALUE})]).records[0],NOW);
  assert.equal(tiny.rates,null);assert.equal(tiny.rateReason,'rate');
});
test('six separate usage rows have no targets or grades and leave all eight qualified headlines unchanged',()=>{
  assert.deepEqual(E.diagnosticDefinitions.map(row=>row.id),usageMetrics);
  const current=E.definitions.map(def=>record(def.id));
  const previous=current.map(value=>({...value,id:'previous',measuredAt:iso(NOW-DAY),windowStart:iso(NOW-2*DAY),windowEnd:iso(NOW-DAY),
    source:{...value.source,sha256:'b'.repeat(64)},...(value.metric==='ships'?{day:E.calendarDay(NOW-DAY,value.timezone)}:{})}));
  const baseline=evaluate([...previous,...current]);
  assert.ok(baseline.every(row=>row.value!==null && row.latest.length===1));
  const diagnostics=usageMetrics.map(metric=>diagnostic(`journal_${metric}_v1`,{durationSeconds:3600}));
  assert.deepEqual(evaluate([...previous,...current,...diagnostics]),baseline);
  assert.deepEqual(evaluate(diagnostics),evaluate([]),'diagnostics cannot add headline coverage, history, values or trends');
  const rows=usageRows(diagnostics);
  for(const row of rows) {
    for(const field of ['value','target','direction','status','score','trend','reportingLamps'])assert.ok(!Object.hasOwn(row,field),`${row.id}/${field}`);
    assert.equal(row.diagnostics.length,1);assert.equal(row.diagnostics[0].records[0].metric,row.id);
    assert.equal(E.diagnosticInfo(row.history[0],NOW).reason,'method');
  }
});
test('usage totals never infer exposure from a wall day or journal span, including zero events',()=>{
  for(const metric of usageMetrics)for(const events of [0,6])for(const window of [
    {windowStart:iso(NOW-DAY),windowEnd:iso(NOW)},
    {windowStart:iso(NOW-31*DAY),windowEnd:iso(NOW)},
    {windowStart:null,windowEnd:null}
  ])for(const durationSeconds of [null,0]) {
    const value=valid([diagnostic(`journal_${metric}_v1`,{events,durationSeconds,...window})]).records[0];
    const info=E.diagnosticInfo(value,NOW);
    assert.equal(value.events,events);assert.equal(value.durationSeconds,durationSeconds);
    assert.equal(info.rates,null);assert.equal(info.rateReason,'usage');
  }
});
test('diagnostic per-hour rates use measured hours of use and retain zero, partial and unsafe-rate boundaries',()=>{
  for(const metric of usageMetrics) {
    const method=`journal_${metric}_v1`;
    for(const window of [{},{windowStart:null,windowEnd:null}]) {
      const info=E.diagnosticInfo(valid([diagnostic(method,{events:9,durationSeconds:1800,...window})]).records[0],NOW);
      assert.deepEqual(info.rates,{events:18});assert.equal(info.reason,'method');
    }
    assert.deepEqual(E.diagnosticInfo(valid([diagnostic(method,{events:0,durationSeconds:3600})]).records[0],NOW).rates,{events:0});
    for(const [patch,reason] of [
      [{unknown:1},'incomplete'],[{complete:false},'incomplete'],[{clockTrusted:false},'clock'],
      [{measuredAt:null,clockTrusted:false},'clock'],[{measuredAt:iso(NOW+1)},'future'],
      [{durationSeconds:Number.MIN_VALUE},'rate'],[{durationSeconds:1e-12},'rate']
    ]) {
      const value=valid([diagnostic(method,{durationSeconds:3600,...patch})]).records[0],info=E.diagnosticInfo(value,NOW);
      assert.equal(value.events,6);assert.equal(value.unknown,patch.unknown||0);
      assert.equal(info.rates,null);assert.equal(info.rateReason,reason);
    }
  }
});
test('usage rows keep newest current totals per lamp without pooling, candidate replacement or undated refresh',()=>{
  for(const metric of usageMetrics) {
    const method=`journal_${metric}_v1`,current=diagnostic(method);
    const older={...current,id:'older',events:3,measuredAt:iso(NOW-DAY),windowStart:null,windowEnd:null};
    const records=[older,current,{...current,id:'candidate',events:999,channel:'candidate',measuredAt:iso(NOW+DAY)},
      {...current,id:'sample',sample:true,events:777,measuredAt:iso(NOW+DAY)},
      {...current,id:'undated',events:888,measuredAt:null,clockTrusted:false},
      {...current,lampId:'synthetic-other',events:5,durationSeconds:1800}];
    const row=usageRows(records).find(row=>row.id===metric);
    assert.equal(row.history.length,4);assert.equal(row.diagnostics.length,1);
    assert.deepEqual(row.diagnostics[0].records,[current]);
    const fleet=usageRows(records,{lampIds:['synthetic-lamp','synthetic-other']}).find(row=>row.id===metric);
    assert.equal(fleet.diagnostics.length,2);assert.deepEqual(fleet.diagnostics.map(group=>group.records[0].events).sort(),[5,6]);
    assert.equal(usageRows(records,{includeSamples:true}).find(row=>row.id===metric).diagnostics[0].records[0].events,777);
    assert.equal(usageRows(records,{lampIds:[]}).find(row=>row.id===metric).history.length,0);
  }
});
test('usage diagnostic ties block a chosen value and deduplicate identical facts without hiding history',()=>{
  for(const metric of usageMetrics) {
    const current=diagnostic(`journal_${metric}_v1`),duplicate={...current,id:'duplicate'};
    const identical=usageRows([current,duplicate]).find(row=>row.id===metric);
    assert.equal(identical.history.length,2);assert.equal(identical.diagnostics[0].records.length,1);
    assert.equal(identical.diagnostics[0].ambiguous,false);
    for(const records of [[current,{...duplicate,events:0}],[{...duplicate,events:0},current]]) {
      const result=usageRows(records).find(row=>row.id===metric);
      assert.equal(result.diagnostics[0].ambiguous,true);assert.equal(result.diagnostics[0].records.length,2);
    }
    assert.throws(()=>valid([current,{...current,events:0}]),/conflicting/);
  }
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
  const other=record('setup',{lampId:'synthetic-other',passed:8,opportunities:9,source:{kind:'setup_export',sha256:'b'.repeat(64),reference:null}});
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
test('separate covered windows can add up to nine hours without filling the gaps',()=>{
  const windows=[{start:iso(NOW-12*3600000),end:iso(NOW-8*3600000)},
    {start:iso(NOW-5*3600000),end:iso(NOW)}];
  const observed=record('ghosts',{windowStart:windows[0].start,exposureWindows:windows,durationSeconds:9*3600,events:3});
  assert.equal(row([observed],'ghosts').value,4);
  assert.equal(row([{...observed,events:0}],'ghosts').status,'met');
  for(const exposureWindows of [windows.slice(1),[windows[1],windows[0]],
    [windows[0],{start:iso(NOW-9*3600000),end:iso(NOW-4*3600000)}],
    [{start:iso(NOW-13*3600000),end:iso(NOW-4*3600000)}]]) {
    assert.throws(()=>valid([{...observed,exposureWindows}]));
  }
  assert.throws(()=>valid([record('quiet',{exposureWindows:windows})]),/not applicable/);
  const sparse=new Array(1);assert.throws(()=>valid([{...observed,exposureWindows:sparse}]));
  const getter=[windows[0]];let called=false;
  Object.defineProperty(getter,'0',{enumerable:true,get(){called=true;throw new Error('unsafe');}});
  assert.throws(()=>valid([{...observed,exposureWindows:getter}]),/exposure/);assert.equal(called,false);
  assert.throws(()=>valid([{...observed,exposureWindows:[{...windows[0],private:'canary'}]}]));
});
test('fleet ghost comparisons require the same covered instants, not only outer bounds',()=>{
  const scope={lampIds:['synthetic-lamp','synthetic-other']};
  const first=record('ghosts',{windowStart:iso(NOW-12*3600000),durationSeconds:9*3600,
    exposureWindows:[{start:iso(NOW-12*3600000),end:iso(NOW-8*3600000)},{start:iso(NOW-5*3600000),end:iso(NOW)}]});
  const other={...first,lampId:'synthetic-other'};
  assert.equal(row([first,other],'ghosts',scope).status,'met');
  const different={...other,exposureWindows:[{start:iso(NOW-12*3600000),end:iso(NOW-7*3600000)},
    {start:iso(NOW-4*3600000),end:iso(NOW)}]};
  assert.equal(row([first,different],'ghosts',scope).reason,'incomparable');
  const continuous=record('ghosts',{windowStart:iso(NOW-9*3600000),durationSeconds:9*3600});
  const explicit={...continuous,lampId:'synthetic-other',exposureWindows:[
    {start:iso(NOW-9*3600000),end:iso(NOW-4*3600000)},
    {start:iso(NOW-4*3600000),end:iso(NOW)}]};
  assert.equal(row([continuous,explicit],'ghosts',scope).status,'met');
  assert.equal(valid([explicit]).records[0].exposureWindows.length,1);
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
