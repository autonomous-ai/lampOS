/* Frozen synthetic public-wire fixtures; no private report data. */
'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');

const fixture=JSON.parse(fs.readFileSync(path.join(__dirname,'fixtures/crash_reports.json'),'utf8'));
const context={window:{}};
vm.createContext(context);
vm.runInContext(fs.readFileSync(path.join(__dirname,'crash_reports.js'),'utf8'),context,{filename:'crash_reports.js'});
const api=context.window.CrashReports;
const clone=value=>JSON.parse(JSON.stringify(value));
const safe=value=>clone(api.validate(value));
const refuses=value=>assert.throws(()=>api.validate(value),error=>error.message==='invalid_crash_report_samples');

assert.equal(api.schema,'lamp-crash-report-samples/1');
assert.equal(Object.isFrozen(api),true);
for(const value of fixture.valid)assert.deepEqual(safe(value),value,'Fixture/browser canonical crash projection mismatch');
for(const row of fixture.invalid)assert.throws(()=>api.validate(row.value),error=>error.message==='invalid_crash_report_samples',row.label);

const original=clone(fixture.valid[0]);
const result=api.validate(original);
result.records[0].dropped.over_rate=99;
result.counters.reasons.exact_duplicate=99;
result.coverage.reasons.pop();
assert.deepEqual(original,fixture.valid[0],'validator retained mutable input containers');
const unordered=clone(fixture.valid[0]);
unordered.records.reverse();unordered.coverage.reasons.reverse();unordered.records.forEach(row=>row.issues.reverse());
assert.deepEqual(safe(unordered),fixture.valid[0],'canonical sorting differs from fixture');

for(const key of Object.keys(fixture.valid[0].records[0])) {
  const candidate=clone(fixture.valid[0]);delete candidate.records[0][key];refuses(candidate);
}
for(const value of [NaN,Infinity,-Infinity,true,undefined,()=>1,-1,0.5,2**32]) {
  const candidate=clone(fixture.valid[0]);candidate.records[0].ran_s=value;refuses(candidate);
}
for(const at of ['2026-11-26T04:13:27','2026-11-26T04:13:27+00:00','2026-02-30T04:13:27Z']) {
  const candidate=clone(fixture.valid[0]);candidate.records[0].reported_at=at;refuses(candidate);
}
for(const [field,value] of [['unit','lamp-private.service'],['result','private'],['signal','private'],['panic','private']]) {
  const candidate=clone(fixture.valid[0]);candidate.records[0][field]=value;refuses(candidate);
}
// A moved lamp reports pai-* units; the updater keeps lamp-update* on both sides.
for(const unit of ['pai-eyes.service','lamp-eyes.service','lamp-update.service']) {
  const candidate=clone(fixture.valid[0]);candidate.records[0].unit=unit;assert.ok(api.validate(candidate).records.some(row=>row.unit===unit));
}
for(const unit of ['pai-update.service','pai-private.service']) {
  const candidate=clone(fixture.valid[0]);candidate.records[0].unit=unit;refuses(candidate);
}
const cycle={};cycle.self=cycle;refuses(cycle);
const huge=clone(fixture.valid[0]);huge.private_canary='x'.repeat(1000000);refuses(huge);
const proto=clone(fixture.valid[0]);
Object.defineProperty(proto.records[0].dropped,'__proto__',{value:{private_canary:'private_canary'},enumerable:true});refuses(proto);
const hidden=clone(fixture.valid[0]);
Object.defineProperty(hidden.records[0],'private_canary',{value:'private_canary',enumerable:false});refuses(hidden);
const symbol=clone(fixture.valid[0]);symbol[Symbol('private_canary')]='private_canary';refuses(symbol);
const sparse=clone(fixture.valid[0]);sparse.records=new Array(2);refuses(sparse);
const arrayField=clone(fixture.valid[0]);arrayField.records.private_canary='private_canary';refuses(arrayField);

const [trusted,untrusted]=fixture.valid[0].records;
assert.equal(trusted.provenance.time_basis,'report_generation');
assert.equal(untrusted.observed_at,null);assert.equal(untrusted.time_trusted,false);
assert.equal(untrusted.provenance.identity_verified,false);assert.equal(untrusted.build,null);
assert.equal(fixture.valid[0].coverage.completeness,'unknown');
assert.equal(fixture.valid[0].coverage.expected_reports,null);
assert.equal('uptime_s' in trusted,false);assert.equal('crash_at' in trusted,false);
assert.equal('exclusions' in fixture.valid[0],false);
console.log(`crash_reports browser validation: ${fixture.valid.length} shared valid cases, ${fixture.invalid.length} shared refusals, boundary/privacy checks passed`);
