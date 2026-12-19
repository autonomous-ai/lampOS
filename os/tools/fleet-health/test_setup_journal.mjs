import assert from 'node:assert/strict';
import test from 'node:test';
import E from './experience.js';
import {createSetupReducer} from './setup_journal.mjs';

// Synthetic messages only, constructed from source at
// 0bc0d7355a9f9e8d8b8a8ba457119c9d81c2430d. No lamp journals or private files.
const CANARY='PRIVATE_SETUP_CANARY_DO_NOT_COPY';
const expectedFields={method:'journal_setup_diagnostics_v1',passed:0,opportunities:0,unknown:0,complete:false};
const line=(reducer,unit,message)=>reducer.entry({atUs:1893456000000000,unit,message,pid:'987654321012345'});
const countEntries=diagnostics=>Object.entries(diagnostics).filter(([,value])=>typeof value==='number');

test('actual Voice tool, pause and coached reask grammars count only diagnostic lines',()=>{
  const r=createSetupReducer();
  for(const message of [
    'lamp-voice: onboarding: setup_step step touch outcome done: noted',
    'lamp-voice: onboarding: setup_step step none outcome failed: noted',
    'lamp-voice: onboarding: setup_step step  outcome done: noted',
    `lamp-voice: onboarding: setup_step step touch outcome skipped: refused (${CANARY})`,
    'lamp-voice: onboarding: redo_setup step all outcome none: noted',
    `lamp-voice: onboarding: redo_setup step touch outcome none: refused (${CANARY})`,
    'lamp-voice: onboarding: paused by voice: nothing asked until they carry on',
    'lamp-voice: onboarding: carried on by voice',
    'lamp-voice: onboarding: touch not done (failed): asked again, coached, time 1: every walk step is needed',
    'lamp-voice: onboarding: how_you_sound: nothing said in 10 s: asked again, coached, time 2'
  ])line(r,'lamp-voice',message);
  const {diagnostics:d,fields}=r.finish();
  assert.deepEqual([d.toolNoted,d.toolRefused,d.redoToolNoted,d.redoToolRefused,d.paused,d.resumed,d.reasked],[3,1,1,1,1,1,2]);
  assert.deepEqual(fields,expectedFields);
  assert.ok(!JSON.stringify(r.finish()).includes(CANARY));
});

test('a moved lamp logs as pai-voice, pai-eyes and pai-cloud, and its lines count the same',()=>{
  const old=[
    ['lamp-voice','lamp-voice: onboarding: setup_step step touch outcome done: noted'],
    ['lamp-voice','lamp-voice: onboarding: paused by voice: nothing asked until they carry on'],
    ['lamp-voice','lamp-voice: onboarding: carried on by voice'],
    ['lamp-voice','lamp-voice: onboarding: touch not done (failed): asked again, coached, time 1: every walk step is needed'],
    ['lamp-eyes','lamp-eyes: required-face Admitted { at_us: 765432109876543 }'],
    ['lamp-eyes','lamp-eyes: required-face Stalled { reason: Camera }'],
    ['lamp-cloud','lamp-cloud: onboarding.step: where_you_sit handed to the client, walk 1893456000000'],
    ['lamp-cloud','lamp-cloud: onboarding.done: acked by the broker, at 1893456001000 kept']
  ];
  const count=rows=>{const r=createSetupReducer();for(const [unit,message] of rows)line(r,unit,message);return r.finish();};
  const moved=count(old.map(([unit,message])=>[unit.replace('lamp-','pai-'),message.replace('lamp-','pai-')]));
  assert.deepEqual(moved,count(old));
  const d=moved.diagnostics;
  assert.deepEqual([d.toolNoted,d.paused,d.resumed,d.reasked,d.faceAdmitted,d.faceStalled,d.cloudStepHanded,d.cloudDoneAcked],
    [1,1,1,1,1,1,1,1]);
  assert.equal(countEntries(count([['pai-skills','pai-voice: onboarding: carried on by voice']]).diagnostics)
    .reduce((sum,[,value])=>sum+value,0),0);
});

test('Eyes uses closed stall and geometry enums, without retaining face times',()=>{
  const r=createSetupReducer();
  line(r,'lamp-eyes','lamp-eyes: required-face Admitted { at_us: 765432109876543 }');
  for(const reason of ['Notice','CuePlayback','Camera','Pose','Distance','Print','Gallery','Capture','Storage',
    ...['NoFace','MultipleFaces','Invalid','NativeUnavailable','LowScore','Small','Clipped','Turned'].map(value=>`Geometry(${value})`)]) {
    line(r,'lamp-eyes',`lamp-eyes: required-face Stalled { reason: ${reason} }`);
    line(r,'lamp-eyes',`lamp-eyes: required-face Failed { reason: ${reason} }`);
  }
  const result=r.finish();
  assert.equal(result.diagnostics.faceAdmitted,1);
  assert.equal(result.diagnostics.faceStalled,17);
  assert.equal(result.diagnostics.faceFailed,17);
  assert.ok(!JSON.stringify(result).includes('765432109876543'));
  assert.deepEqual(result.fields,expectedFields);
});

test('Cloud handoff and broker ack are delivery counts, including failed persistence',()=>{
  const r=createSetupReducer();
  for(const message of [
    'lamp-cloud: onboarding.step: where_you_sit handed to the client, walk 1893456000000',
    `lamp-cloud: onboarding.step: make_skill handed to the client, walk 1893456000000, not kept (${CANARY}): tried again after a restart`,
    'lamp-cloud: onboarding.step: touch not handed to the client, not tried again, walk 1893456000000',
    `lamp-cloud: onboarding.step: try_skill not handed to the client, not tried again, walk 1893456000000, not kept (${CANARY}): tried again after a restart`,
    'lamp-cloud: onboarding.done: handed to the client, at 1893456001000',
    'lamp-cloud: onboarding.done: acked by the broker, at 1893456001000 kept',
    `lamp-cloud: onboarding.done: acked by the broker, at 1893456001000 not kept (${CANARY}): said again after a restart`
  ])line(r,'lamp-cloud',message);
  const result=r.finish(),d=result.diagnostics;
  assert.deepEqual([d.cloudStepHanded,d.cloudStepNotHanded,d.cloudDoneHanded,d.cloudDoneAcked],[2,2,1,2]);
  assert.deepEqual(result.fields,expectedFields);
  for(const privateValue of [CANARY,'1893456000000','1893456001000','987654321012345'])assert.ok(!JSON.stringify(result).includes(privateValue));
});

test('replayed receipts and redo calls never fabricate unique attempts or successes',()=>{
  const r=createSetupReducer();
  const ack='lamp-cloud: onboarding.done: acked by the broker, at 1893456001000 kept';
  line(r,'lamp-cloud',ack);
  line(r,'lamp-voice','lamp-voice: onboarding: redo_setup step all outcome none: noted');
  line(r,'lamp-cloud',ack);
  const {diagnostics,fields}=r.finish();
  assert.equal(diagnostics.cloudDoneAcked,2);
  assert.equal(diagnostics.counting,'matching_journal_lines');
  assert.equal(diagnostics.attemptBoundary,'unavailable');
  assert.equal(diagnostics.replayOrRedo,'not_distinguishable');
  assert.deepEqual(fields,expectedFields);
  const measuredAt='2030-01-01T00:00:02.000Z';
  const record={id:'synthetic-setup',metric:'setup',lampId:'synthetic-lamp',sample:true,channel:'current',
    measuredAt,windowStart:'2030-01-01T00:00:00.000Z',windowEnd:measuredAt,clockTrusted:true,
    build:'synthetic-build',cohort:'synthetic-journal-v1',source:{kind:'setup_export',sha256:'a'.repeat(64),reference:null},...fields};
  const row=E.evaluate({records:[record]},{now:Date.parse(measuredAt),lampIds:['synthetic-lamp'],includeSamples:true}).find(value=>value.id==='setup');
  assert.equal(row.status,'no_data');
  assert.equal(row.value,null);
});

test('unknown tokens, wrong units, session JSON and injected lines are ignored without leakage',()=>{
  const r=createSetupReducer();
  for(const [unit,message] of [
    ['lamp-cloud','lamp-voice: onboarding: setup_step step touch outcome done: noted'],
    [CANARY,'lamp-cloud: onboarding.done: acked by the broker, at 1 kept'],
    ['lamp-voice',`lamp-voice: onboarding: setup_step step ${CANARY} outcome done: noted`],
    ['lamp-voice',`lamp-voice: onboarding: setup_step step touch outcome ${CANARY}: noted`],
    ['lamp-voice',`lamp-voice: onboarding: ${CANARY} not done (failed): asked again, coached, time 1: every walk step is needed`],
    ['lamp-eyes',`lamp-eyes: required-face Stalled { reason: ${CANARY} }`],
    ['lamp-eyes',`lamp-eyes: required-face Failed { reason: Geometry(${CANARY}) }`],
    ['lamp-eyes',`lamp-eyes: required-face Admitted { at_us: ${CANARY} }`],
    ['lamp-cloud',`lamp-cloud: onboarding.step: ${CANARY} handed to the client, walk 1`],
    ['lamp-cloud',`lamp-cloud: onboarding.done: acked by the broker, at ${CANARY} kept`],
    ['lamp-cloud','lamp-cloud: onboardingXstep: touch handed to the client, walk 1'],
    ['lamp-cloud','lamp-cloud: onboardingXdone: acked by the broker, at 1 kept'],
    ['lamp-voice',`{"kind":"onboarding_finished","at_us":1,"person":"${CANARY}"}`],
    ['lamp-voice','{"kind":"onboarding_step","step":"touch","outcome":"done","at_us":1}'],
    ['lamp-voice',`${CANARY} lamp-voice: onboarding: setup_step step touch outcome done: noted`],
    ['lamp-voice',`lamp-voice: onboarding: setup_step step touch outcome done: noted\n${CANARY}`],
    ['lamp-cloud',`lamp-cloud: onboarding.done: acked by the broker, at 1 not kept (${CANARY}\u0000): said again after a restart`],
    ['lamp-cloud',`lamp-cloud: onboarding.done: acked by the broker, at 1 not kept (${'x'.repeat(5000)}): said again after a restart`]
  ])line(r,unit,message);
  for(const input of [null,undefined,{},false,{unit:'lamp-voice',message:{person:CANARY}}])r.entry(input);
  assert.ok(countEntries(r.finish().diagnostics).every(([,value])=>value===0));
  assert.ok(!JSON.stringify(r.finish()).includes(CANARY));
  assert.deepEqual(r.finish().fields,expectedFields);
});

test('finish returns independent closed snapshots and zero lines stay unqualified',()=>{
  const r=createSetupReducer(),before=r.finish();
  assert.deepEqual(before.fields,expectedFields);
  assert.ok(countEntries(before.diagnostics).every(([,value])=>value===0));
  before.diagnostics.toolNoted=99;
  before.fields.complete=true;
  line(r,'lamp-voice','lamp-voice: onboarding: setup_step step touch outcome done: noted');
  const after=r.finish();
  assert.equal(after.diagnostics.toolNoted,1);
  assert.deepEqual(after.fields,expectedFields);
  assert.deepEqual(Object.keys(after).sort(),['diagnostics','fields']);
  assert.ok(Object.values(after.diagnostics).every(value=>Number.isSafeInteger(value) ||
    ['matching_journal_lines','unavailable','not_distinguishable','not_reached','reached'].includes(value)));
});
