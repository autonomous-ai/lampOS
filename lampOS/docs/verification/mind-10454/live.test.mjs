// Execute a disposable copy with a fake transport and clock. There is no
// live mock setting. The duplicate has neither SSH nor audio subprocesses.
import test from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fixture } from './fixture.test-helper.mjs';
import { sha } from './clips.mjs';

const mock = String.raw`
import fs from 'node:fs';
let t=1800000000000;
const subs={};
function emit(topic,obj){
 const s=subs[topic];
 s.callback(JSON.stringify({topic,boot:'a',seq:++s.seq})+' '+JSON.stringify(obj));
}
function tick(ms){
 t+=ms;
 if(subs['voice/state'])emit('voice/state',{state:'resting'});
 if(subs['voice/mute'])emit('voice/mute',{muted:false});
 if(subs['room/presence'])emit('room/presence',{someone:false});
}
globalThis.clock10454=()=>t;
globalThis.step10454=tick;
let n=0;
export function guard(){
 const log=f=>fs.appendFileSync(f,'1');
 const buf=x=>Buffer.from(x+'\n');
 const run=async(cmd,args,opts={})=>{
   const last=args.at(-1);
   if(cmd==='/usr/bin/afplay'){
     if(process.env.FAIL==='play' && n===30)throw Error('simulated');
     n++;
     tick(1000);
     emit('voice/state',{state:'speaking'});
     emit('voice/heard',{text:'sample test target discard-me',finished:true,request:n});
     emit('voice/said',{text:'synthetic reply',finished:true,request:n});
     tick(100);
     return;
   }
   if(cmd!=='ssh')throw Error('unexpected');
   if(last.startsWith('exec ')){
     const topic=last.split(' tap ')[1].split(' ')[0];
     return new Promise(resolve=>{subs[topic]={resolve,callback:opts.onLine,seq:0};tick(0);});
   }
   if(last.startsWith('echo ready')){
     const stdin={write(){},end(){}};
     for(const line of ['ready',String(t),String(t),String(t)])opts.onLine(line,stdin);
     return;
   }
   if(last.startsWith('systemctl'))return buf('a'.repeat(32));
   if(last.startsWith('date '))return buf(++t);
   if(last==='sudo -n sh -s'){
     if(opts.input.includes('pkill')){
       for(const s of Object.values(subs))s.resolve();
       log('stopped');
       if(process.env.FAIL==='stop')throw Error('simulated');
     }else {
       log('started');
       if(process.env.FAIL==='recorder')throw Object.assign(Error('discard-me'),{exitStatus:66});
     }
     return;
   }
   if(last.includes('lampos sh')){
      if(opts.input.includes('targets'))return buf('true');
      if(opts.input.includes('rmdir'))log('restored');
      if(opts.input.includes('mkdir'))log('began');
      return;
   }
   if(last.startsWith('sudo -n cat '))return buf('{}');
   if(last.startsWith('sudo -n python3'))return buf('{"a":{"turn":1,"decided_at_us":2,"text":"discard-me"}}');
   if(last.startsWith('sudo -n journalctl'))return buf(JSON.stringify({_SYSTEMD_INVOCATION_ID:'a'.repeat(32),__REALTIME_TIMESTAMP:'1800000000000000',MESSAGE:'lamp-voice second: loopback chat answered'}));
   throw Error('unknown');
 };
 return {run,left:()=>1e7,abort:()=>{throw Error('unexpected abort');},uncertain:()=>false,stopStreams(){}};
}
`;
for (const [phase, fault, code, count] of [
  ['before', 'recorder', 2, 0],
  ['before', '', 0, 10],
  ['after', '', 0, 10],
  ['paired', '', 0, 200],
  ['paired', 'play', 1, 10],
  ['paired', 'stop', 2, 200],
  ['paired', 'fewer', 1, 20],
  ['paired', 'denied', 1, 20],
]) {
  test('mock holder ' + phase + ' ' + fault + ' exit ' + code, (t) => {
    const { env, code: kit, run, root } = fixture(t);
    function edit(name, f) {
      const file = join(kit, name + '.mjs');
      const s = readFileSync(file, 'utf8');
      const out = f(s);
      assert.notEqual(out, s);
      writeFileSync(file, out);
    }
    edit(
      'guard',
      (s) =>
        mock +
        s
          .slice(s.indexOf('export const busHash'))
          .replace(
            /^/,
            "import assert from 'node:assert/strict';import {randomBytes} from 'node:crypto';\n",
          ),
    );
    edit('live', (s) =>
      s.replace('71faa1ee31b8e505d296dfc26044e260f66bf1b7b03a452d6ff682e081bc51ac', sha('mock')),
    );
    edit(
      'clips',
      (s) =>
        s.slice(0, s.indexOf('export async function measure')) +
        'export async function measure(dir,bank){for(const c of bank){c.last=900;c.ms=1100;}}',
    );
    for (const file of ['follow', 'player'])
      edit(file, (s) =>
        s
          .replaceAll('performance.now()', 'globalThis.clock10454()')
          .replaceAll('Date.now', 'globalThis.clock10454')
          .replace('pause = sleep', 'pause = globalThis.step10454')
          .replace('pause=sleep', 'pause=globalThis.step10454'),
      );
    edit('live', (s) =>
      s.replace(
        'await checkpoint(',
        `
      const entry={claude:env.FAIL==='fewer'?7:8,collection_sha256:sha(readFileSync(join(root,'collection.json')))};
      json(join(root,'counts.json'),entry);
      json(join(root,'decision.json'),{...entry,decision:env.FAIL==='denied'?'stop':'continue'});
      await checkpoint(`,
      ),
    );
    const sw = join(root, 'sw');
    writeFileSync(sw, 'mock');
    const t0 = Math.floor(Date.now() / 1000);
    const result = spawnSync(process.execPath, [join(kit, 'live.mjs')], {
      env: {
        ...env,
        FAIL: fault,
        MIND_T0: String(t0),
        MIND_END: String(t0 + 18000),
        MIND_PHASE: phase,
        MIND_SWIN: sw,
        MIND_RUN: run,
        FOLLOW_DIR: join(root, 'ram'),
        LAMP_SSH: 'fake.invalid',
        MIND_BUS: '/tmp/kit/lamp-bus-lv',
        MIND_ROOT: '/run/bus',
      },
      timeout: 10000,
    });
    const read = (name) => readFileSync(join(run, name), 'utf8');
    const data = JSON.parse(read('collection.json'));
    assert.equal(result.status, code, data.reason ?? 'status');
    assert.equal(result.stdout.length, 0);
    if (!fault) assert.equal(result.stderr.length, 0);
    else {
      assert.match(String(result.stderr), /^refused /);
      assert.doesNotMatch(String(result.stderr), /discard-me|simulated|synthetic|\/Users/);
      if (fault === 'recorder')
        assert.match(
          String(result.stderr),
          /^refused start\/record_missing operation failed exit 66/,
        );
    }
    assert.equal(data.plays.length, count);
    assert.equal(read('started') + read('stopped'), '11');
    assert.equal(existsSync(join(run, 'began')), phase === 'paired');
    assert.equal(existsSync(join(run, 'restored')), phase === 'paired');
    assert(!read('collection.json').includes('synthetic'));
    if (fault === 'recorder') {
      assert.equal(data.startup, 'record_missing');
      assert.equal(data.reason, 'start');
      assert(!read('collection.json').includes('discard-me'));
      assert(!existsSync(join(run, 'judge.jsonl')));
    } else assert(!read('judge.jsonl').includes('discard-me'));
    if (!fault) {
      const rows = read('judge.jsonl')
        .trim()
        .split('\n')
        .map((x) => JSON.parse(x));
      assert.equal(rows.length, count);
      assert(rows.every((r) => r.completed && r.reply === 'synthetic reply'));
      assert(!read('numeric-stages.json').includes('discard-me'));
      if (phase === 'paired')
        for (const k of [2, 6])
          assert.equal(JSON.parse(read('through-' + k + '/collection.json')).plays.length, k * 10);
    }
  });
}

test('top-level refusal prints only the static check and source location', (t) => {
  const { code } = fixture(t);
  const r = spawnSync(process.execPath, [join(code, 'live.mjs')], {
    env: { ...process.env, MIND_PHASE: 'discard-me' },
  });
  assert.equal(r.status, 2);
  assert.match(String(r.stderr), /^refused live invalid phase live\.mjs:\d+\n$/);
});

// Exercise the real long scheduler, tap parser, state changes, manifests and
// recovery in a disposable kit, replacing only transport, devices and time.
for (const [fault, code, mode = 'claude'] of [
  ['', 0, 'codex'],
  ['', 0, 'before'],
  ['', 0, 'short'],
  ['', 1, 'partial'],
  ['', 0],
  ['restart', 1],
  ['recorder', 2],
  ['stop', 2],
  ['play', 1],
  ['snapshot', 1],
]) {
  const direct = mode === 'before',
    sealed = direct || mode === 'codex' || mode === 'partial';
  test('long simulation ' + mode + ' ' + (fault || 'complete'), (t) => {
    const { root, run, code: kit, env } = fixture(t);
    function change(name, transform) {
      const f = join(kit, name + '.mjs'),
        raw = readFileSync(f, 'utf8');
      const result = transform(raw);
      assert.notEqual(raw, result);
      writeFileSync(f, result);
    }
    const fake = mock
      .replace(
        'left:()=>1e7',
        'left:()=>' +
          (1800000000000 +
            (mode === 'partial' ? 8 : sealed ? 120 : mode === 'short' ? 195 : 310) * 60000) +
          '-t',
      )
      .replace(
        "if(last.startsWith('sudo -n cat '))return buf('{}');",
        `if(last.startsWith('sudo -n cat ')){
   if(process.env.FAIL==='snapshot')return buf('{}');
   return buf(JSON.stringify({topic:'voice/'+last.split('voice_').at(-1).split('.')[0],declaration:{}}));
  }`,
      )
      .replace(
        'globalThis.step10454=tick;',
        `globalThis.step10454=ms=>{
     tick(ms);
     if(fs.existsSync('restart-request.json')&&!fs.existsSync('restart-ready.json')){
       const {nonce}=JSON.parse(fs.readFileSync('restart-request.json'));
       fs.writeFileSync('restart-ready.json',JSON.stringify({nonce,ready:process.env.FAIL!=='restart'}));
     }
   };`,
      );
    change(
      'guard',
      (s) =>
        fake +
        "import assert from 'node:assert/strict'; import {randomBytes} from 'node:crypto';\n" +
        s.slice(s.indexOf('export const busHash')),
    );
    change(
      'clips',
      (s) =>
        s.slice(0, s.indexOf('export async function measure')) +
        'export async function measure(dir,bank){for(const c of bank){c.last=900;c.ms=1100;}}',
    );
    change(
      'extras',
      (s) =>
        s.slice(0, s.indexOf('export function extras(')) +
        "export function extras(dir,wake){return Object.keys(prompts).map(id=>({id,prompt:'sample test target',category:'memory',wake,target:wake}));}",
    );
    for (const name of ['itinerary', 'long', 'player', 'follow']) {
      change(name, (s) =>
        s
          .replaceAll('performance.now()', 'globalThis.clock10454()')
          .replaceAll('Date.now', 'globalThis.clock10454')
          .replace(/pause\s*=\s*sleep/g, 'pause = globalThis.step10454')
          .replaceAll('await sleep(', 'await globalThis.step10454('),
      );
    }
    const result = spawnSync(process.execPath, [join(kit, 'long.mjs')], {
      env: {
        ...env,
        FAIL: fault,
        MIND_T0: '1800000000',
        MIND_END: '1800018600',
        MIND_PHASE: direct ? 'before' : 'long',
        ...(!direct && {
          MIND_ARM: sealed ? 'codex' : 'claude',
          MIND_LIST: sealed ? 'sealed' : 'long',
        }),
        MIND_RUN: run,
        FOLLOW_DIR: join(root, 'ram'),
        MIND_BUS: '/tmp/kit/lamp-bus-lv',
        MIND_ROOT: '/run/bus',
        LAMP_SSH: 'fake.invalid',
      },
      timeout: 20000,
    });
    assert.equal(result.status, code, String(result.stderr));
    const read = (name) => readFileSync(join(run, name), 'utf8');
    const c = JSON.parse(read('collection.json'));
    assert.equal(c.code, code);
    if (fault === 'play' || !fault) assert.equal(JSON.parse(read('play-1.json')).position, 1);
    assert.equal(read('stopped'), '1');
    if (direct) {
      for (const k of ['began', 'restored']) assert(!existsSync(join(run, k)));
    } else assert.equal(read('restored'), '1');
    assert.equal(c.complete, code === 0);
    if (sealed) {
      assert.equal(c.arm, direct ? 'direct' : 'codex');
      assert.equal(c.phase, direct ? 'before' : 'long');
      assert.deepEqual(c.events, []);
      if (mode === 'partial') {
        assert.equal(c.reason, 'deadline');
        assert(c.plays.length > 0 && c.plays.length < 100);
      } else {
        assert.equal(c.plays.length, direct ? 10 : 100);
        assert(c.blocks.every((b) => b.ids.length === 10));
      }
      assert.equal(new Set(c.plays.map((x) => x.id)).size, c.plays.length);
      assert.equal(c.closed_blocks, c.blocks.length);
      assert.equal(c.segments, Math.ceil(c.blocks.length / 2));
      assert(!existsSync(join(run, 'segment-1/numeric-stages.json')));
      assert.deepEqual(JSON.parse(read('segment-1/collection.json')).plays, c.plays.slice(0, 20));
      return;
    }
    assert(!read('collection.json').includes('discard-me'));
    if (!fault) {
      assert.equal(c.events.filter((x) => x.kind === 'restart').length, 1);
      assert.deepEqual(
        c.events.filter((x) => x.kind === 'silence').map((x) => x.ms),
        [360000, 1200000, 3600000],
      );
      assert(c.blocks.every((x) => x.arm === 'claude'));
      assert.equal(c.closed_blocks, c.blocks.length);
      assert(c.plays.length > (mode === 'short' ? 55 : 200));
      const all = [];
      for (let n = 1; n <= c.segments; n++) {
        const seg = JSON.parse(read('segment-' + n + '/collection.json'));
        assert.equal(seg.segment, n);
        assert(JSON.parse(read('segment-' + n + '/child.json')).from === seg.blocks[0].start_ms);
        all.push(...seg.plays);
      }
      assert.deepEqual(all, c.plays);
      assert(!read('judge.jsonl').includes('discard-me'));
    }
  });
}
