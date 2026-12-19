/* Frozen synthetic public-wire fixtures; no private report data. */
'use strict';
const assert=require('node:assert/strict');
const fs=require('node:fs');
const path=require('node:path');
const vm=require('node:vm');
const SOURCE=fs.readFileSync(path.join(__dirname,'health_reports.js'),'utf8');
const baselineIndex=process.argv.indexOf('--baseline');
const BASELINE=baselineIndex<0?null:fs.readFileSync(process.argv[baselineIndex+1],'utf8');

const fixture=JSON.parse(fs.readFileSync(path.join(__dirname,'fixtures/health_reports.json'),'utf8'));
const context={window:{}};
vm.createContext(context);
vm.runInContext(SOURCE,context,{filename:'health_reports.js'});
const api=context.window.HealthReports;
const clone=value=>JSON.parse(JSON.stringify(value));
const safe=value=>clone(api.validate(value));
const refuses=value=>assert.throws(()=>api.validate(value),error=>error.message==='invalid_health_report_samples');

assert.equal(api.schema,'lamp-health-report-samples/1');
assert.equal(Object.isFrozen(api),true);
for(const value of fixture.valid) {
  assert.deepEqual(safe(value),value,'Fixture/browser canonical projection mismatch');
  assert.deepEqual(clone(api.parse(JSON.stringify(value))),value,'Fixture/fresh JSON canonical projection mismatch');
  assert.deepEqual(clone(api.parseDashboard(JSON.stringify({lamps:[{healthReports:value}]})).lamps[0].healthReports),value,'Fixture/dashboard JSON canonical projection mismatch');
}
for(const row of fixture.invalid) {
  assert.throws(()=>api.validate(row.value),error=>error.message==='invalid_health_report_samples',row.label);
  assert.throws(()=>api.parse(JSON.stringify(row.value)),error=>error.message==='invalid_health_report_samples',row.label);
  assert.throws(()=>api.parseDashboard(JSON.stringify({lamps:[{healthReports:row.value}]})),error=>error.message==='invalid_health_report_samples',row.label);
}

const original=clone(fixture.valid[0]);
const result=api.validate(original);
result.records[0].parts[0].level='ok';
result.counters.reasons.exact_duplicate=99;
assert.deepEqual(original,fixture.valid[0],'validator retained mutable input containers');

const unordered=clone(fixture.valid[0]);
unordered.records.reverse();unordered.coverage.reasons.reverse();
assert.deepEqual(safe(unordered),fixture.valid[0],'canonical sorting differs from fixture');

for(const value of [NaN,Infinity,-Infinity,true,undefined,()=>1]) {
  const candidate=clone(fixture.valid[0]);
  candidate.records[0].board.hottest_c=value;
  refuses(candidate);
}
// A moved lamp reports pai-* units; the updater keeps lamp-update* on both sides.
{
  const moved=clone(fixture.valid[0]);
  moved.records[0].restarts=[{unit:'pai-eyes.service',count:1},{unit:'pai-voice.service',count:2}];
  moved.records[0].failed_units=['lamp-update.service','pai-eyes.service'];
  const result=safe(moved);
  assert.deepEqual(result.records.find(row=>row.seq===moved.records[0].seq).failed_units,['lamp-update.service','pai-eyes.service']);
  for(const unit of ['pai-update.service','pai-private.service']) {
    const candidate=clone(fixture.valid[0]);candidate.records[0].failed_units=[unit];refuses(candidate);
  }
}
const cycle={};cycle.self=cycle;refuses(cycle);
const huge=clone(fixture.valid[0]);huge.private_canary='x'.repeat(1000000);refuses(huge);
const proto=clone(fixture.valid[0]);
Object.defineProperty(proto.records[0].board,'__proto__',{value:{private_canary:'private_canary'},enumerable:true});
refuses(proto);
const hidden=clone(fixture.valid[0]);
Object.defineProperty(hidden.records[0].board,'private_canary',{value:'private_canary',enumerable:false});
refuses(hidden);
const symbol=clone(fixture.valid[0]);symbol[Symbol('private_canary')]='private_canary';refuses(symbol);
const sparse=clone(fixture.valid[0]);sparse.records=new Array(2);refuses(sparse);
const arrayField=clone(fixture.valid[0]);arrayField.records.private_canary='private_canary';refuses(arrayField);
const untrusted=fixture.valid[0].records[1];
assert.equal(untrusted.observed_at,null);assert.equal(untrusted.time_trusted,false);
assert.equal(untrusted.provenance.identity_verified,false);
assert.equal(untrusted.build,null);assert.equal(untrusted.selftest.build,null);
assert.equal(fixture.valid[0].coverage.completeness,'unknown');
assert.equal(fixture.valid[0].coverage.expected_reports,null);
assert.equal(fixture.valid[0].records[0].selftest.run_time_known,false);
assert.equal('metrics' in fixture.valid[0].records[0],false);
assert.equal('skills' in fixture.valid[0].records[0],false);
function instantiate(source) {
  const realm=vm.createContext({window:{}});
  vm.runInContext(source,realm,{filename:'health_reports-test.js'});
  return realm;
}
function outcome(source,patch,empty=false) {
  const realm=instantiate(source);
  realm.inputJSON=JSON.stringify(fixture.valid[empty?1:0]);
  const result=vm.runInContext(`(()=>{
    const value=JSON.parse(inputJSON);let calls=0;
    ${patch}
    try {
      const result=window.HealthReports.validate(value,true);
      return {accepted:true,result,calls,negativeZero:Object.is(result.records[0]?.board?.cpu_load,-0)};
    } catch(error) {return {accepted:false,error:error.message,calls};}
  })()`,realm);
  return clone(result);
}
let adversarialChecks=0;
function compare(patch,accepted,{calls,empty=false}={}) {
  const actual=outcome(SOURCE,patch,empty);
  assert.equal(actual.accepted,accepted,patch);
  if(calls!==undefined)assert.equal(actual.calls,calls,patch);
  if(!accepted)assert.equal(actual.error,'invalid_health_report_samples');
  if(BASELINE)assert.deepEqual(actual,outcome(BASELINE,patch,empty),'baseline JS-value behavior changed');
  adversarialChecks++;
  return actual;
}
for(const values of [[1001,.4],[.4,1001]]) {
  const sequence=JSON.stringify(values);
  compare(`const values=${sequence};Object.defineProperty(value.records[0].board,'cpu_load',{get(){return values[calls++];},enumerable:true});`,values[1]===.4,{calls:2});
  compare(`const values=${sequence};value.records[0].board=new Proxy(value.records[0].board,{get(target,key,receiver){return key==='cpu_load'?values[calls++]:Reflect.get(target,key,receiver);}});`,values[1]===.4,{calls:2});
}
compare(`const item=value.records[0];Object.defineProperty(value.records,'0',{get(){calls++;return item;},enumerable:true});`,true,{calls:2});
compare(`const parent=Object.create(Array.prototype);Object.defineProperty(parent,Symbol.iterator,{get(){calls++;return Array.prototype[Symbol.iterator];}});Object.setPrototypeOf(value.records,parent);`,true,{calls:1});
compare(`const parent=Object.create(Array.prototype);parent[Symbol.iterator]=function*(){calls++;};value.records=[null];Object.setPrototypeOf(value.records,parent);`,true,{calls:1,empty:true});
compare(`const parent=Object.create(Array.prototype);parent[Symbol.iterator]=function*(){calls++;};value.records=['x'.repeat(257)];Object.setPrototypeOf(value.records,parent);`,false,{calls:0,empty:true});
for(const length of [256,257])compare(`const parent=Object.create(Array.prototype);parent[Symbol.iterator]=function*(){};value.records=['😀'.repeat(${length})];Object.setPrototypeOf(value.records,parent);`,length===256,{empty:true});
compare(`value.records[0].board=Object.assign(Object.create(null),value.records[0].board);`,true);
compare(`class Board{};value.records[0].board=Object.assign(new Board(),value.records[0].board);`,true);
compare(`const parent={cpu_load:value.records[0].board.cpu_load};delete value.records[0].board.cpu_load;Object.setPrototypeOf(value.records[0].board,parent);`,false);
compare(`Object.defineProperty(value.records[0].board,'cpu_load',{enumerable:false});`,true);
compare(`Object.defineProperty(value.records,'0',{enumerable:false});`,true);
compare(`Object.defineProperty(value.records,'private_canary',{value:'private_canary',enumerable:false});`,false);
compare(`value.records[Symbol('private_canary')]='private_canary';`,false);
compare(`delete value.records[0];`,false);
compare(`value.records[0].board=new Date();`,false);
compare(`value.records[0].board=new Map();`,false);
compare(`value.records[0].board.cpu_load=new Number(.4);`,false);
compare(`value.records[0].board.cpu_load=value;`,false);
compare(`value.records[0].board.cpu_load=-0;`,true);
compare(`value.counters.input_bytes=32*1024*1024;`,true);
compare(`value.counters.input_bytes=32*1024*1024+1;`,false);

// Exact node/key accounting and depth boundaries at smaller test-only limits.
function treeSize(value,depth=0) {
  let nodes=1,maximumDepth=depth;
  const children=Array.isArray(value)?value:value && typeof value==='object'?Object.values(value):[];
  if(value && typeof value==='object' && !Array.isArray(value))nodes+=Reflect.ownKeys(value).length;
  for(const child of children) {
    const size=treeSize(child,depth+1);nodes+=size.nodes;maximumDepth=Math.max(maximumDepth,size.maximumDepth);
  }
  return {nodes,maximumDepth};
}
const shape=treeSize(fixture.valid[0]);
for(const [nodes,depth,accepted] of [[shape.nodes,shape.maximumDepth,true],[shape.nodes-1,16,false],[4000000,shape.maximumDepth-1,false]]) {
  const boundedSource=SOURCE.replace('MAX_NODES=4000000',`MAX_NODES=${nodes}`).replace('MAX_DEPTH=16',`MAX_DEPTH=${depth}`);
  const boundedAPI=instantiate(boundedSource).window.HealthReports;
  const input=JSON.stringify(fixture.valid[0]);
  if(accepted) {
    for(let repeat=0;repeat<3;repeat++)assert.deepEqual(clone(boundedAPI.parse(input)),fixture.valid[0],'budget leaked across calls');
    const root=boundedAPI.parseDashboard(JSON.stringify({lamps:[{healthReports:fixture.valid[0]},{healthReports:fixture.valid[0]}]}));
    assert.equal(root.lamps.length,2,'each sidecar has its own unchanged node/depth budget');
  } else {
    assert.throws(()=>boundedAPI.parse(input),error=>error.message==='invalid_health_report_samples');
    assert.throws(()=>boundedAPI.validate(clone(fixture.valid[0])),error=>error.message==='invalid_health_report_samples');
    assert.throws(()=>boundedAPI.parseDashboard(JSON.stringify({lamps:[{healthReports:fixture.valid[0]}]})),error=>error.message==='invalid_health_report_samples');
  }
  if(BASELINE) {
    const old=instantiate(BASELINE.replace('MAX_NODES=4000000',`MAX_NODES=${nodes}`).replace('MAX_DEPTH=16',`MAX_DEPTH=${depth}`)).window.HealthReports;
    if(accepted)assert.deepEqual(clone(old.validate(fixture.valid[0])),fixture.valid[0]);
    else assert.throws(()=>old.validate(fixture.valid[0]),error=>error.message==='invalid_health_report_samples');
  }
}
const sameText=JSON.stringify(fixture.valid[0]);
const firstParsed=api.parse(sameText),secondParsed=api.parse(sameText);
firstParsed.records[0].board.cpu_load=123;
assert.notEqual(secondParsed.records[0].board.cpu_load,123,'parse cached mutable canonical output');
const changed=clone(fixture.valid[0]);api.validate(changed);changed.records[0].board.cpu_load=1001;refuses(changed);
for(const raw of ['null','[]','{',sameText.replace(/"cpu_load":[^,}]+/,'"cpu_load":1e309')])assert.throws(()=>api.parse(raw),error=>error.message==='invalid_health_report_samples');
for(const value of [undefined,null,{},1,()=>sameText])assert.throws(()=>api.parse(value),error=>error.message==='invalid_health_report_samples');
assert.throws(()=>api.parse(' '.repeat(32*1024*1024+1)),error=>error.message==='invalid_health_report_samples');
assert.equal(Object.is(api.parse(sameText.replace(/"cpu_load":[^,}]+/,'"cpu_load":-0')).records[0].board.cpu_load,-0),true);
let ignoredCallback=false;api.parse(sameText,()=>{ignoredCallback=true;});assert.equal(ignoredCallback,false);
const dashboardText=JSON.stringify({schema:'intermediate-only',lamps:[{healthReports:fixture.valid[0]}]});
const firstRoot=api.parseDashboard(dashboardText,()=>{ignoredCallback=true;});
assert.equal(ignoredCallback,false);
assert.equal(firstRoot.schema,'intermediate-only','This boundary does not claim to validate the dashboard wrapper.');
firstRoot.lamps[0].healthReports.records[0].board.cpu_load=123;
assert.notEqual(api.parseDashboard(dashboardText).lamps[0].healthReports.records[0].board.cpu_load,123);
assert.equal(Object.is(api.parseDashboard(dashboardText.replace(/"cpu_load":[^,}]+/,'"cpu_load":-0')).lamps[0].healthReports.records[0].board.cpu_load,-0),true);
for(const value of [undefined,null,{},1,()=>dashboardText,'{',dashboardText.replace(/"cpu_load":[^,}]+/,'"cpu_load":1e309'),' '.repeat(24*1024*1024+1)])
  assert.throws(()=>api.parseDashboard(value),error=>error.message==='invalid_health_report_samples');
assert.equal(api.parseDashboard(JSON.stringify({lamps:Array.from({length:1000},()=>({}))})).lamps.length,1000);
assert.throws(()=>api.parseDashboard(JSON.stringify({lamps:Array.from({length:1001},()=>({}))})),error=>error.message==='invalid_health_report_samples');
console.log(`health_reports browser validation: ${fixture.valid.length} shared valid cases and ${fixture.invalid.length} shared refusals on all three APIs; ${adversarialChecks} JS behavior cases${BASELINE?' matched baseline':''}; exact budgets/freshness/privacy checks passed`);
