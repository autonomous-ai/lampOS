import { readFileSync, statSync, existsSync, realpathSync } from 'node:fs';
import { join } from 'node:path';
import assert from 'node:assert/strict';
import { sha, table, checkClips, endpoints } from './clips.mjs';
import { talk, looks } from './report.mjs';
import { playBound, checkBound, stopReserve } from './blocks.mjs';

const taskIds = ['T0', 'T1'];
const read = (file) => readFileSync(file, 'utf8');
export function range(rows, ids) {
  const first = rows.findIndex((r) => r.id === ids[0]);
  assert(first >= 0);
  for (const [i, id] of ids.entries()) {
    const r = rows[first + i];
    assert(r.id === id && Number(r.n) === first + i + 1);
    assert(r.file === 'clips/' + id + '.wav' || r.file === './clips/' + id + '.wav');
    assert(Number.isFinite(+r.level) && +r.level > 0);
  }
  return { start: first + 1, end: first + ids.length };
}

export function player(g, dir, reader, env) {
  const playlist = join(dir, 'live-playlist.tsv');
  const source = read(playlist);
  const rows = table(source, ['n', 'id', 'file', 'level']);
  const clips = {};
  const rule = env.MIND_RULE;
  assert(/^[A-Za-z0-9_-]{1,40}$/.test(rule ?? ''));
  assert(realpathSync(dir) === realpathSync(process.cwd()));
  const pins = [
    ['live-play.sh', env.MIND_PLAYER_SHA],
    ['live_follow.py', env.MIND_FOLLOW_SHA],
  ];
  function validate() {
    assert.equal(read(playlist), source);
    for (const [file, digest] of pins) assert(sha(readFileSync(file)) === digest);
  }
  function bank(leg, ids, file) {
    range(rows, ids);
    clips[leg] = checkClips(dir, reader, ids, join(dir, file), leg);
  }
  async function play(seg, ids, leg) {
    assert(/^[wbt][1-9]$/.test(seg));
    validate();
    for (const f of [
      'plays-' + seg + '.tsv',
      'receipt-' + seg + '.txt',
      'follow-' + seg + '.tsv',
      'not-played-' + seg + '.tsv',
    ])
      assert(!existsSync(f));
    const deadline = new Date(Date.now() + g.left() - stopReserve - playBound);
    const endBy = [deadline.getHours(), deadline.getMinutes()]
      .map((n) => String(n).padStart(2, '0'))
      .join(':');
    const vars = { ...env, RULE: rule, SEG: seg, END_BY: endBy };
    for (const k of ['ONLY', 'START', 'END']) delete vars[k];
    if (!ids) vars.ONLY = 'check';
    else {
      const { start, end } = range(rows, ids);
      for (const id of ids) {
        const clip = clips[leg].find((c) => c.id === id);
        assert.equal(sha(readFileSync(join(dir, 'clips', id + '.wav'))), clip.sha256);
      }
      vars.START = String(start);
      vars.END = String(end);
    }
    await g.run('./live-play.sh', [], {
      env: vars,
      timeout: ids ? ids.length * playBound + 15000 : checkBound,
    });
    const receipt = read('receipt-' + seg + '.txt');
    if (!ids) {
      assert(/^check_answered=yes$/m.test(receipt));
      return;
    }
    return read('plays-' + seg + '.tsv');
  }
  return {
    verify() {
      validate();
      assert(statSync(dir).isDirectory() && (statSync(dir).mode & 0o077) === 0);
      bank('talk', talk, 'scene-a-inventory.tsv');
    },
    check: (block) => play('w' + block),
    async play({ block, leg, ids }) {
      const raw = await play('b' + block, ids, leg);
      return endpoints(raw, clips[leg], block);
    },
    ready(leg) {
      if (!existsSync(leg + '.tsv')) return false;
      assert(['task', 'look'].includes(leg));
      bank(leg, leg === 'task' ? taskIds : looks, leg + '.tsv');
      return true;
    },
    async task(step) {
      const i = step === 'ask' ? 0 : 1;
      const raw = await play('t' + (i + 1), [taskIds[i]], 'task');
      assert(endpoints(raw, [clips.task[i]], 0).length === 1);
    },
  };
}
