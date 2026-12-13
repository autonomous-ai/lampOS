#!/usr/bin/env node
// Holder child for one locked Claude run. Only the holder touches the adapter.
import assert from 'node:assert/strict';
import { writeFileSync, mkdirSync, realpathSync, statSync, readdirSync } from 'node:fs';
import { join, isAbsolute } from 'node:path';
import { performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';
import { guard, recorder } from './guard.mjs';
import { choice } from './choice.mjs';
import { tasks } from './tasks.mjs';
import { player } from './player.mjs';
import { inventory } from './clips.mjs';
import { extras } from './extras.mjs';
import { prepare } from './scorer.mjs';
import { markers } from './report.mjs';
import { itinerary, publish, reserve, restart } from './itinerary.mjs';

process.umask(0o077);
process.exitCode = 2;
const env = process.env;
let step = 'setup';
function refused(error) {
  const code = Number.isInteger(error?.exitStatus) ? error.exitStatus : 'check';
  const at = error?.stack?.match(
    /\/(long|itinerary|guard|player|extras|clips|follow|choice|tasks|report)\.mjs:(\d+):\d+\)?$/m,
  );
  console.error('refused ' + step + ' ' + code + (at ? ' ' + at[1] + '.mjs:' + at[2] : ''));
}
async function main() {
  assert(env.MIND_PHASE === 'long');
  const g = guard(Number(env.MIND_T0), Number(env.MIND_END), true);
  for (const s of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(s, g.abort);
  assert(
    isAbsolute(env.MIND_RUN) &&
      isAbsolute(env.FOLLOW_DIR) &&
      statSync(env.FOLLOW_DIR).isDirectory(),
  );
  const dir = realpathSync(env.MIND_RUN);
  assert((statSync(dir).mode & 0o077) === 0 && !readdirSync(dir).length);
  process.chdir(dir);
  const bank = inventory(env),
    ids = bank.map((c) => c.id);
  const extra = extras(env.MIND_EXTRA, bank[0].wake);
  assert(new Set([...ids, ...extra.map((c) => c.id)]).size === 142);
  const rec = recorder(g, env);
  const output = async (cmd, opts = {}) =>
    String(await rec.ssh(cmd, { capture: true, ...opts })).trim();
  const invocation = async (unit) => {
    const v = await output('systemctl show lamp-' + unit + '.service -p InvocationID --value');
    assert(/^[a-f0-9]{32}$/.test(v));
    return v;
  };
  const clock = async () => {
    const s = await output('date +%s%3N');
    assert(/^\d{13}$/.test(s));
    return Number(s);
  };
  const tid = await invocation('tasks'),
    vid = await invocation('voice');
  const select = choice(rec.ssh, tid);
  const stable = async () => {
    await select.check('claude');
    assert.equal(await invocation('voice'), vid);
  };
  // Give the player a separate cutoff. Recorder shutdown retains the reserve.
  const playback = {
    ...g,
    left: () => g.left() - reserve,
    run: (cmd, args, opts) => {
      if (cmd === '/usr/bin/afplay') assert(g.left() > reserve + opts.timeout);
      return g.run(cmd, args, opts);
    },
  };
  const p = player(playback, dir, prepare(dir), env, rec, [...bank, ...extra]);
  step = 'preflight';
  await p.verify();
  await select.check('autonomous');
  await tasks(rec.ssh).hermes();
  const child = {
    phase: 'long',
    tid,
    vid,
    from: await clock(),
    ns: rec.ns,
    tap_name: rec.tapName,
    mark: select.mark,
  };
  publish('child.json', child);
  const blocks = [],
    plays = [],
    events = [],
    receipts = [];
  let reason = null,
    segment = 0,
    first = 0,
    opened = 0,
    stopped = false,
    restored = false;
  const check = () => {
    assert(!g.uncertain() && g.left() > reserve);
    p.check();
  };
  // Collect markers while this target is still in the journal. A grep
  // with no rows returns 1 on some systemd versions. Never infer a route.
  async function capture(from, to) {
    let journal;
    try {
      journal = await output(
        'sudo -n journalctl --no-pager -q -u lamp-voice.service _SYSTEMD_INVOCATION_ID=' +
          vid +
          ' --since=@' +
          Math.floor(from / 1000) +
          ' --until=@' +
          Math.ceil(to / 1000) +
          " -o json --output-fields=MESSAGE,_SYSTEMD_INVOCATION_ID --grep='^lamp-voice second: loopback chat (answered|fallback [0-9]+)$'",
        { timeout: 20000 },
      );
    } catch (e) {
      if (e?.exitStatus !== 1) throw e;
      return false;
    }
    const rows = markers(journal, vid).filter((v) => v.at >= from && v.at < to);
    receipts.push(...rows);
    return rows.length > 0;
  }
  const snapshot = async () => {
    if (first === blocks.length) return;
    step = 'snapshot';
    await stable();
    const part = blocks.slice(first),
      from = part[0].start_ms,
      to = part.at(-1).end_ms;
    const root = 'segment-' + ++segment;
    mkdirSync(root, { mode: 0o700 });
    publish(join(root, 'child.json'), { ...child, from });
    mkdirSync(join(root, 'bus'));
    for (const topic of ['turn', 'timing', 'playout']) {
      const data = await rec.pull(topic);
      assert(data.length < 199 * 1024 * 1024);
      const last = data.lastIndexOf(10);
      assert(last > 0);
      const lines = data.subarray(0, last).toString().split('\n');
      const rows = lines.filter((line, i) => {
        const row = JSON.parse(line);
        if (i === 0) {
          assert(row.declaration && row.topic === 'voice/' + topic);
          return true;
        }
        const h = row.header;
        assert(h.topic === 'voice/' + topic && Number.isSafeInteger(h.at_unix_ms));
        return h.at_unix_ms >= from && h.at_unix_ms < to;
      });
      writeFileSync(join(root, 'bus', 'voice_' + topic + '.jsonl'), rows.join('\n') + '\n', {
        flag: 'wx',
        mode: 0o600,
      });
    }
    publish(
      join(root, 'voice.json'),
      receipts.filter((v) => v.at >= from && v.at < to),
    );
    await stable();
    check();
    publish(join(root, 'collection.json'), {
      phase: 'long',
      segment,
      blocks: part,
      plays: plays.filter((x) => x.block > first),
      complete: true,
      reason: null,
    });
    first = blocks.length;
  };
  try {
    step = 'start';
    assert(g.left() > reserve + 150 * 60000);
    await select.begin();
    await select.select('autonomous', 'claude');
    await stable();
    await rec.start();
    await p.start();
    await itinerary(
      {
        left: g.left,
        async play({ id, leg, epoch }) {
          step = 'play';
          check();
          if (first === blocks.length) opened = performance.now();
          const block = blocks.length + 1,
            arm = 'claude';
          await stable();
          if (block % 10 === 1) await tasks(rec.ssh).hermes();
          const start_ms = await clock();
          const batch = await p.play(
            { block, arm, ids: [id], interrupt: leg === 'interrupt' },
            check,
          );
          const end_ms = await clock();
          assert(end_ms > start_ms);
          step = 'markers';
          const captured = await capture(start_ms, end_ms);
          blocks.push({
            block,
            arm,
            ids: batch.map((x) => x.id),
            start_ms,
            end_ms,
            leg,
            epoch,
            captured,
          });
          for (const x of batch) plays.push({ ...x, position: plays.length + 1, leg, epoch });
          publish('progress-' + block + '.json', {
            block,
            leg,
            epoch,
            plays: plays.length,
            captured,
          });
          if (performance.now() - opened >= 45 * 60000) await snapshot();
        },
        flush: snapshot,
        async silence(ms) {
          step = 'silence';
          check();
          const before = p.activity(),
            from = await clock(),
            start = performance.now();
          while (performance.now() - start < ms) {
            check();
            await sleep(Math.min(500, ms - (performance.now() - start)));
          }
          check();
          events.push({
            kind: 'silence',
            ms,
            from,
            to: await clock(),
            quiet: before.every((x, i) => x === p.activity()[i]),
          });
          publish('silence-' + ms + '.json', events.at(-1));
        },
        async restart() {
          step = 'restart';
          check();
          await stable();
          const from = await clock();
          await restart(dir, check);
          await stable();
          await tasks(rec.ssh).hermes();
          events.push({ kind: 'restart', from, to: await clock() });
        },
      },
      ids,
    );
  } catch (error) {
    reason = step;
    refused(error);
  } finally {
    try {
      step = 'stop';
      await p.stop();
      stopped = true;
    } catch (error) {
      reason ??= step;
      refused(error);
    }
    try {
      step = 'restore';
      await select.restore();
      restored = true;
    } catch (error) {
      reason ??= step;
      refused(error);
    }
  }
  step = 'receipt';
  const code = !stopped || !restored || g.uncertain() || reason === 'start' ? 2 : reason ? 1 : 0;
  publish('collection.json', {
    phase: 'long',
    blocks,
    plays,
    events,
    segments: segment,
    closed_blocks: first,
    reason,
    code,
    complete: code === 0,
  });
  return code;
}
try {
  process.exitCode = await main();
} catch (error) {
  refused(error);
}
