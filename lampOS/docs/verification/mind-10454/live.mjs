#!/usr/bin/env node
// The holder invokes this child only after acquiring the lock, arming
// independent recovery and checking the staged voice and adapter.
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, statSync, writeFileSync, realpathSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { checkpoint } from './gate.mjs';
import { guard, recorder } from './guard.mjs';
import { setTimeout as pause } from 'node:timers/promises';
import { series, closeWindow } from './blocks.mjs';
import { prepare, stagesOf } from './scorer.mjs';
import { markers } from './report.mjs';
import { choice } from './choice.mjs';
import { tasks } from './tasks.mjs';
import { player } from './player.mjs';
import { sha } from './clips.mjs';

process.umask(0o077);
process.exitCode = 2;
const env = process.env;
const put = (name, data) => writeFileSync(name, data, { flag: 'wx', mode: 0o600 });
const json = (name, obj) => put(name, JSON.stringify(obj) + '\n');
const swinHash = '71faa1ee31b8e505d296dfc26044e260f66bf1b7b03a452d6ff682e081bc51ac';
const interrupt = ['SIGINT', 'SIGTERM', 'SIGHUP'];
// Node assertion diffs and child errors may contain private values.
const messages = new Set([
  'checkpoint capture',
  'tap stop',
  'tap stream unavailable',
  'tap readiness timeout',
  'invalid phase',
  'voice invocation changed',
  'invalid clock sample',
  'insufficient time',
  'child',
]);
function refused(step, error) {
  const location = error?.stack?.match(
    /\/(live|blocks|player|follow|guard|choice|tasks|gate|clips|report|scorer)\.mjs:(\d+):\d+\)?$/m,
  );
  const where = location ? ' ' + location[1] + '.mjs:' + location[2] : '';
  const status = Number.isInteger(error?.exitStatus) ? ' exit ' + error.exitStatus : '';
  const message = messages.has(error?.message)
    ? error.message
    : error?.code === 'ERR_ASSERTION'
      ? 'assertion failed'
      : error instanceof SyntaxError
        ? 'invalid input'
        : ['EACCES', 'EEXIST', 'ENOENT', 'EPERM'].includes(error?.code)
          ? error.code
          : 'operation failed';
  console.error('refused ' + step + ' ' + message + status + where);
}
async function main() {
  const phase = env.MIND_PHASE;
  assert(['before', 'paired', 'after'].includes(phase), 'invalid phase');
  const paired = phase === 'paired';
  const g = guard(Number(env.MIND_T0), Number(env.MIND_END));
  for (const signal of interrupt) process.on(signal, g.abort);
  for (const path of [env.MIND_RUN, env.FOLLOW_DIR, env.MIND_SWIN]) assert(isAbsolute(path));
  const dir = realpathSync(env.MIND_RUN);
  assert((statSync(dir).mode & 0o077) === 0 && statSync(env.FOLLOW_DIR).isDirectory());
  process.chdir(dir);
  const sw = readFileSync(env.MIND_SWIN);
  assert.equal(sha(sw), swinHash);
  const reader = prepare(dir);

  const rec = recorder(g, env);
  const { ssh } = rec;
  const p = player(g, dir, reader, env, rec);
  const output = async (cmd, opts = {}) =>
    String(await ssh(cmd, { capture: true, ...opts })).trim();
  const invocation = async (unit) => {
    const id = await output('systemctl show lamp-' + unit + '.service -p InvocationID --value');
    assert(/^[a-f0-9]{32}$/.test(id));
    return id;
  };
  const clock = async () => {
    const value = await output('date +%s%3N');
    assert(/^\d{13}$/.test(value), 'invalid clock sample');
    return Number(value);
  };
  const tid = await invocation('tasks'),
    vid = await invocation('voice');
  const select = choice(ssh, tid),
    api = tasks(ssh);
  const from = await clock();
  let arm = 'autonomous',
    seq = 0;
  json('child.json', {
    phase,
    tid,
    vid,
    from,
    ns: rec.ns,
    tap_name: rec.tapName,
    mark: select.mark,
  });
  const stable = async () => {
    await select.check(arm);
    assert.equal(await invocation('voice'), vid, 'voice invocation changed');
  };
  let startup;
  const result = await series(
    g,
    {
      refused: (step, error) => refused(step === 'start' ? 'start/' + startup : step, error),
      preflight: async () => {
        await p.verify();
        await stable();
        await api.hermes();
      },
      start: async () => {
        startup = 'selection';
        if (paired) await select.begin();
        startup = 'recorder';
        try {
          await rec.start();
        } catch (error) {
          // Only fixed labels leave this boundary. Never copy child output.
          const failures = [
            'bus_hash',
            'bus_root',
            'namespace',
            'bus_directory',
            'pgrep',
            'record_missing',
            'record_multiple',
          ];
          const status = error?.exitStatus;
          if (Number.isInteger(status)) startup = failures[status - 61] ?? 'recorder';
          throw error;
        }
        startup = 'player';
        await p.start();
      },
      stop: p.stop,
      restore: paired ? select.restore : () => select.check('autonomous'),
      clock,
      select: async (prev, next) => {
        assert.equal(prev, arm);
        if (!paired) {
          assert.equal(next, 'direct');
          await stable();
          return { arm: 'direct', switch_ms: 0 };
        }
        const receipt = await select.select(prev, next);
        arm = next;
        await stable();
        await api.hermes();
        return receipt;
      },
      check: async (block) => {
        await p.check(block);
        await stable();
      },
      play: async (spec) => {
        const batch = await p.play(spec, stable);
        const last = batch.findLast((c) => !c.skip);
        if (last) await closeWindow(g, clock, last.end, pause);
        await stable();
        return batch;
      },
      snapshot: async (data) => {
        const block = data.blocks.length;
        if (![2, 6].includes(block)) return;
        // The first pair requires a PM release. Later reads are provisional.
        const root = 'through-' + block;
        try {
          mkdirSync(root);
          await collect(root, true);
          json(join(root, 'collection.json'), data);
        } catch (error) {
          refused('capture', error);
          json(root + '-incomplete.json', { block });
          if (block === 2) throw Error('checkpoint capture');
        }
        if (block === 2) {
          await checkpoint(root, g, p.check);
          await stable();
        }
      },
      record: (data) => json('progress-' + ++seq + '.json', data),
    },
    phase,
    p.ids,
  );
  if (result.reason === 'start') result.startup = startup;
  json('collection.json', result);
  if (g.uncertain() || result.code === 2) return 2;
  arm = 'autonomous';
  if (!result.blocks.length) return 1;
  try {
    await collect('.', false);
    return g.uncertain() ? 2 : result.code;
  } catch (error) {
    refused('collect', error);
    return g.uncertain() ? 2 : 1;
  }
  async function collect(root, partial) {
    assert.equal(await invocation('voice'), vid, 'voice invocation changed');
    const to = await clock();
    mkdirSync(join(root, 'bus'));
    for (const topic of ['turn', 'timing', 'playout']) {
      const payload = await rec.pull(topic);
      assert(payload.length);
      const last = payload.lastIndexOf(10);
      assert(last > 0 && (partial || last === payload.length - 1));
      put(join(root, 'bus', 'voice_' + topic + '.jsonl'), payload.subarray(0, last + 1));
    }
    const begin = new Date(from).toISOString(),
      end = new Date(to).toISOString();
    const stages = stagesOf(
      await output('sudo -n python3 -I - ' + begin + ' ' + end, {
        input: sw,
        timeout: 30000,
        limit: 16 * 1024 * 1024,
      }),
    );
    json(join(root, 'numeric-stages.json'), stages);
    const lines = paired
      ? await output(
          'sudo -n journalctl --no-pager -q -u lamp-voice.service _SYSTEMD_INVOCATION_ID=' +
            vid +
            ' --since=@' +
            Math.floor(from / 1000) +
            ' --until=@' +
            Math.ceil(to / 1000) +
            " -o json --output-fields=MESSAGE,_SYSTEMD_INVOCATION_ID --grep='^lamp-voice second: loopback chat (answered|fallback [0-9]+)$'",
          { timeout: 20000 },
        )
      : '';
    const receipts = markers(lines, vid);
    json(join(root, 'voice.json'), receipts);
    await stable();
  }
}
try {
  const code = await main();
  process.exitCode = code;
} catch (error) {
  refused('live', error);
  process.exitCode = 2;
}
