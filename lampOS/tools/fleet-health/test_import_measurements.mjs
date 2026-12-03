import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {mergeMeasurements,readJSON,writeSnapshot} from './import_measurements.mjs';
import fixture from './fixtures/scorecard.js';
const {record,diagnostic,envelope}=fixture;
const base={schema:'lamp-health-dashboard/1',generatedAt:'2026-11-29T12:00:00Z',lamps:[{id:'synthetic-lamp',metrics:{},build:{version:'test-build',feed:'unknown'}}]};
const directory=fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(),'lamp-scorecard-test-')));
const output=path.join(directory,'dashboard.json');
try {
  const first=mergeMeasurements(base,envelope([record()]));
  assert.equal(first.measurements.records.length,1);
  writeSnapshot(output,first);
  assert.equal(fs.statSync(output).mode&0o777,0o600);
  const bytes=fs.readFileSync(output,'utf8');
  const repeated=mergeMeasurements(readJSON(output),envelope([record()]));
  assert.equal(repeated.measurements.records.length,1);
  assert.throws(()=>mergeMeasurements(readJSON(output),envelope([record('hey_lamp',{passed:1})])),/conflicting/);
  assert.equal(fs.readFileSync(output,'utf8'),bytes,'failed import changed the previous snapshot');
  const two=mergeMeasurements(repeated,envelope([record('setup')]));
  writeSnapshot(output,two);assert.equal(readJSON(output).measurements.records.length,2);
  const usageMetrics=['cut_ins','stops','repeats','pull_aways','false_starts','engagement'];
  const diagnostics=['journal_turn_activity_v1','journal_listening_without_answer_v1','journal_face_sightings_v1',
    ...usageMetrics.map(metric=>`journal_${metric}_v1`)].map(method=>diagnostic(method));
  const withDiagnostics=mergeMeasurements(two,envelope(diagnostics));
  writeSnapshot(output,withDiagnostics);
  assert.deepEqual(JSON.parse(JSON.stringify(readJSON(output).measurements.records.slice(2))),diagnostics);
  assert.equal(mergeMeasurements(withDiagnostics,envelope(diagnostics)).measurements.records.length,11);
  for(const metric of usageMetrics) {
    const method=`journal_${metric}_v1`;
    assert.throws(()=>mergeMeasurements(withDiagnostics,envelope([diagnostic(method,{unknown:1})])),/conflicting/);
    const measured=diagnostic(method,{id:`measured-${metric}`,durationSeconds:1800});
    const appended=mergeMeasurements(withDiagnostics,envelope([measured]));
    writeSnapshot(output,appended);
    assert.deepEqual(JSON.parse(JSON.stringify(readJSON(output).measurements.records.at(-1))),measured);
  }
  assert.throws(()=>mergeMeasurements(withDiagnostics,envelope([diagnostic(undefined,{wakes:0})])),/conflicting/);
  const large=envelope(Array.from({length:600},(_,i)=>diagnostic(undefined,{id:`synthetic-${i}`})));
  assert.ok(Buffer.byteLength(JSON.stringify(large))>256*1024);
  const many=mergeMeasurements(base,large);writeSnapshot(output,many);
  assert.equal(readJSON(output).measurements.records.length,600,'local UI import must not inherit Backend upload limits');
  assert.throws(()=>mergeMeasurements(base,envelope([record('hey_lamp',{transcript:'private canary'})])),/unsupported/);
  fs.writeFileSync(path.join(directory,'bad.json'),'{"__proto__":{"private":"canary"}}');
  assert.throws(()=>readJSON(path.join(directory,'bad.json')),/forbidden/);
  fs.symlinkSync(output,path.join(directory,'link.json'));
  assert.throws(()=>writeSnapshot(path.join(directory,'link.json'),two),/symbolic/);
  assert.equal(fs.readdirSync(directory).filter(name=>name.endsWith('.tmp')).length,0);
  // Run the real CLI in an isolated source copy: a regression must never write
  // the owner's actual ignored snapshot while testing failure paths.
  const isolated=path.join(directory,'cli');fs.mkdirSync(isolated);
  for(const name of ['import_measurements.mjs','catalog.js','experience.js','health_reports.js','crash_reports.js','loader.js'])fs.copyFileSync(fileURLToPath(new URL(name,import.meta.url)),path.join(isolated,name));
  const isolatedOutput=path.join(isolated,'data/local/dashboard.json');fs.mkdirSync(path.dirname(isolatedOutput),{recursive:true});
  const sentinel='{"synthetic_sentinel":true}\n';fs.writeFileSync(isolatedOutput,sentinel);
  const canary='PRIVATE_CANARY';
  const cli=path.join(isolated,'import_measurements.mjs'),alias=path.join(isolated,'import-alias.mjs');
  fs.symlinkSync(cli,alias);
  const prototypeBase=JSON.parse(JSON.stringify(base));Object.defineProperty(prototypeBase,'__proto__',{value:{private:canary},enumerable:true});
  for(const [label,measurementText,dashboardText] of [
    ['malformed measurements',canary,JSON.stringify(base)],
    ['malformed dashboard',JSON.stringify(envelope([record()])),canary],
    ['forbidden measurement field',JSON.stringify(envelope([record('hey_lamp',{transcript:canary})])),JSON.stringify(base)],
    ['forbidden dashboard key',JSON.stringify(envelope([record()])),JSON.stringify(prototypeBase)],
    ...usageMetrics.map(metric=>['forbidden usage identifier',JSON.stringify(envelope([diagnostic(`journal_${metric}_v1`,{requestId:canary})])),JSON.stringify(base)])
  ]) {
    const measurementFile=path.join(directory,'cli-measurements.json'),dashboardFile=path.join(directory,'cli-dashboard.json');
    fs.writeFileSync(measurementFile,measurementText);fs.writeFileSync(dashboardFile,dashboardText);
    for(const entry of [cli,alias]) {
      const run=spawnSync(process.execPath,[entry,measurementFile,dashboardFile],{encoding:'utf8',timeout:15000,maxBuffer:65536});
      assert.equal(run.status,1,label);assert.ok(!run.error,label);
      assert.ok(!(run.stdout+run.stderr).includes('PRIVATE_'),`${label} echoed rejected input`);
      assert.equal(fs.readFileSync(isolatedOutput,'utf8'),sentinel,`${label} changed the output`);
    }
  }
  console.log('PASS atomic local import, exact deduplication, conflicting facts, private fields, permissions and prototype guards');
  console.log('PASS actual CLI malformed measurement/dashboard and forbidden-field diagnostics contain no rejected content');
  console.log('PASS all nine diagnostic methods round-trip, six usage methods retain null and measured duration, and local import accepts 600 records above 256 KiB');
} finally {fs.rmSync(directory,{recursive:true,force:true});}
