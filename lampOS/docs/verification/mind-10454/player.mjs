import assert from 'node:assert/strict';
import { performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';
import { openSync, writeSync, closeSync } from 'node:fs';
import { inventory, measure, verifyFile } from './clips.mjs';
import { tracker, watch } from './follow.mjs';
import { stopReserve } from './blocks.mjs';

// Handshake before measuring, so SSH setup does not enter the offset.
export async function offset(ssh, now = Date.now) {
  const samples = [];
  let start;
  await ssh('echo ready; for i in 1 2 3; do read -r x || exit 1; date +%s%3N; done', {
    interactive: true,
    onLine: (line, stdin) => {
      const end = now();
      if (start === undefined) assert(line === 'ready');
      else {
        assert(/^\d{13}$/.test(line) && end >= start);
        samples.push({ offset_ms: Number(line) - (start + end) / 2, rtt_ms: end - start });
      }
      if (samples.length === 3) stdin.end();
      else {
        start = now();
        stdin.write('x\n');
      }
    },
  });
  assert(samples.length === 3);
  const best = samples.sort((a, b) => a.rtt_ms - b.rtt_ms)[0];
  assert(best.rtt_ms <= 200);
  return best;
}
export function driver(
  g,
  track,
  play,
  clock,
  now = () => performance.now(),
  wall = Date.now,
  pause = sleep,
) {
  const safe = () => {
    assert(!g.uncertain() && g.left() > stopReserve);
    track.safe();
  };
  async function wait(test, ms) {
    const until = now() + ms;
    while (true) {
      safe();
      if (test()) return true;
      if (now() >= until) return false;
      await pause(Math.min(100, until - now()));
    }
  }
  async function reply(since, ms) {
    if (!(await wait(() => track.last() >= since, ms))) return 'silent';
    return (await wait(() => track.resting(1500), ms)) ? 'rested' : 'rest_timeout';
  }
  async function run(c) {
    const began = now();
    const idle = () => track.idle();
    await wait(
      () => idle() && track.empty() && (track.last() < began || now() - track.last() >= 22000),
      Infinity,
    );
    safe();
    const wake = now();
    await play(c.wake);
    const waits = { wake: await reply(wake - 500, 15000) };
    if (c.context) {
      if (!(await wait(idle, 60000))) return { waits, skip: 'context_busy' };
      const context = now();
      await play(c.context);
      waits.context = await reply(context - 500, 60000);
    }
    if (!(await wait(idle, 60000))) return { waits, skip: 'target_busy' };
    track.prime(c.prompt);
    const sync = await clock();
    safe();
    if (!idle()) return { waits, skip: 'target_busy' };
    track.begin();
    const at = now(),
      start = wall();
    await play(c.target);
    const end = wall();
    assert(end > start && Math.abs(end - start - (now() - at)) < 100);
    waits.target = await reply(at - 100, 60000);
    const ended = now(),
      replyEnd = wall();
    const tools = c.category === 'tools';
    const after = tools ? await clock() : null;

    // Preserve the full native scoring window even for a very short response.
    waits.gap = await wait(
      () => now() - Math.max(ended, track.last()) >= 22000 && wall() - end >= 25001,
      82000,
    );
    let evidence = {};
    if (tools) {
      safe();
      const skew = Math.abs(replyEnd - start - (ended - at));
      const drift = Math.abs(after.offset_ms - sync.offset_ms);
      evidence = {
        target_start_ms: Math.round(start + sync.offset_ms),
        reply_wait_end_ms: Math.round(replyEnd + after.offset_ms),
        uncertainty_ms: Math.ceil(2 + skew + drift + Math.max(sync.rtt_ms, after.rtt_ms) / 2),
        heard_requests: track.requests(),
        tap_continuous: track.identified() && waits.gap && skew < 100 && drift <= 200,
      };
    }
    return {
      ...evidence,
      waits,
      heard: track.finish(),
      mac_ms: start,
      ...sync,
      start: ((start + sync.offset_ms) / 1000).toFixed(6),
      end: ((end + sync.offset_ms) / 1000).toFixed(6),
      last: c.last,
      length_differs: Math.abs(end - start - c.ms) > 100,
    };
  }
  return { run, initial: () => wait(() => track.resting(45000), Infinity) };
}

export function player(g, dir, reader, env, rec) {
  const bank = inventory(env);
  const track = tracker();
  let finish, fd;
  const d = driver(
    g,
    track,
    async (clip) => {
      verifyFile(clip);
      track.safe();
      await g.run('/usr/bin/afplay', ['-v', '1.0', clip.file], { timeout: 60000 });
    },
    () => offset(rec.ssh),
  );
  return {
    ids: bank.map((c) => c.id),
    verify: async () => measure(dir, bank, reader, g),
    async start() {
      fd = openSync('judge.jsonl', 'wx', 0o600);
      finish = watch(g, rec, track);
      for (let i = 0; i < 150 && !track.ready(); i++) {
        assert(!g.uncertain(), 'tap stream unavailable');
        await sleep(100);
      }
      assert(track.ready(), 'tap readiness timeout');
      track.safe();
      await d.initial();
    },
    async stop() {
      try {
        if (finish) await finish();
        else await rec.stop();
      } finally {
        if (fd !== undefined) closeSync(fd);
      }
    },
    check: () => track.safe(),
    async play({ block, arm, ids }, stable) {
      const batch = [];
      for (const id of ids) {
        await stable();
        const c = bank.find((c) => c.id === id);
        const { heard = { request: null, completed: false, reply: null }, ...result } =
          await d.run(c);
        const { category } = c;
        const { follow_on_requests = [], ...answer } = heard;
        const row = { block, arm, id, category, ...answer };
        const bytes = Buffer.from(JSON.stringify(row) + '\n');
        assert.equal(writeSync(fd, bytes), bytes.length);
        batch.push({
          block,
          id,
          category,
          target_request: heard.request,
          follow_on_requests,
          completed: heard.completed,
          ...result,
        });
      }
      return batch;
    },
  };
}
