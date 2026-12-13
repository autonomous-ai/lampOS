// Run a disposable copy against a local fake SSH program. No live override
// exists for the recorder, WAV inventory or stage reader.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { readFileSync, writeFileSync, mkdirSync, mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { v2, sha, pcm } from './clips.mjs';
import { talk } from './report.mjs';

function fixture(t) {
  const root = mkdtempSync(join(tmpdir(), 'card-test-'));
  t.after(() => rmSync(root, { recursive: true }));
  const run = join(root, 'run'),
    kit = join(root, 'kit'),
    ram = join(root, 'ram');
  for (const d of [run, kit, ram, join(run, 'clips')]) mkdirSync(d, { mode: 0o700 });
  const put = (name, data) => writeFileSync(join(run, name), data, { mode: 0o700 });
  const inv = ['scene_index\twav\tpcm_sha256'];
  const rows = ['n\tid\tfile\tlevel'];
  for (const [i, id] of talk.entries()) {
    const b = Buffer.alloc(44 + 32000);
    Buffer.from(
      '524946460000000057415645666d74201000000001000100803e0000007d00000200100064617461007d0000',
      'hex',
    ).copy(b);
    b.writeUInt32LE(b.length - 8, 4);
    b.fill(10 + i, 44);
    put('clips/' + id + '.wav', b);
    inv.push([i + 1, id + '.wav', pcm(b)].join('\t'));
    rows.push([i + 1, id, 'clips/' + id + '.wav', 1].join('\t'));
  }
  const inventory = inv.join('\n') + '\n';
  put('scene-a-inventory.tsv', inventory);
  put('live-playlist.tsv', rows.join('\n') + '\n');
  put('stage-reader', 'mock');
  put('live_follow.py', 'mock');
  const here = fileURLToPath(new URL('.', import.meta.url));
  for (const f of readdirSync(here).filter((f) => f.endsWith('.mjs') && !f.endsWith('.test.mjs'))) {
    const source = readFileSync(join(here, f), 'utf8')
      .replace(v2, sha(inventory))
      .replace('71faa1ee31b8e505d296dfc26044e260f66bf1b7b03a452d6ff682e081bc51ac', sha('mock'))
      .replace(/g\.run\(\s*['"]ssh['"]/, 'g.run(' + JSON.stringify(join(root, 'mock-ssh')));
    if (f === 'guard.mjs') assert(source.includes(join(root, 'mock-ssh')));
    writeFileSync(join(kit, f), source);
  }
  const pre = '#!' + process.execPath + '\nconst fs=require("node:fs"), e=process.env;\n';
  const player =
    pre +
    String.raw`
fs.appendFileSync('runs',e.SEG+'\n');
if(e.SEG===e.FAIL)process.exit(1);
fs.writeFileSync('receipt-'+e.SEG+'.txt','check_answered=yes\n');
if(e.ONLY==='check')process.exit(0);
if(e.START!=='1'||e.END!=='15')process.exit(1);
const t=Number(fs.readFileSync('clock','utf8'));
const lines=['n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns'];
for(let i=0;i<15;i++){
 const ms=t+1000+i*40000;
 lines.push([i+1,'A'+i,ms+'000000',(ms+1000)+'000000',0].join('\t'));
}
fs.writeFileSync('plays-'+e.SEG+'.tsv',lines.join('\n')+'\n');
`;
  put('live-play.sh', player);
  const remote =
    pre +
    String.raw`
const cmd=process.argv.at(-1),s=fs.readFileSync(0,'utf8');
if(cmd.startsWith('systemctl'))console.log('a'.repeat(32));
else if(cmd==='date +%s%3N'){
 const at=Number(fs.existsSync('clock')?fs.readFileSync('clock','utf8'):1800000000000)+610000;
 fs.writeFileSync('clock',String(at));console.log(at);
}
else if(cmd==='sh -s' && s.includes('pkill')){
 fs.writeFileSync('stopped','1');if(e.FAIL==='stop')process.exit(1);
}
else if(cmd==='sh -s' && s.includes('record '))fs.writeFileSync('started','1');
else if(cmd.includes('lampos sh -s') && s.includes('targets'))console.log('true');
else if(cmd.includes('lampos sh -s') && s.includes('rmdir'))fs.writeFileSync('restored','1');
else if(cmd.includes('lampos sh -s') && s.includes('engine-default.json')){}
else if(cmd.startsWith('cat '))console.log('{}');
else if(cmd.startsWith('sudo -n python3'))console.log('{"a":{"turn":1,"decided_at_us":2,"text":"discard-me"}}');
else if(cmd.startsWith('sudo -n journalctl'))console.log(JSON.stringify({_SYSTEMD_INVOCATION_ID:'a'.repeat(32),__REALTIME_TIMESTAMP:'1800000000000000',MESSAGE:'lamp-voice second: loopback chat answered'}));
else process.exit(1);
`;
  writeFileSync(join(root, 'mock-ssh'), remote, { mode: 0o700 });
  const t0 = Math.floor(Date.now() / 1000);
  const env = {
    PATH: process.env.PATH,
    HOME: root,
    GIT_DIR: execFileSync('git', ['rev-parse', '--absolute-git-dir'], {
      cwd: here,
      encoding: 'utf8',
    }).trim(),
    LAMP_SSH: 'fake.invalid',
    MIND_RUN: run,
    FOLLOW_DIR: ram,
    MIND_T0: String(t0),
    MIND_END: String(t0 + 4200),
    MIND_SWIN: join(run, 'stage-reader'),
    MIND_PLAYER_SHA: sha(player),
    MIND_FOLLOW_SHA: sha('mock'),
    MIND_BUS: '/tmp/kit/lamp-bus-lv',
    MIND_ROOT: '/run/bus',
    MIND_RULE: 'test',
  };
  return {
    run,
    invoke: (FAIL) =>
      spawnSync(process.execPath, [join(kit, 'live.mjs')], {
        env: { ...env, FAIL },
        timeout: 20000,
      }),
  };
}

for (const [fault, code, n] of [
  ['', 0, 60],
  ['b2', 1, 15],
  ['stop', 2, 60],
])
  test('child outcome ' + code + ' under a mock holder', (t) => {
    const { run, invoke } = fixture(t);
    const r = invoke(fault);
    assert.equal(r.status, code);
    assert.equal(r.stdout.length + r.stderr.length, 0);
    const read = (f) => readFileSync(join(run, f), 'utf8');
    assert.equal(read('started') + read('stopped') + read('restored'), '111');
    assert.equal(JSON.parse(read('collection.json')).plays.length, n);
    if (code === 0) assert(!read('numeric-stages.json').includes('discard-me'));
  });
