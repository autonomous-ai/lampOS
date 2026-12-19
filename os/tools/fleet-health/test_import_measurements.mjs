import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {spawnSync} from 'node:child_process';
import {mergeMeasurements,readJSON,writeSnapshot} from './import_measurements.mjs';
import fixture from './fixtures/scorecard.js';
const {record,envelope}=fixture;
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
    ['forbidden dashboard key',JSON.stringify(envelope([record()])),JSON.stringify(prototypeBase)]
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
  // A moved lamp reports pai-* units; one not yet moved lamp-*; the updater keeps lamp-update*.
  const unitRow=id=>({id,activeState:'active',subState:'running',restarts:0});
  const withUnits=ids=>({...base,lamps:[{...base.lamps[0],units:ids.map(unitRow)}]});
  const ids=['pai-voice.service','lamp-voice.service','lamp-update.service','pai-eyes-camera@.service'];
  assert.deepEqual(mergeMeasurements(withUnits(ids),envelope([record()])).lamps[0].units.map(row=>row.id),ids);
  for(const id of ['pai-update.service','pai-private.service'])
    assert.throws(()=>mergeMeasurements(withUnits([id]),envelope([record()])),/supported fixed ID/);
  console.log('PASS atomic local import, exact deduplication, conflicting facts, private fields, permissions and prototype guards');
  console.log('PASS actual CLI malformed measurement/dashboard and forbidden-field diagnostics contain no rejected content');
} finally {fs.rmSync(directory,{recursive:true,force:true});}
