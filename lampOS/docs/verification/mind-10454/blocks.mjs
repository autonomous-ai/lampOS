import assert from 'node:assert/strict';
import { arms, talk, looks } from './report.mjs';

// The outer holder owns staging, the lock, default-file recovery and the
// independent timer. Leave enough time to stop and verify before its cutoff.
export const stopReserve = 45000;
export const playBound = 54000;
export const checkBound = 60000;
export function plan(look = false) {
  return [
    ...arms.map((arm, i) => ({ arm, leg: 'talk', ids: talk, block: i + 1 })),
    ...(look
      ? arms.slice(0, 3).map((arm, i) => ({ arm, leg: 'look', ids: looks, block: i + 5 }))
      : []),
  ];
}

export async function series(g, io) {
  const blocks = [],
    plays = [],
    task_switch_ms = [];
  let attempted = false,
    stopped = false,
    complete = false,
    restored = false;
  let phase = 'preflight',
    reason = null,
    task = 'unmeasured',
    look = 'deferred';
  const requireTime = (ms) => assert(g.left() > ms + stopReserve && !g.uncertain());
  try {
    requireTime(checkBound + playBound);
    await io.preflight();
    phase = 'start';
    attempted = true;
    await io.start();
    let previous = 'autonomous';
    for (const spec of plan(true)) {
      const { arm, block, leg, ids } = spec;
      if (block === 5) {
        phase = 'look';
        if (
          g.left() < 3 * (playBound * 5 + checkBound + 15000) + stopReserve ||
          !(await io.lookReady())
        )
          break;
        look = 'started';
      }
      requireTime(checkBound + playBound);
      phase = 'switch';
      const receipt = await io.select(previous, arm);
      previous = arm;
      assert(receipt.arm === arm && Number.isFinite(receipt.switch_ms) && receipt.switch_ms >= 0);
      phase = 'check';
      const check_ms = await io.clock();
      await io.check(block);
      phase = 'play';
      requireTime(playBound);
      const start_ms = await io.clock();
      const b = { arm, block, leg, switch_ms: receipt.switch_ms, check_ms, start_ms };
      const batch = await io.play(spec);
      b.end_ms = await io.clock();
      assert(b.end_ms > start_ms && batch.length <= ids.length);
      for (const [i, p] of batch.entries()) assert(p.id === ids[i] && p.block === block);
      blocks.push(b);
      plays.push(...batch);
      io.record({ blocks, plays });
      assert(batch.length === ids.length);
      if (block === 4) {
        complete = true;
        phase = 'task';
        if (g.left() > stopReserve + 180000 && (await io.taskReady())) {
          const to = await io.select(previous, 'claude');
          assert(to.arm === 'claude');
          task_switch_ms.push(to.switch_ms);
          task = await io.task();
          const back = await io.select('claude', 'autonomous');
          assert(back.arm === 'autonomous');
          task_switch_ms.push(back.switch_ms);
          io.record({ blocks, plays, task, task_switch_ms });
        }
      }
      if (block === 7) look = 'complete';
    }
  } catch {
    reason = phase;
  } finally {
    if (attempted) {
      try {
        await io.stop();
        stopped = true;
      } catch {
        reason ??= 'stop';
      }
      try {
        await io.restore();
        restored = true;
      } catch {
        reason ??= 'restore';
      }
    }
  }
  const uncertain = reason === 'start' || g.uncertain() || (attempted && (!stopped || !restored));
  return {
    code: uncertain ? 2 : complete && !reason ? 0 : 1,
    reason,
    blocks,
    plays,
    task,
    task_switch_ms,
    look,
    complete,
  };
}

// The pinned reader accepts events up to 25 s past the last clip. A new
// warm check inside that interval would look like another answer to A14.
export async function closeWindow(g, clock, end, pause) {
  const boundary = Math.ceil(Number(end) * 1000) + 25001;
  assert(Number.isSafeInteger(boundary));
  let left = boundary - (await clock());
  assert(left <= 25001);
  if (left <= 0) return;
  while (left > 0) {
    assert(!g.uncertain() && g.left() > stopReserve + left);
    const step = Math.min(left, 250);
    await pause(step);
    left -= step;
  }
  assert(!g.uncertain() && (await clock()) >= boundary);
}
