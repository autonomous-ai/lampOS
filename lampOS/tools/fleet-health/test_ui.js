#!/usr/bin/env node
'use strict';

// Dependency-free contract and rendering checks. This DOM double does not test
// browser layout, CSS, accessibility trees, paint latency, or browser consoles.
// Run: node test_ui.js [--data /path/to/an/ignored/dashboard.json]
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { performance } = require('node:perf_hooks');

const root = __dirname;
const index = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const scripts = [...index.matchAll(/<script\b[^>]*\bsrc="([^"]+)"[^>]*>/g)].map(match => match[1]);
const asyncErrors = [];
process.on('unhandledRejection', error => asyncErrors.push(error));

class Element {
  constructor(tagName = 'DIV', attributes = {}) {
    this.tagName = tagName.toUpperCase();
    this.attributes = new Map();
    this.dataset = {};
    this.listeners = new Map();
    this.hidden = false;
    this.open = false;
    this.innerHTML = '';
    this.textContent = '';
    this.style = {};
    this.value = '';
    this.files = [];
    this.classes = new Set();
    this.classList = {
      toggle: (name, force) => {
        const enabled = force === undefined ? !this.classes.has(name) : force;
        if (enabled) this.classes.add(name); else this.classes.delete(name);
        return enabled;
      },
      contains: name => this.classes.has(name)
    };
    for (const [key, value] of Object.entries(attributes)) this.setAttribute(key, value);
  }
  setAttribute(key, value) {
    this.attributes.set(key, String(value));
    if (key === 'id') this.id = String(value);
    if (key.startsWith('data-')) this.dataset[key.slice(5).replace(/-([a-z])/g, (_, char) => char.toUpperCase())] = String(value);
  }
  getAttribute(key) { return this.attributes.get(key) ?? null; }
  hasAttribute(key) { return this.attributes.has(key); }
  addEventListener(type, listener) {
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(listener);
  }
  async emit(type, event = {}) {
    for (const listener of this.listeners.get(type) || []) await listener({ target: this, preventDefault() {}, ...event });
  }
  closest(selector) {
    if (selector === 'button') return this.tagName === 'BUTTON' ? this : null;
    return selector.split(',').some(part => /^\[([^\]]+)\]$/.test(part) && this.hasAttribute(part.slice(1, -1))) ? this : null;
  }
  focus() { this.focused = true; }
  click() { return this.emit('click'); }
  setSelectionRange() {}
  showModal() { this.open = true; }
  close() { this.open = false; }
  getBoundingClientRect() { return { left: 0, top: 0, right: 640, bottom: 300, width: 640, height: 300 }; }
}

async function startHarness(data, options = {}) {
  const elements = new Map();
  for (const match of index.matchAll(/<([a-z][a-z0-9-]*)\b[^>]*\bid="([^"]+)"[^>]*>/g)) elements.set(match[2], new Element(match[1], { id: match[2] }));
  assert.ok(elements.has('health-bootstrap'), 'The HTML must declare the bootstrap data element.');
  elements.get('health-bootstrap').textContent = options.bootstrapText ?? (data === undefined ? 'null' : JSON.stringify(data));
  const navigation = [...index.matchAll(/data-nav="([^"]+)"/g)].map(match => new Element('button', { 'data-nav': match[1] }));
  const brand = new Element('a');
  const document = new Element('document');
  document.documentElement = new Element('html');
  document.getElementById = id => {
    if (elements.has(id)) return elements.get(id);
    // Generated controls exist only after the relevant render has produced them.
    for (const node of elements.values()) {
      if (node.innerHTML.includes(`id="${id}"`)) {
        const generated = new Element('div', { id });
        elements.set(id, generated);
        return generated;
      }
    }
    return null;
  };
  document.querySelector = selector => selector === '.brand' ? brand : null;
  document.querySelectorAll = selector => selector === '[data-nav]' ? navigation : [];
  const window = new Element('window');
  window.matchMedia = () => ({ matches: options.dark === true });
  window.innerWidth = 1440;
  window.innerHeight = 900;
  const storage = new Map();
  // Freeze the review clock, not just the fixture date: stale/future checks use
  // wall time in the actual UI and must be repeatable on later test runs.
  class ReviewDate extends Date {
    constructor(...args){super(...(args.length?args:['2026-11-29T12:00:00Z']));}
    static now(){return Date.parse('2026-11-29T12:00:00Z');}
  }
  const consoleErrors = [];
  const requests = [];
  const context = vm.createContext({
    window, document, performance, Intl, Date:ReviewDate, URL, AbortController, TextDecoder,
    setTimeout, clearTimeout,
    localStorage: { getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value) },
    location: { protocol: options.protocol || 'file:' },
    console: { log() {}, warn() {}, error: (...args) => consoleErrors.push(args) },
    fetch: async (url, init) => {
      requests.push({ url, init });
      if (options.fetch) return options.fetch(url, init);
      if (options.httpMissing) return { status: 404, ok: false };
      throw new Error('Unexpected network access in a local bootstrap test.');
    }
  });
  assert.deepEqual(scripts, ['catalog.js', 'feature_inventory.js', 'hardware_inventory.js', 'okr.js', 'experience.js', 'health_reports.js', 'crash_reports.js', 'loader.js', 'app.js'], 'Run the actual declared script order.');
  for (const script of scripts) {
    assert.equal(path.basename(script), script, 'UI scripts must be local files.');
    // Execute the complete scripts, including app.js start(), without rewriting.
    vm.runInContext(fs.readFileSync(path.join(root, script), 'utf8'), context, { filename: script, timeout: 2000 });
    // A UI-specific fixture can exercise the documented evaluator contract;
    // all other checks execute the real OKR evaluator unchanged.
  }
  await new Promise(resolve => setImmediate(resolve));
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(consoleErrors.length, 0, 'A UI script wrote to console.error.');
  assert.equal(asyncErrors.length, 0, 'A UI script rejected an unhandled promise.');
  assert.ok(window.LampHealthUI, 'The application must finish defining its public interface.');
  if (!options.pendingStartup) assert.ok(window.LampHealthPerformance?.renders > 0, 'Startup must actually render.');
  if (options.evaluateOKR) {
    window.LampOKR = { ...window.LampOKR, evaluate: options.evaluateOKR };
    await document.emit('click', { target: new Element('button', { 'data-all-evaluations': '' }) });
  }
  return {
    window, elements, document, requests,
    html: () => elements.get('app').innerHTML,
    click: attributes => document.emit('click', { target: new Element('button', attributes) }),
    change: (id, value) => document.emit('change', { target: Object.assign(new Element('select', { id }), { value }) }),
    input: async (id, value) => {
      await document.emit('input', { target: Object.assign(new Element('input', { id }), { value, selectionStart: value.length }) });
      await new Promise(resolve => setTimeout(resolve, 180));
    },
    expand: (id, open) => document.emit('toggle', { target: Object.assign(new Element('details', { 'data-okr-objective': id }), { open }) }),
  };
}

const at = '2025-01-02T12:00:00Z';
const {record,diagnostic,envelope}=require('./fixtures/scorecard.js');
const usageMetrics=['cut_ins','stops','repeats','pull_aways','false_starts','engagement'];
function fixture(records=[]) {
  return {schema:'lamp-health-dashboard/1',generatedAt:at,lamps:[{id:'synthetic-lamp',sample:false,pinned:true,timezone:'UTC',build:{version:'test-build',feed:'unknown'},metrics:{}}],measurements:envelope(records)};
}
const tests=[];
function test(name,run){tests.push({name,run});}
function deferred() {
  let resolve, reject;
  const promise=new Promise((yes,no)=>{resolve=yes;reject=no;});
  return {promise,resolve,reject};
}
const settle=()=>new Promise(resolve=>setImmediate(resolve));
function chooseFile(harness, pending) {
  const input=harness.elements.get('data-file');
  input.value='selected-health.json';
  input.files=[{size:1000,text:()=>pending.promise}];
  return input.emit('change');
}
function response(data) {
  return {ok:true,status:200,headers:{get:()=>null},text:async()=>JSON.stringify(data)};
}
test('empty file and HTTP views render exactly eight rows and no fabricated success',async()=>{
  for(const options of [{},{protocol:'http:',httpMissing:true}]) {
    const harness=await startHarness(undefined,options);
    assert.equal((harness.html().match(/data-experience-row=/g)||[]).length,8);
    assert.equal((harness.html().match(/data-diagnostic-row=/g)||[]).length,6);
    assert.equal((harness.html().match(/No current diagnostic imported/g)||[]).length,6);
    assert.ok(harness.html().includes('Open health JSON'));
    assert.ok(!harness.html().includes('At target'));
    assert.equal(harness.requests.length,options.protocol?1:0);
  }
});
test('the primary view is five columns with one scope selector and no expanded feature tree',async()=>{
  const harness=await startHarness(fixture([record('hey_lamp',{passed:203})]));
  const html=harness.html();
  assert.equal((html.match(/data-experience-row=/g)||[]).length,8);
  for(const label of ['Outcome','Latest','Target','Measured','Trend'])assert.ok(html.includes(`>${label}</th>`));
  assert.ok(html.includes('67.7%'));assert.ok(html.includes('≥ 95%'));
  assert.ok(!html.includes('data-okr-objective'));
  assert.ok(!html.includes('id="score-mode"'));
  assert.ok(!html.includes('data-range='));
});
test('fleet and lamp use the same rows while incomplete coverage is explicit',async()=>{
  const data=fixture([record('hey_lamp')]);
  data.lamps.push({...data.lamps[0],id:'synthetic-other',pinned:false});
  const harness=await startHarness(data);
  assert.ok(harness.html().includes('Partial fleet'));
  await harness.change('okr-scope','synthetic-lamp');
  assert.ok(harness.html().includes('synthetic-lamp scorecard'));
  assert.equal((harness.html().match(/data-experience-row=/g)||[]).length,8);
  await harness.change('okr-scope','synthetic-other');
  assert.ok(!harness.html().includes('<strong>100%</strong>'));
  assert.ok(!harness.html().includes('At target'));
});
test('recorded replay stays dated beside newer diagnostics in fleet, lamp and detail views',async()=>{
  const replay=record('hey_lamp',{id:'replay',method:'offline_replay_10w_bar0.9_v1',passed:203,
    measuredAt:'2026-11-28T12:00:00.000Z',windowStart:'2026-11-28T00:00:00.000Z',windowEnd:'2026-11-28T12:00:00.000Z'});
  const journal=record('hey_lamp',{method:'offline_detector',complete:false,passed:0,opportunities:0,
    source:{kind:'nightly_export',sha256:'b'.repeat(64),reference:null}});
  const harness=await startHarness(fixture([replay,journal]));
  for(const scope of ['','synthetic-lamp']) {
    await harness.change('okr-scope',scope);
    const html=harness.html();
    for(const text of ['<strong>67.7%</strong>','Recorded audio replay','Latest diagnostic','Diagnostic only',
      'datetime="2026-11-28T12:00:00.000Z"','datetime="2026-11-29T12:00:00.000Z"','Offline detector evaluation','Observed window'])assert.ok(html.includes(text),text);
    assert.ok(!html.includes('<strong>0%</strong>'));
  }
  await harness.click({'data-experience-detail':'hey_lamp'});
  const detail=harness.elements.get('metric-detail').innerHTML;
  for(const text of ['Headline measured:','Latest diagnostic','Diagnostic · not headline','67.7%','offline_detector'])assert.ok(detail.includes(text),text);
});
test('journal diagnostics show plain counts and only verified rates, never headline percentages',async()=>{
  const harness=await startHarness(fixture([diagnostic(),diagnostic('journal_listening_without_answer_v1',
    {durationSeconds:null,exposureVerified:false}),diagnostic('journal_face_sightings_v1')]));
  const html=harness.html();
  for(const text of ['6 wakes / h','4 answered turns / h','2 held-back turns / h','Listening shown without an answer',
    'Rate unavailable','5 known sightings','3 unknown sightings','not unique people or recognition accuracy'])assert.ok(html.includes(text),text);
  assert.ok(!html.includes('At target'));assert.ok(!html.includes('<strong>0%</strong>'));
  assert.equal((html.match(/data-experience-row=/g)||[]).length,8);
  await harness.click({'data-experience-detail':'answers_right'});
  const detail=harness.elements.get('metric-detail').innerHTML;
  assert.ok(detail.includes('observed duration unknown'));assert.ok(detail.includes('Diagnostic · not headline'));
});
test('six usage rows show diagnostic totals, unknowns and measured-hours rates without adding a grade',async()=>{
  const diagnostics=usageMetrics.map((metric,index)=>diagnostic(`journal_${metric}_v1`,
    {events:index+1,unknown:index===2?1:0,durationSeconds:index===0?null:1800}));
  const harness=await startHarness(fixture(diagnostics));
  for(const scope of ['','synthetic-lamp']) {
    await harness.change('okr-scope',scope);
    const html=harness.html();
    assert.equal((html.match(/data-experience-row=/g)||[]).length,8);
    assert.equal((html.match(/data-diagnostic-row=/g)||[]).length,6);
    assert.ok(!html.includes('At target'));assert.ok(!html.includes('Below target'));
    const section=html.slice(html.indexOf('<section class="usage-diagnostics"'));
    for(const text of ['Cut-ins','Stops','Repeats','Pull-aways','False starts','Engagement',
      '1 events total · 0 unknown · hours of use unknown · Rate unavailable',
      '2 events total · 0 unknown · 0.5 measured h of use · Diagnostic rate: 4 events / h of use',
      '3 events total · 1 unknown · 0.5 measured h of use · Rate unavailable',
      'These journal counts cannot qualify an experience headline.'])assert.ok(section.includes(text),text);
    for(const text of ['data-label="Target"','data-label="Trend"','experience-status','<strong>0%'])assert.ok(!section.includes(text),text);
  }
  for(const metric of usageMetrics) {
    await harness.click({'data-diagnostic-detail':metric});
    const detail=harness.elements.get('metric-detail').innerHTML;
    for(const text of [`journal_${metric}_v1`,'Diagnostic only','Measurement history','SHA-256','Cohort:',
      'No words, audio, images, request IDs, face IDs or account IDs.'])assert.ok(detail.includes(text),text);
    assert.ok(!detail.includes('Feature evaluations'));assert.ok(!detail.includes('At target'));
  }
});
test('usage diagnostics cannot refresh or replace a qualified headline in fleet or lamp views',async()=>{
  const qualified=record('hey_lamp',{method:'offline_replay_10w_bar0.9_v1',passed:203,
    measuredAt:'2026-11-28T12:00:00.000Z',windowStart:null,windowEnd:null});
  const before=await startHarness(fixture([qualified]));
  const after=await startHarness(fixture([qualified,...usageMetrics.map(metric=>diagnostic(`journal_${metric}_v1`,{durationSeconds:3600}))]));
  const headline=html=>html.match(/<table class="experience-table">[\s\S]*?<\/table>/)[0];
  for(const scope of ['','synthetic-lamp']) {
    await before.change('okr-scope',scope);await after.change('okr-scope',scope);
    assert.equal(headline(after.html()),headline(before.html()));
  }
});
test('usage history preserves candidates and conflicts without inventing a pooled fleet rate',async()=>{
  const current=diagnostic('journal_engagement_v1',{durationSeconds:3600});
  const data=fixture([current,{...current,id:'conflict',events:0},
    {...current,id:'candidate',channel:'candidate',events:999},
    {...current,id:'other',lampId:'synthetic-other',events:5,durationSeconds:1800}]);
  data.lamps.push({...data.lamps[0],id:'synthetic-other',pinned:false});
  const harness=await startHarness(data);
  for(const text of ['Conflicting diagnostics at this time','5 events total','Diagnostic rate: 10 events / h of use'])assert.ok(harness.html().includes(text),text);
  assert.ok(!harness.html().includes('999 events'));assert.ok(!harness.html().includes('6 events total'));
  await harness.click({'data-diagnostic-detail':'engagement'});
  const detail=harness.elements.get('metric-detail').innerHTML;
  assert.ok(detail.includes('Candidate · not current'));assert.ok(detail.includes('999 events total'));
  await harness.change('okr-scope','synthetic-other');
  assert.ok(!harness.html().includes('Conflicting diagnostics at this time'));
  assert.ok(harness.html().includes('Diagnostic rate: 10 events / h of use'));
});
test('usage imports refuse raw text and request, face or account identifiers without echoing input',async()=>{
  for(const metric of usageMetrics)for(const field of ['text','requestId','faceId','accountId']) {
    const harness=await startHarness(fixture([diagnostic(`journal_${metric}_v1`,{[field]:'PRIVATE_CANARY'})]));
    assert.equal(harness.elements.get('notice').hidden,false);
    assert.ok(!harness.html().includes('PRIVATE_'));
    assert.ok(!harness.elements.get('notice').textContent.includes('PRIVATE_'));
    assert.ok(!harness.html().includes('6 events total'));
  }
});
test('diagnostic ties are explicit and candidates cannot replace their latest current context',async()=>{
  const current=diagnostic(),conflict={...current,id:'conflict',wakes:0};
  const harness=await startHarness(fixture([current,conflict,diagnostic(undefined,{id:'candidate',channel:'candidate',wakes:999})]));
  assert.ok(harness.html().includes('Conflicting diagnostics at this time'));
  assert.ok(harness.html().includes('Conflicting records; inspect measurement history.'));
  assert.ok(!harness.html().includes('999 wakes'));assert.ok(!harness.html().includes('6 wakes / h'));
  await harness.click({'data-experience-detail':'quiet'});
  assert.ok(harness.elements.get('metric-detail').innerHTML.includes('Candidate · not current'));
});
test('source details retain candidates, private-data exclusions and all supporting contracts',async()=>{
  const harness=await startHarness(fixture([record('hey_lamp',{passed:203}),record('hey_lamp',{id:'candidate',channel:'candidate',passed:265})]));
  assert.ok(!harness.html().includes('88.3%'));
  await harness.click({'data-experience-detail':'hey_lamp'});
  const detail=harness.elements.get('metric-detail').innerHTML;
  assert.ok(harness.elements.get('metric-dialog').open);
  for(const text of ['203 / 300','265 / 300','Candidate · not current','SHA-256','Feature evaluations','No words, audio, images or person identities'])assert.ok(detail.includes(text),text);
  await harness.click({'data-experience-audit':'hey_lamp'});
  assert.equal(harness.window.LampHealthUI.getState().view,'audit');
  assert.ok(harness.window.LampHealthUI.getState().auditIds.length>0);
  assert.equal(harness.elements.get('metric-dialog').open,false);
  await harness.click({'data-nav':'okr'});
  assert.equal((harness.html().match(/data-experience-row=/g)||[]).length,8);
});
test('ghost detail distinguishes covered periods from its outer observation span',async()=>{
  const windows=[{start:'2026-11-29T00:00:00.000Z',end:'2026-11-29T04:00:00.000Z'},
    {start:'2026-11-29T07:00:00.000Z',end:'2026-11-29T12:00:00.000Z'}];
  const harness=await startHarness(fixture([record('ghosts',{windowStart:windows[0].start,
    windowEnd:windows[1].end,durationSeconds:9*3600,exposureWindows:windows})]));
  await harness.click({'data-experience-detail':'ghosts'});
  const detail=harness.elements.get('metric-detail').innerHTML;
  for(const text of ['Covered periods: 2','9 observed h','at least nine covered hours','Dark, unknown-light and interrupted hours do not count'])assert.ok(detail.includes(text),text);
  assert.ok(!detail.includes('A complete labelled window must cover'));
});
test('invalid imports fail without printing a privacy canary',async()=>{
  const canary='private spoken words';
  const harness=await startHarness(fixture([record('hey_lamp',{transcript:canary})]));
  assert.ok(!harness.html().includes('67.7%'));
  assert.ok(!harness.html().includes(canary));
  assert.ok(!harness.elements.get('notice').textContent.includes(canary));
  assert.equal(harness.elements.get('notice').hidden,false);
  for(const text of ['PRIVATE_CANARY','__proto__ PRIVATE_CANARY']) {
    const invalid=await startHarness(undefined,{bootstrapText:text});
    assert.ok(!invalid.elements.get('notice').textContent.includes('PRIVATE_'));
    assert.equal(invalid.elements.get('notice').hidden,false);
  }
});
test('newer file selections own results and notices across both completion orders',async()=>{
  for(const source of ['startup','file'])for(const order of ['older-first','newer-first'])for(const fails of [false,true]) {
    const older=deferred(),newer=deferred();
    const harness=await startHarness(source==='startup'?undefined:fixture([record('hey_lamp',{passed:150})]),
      source==='startup'?{protocol:'http:',pendingStartup:true,fetch:()=>older.promise}:{});
    const olderDone=source==='file'?chooseFile(harness,older):null;
    const newerDone=chooseFile(harness,newer);
    const before=harness.html(),notice=harness.elements.get('notice').textContent;
    async function finishOlder() {
      if(fails)older.reject(new Error('Older read failed.'));
      else older.resolve(source==='startup'?response(fixture([record()])):JSON.stringify(fixture([record()])));
      if(olderDone)await olderDone;
      await settle();
    }
    async function finishNewer() {
      newer.resolve(JSON.stringify(fixture([record('hey_lamp',{passed:203})])));
      await newerDone;
    }
    if(order==='older-first') {
      await finishOlder();
      assert.equal(harness.html(),before,`${source}: old result changed the view while the selected file was pending`);
      assert.equal(harness.elements.get('notice').textContent,notice);
      assert.equal(harness.elements.get('data-file').value,'selected-health.json');
      await finishNewer();
    } else {
      await finishNewer();await finishOlder();
    }
    assert.ok(harness.html().includes('67.7%'),`${source}: newest selected file must remain visible`);
    assert.equal(harness.elements.get('notice').textContent,'Local health data opened. No file was uploaded.');
    assert.equal(harness.elements.get('notice').classList.contains('error-notice'),false);
    assert.equal(harness.elements.get('data-file').value,'');
  }
  const completed=await startHarness(undefined,{protocol:'http:',fetch:async()=>response(fixture([record()]))});
  const selected=deferred(),done=chooseFile(completed,selected);
  selected.resolve(JSON.stringify(fixture([record('hey_lamp',{passed:203})])));await done;
  assert.ok(completed.html().includes('67.7%'),'manual selection after completed startup still works');
});
test('a rejected newer selection keeps its notice and never revives an earlier pending load',async()=>{
  for(const source of ['startup','file'])for(const order of ['older-first','newer-first']) {
    const older=deferred(),newer=deferred();
    const harness=await startHarness(source==='startup'?undefined:fixture([record('hey_lamp',{passed:150})]),
      source==='startup'?{protocol:'http:',pendingStartup:true,fetch:()=>older.promise}:{});
    const before=harness.html();
    const olderDone=source==='file'?chooseFile(harness,older):null;
    const newerDone=chooseFile(harness,newer);
    async function finishOlder() {
      older.resolve(source==='startup'?response(fixture([record()])):JSON.stringify(fixture([record()])));
      if(olderDone)await olderDone;
      await settle();
    }
    async function finishNewer() {newer.reject(new Error('Selected file could not be read.'));await newerDone;}
    if(order==='older-first'){await finishOlder();await finishNewer();}
    else{await finishNewer();await finishOlder();}
    assert.equal(harness.html(),before);
    assert.equal(harness.elements.get('notice').textContent,'Could not open this data: Selected file could not be read.');
    assert.equal(harness.elements.get('notice').classList.contains('error-notice'),true);
  }
});
test('the evidence selector controls supporting evaluations and keeps headline sources fixed',async()=>{
  const harness=await startHarness(fixture([record('hey_lamp',{passed:203})]));
  await harness.click({'data-nav':'data'});
  assert.ok(harness.html().includes('evidence used by supporting feature evaluations'));
  assert.ok(!harness.html().includes('evidence appears in the scorecard'));
  await harness.click({'data-okr-mode':'controlled'});
  await harness.click({'data-all-evaluations':''});
  assert.equal(harness.window.LampHealthUI.getState().view,'audit');
  assert.equal(harness.window.LampHealthUI.getState().okrMode,'controlled');
  await harness.click({'data-nav':'okr'});
  assert.ok(harness.html().includes('67.7%'));
});
test('theme, data navigation, and legacy health evidence remain reachable',async()=>{
  const data=fixture();
  data.lamps[0].healthReports=JSON.parse(fs.readFileSync(path.join(root,'fixtures/health_reports.json'),'utf8')).valid[0];
  const harness=await startHarness(data,{dark:true});
  assert.equal(harness.document.documentElement.dataset.theme,'dark');
  await harness.click({id:'theme-toggle'});
  assert.equal(harness.document.documentElement.dataset.theme,'light');
  for(const view of ['fleet','data','reports','okr']) {
    await harness.click({'data-nav':view});
    assert.equal(harness.window.LampHealthUI.getState().view,view);
  }
  assert.equal(harness.requests.length,0);
});
test('actual script startup and scope changes stay within the local scripting budget',async()=>{
  for(const mode of ['headlines','usage diagnostics']) {
    const started=performance.now();
    const data=fixture(Array.from({length:7000},(_,i)=>{
      const patch={id:`run-${i}`,channel:i%2?'candidate':'current'};
      return mode==='headlines'?record('hey_lamp',patch):diagnostic(`journal_${usageMetrics[Math.floor(i/2)%6]}_v1`,patch);
    }));
    const harness=await startHarness(data);
    const first=performance.now()-started;
    const times=[];
    for(const scope of ['synthetic-lamp','','synthetic-lamp','']) {
      const start=performance.now();await harness.change('okr-scope',scope);times.push(performance.now()-start);
    }
    assert.ok(first<2000,`${mode} startup scripting took ${first.toFixed(1)} ms`);
    assert.ok(Math.max(...times)<200,`${mode} scope scripting took ${Math.max(...times).toFixed(1)} ms`);
    console.log(`MEASURE Node VM only (${mode}): first render ${first.toFixed(1)} ms; repeated scope ${Math.max(...times).toFixed(1)} ms maximum; CSS, paint and browser I/O excluded.`);
  }
});
(async()=>{
  for(const item of tests){await item.run();console.log(`PASS ${item.name}`);}
  assert.equal(asyncErrors.length,0);
  console.log(`${tests.length} actual-script UI checks passed.`);
})().catch(error=>{console.error(error);process.exitCode=1;});
