import assert from 'node:assert/strict';
import test from 'node:test';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {reduceSetupReceipt} from './setup_evidence.mjs';
import {collectJournal,readContext,sha} from './journal_source.mjs';
import {createSetupReducer} from './setup_journal.mjs';
import Experience from './experience.js';

const startUs=Date.parse('2026-11-29T00:00:00Z')*1000,endUs=startUs+600_000_000;
const window={startUs,endUs},H='a'.repeat(64),CANARY='PRIVATE_SETUP_CANARY';
const clone=value=>structuredClone(value);
function attempt(index=1,patch={}) {
  return {attempt_id:index.toString(16).padStart(32,'0'),start_us:startUs,end_us:startUs+299_000_000,
    elapsed_us:300_000_000,completion:'verified',silent_failure_check:'pass',result:'pass',
    reason:'verified_within_five_minutes',evidence_sha256:[H],...patch};
}
function receipt(attempts=[attempt()]) {
  return {schema:'lamp-setup-run-records/1',source_head:'0bc0d7355a9f9e8d8b8a8ba457119c9d81c2430d',
    method:'verified_setup_5m',window_start_us:startUs,window_end_us:endUs,clock_trusted:true,
    census:{status:'complete',complete:true,gaps:[],unaccounted_cases:0,
      missing_start_times:attempts.filter(x=>x.start_us===null).length,not_started_cases:0,evidence_sha256:[H]},
    attempts,counts:{opportunities:attempts.length,passed:attempts.filter(x=>x.result==='pass').length,
      failed:attempts.filter(x=>x.result==='fail').length,unknown:attempts.filter(x=>x.result==='unknown').length},
    evaluation_sha256:H,manifest_sha256:H,ledger_sha256:H,producer_sha256:H,
    qualification:'attended_attempt_evidence_not_fleet_qualification'};
}
function fixture(t,raw=receipt(),journal='') {
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'setup-evidence-test-'));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  const journalFile=path.join(root,'journal'),receiptFile=path.join(root,'receipt.json'),contextFile=path.join(root,'context.json');
  const bytes=JSON.stringify(raw)+'\n';fs.writeFileSync(journalFile,journal);fs.writeFileSync(receiptFile,bytes);
  const context={schema:'lamp-scorecard-journal-context/1',metric:'setup',id:'synthetic-setup',
    lampId:'synthetic-lamp',build:'synthetic-build',cohort:'synthetic-setup-v1',sample:true,channel:'current',
    windowStart:new Date(startUs/1000).toISOString(),windowEnd:new Date(endUs/1000).toISOString(),
    clockTrusted:true,sourceReference:null,journalSha256:sha(journal),setupReceiptSha256:sha(bytes)};
  fs.writeFileSync(contextFile,JSON.stringify(context));
  return {root,journalFile,receiptFile,contextFile,context:readContext(contextFile,'setup')};
}
function collect(f) {return collectJournal(f.journalFile,f.context,createSetupReducer,f.receiptFile);}
function headline(result) {
  return Experience.evaluate(result.measurements,{now:endUs/1000,includeSamples:true,lampIds:['synthetic-lamp']}).find(x=>x.id==='setup');
}

test('exactly five minutes passes using evaluator elapsed time, not wall-clock subtraction',()=>{
  const result=reduceSetupReceipt(receipt(),window);
  assert.equal(result.fields.passed,1);assert.equal(result.fields.complete,true);
  const late=attempt(1,{elapsed_us:300_000_001,result:'fail',reason:'over_five_minutes'});
  const failure=reduceSetupReceipt(receipt([late]),window);
  assert.equal(failure.fields.passed,0);assert.equal(failure.diagnostics.overFiveMinutes,1);
});
test('known failures and unknown attempts stay in the denominator',()=>{
  const attempts=[attempt(),attempt(2,{completion:'failed',result:'fail',reason:'setup_verification_failed'}),
    attempt(3,{silent_failure_check:'fail',result:'fail',reason:'silent_failure_observed'}),
    attempt(4,{completion:'unknown',end_us:null,elapsed_us:null,result:'unknown',reason:'incomplete_verification'})];
  const result=reduceSetupReceipt(receipt(attempts),window);
  assert.deepEqual({...result.fields,attemptHashes:undefined},{method:'verified_setup_5m',passed:1,opportunities:4,unknown:1,complete:true,attemptHashes:undefined});
  assert.equal(result.fields.attemptHashes.length,4);
  assert.deepEqual(result.diagnostics.counts,{opportunities:4,passed:1,failed:2,unknown:1});
});
test('census gaps, missing starts and unaccounted cases cannot claim completeness',()=>{
  for(const mutate of [r=>{r.census.status='unknown';},r=>{r.census.unaccounted_cases=1;},
    r=>{r.census.evidence_sha256=[];},r=>{r.census.gaps=[{start_us:startUs,end_us:startUs+1}];}]) {
    const r=receipt();mutate(r);assert.throws(()=>reduceSetupReceipt(r,window));
    r.census.complete=false;assert.equal(reduceSetupReceipt(r,window).fields.complete,false);
  }
  const r=receipt([attempt(1,{start_us:null,end_us:null,elapsed_us:null,completion:'unknown',
    result:'unknown',reason:'incomplete_verification'})]);
  r.census.complete=false;assert.equal(reduceSetupReceipt(r,window).fields.unknown,1);
  r.census.missing_start_times=0;assert.throws(()=>reduceSetupReceipt(r,window));
});
test('duplicate IDs, forged totals, stale windows, outcome contradictions and missing proof are refused',()=>{
  const changes=[r=>r.attempts.push(clone(r.attempts[0])),r=>r.counts.passed=0,
    r=>r.window_start_us++,r=>r.source_head='f'.repeat(40),r=>r.attempts[0].elapsed_us=300_000_001,
    r=>r.attempts[0].silent_failure_check='unknown',r=>r.attempts[0].evidence_sha256=[],
    r=>r.attempts[0].start_us=endUs,r=>r.attempts[0].end_us=startUs-1,
    r=>r.attempts[0].elapsed_us=-1,r=>r.attempts[0].reason=CANARY,
    r=>delete r.producer_sha256,r=>r.qualification='qualified'];
  for(const change of changes){const r=receipt();change(r);assert.throws(()=>reduceSetupReceipt(r,window));}
});
test('closed nested contracts reject private text and accessors without invoking them',()=>{
  for(const object of ['root','census','attempt','counts','gap']) {
    const r=receipt();
    const target=object==='root'?r:object==='attempt'?r.attempts[0]:object==='gap'?(r.census.gaps=[{start_us:startUs,end_us:startUs+1}])[0]:r[object];
    target.private=CANARY;assert.throws(()=>reduceSetupReceipt(r,window));
  }
  const r=receipt();let called=false;
  Object.defineProperty(r.attempts[0],'completion',{enumerable:true,get(){called=true;throw new Error(CANARY);}});
  assert.throws(()=>reduceSetupReceipt(r,window));assert.equal(called,false);
  const sparse=receipt();sparse.attempts=new Array(1);assert.throws(()=>reduceSetupReceipt(sparse,window));
});
test('a selected receipt yields a score, while clock distrust or an unknown attempt withholds it',t=>{
  const f=fixture(t),result=collect(f);
  assert.equal(headline(result).status,'met');assert.equal(headline(result).value,100);
  assert.equal(result.source.context.setupReceiptSha256,sha(fs.readFileSync(f.receiptFile)));
  assert.equal(result.measurements.records[0].source.sha256,sha(fs.readFileSync(f.receiptFile)));
  const text=JSON.stringify(result);assert.ok(!text.includes(f.root));assert.ok(!text.includes(receipt().attempts[0].attempt_id));
  assert.equal(result.source.diagnostics.evidence.counts.opportunities,1);
  const clock=receipt();clock.clock_trusted=false;
  assert.equal(headline(collect(fixture(t,clock))).reason,'clock');
  const unknown=receipt([attempt(1,{completion:'unknown',result:'unknown',reason:'incomplete_verification'})]);
  assert.equal(headline(collect(fixture(t,unknown))).reason,'incomplete');
  assert.equal(headline(collect(fixture(t,receipt([])))).reason,'empty');
});
test('receipt hash, selected path, size and selected journal integrity fail closed',t=>{
  const f=fixture(t);
  assert.throws(()=>collectJournal(f.journalFile,f.context,createSetupReducer),/setup_receipt_required/);
  fs.appendFileSync(f.receiptFile,' ');assert.throws(()=>collect(f),/source_mismatch/);
  const bad=fixture(t,receipt(),CANARY+'\n');assert.equal(headline(collect(bad)).reason,'incomplete');
  const large=fixture(t),fd=fs.openSync(large.receiptFile,'r+');
  try {fs.ftruncateSync(fd,4*1024*1024+1);}finally{fs.closeSync(fd);}
  assert.throws(()=>collect(large),/limit/);
  const link=fixture(t);fs.renameSync(link.receiptFile,path.join(link.root,'actual'));fs.symlinkSync(path.join(link.root,'actual'),link.receiptFile);
  assert.throws(()=>collect(link));
});

test('renamed imports and overlapping attempt receipts cannot count a setup twice',t=>{
  const f=fixture(t),record=collect(f).measurements.records[0];
  const validate=records=>Experience.validate({schema:Experience.schema,records});
  assert.equal(validate([record,record]).records.length,1);
  assert.throws(()=>validate([record,{...record,id:'renamed'}]),/repeated setup/);
  assert.throws(()=>validate([record,{...record,lampId:'synthetic-other'}]),/repeated setup/);
  assert.throws(()=>validate([record,{...record,id:'reexported',source:{...record.source,sha256:'d'.repeat(64)}}]),/repeated setup/);
  const changed={...record,id:'new-attempt',source:{...record.source,sha256:'d'.repeat(64)},attemptHashes:['e'.repeat(64)]};
  assert.equal(validate([record,changed]).records.length,2);
});

test('legacy records cannot bypass source replay checks by omitting attempt hashes',t=>{
  const record=collect(fixture(t)).measurements.records[0];
  const legacy={...record,id:'legacy-copy',lampId:'synthetic-other'};delete legacy.attemptHashes;
  for(const records of [[record,legacy],[legacy,record]]) {
    assert.throws(()=>Experience.validate({schema:Experience.schema,records}),/repeated setup/);
  }
});
