import assert from 'node:assert/strict';
export const arms = ['autonomous', 'claude'];
export const phases = ['before', 'paired', 'after'];
export const stopReserve = 45000;
export const playBound = 54000;
export const checkBound = 60000;

export function plan(phase, ids) {
  assert(phases.includes(phase));
  assert(ids.length === 100 && new Set(ids).size === 100);
  const paired = phase === 'paired';
  return Array.from({ length: paired ? 20 : 1 }, (_, i) => {
    const first = 10 * Math.floor(i / 2);
    return {
      block: i + 1,
      arm: paired ? arms[i % 2] : 'direct',
      ids: ids.slice(first, first + 10),
    };
  });
}
export async function series(g, io, phase, ids) {
  const specs = plan(phase, ids);
  const blocks = [],
    plays = [];
  let attempted = false,
    stopped = false,
    restored = false,
    complete = false;
  let step = 'preflight',
    reason = null;
  const requireTime = (ms) => assert(g.left() > ms + stopReserve && !g.uncertain());
  try {
    requireTime(checkBound + playBound);
    await io.preflight();
    step = 'start';
    attempted = true;
    await io.start();
    let previous = 'autonomous';
    for (const spec of specs) {
      const { block, arm, ids } = spec;
      requireTime(checkBound + playBound);
      step = 'switch';
      const receipt = await io.select(previous, arm);
      previous = arm;
      assert(receipt.arm === arm && Number.isFinite(receipt.switch_ms) && receipt.switch_ms >= 0);
      step = 'check';
      const check_ms = await io.clock();
      await io.check(block);
      step = 'play';
      requireTime(playBound);
      const start_ms = await io.clock();
      const batch = await io.play(spec);
      const end_ms = await io.clock();
      assert(check_ms < start_ms && end_ms > start_ms && batch.length <= 10);
      for (const [i, p] of batch.entries()) assert(p.id === ids[i] && p.block === block);
      blocks.push({ ...spec, switch_ms: receipt.switch_ms, check_ms, start_ms, end_ms });
      plays.push(...batch);
      io.record({ phase, blocks, plays });
      assert(batch.length === 10);
      if (phase === 'paired' && block % 2 === 0 && block < 20) {
        step = 'snapshot';
        await io.snapshot({ phase, blocks, plays, complete: false, reason: null });
      }
    }
    complete = true;
  } catch (error) {
    reason = step;
    io.refused?.(step, error);
  } finally {
    if (attempted) {
      try {
        await io.stop();
        stopped = true;
      } catch (error) {
        reason ??= 'stop';
        io.refused?.('stop', error);
      }
      try {
        await io.restore();
        restored = true;
      } catch (error) {
        reason ??= 'restore';
        io.refused?.('restore', error);
      }
    }
  }
  const uncertain = reason === 'start' || g.uncertain() || (attempted && (!stopped || !restored));
  return {
    code: uncertain ? 2 : complete && !reason ? 0 : 1,
    phase,
    reason,
    blocks,
    plays,
    complete,
  };
}

// The pinned reader accepts events up to 25 s past the last clip. A new
// warm check inside that interval would look like another answer to the final question.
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
