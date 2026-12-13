import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { existsSync, lstatSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { performance } from 'node:perf_hooks';

const minute = 60000;
export const reserve = 10 * minute;
// 86 quiet minutes + 45 groups at 95 seconds + five for restart,
// rounded up with room to close the receipts. Reject late starts.
export const minimum = 165 * minute;
export function publish(path, value) {
  const tmp = path + '.' + randomBytes(12).toString('hex');
  writeFileSync(tmp, JSON.stringify(value) + '\n', { flag: 'wx', mode: 0o600 });
  assert(!existsSync(path));
  renameSync(tmp, path);
}

export async function restart(dir, check, now = () => performance.now(), pause = sleep) {
  const request = join(dir, 'restart-request.json'),
    ready = join(dir, 'restart-ready.json');
  assert(!existsSync(ready));
  const nonce = randomBytes(16).toString('hex');
  const deadline = now() + 300000;
  check();
  publish(request, { nonce });
  for (;;) {
    check();
    assert(now() < deadline);
    if (existsSync(ready)) {
      const st = lstatSync(ready);
      assert(st.isFile() && st.size <= 1024 && st.nlink === 1);
      assert.deepEqual(JSON.parse(readFileSync(ready, 'utf8')), { nonce, ready: true });
      return;
    }
    await pause(250);
  }
}

// Spend surplus time on the sealed loop, preserving space for every
// required leg even on a late start. The holder owns the hard deadline.
export async function itinerary(io, ids) {
  assert(ids.length === 100);
  const budget = io.left() - reserve;
  const remaining = () => io.left() - reserve;
  const elapsed = () => budget - remaining();
  assert(budget >= minimum, 'too late for mandatory legs');
  // Short sessions spend nothing on repeats until all three probes finish.
  // For longer sessions reserve two minutes per outstanding group,
  // including the optional one about to start, plus restart and collection.
  const fill = async (fraction, quiet, groups, restartMinutes) => {
    if (budget < 225 * minute) return;
    const keep = (quiet + 2 * (groups + 1) + restartMinutes + 3) * minute;
    await loop(Math.min(budget * fraction, budget - keep));
  };
  let cursor = 0,
    epoch = 1;
  const play = async (id, leg) => {
    assert(remaining() > 2 * minute);
    await io.play({ id, leg, epoch });
  };
  const loop = async (until) => {
    while (elapsed() < until && remaining() > 2 * minute)
      await play(ids[cursor++ % ids.length], 'loop');
  };
  const silence = async (minutes, index) => {
    assert(remaining() > (minutes + 2) * minute);
    await io.flush();
    await io.silence(minutes * minute);
    await play(ids[index], 'silence-' + minutes);
  };
  const many = async (prefix, leg, from, to) => {
    for (let i = from; i < to; i++) await play(prefix + i, leg);
  };
  await many('tell', 'teach', 0, 10);
  await silence(6, 0);
  await fill(0.18, 80, 34, 5);
  await many('story', 'interrupt', 0, 5);
  await silence(20, 1);
  await fill(0.45, 60, 28, 5);
  await play('correct', 'change');
  await play('forget', 'change');
  await many('ask', 'recall-before', 0, 10);
  await io.flush();
  await io.restart();
  epoch = 2;
  await many('ask', 'recall-after', 0, 10);
  await many('story', 'interrupt', 5, 10);
  await fill(0.68, 60, 1, 0);
  await silence(60, 2);
  await loop(budget - 2 * minute);
  await io.flush();
}
