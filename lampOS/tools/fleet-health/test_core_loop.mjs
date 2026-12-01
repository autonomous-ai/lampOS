import assert from 'node:assert/strict';
import {test} from 'node:test';
import {mkdtemp,writeFile,readFile,symlink} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {createHash} from 'node:crypto';
import {performance} from 'node:perf_hooks';
import {runInNewContext} from 'node:vm';
import {normalizeReport,normalizeReviews,reportIdentity,summarize,quantile,measures,validateScoreboard} from './core_loop.mjs';
import {importManifest} from './import_core_loop.mjs';
const sha = s=>createHash('sha256').update(s).digest('hex');
const clone = x=>JSON.parse(JSON.stringify(x));
// Real producer methods with device/subprocess I/O mocked by Tests. Never field evidence.
const producerFixture=JSON.parse(await readFile(new URL('./fixtures/core-loop-producer-synthetic.json',import.meta.url),'utf8'));
const installedFixture=JSON.parse(await readFile(new URL('./fixtures/core-loop-installed-synthetic.json',import.meta.url),'utf8'));
const builds = {installed:{sequence:17097,commit:'a'.repeat(40)},integration:{commit:'b'.repeat(40),base:{sequence:17097}}};
function report() {
  const blocks=['baseline','new'].map((arm,block)=>({pair:0,block,arm,builds,
    manifest_sha256:'c'.repeat(64),arm_verification:{status:'verified',loop:block?'on':'off'},
    evaluation:{measurement_complete:true,journal_capture_complete:true,
      lines:[{scene:'A',i:0,role:'line',outcome:block?'answered':'held'},
        {scene:'B',i:0,role:'question',outcome:'answered'},
        {scene:'C',i:0,role:'line',outcome:'not heard'},
        {scene:'E',i:0,role:'line',outcome:'late'}],
      local_timing:{version:'turn-clock/1',capture_integrity:true,complete:true,
        turns:[{scene:'A',i:0,role:'line',attempt:1,turn_index:0,pairing_reliable:true,
          status:'measured',loop:block?'on':'off',final_to_request_ms:block?6:4,
          ask_to_grant_ms:block?3:null,ask_to_grant_status:block?'measured':'not_applicable'}]}}}));
  const build_checks=blocks.flatMap(b=>['before_playback','after_block'].map(phase=>({arm:b.arm,phase,
    status:'verified',manifest_sha256:b.manifest_sha256,...builds})));
  const restoration=clone(producerFixture.build_checks.at(-1));
  restoration.installed=clone(builds.installed);
  restoration.integration={...clone(builds.integration),sha256:restoration.staged_sha256};
  // Keep all fixtures' build identities aligned with the restored receipt.
  for(const b of blocks) b.builds={...builds,integration:restoration.integration};
  for(const c of build_checks) c.integration=restoration.integration;
  build_checks.push(restoration);
  return {version:'interleaved-eval/1',status:'complete',blocks,build_checks,
    architecture:{observed_quality_regressions:['C_missed_regressed']}};
}
function normalized(raw=report(),night='2026-12-01') {
  return normalizeReport(raw,{night,lamp:'lamp-dbda',sha256:sha(JSON.stringify(raw)+night)},sha(reportIdentity(raw)));
}
test('calls, selected questions and pooled local boundaries stay distinct',()=>{
  const s=summarize([normalized()]);
  assert.equal(s.pairs,1);
  assert.equal(s.metrics.calls.baseline.yes,0);assert.equal(s.metrics.calls.new.yes,1);
  assert.equal(s.metrics.questions.new.yes,1);assert.equal(s.metrics.questions.new.total,3);
  assert.equal(s.metrics.questions.new.late,1);assert.equal(s.metrics.questions.new.not_heard,1);
  assert.equal(s.metrics.delay_p50.baseline.value,4);assert.equal(s.metrics.delay_p90.new.value,6);
  assert.equal(s.metrics.grant_p50.baseline.kind,'na');assert.equal(s.metrics.grant_p50.new.value,3);
  for (const key of ['side_lines','over_answer']) assert.equal(s.metrics[key].new.total,0);
  assert.equal(s.metrics.calls.verdict,'not yet sure');
});
test('never complement a bad-event count or reverse an overlap direction',()=>{
  const raw=report();raw.blocks.forEach(b=>{b.score={rows:{unprompted_room_answers:{known_count:0},speaking_over_person:{observed_count:10}}};});
  const m=summarize([normalized(raw)]).metrics;
  assert.equal(m.side_lines.new.total,0);assert.equal(m.over_answer.new.total,0);
});
test('unknown, incomplete capture, late and held outcomes are not successes',()=>{
  const raw=report(), e=raw.blocks[1].evaluation;
  e.journal_capture_complete=false;e.lines[1].outcome='unknown';
  const m=summarize([normalized(raw)]).metrics;
  assert.equal(m.questions.new.yes,0);assert.equal(m.questions.new.unknown,2);
});
test('unmatched, reversed, unverified, incomplete and failed pairs are excluded',()=>{
  for (const mutate of [r=>r.blocks.pop(),r=>r.blocks[1].evaluation.lines.pop(),
    r=>r.blocks[1].arm_verification.loop='off',r=>r.blocks[1].block=0,
    r=>r.build_checks.pop(),
    r=>r.build_checks[0].status='refused',r=>r.status='failed',r=>r.status='in_progress']) {
    const raw=report();mutate(raw);const s=summarize([normalized(raw)]);
    assert.equal(s.pairs,0);assert.equal(s.excluded,1);
  }
});
test('duplicate attempts, duplicate opportunities, changed builds and voice-only candidates refuse',()=>{
  let raw=report();raw.blocks[0].evaluation.lines.push(clone(raw.blocks[0].evaluation.lines[0]));
  assert.throws(()=>normalized(raw),/Duplicate scene/);
  raw=report();raw.blocks[0].evaluation.local_timing.turns.push(clone(raw.blocks[0].evaluation.local_timing.turns[0]));
  assert.throws(()=>normalized(raw),/Duplicate timing/);
  raw=clone(report());raw.blocks[0].builds.installed.sequence++;
  assert.throws(()=>normalized(raw),/identity changed/);
  raw=clone(report());raw.blocks[1].manifest_sha256='d'.repeat(64);
  assert.throws(()=>normalized(raw),/identity changed/);
  raw=clone(report());raw.blocks[0].builds.candidate={};
  assert.throws(()=>normalized(raw),/Not a core-loop/);
});
test('match timing attempts and preserve unknown and integrity obligations',()=>{
  const raw=report(), timing=raw.blocks[1].evaluation.local_timing;
  timing.turns[0].attempt=2;timing.missing_attempts=1;
  let m=summarize([normalized(raw)]).metrics;
  assert.equal(m.delay_p50.new.value,null);assert.equal(m.delay_p50.new.unknown,3);
  timing.turns[0].attempt=1;timing.turns[0].pairing_reliable=false;
  m=summarize([normalized(raw)]).metrics;
  assert.equal(m.delay_p50.new.value,null);assert.equal(m.grant_p50.new.value,null);
  timing.turns[0].pairing_reliable=true;timing.turns[0].status='not_measured';
  assert.equal(summarize([normalized(raw)]).metrics.delay_p50.new.value,null);
});
test('pool underlying samples, do not average nightly quantiles, do not double-count',()=>{
  const one=normalized(), raw=report();
  for (const b of raw.blocks) {
    const row=b.evaluation.local_timing.turns[0];row.final_to_request_ms=100;
    b.evaluation.local_timing.turns.push({...row,attempt:2,final_to_request_ms:200});
  }
  const two=normalized(raw,'2026-12-02'), s=summarize([one,two,one]);
  assert.equal(s.pairs,2);assert.equal(s.metrics.delay_p50.new.n,3);
  assert.equal(s.metrics.delay_p50.new.value,100);assert.equal(s.metrics.delay_p90.new.value,180);
  assert.equal(quantile([],0.5),null);
});
test('lamps and builds cannot be pooled',()=>{
  const a=normalized(), b={...a,sha256:'f'.repeat(64),lamp:'lamp-other'};
  assert.throws(()=>summarize([a,b]),/one lamp/);
  b.lamp=a.lamp;b.cohort='d'.repeat(64);assert.throws(()=>summarize([a,b]),/one lamp/);
});
test('Tests review requires exact report set, source and valid enum; conflicts stay uncertain',()=>{
  const a=normalized(), source='https://github.com/autonomous-ai/lampOS/issues/9199#issuecomment-123';
  const review={by:'Tests',source,reports:[a.sha256],verdicts:{calls:'better',side_lines:'better'}};
  const reviews=normalizeReviews([review]);
  assert.equal(summarize([a],reviews).metrics.calls.verdict,'better');
  assert.equal(summarize([a],reviews).metrics.side_lines.verdict,'not yet sure');
  assert.equal(summarize([a,normalized(report(),'2026-12-02')],reviews).metrics.calls.verdict,'not yet sure');
  assert.equal(summarize([a],normalizeReviews([review,{...review,verdicts:{calls:'worse'}}])).metrics.calls.verdict,'not yet sure');
  assert.throws(()=>normalizeReviews([{...review,source:'javascript:alert(1)'}]),/source comment/);
  assert.throws(()=>normalizeReviews([{...review,verdicts:{calls:'PASS'}}]),/Invalid Tests verdict/);
});
test('import is hash-pinned, contained, deduplicated and drops all raw/private content',async()=>{
  const dir=await mkdtemp(join(tmpdir(),'scoreboard-test-')), raw=report();
  raw.secret='NEVER_EMIT';raw.blocks[0].evaluation.lines[0].text='NEVER_EMIT';
  const bytes=JSON.stringify(raw), entry={file:'report.json',sha256:sha(bytes),night:'2026-12-01',lamp:'lamp-dbda'};
  const manifest={version:'core-loop-scoreboard-input/1',reports:[entry,entry]};
  const file=join(dir,'manifest.json');
  await writeFile(join(dir,'report.json'),bytes);await writeFile(file,JSON.stringify(manifest));
  const result=await importManifest(file);
  assert.equal(result.reports.length,1);assert.ok(!JSON.stringify(result).includes('NEVER_EMIT'));
  assert.deepEqual(result.reports[0].regressions,['C_missed_regressed']);
  manifest.reports=[{...entry,sha256:'0'.repeat(64)}];await writeFile(file,JSON.stringify(manifest));
  await assert.rejects(importManifest(file),/SHA-256 mismatch/);
  await symlink(join(dir,'report.json'),join(dir,'alias.json'));
  manifest.reports=[{...entry,file:'../outside.json'}];await writeFile(file,JSON.stringify(manifest));
  const other=await mkdtemp(join(tmpdir(),'scoreboard-outside-'));
  const outside=join(other,'outside.json');await writeFile(outside,bytes);
  manifest.reports=[{...entry,file:outside}];await writeFile(file,JSON.stringify(manifest));
  await assert.rejects(importManifest(file),/within the manifest/);
  manifest.reports=[entry,{...entry,night:'2026-12-02'}];await writeFile(file,JSON.stringify(manifest));
  await assert.rejects(importManifest(file),/Conflicting duplicate/);
});
test('headline updates remain local and quick over 100 nights',()=>{
  const reports=Array.from({length:100},(_,i)=>({...normalized(),sha256:sha(String(i))}));
  const start=performance.now();for(let i=0;i<100;i++) summarize(reports);
  const elapsed=performance.now()-start;
  console.log(`100 repeated summaries of 100 nights: ${elapsed.toFixed(1)} ms`);
  assert.ok(elapsed<2000,'host computation budget; does not claim browser paint latency');
});
test('local page has navigation, explicit boundaries and no inline executable content',async()=>{
  const html=await readFile(new URL('./core-loop.html',import.meta.url),'utf8');
  assert.match(html,/attested installed releases stay separate/);assert.match(html,/id="night"/);
  assert.match(html,/scope="col"/);assert.ok(!/<script(?![^>]*src=)/.test(html));
  assert.match(await readFile(new URL('./index.html',import.meta.url),'utf8'),/href="core-loop.html"/);
});

test('actual page renders rows, changes nights, rejects invalid loads and ignores stale responses',async()=>{
  // DOM contract double, not a browser layout/paint test.
  class Element {
    constructor(tag='div'){this.tag=tag;this.children=[];this.value='';this.listeners={};this._text='';}
    set textContent(v){this._text=String(v);this.children=[];}
    get textContent(){return this._text+this.children.map(c=>c.textContent).join(' ');}
    append(...children){this.children.push(...children);}
    replaceChildren(...children){this._text='';this.children=children;if(this.tag==='select')this.value=children[0]?.value||'';}
    addEventListener(type,fn){this.listeners[type]=fn;}
  }
  const ids=['notice','cohort','night','reload','period','coverage','warnings','rows','sources','updated','build-description'];
  const nodes=Object.fromEntries(ids.map(id=>[id,new Element(['night','cohort'].includes(id)?'select':'div')]));
  nodes.night.value='all';
  const requests=[];
  const source=(await readFile(new URL('./core_loop_page.mjs',import.meta.url),'utf8')).replace(/^import[^\n]+\n/,'');
  const context={document:{getElementById:id=>nodes[id],createElement:tag=>new Element(tag)},
    measures,summarize,validateScoreboard,AbortSignal,fetch:()=>new Promise(resolve=>requests.push(resolve))};
  const start=performance.now();runInNewContext(source,context);
  assert.equal(nodes.rows.children.length,8);assert.match(nodes.rows.textContent,/Not measured/);
  const data={version:'core-loop-scoreboard/1',imported_at:'2026-12-01T12:00:00Z',reports:[normalized(),normalized(report(),'2026-12-02')],reviews:[]};
  const flush=()=>new Promise(resolve=>setImmediate(resolve));
  const refresh=nodes.reload.listeners.click();
  requests[1]({ok:true,json:async()=>data});await refresh;
  assert.match(nodes.coverage.textContent,/2 pairs so far/);assert.match(nodes.rows.textContent,/not yet sure/);
  assert.match(nodes['build-description'].textContent,/integration build, not installed stable/);
  assert.match(nodes.warnings.textContent,/regressed/);
  requests[0]({ok:false,status:404});await flush();
  assert.match(nodes.notice.textContent,/saved interleave reports/);
  nodes.night.value='2026-12-01';nodes.night.listeners.change();assert.match(nodes.coverage.textContent,/1 pairs so far/);
  const good=nodes.rows.textContent;
  const bad=nodes.reload.listeners.click();const corrupt=clone(data);delete corrupt.reports[0].regressions;
  requests[2]({ok:true,json:async()=>corrupt});await bad;
  assert.equal(nodes.rows.textContent,good);assert.match(nodes.notice.textContent,/Keeping the previous data/);
  const absent=report();for(const b of absent.blocks) delete b.evaluation.local_timing;
  const absentReport=normalized(absent), unavailable={...data,reports:[absentReport],reviews:[{
    by:'Tests',reports:[absentReport.sha256],source:'https://github.com/autonomous-ai/lampOS/pull/9291#issuecomment-123',
    verdicts:{delay_p50:'better',grant_p50:'better'}}]};
  const loadAbsent=nodes.reload.listeners.click();requests[3]({ok:true,json:async()=>unavailable});await loadAbsent;
  assert.doesNotMatch(nodes.rows.textContent,/Not applicable/);
  for(const row of nodes.rows.children) assert.equal(row.children[3].children[0].textContent,'not yet sure');
  assert.match(nodes.rows.textContent,/Recorded review \(not applied\)/);
  assert.match(nodes.rows.textContent,/Supported measurement unavailable/);
  const loadInstalled=nodes.reload.listeners.click();
  requests[4]({ok:true,json:async()=>({...data,reports:[normalized(installedFixture)]})});await loadInstalled;
  assert.match(nodes.coverage.textContent,/2 pairs so far/);
  assert.match(nodes['build-description'].textContent,/attested installed release, with R0\/R test settings/);
  assert.match(nodes.cohort.textContent,/installed release/);
  console.log(`Actual page startup, data load and selection in DOM double: ${(performance.now()-start).toFixed(1)} ms; no browser paint`);
});

test('real producer receipt shape imports two pairs and rejects restoration failures or omission',()=>{
  assert.equal(producerFixture.synthetic,true);assert.equal(producerFixture.not_field_evidence,true);
  assert.equal(producerFixture.build_checks.at(-1).manifest_sha256,undefined);
  assert.equal(summarize([normalized(producerFixture)]).pairs,2);
  for(const mutate of [r=>r.build_checks.pop(),r=>r.build_checks.at(-1).status='refused',
    r=>r.build_checks.at(-1).restoration='integration',r=>r.build_checks.at(-1).arm='new',
    r=>r.build_checks.at(-1).running['lamp-voice'].source='integration',
    r=>delete r.build_checks.at(-1).running,
    r=>r.build_checks.at(-1).staged_sha256['lamp-policy']='0'.repeat(64),
    r=>r.build_checks.at(-1).manifest_sha256='0'.repeat(64),
    r=>r.build_checks.find(c=>c.phase==='before_playback').manifest_sha256=undefined]) {
    const raw=clone(producerFixture);mutate(raw);const summary=summarize([normalized(raw)]);
    assert.equal(summary.pairs,0);assert.equal(summary.excluded,2);
  }
});

test('R0 grant applicability requires explicit valid off/not-applicable clocks',()=>{
  const raw=clone(producerFixture);
  let summary=summarize([normalized(raw)]);
  assert.equal(summary.metrics.grant_p50.baseline.kind,'na');
  for(const b of raw.blocks) if(b.arm==='baseline') delete b.evaluation.local_timing;
  summary=summarize([normalized(raw)]);
  assert.equal(summary.metrics.grant_p50.baseline.kind,'ms');
  assert.equal(summary.metrics.grant_p50.baseline.value,null);
  assert.ok(summary.metrics.grant_p50.baseline.unknown>0);
  assert.equal(summary.metrics.grant_p50.new.value,3);
  for(const mutate of [t=>delete t.turns[0].ask_to_grant_status,
    t=>t.turns[0].status='not_measured',t=>t.turns[0].loop='on',
    t=>t.turns[0].pairing_reliable=false,t=>t.capture_integrity=false]) {
    const partial=clone(producerFixture);mutate(partial.blocks[0].evaluation.local_timing);
    const metric=summarize([normalized(partial)]).metrics.grant_p90;
    assert.equal(metric.baseline.kind,'ms');assert.ok(metric.baseline.unknown>0);
    assert.ok(metric.baseline.structural_na>=1,'the other pair retains its explicit off-path evidence');
  }
  assert.equal(summarize([]).metrics.grant_p50.baseline.kind,'ms');
});

test('unavailable metric reviews remain uncertain with provenance retained',()=>{
  for(const kind of ['all_timing','off_timing','all_calls']) {
    const raw=clone(producerFixture);
    for(const b of raw.blocks) {
      if(kind==='all_timing'||(kind==='off_timing'&&b.arm==='baseline')) delete b.evaluation.local_timing;
      if(kind==='all_calls') for(const r of b.evaluation.lines) if(r.scene==='A') r.outcome='unknown';
    }
    const n=normalized(raw), source='https://github.com/autonomous-ai/lampOS/pull/9291#issuecomment-123';
    const reviews=normalizeReviews([{by:'Tests',reports:[n.sha256],source,
      verdicts:Object.fromEntries(measures.map(([key])=>[key,'better']))}]);
    const m=summarize([n],reviews).metrics;
    const keys=kind==='all_calls' ? ['calls'] : ['delay_p50','delay_p90','grant_p50','grant_p90'];
    for(const key of keys) {
      assert.equal(m[key].verdict,'not yet sure');assert.deepEqual(m[key].sources,[]);
      assert.deepEqual(m[key].review_sources,[source]);assert.equal(m[key].review_reason,'unavailable');
    }
  }
});

test('producer-derived synthetic fixture cannot enter the live importer',async()=>{
  const dir=await mkdtemp(join(tmpdir(),'scoreboard-synthetic-'));
  const bytes=JSON.stringify(producerFixture);await writeFile(join(dir,'report.json'),bytes);
  const file=join(dir,'manifest.json');
  await writeFile(file,JSON.stringify({version:'core-loop-scoreboard-input/1',reports:[{
    file:'report.json',sha256:sha(bytes),night:'2026-12-01',lamp:'lamp-dbda'}]}));
  await assert.rejects(importManifest(file),/Synthetic examples/);
});

test('installed producer preserves two verified pairs and separate build provenance',()=>{
  const n=normalized(installedFixture), summary=summarize([n]);
  assert.equal(n.build_mode,'installed');assert.equal(summary.pairs,2);assert.equal(summary.excluded,0);
  validateScoreboard({version:'core-loop-scoreboard/1',imported_at:'2026-12-02T00:00:00Z',reports:[n],reviews:[]});
  const integration=normalized(producerFixture);
  assert.equal(integration.build_mode,'integration');assert.notEqual(integration.cohort,n.cohort);
  assert.throws(()=>summarize([integration,n]),/one lamp and build cohort/);
  const legacy={...integration};delete legacy.build_mode;
  validateScoreboard({version:'core-loop-scoreboard/1',imported_at:'2026-12-02T00:00:00Z',reports:[legacy],reviews:[]});
  for(const metric of Object.values(summary.metrics)) assert.equal(metric.verdict,'not yet sure');
  const projected=JSON.stringify(n);
  for(const privateField of ['running','starttime','flags','/opt/lampOS','installed_pair','boot_sha256'])
    assert.ok(!projected.includes(privateField),'raw proof must not enter served data: '+privateField);
});

test('installed schema refuses missing attestation, mixed modes and changed block identity',()=>{
  const controls=[
    r=>delete r.blocks[0].builds.installed_pair.capability,
    r=>r.blocks[0].builds.installed_pair.capability='unreviewed',
    r=>r.blocks[0].builds.installed_pair.schema='installed-core-loop-build/2',
    r=>r.blocks[0].builds.installed_pair.build.sequence=0,
    r=>r.blocks[0].builds.installed_pair.build.commit='bad',
    r=>r.blocks[0].builds.installed_pair.sha256['lamp-voice']='bad',
    r=>delete r.blocks[0].builds.installed_pair.sha256['lamp-world'],
    r=>r.blocks[0].builds.installed_pair.sha256.extra='a'.repeat(64),
    r=>r.blocks[0].builds.integration=clone(builds.integration),
    r=>r.blocks[0].builds.candidate={},
    r=>r.blocks[0].builds.installed.sequence++,
    r=>r.blocks[1].manifest_sha256='f'.repeat(64),
  ];
  for(const mutate of controls) {const r=clone(installedFixture);mutate(r);assert.throws(()=>normalized(r));}
});

test('installed proof failures exclude every pair instead of relaxing the guard',()=>{
  const controls={
    missing_initial:r=>r.build_checks.shift(),
    missing_before:r=>r.build_checks.splice(1,1),
    missing_after:r=>r.build_checks.splice(2,1),
    reordered:r=>r.build_checks.reverse(),
    duplicate:r=>r.build_checks.splice(2,0,clone(r.build_checks[1])),
    missing_restore:r=>r.build_checks.pop(),
    extra_after_restore:r=>r.build_checks.push(clone(r.build_checks[0])),
    odd_complete_plan:r=>{r.blocks.pop();r.build_checks.splice(9,3);},
    refused:r=>r.build_checks[1].status='refused',
    missing_manifest:r=>delete r.build_checks[1].manifest_sha256,
    changed_manifest:r=>r.build_checks[1].manifest_sha256='f'.repeat(64),
    missing_attestation:r=>delete r.build_checks[1].installed_pair,
    changed_attestation:r=>r.build_checks[1].installed_pair.sha256['lamp-policy']='f'.repeat(64),
    mixed_receipt:r=>r.build_checks[1].integration={},
    wrong_arm:r=>r.build_checks[1].arm='new',
    wrong_observed:r=>r.build_checks[1].observed_arm='R',
    missing_lock:r=>delete r.build_checks[1].updater_lock,
    released_lock:r=>r.build_checks.at(-1).updater_lock=false,
    missing_boot:r=>delete r.build_checks[0].boot_sha256,
    changed_boot:r=>r.build_checks[2].boot_sha256='f'.repeat(64),
    missing_controller:r=>delete r.build_checks[1].controller_sha256,
    changed_controller:r=>r.build_checks[2].controller_sha256='f'.repeat(64),
    missing_disk:r=>delete r.build_checks[1].installed_sha256['lamp-policy'],
    changed_disk:r=>r.build_checks[1].installed_sha256['lamp-policy']='f'.repeat(64),
    changed_name:r=>r.build_checks[1].installed_sha256['lamp-name']='f'.repeat(64),
    missing_process:r=>delete r.build_checks[1].running['lamp-skills'],
    inactive_voice:r=>r.build_checks[1].running['lamp-voice'].active=false,
    wrong_source:r=>r.build_checks[1].running['lamp-voice'].source='integration',
    wrong_pid:r=>r.build_checks[1].running['lamp-voice'].pid=0,
    no_start:r=>delete r.build_checks[1].running['lamp-voice'].starttime,
    malformed_start:r=>r.build_checks[2].running['lamp-voice'].starttime=-1,
    gate_conflict:r=>r.build_checks[1].running['lamp-voice'].gate_by_rule=true,
    missing_endpoint:r=>delete r.build_checks[1].running['lamp-voice'].flags.LAMP_ENDPOINT_CALLED_QUESTION,
    changed_endpoint:r=>r.build_checks[1].running['lamp-voice'].flags.LAMP_ENDPOINT_CALLED_QUESTION='off',
    wrong_policy:r=>r.build_checks[1].running['lamp-voice'].flags.LAMP_VOICE_ASK_POLICY='on',
    wrong_skills:r=>r.build_checks[4].running['lamp-skills'].flags.LAMP_SKILLS_ASK='skip',
    wrong_world:r=>r.build_checks[4].running['lamp-world'].active=false,
    no_show:r=>delete r.build_checks[1].arm_verification.show,
    no_show_hash:r=>delete r.build_checks[1].arm_verification.show_script_sha256,
    wrong_show_hash:r=>r.build_checks[1].arm_verification.show_script_sha256='f'.repeat(64),
    unrecognized_show_producer:r=>{for(const c of r.build_checks)c.arm_verification.show_script_sha256='f'.repeat(64);},
    wrong_show_count:r=>r.build_checks[1].arm_verification.show.switch_count=10,
    wrong_show_pid:r=>r.build_checks[1].arm_verification.show.units['lamp-voice'].pid++,
    wrong_show_path:r=>r.build_checks[1].arm_verification.show.units['lamp-voice'].path='/tmp/lamp-voice',
    wrong_show_flag:r=>r.build_checks[1].arm_verification.show.units['lamp-voice'].switches.LAMP_SIMPLE_CALL='off',
    unproved_block:r=>delete r.blocks[0].arm_verification.show,
    wrong_restore_marker:r=>r.build_checks.at(-1).restoration='installed_product',
    changed_restore_flags:r=>r.build_checks.at(-1).running['lamp-voice'].flags.LAMP_SIMPLE_CALL='on',
    missing_measurement_status:r=>delete r.measurement_failure,
    measurement_failed:r=>r.measurement_failure='block_failed',
    missing_cleanup_status:r=>delete r.restoration_failure,
    cleanup_failed:r=>r.restoration_failure='installed_loop_controller_cleanup_unverified',
    incomplete:r=>r.status='in_progress',
  };
  for(const [label,mutate] of Object.entries(controls)) {
    const r=clone(installedFixture);mutate(r);const s=summarize([normalized(r)]);
    assert.equal(s.pairs,0,label);assert.equal(s.excluded,2,label);
  }
  console.log(`Installed proof refusal controls: ${Object.keys(controls).length}`);
});

test('installed diagnostics receipts are required in order when diagnostics are present',()=>{
  const raw=clone(installedFixture), checks=[];
  for(const b of raw.blocks) {
    b.diagnostics={};
    const start=b.block*3;
    checks.push(...raw.build_checks.slice(start,start+2),{...clone(raw.build_checks[start+1]),phase:'before_diagnostics'},raw.build_checks[start+2]);
  }
  raw.build_checks=[...checks,raw.build_checks.at(-1)];
  assert.equal(summarize([normalized(raw)]).pairs,2);
  raw.build_checks.splice(2,1);assert.equal(summarize([normalized(raw)]).pairs,0);
});

test('installed cohorts preserve endpoint and name-model differences',()=>{
  const base=normalized(installedFixture);
  for(const kind of ['endpoint','name']) {
    const r=clone(installedFixture);
    for(const c of r.build_checks) {
      if(kind==='endpoint') c.running['lamp-voice'].flags.LAMP_ENDPOINT_CALLED_QUESTION='off';
      else {c.installed_sha256['lamp-name']='f'.repeat(64);c.running['lamp-name'].sha256='f'.repeat(64);}
    }
    const changed=normalized(r);assert.equal(summarize([changed]).pairs,2);
    assert.notEqual(base.cohort,changed.cohort);
    assert.throws(()=>summarize([base,changed]),/one lamp and build cohort/);
  }
});

test('installed synthetic producer marker alone is refused by the live importer',async()=>{
  const dir=await mkdtemp(join(tmpdir(),'scoreboard-installed-synthetic-'));
  const raw=clone(installedFixture);delete raw.synthetic;delete raw.not_field_evidence;
  const file=join(dir,'manifest.json');
  for(const marker of [true,false,'false',null]) {
    raw.synthetic_fixture=marker;const bytes=JSON.stringify(raw);
    await writeFile(join(dir,'report.json'),bytes);
    await writeFile(file,JSON.stringify({version:'core-loop-scoreboard-input/1',reports:[{
      file:'report.json',sha256:sha(bytes),night:'2026-12-02',lamp:'lamp-dbda'}]}));
    await assert.rejects(importManifest(file),/Synthetic examples/);
  }
});

test('installed restoration preserves an initially active world and allows evidenced process restarts',()=>{
  const raw=clone(installedFixture);
  for(const c of [raw.build_checks[0],raw.build_checks.at(-1)]) {
    c.running['lamp-world']=clone(raw.build_checks[4].running['lamp-world']);
    c.arm_verification.show.units['lamp-world']=clone(raw.build_checks[4].arm_verification.show.units['lamp-world']);
  }
  assert.equal(summarize([normalized(raw)]).pairs,2);
  // A process may restart between observations; its own show must match.
  raw.build_checks[2].running['lamp-voice'].pid=900;
  raw.build_checks[2].running['lamp-voice'].starttime=90000;
  raw.build_checks[2].arm_verification.show.units['lamp-voice'].pid=900;
  assert.equal(summarize([normalized(raw)]).pairs,2);
  raw.build_checks.at(-1).running['lamp-world']=clone(installedFixture.build_checks.at(-1).running['lamp-world']);
  raw.build_checks.at(-1).arm_verification.show.units['lamp-world']=clone(installedFixture.build_checks.at(-1).arm_verification.show.units['lamp-world']);
  assert.equal(summarize([normalized(raw)]).pairs,0);
});

test('installed receipt validation keeps the local 100-report computation budget',()=>{
  const start=performance.now();
  for(let i=0;i<100;i++) assert.equal(normalized(installedFixture).pairs.length,2);
  const elapsed=performance.now()-start;
  console.log(`100 installed report validations: ${elapsed.toFixed(1)} ms; no browser paint`);
  assert.ok(elapsed<2000);
});
