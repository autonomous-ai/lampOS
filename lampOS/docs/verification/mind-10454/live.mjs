#!/usr/bin/env node
// The holder invokes this child only after acquiring the lock, arming
// independent recovery and checking the staged voice and adapter.
import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, statSync, writeFileSync, realpathSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';
import { guard, recorder } from './guard.mjs';
import { setTimeout as pause } from 'node:timers/promises';
import { series, closeWindow } from './blocks.mjs';
import { prepare, stagesOf } from './scorer.mjs';
import { markers } from './report.mjs';
import { choice } from './choice.mjs';
import { probe, tasks } from './tasks.mjs';
import { player } from './player.mjs';
import { sha } from './clips.mjs';

process.umask(0o077);
process.exitCode = 2;
const env = process.env;
const put = (name, data) => writeFileSync(name, data, { flag: 'wx', mode: 0o600 });
const json = (name, obj) => put(name, JSON.stringify(obj) + '\n');
const swinHash = '71faa1ee31b8e505d296dfc26044e260f66bf1b7b03a452d6ff682e081bc51ac';
const interrupt = ['SIGINT', 'SIGTERM', 'SIGHUP'];
async function main() {
  const g = guard(Number(env.MIND_T0), Number(env.MIND_END));
  for (const signal of interrupt) process.on(signal, g.abort);
  for (const path of [env.MIND_RUN, env.FOLLOW_DIR, env.MIND_SWIN]) assert(isAbsolute(path));
  const dir = realpathSync(env.MIND_RUN);
  assert((statSync(dir).mode & 0o077) === 0 && statSync(env.FOLLOW_DIR).isDirectory());
  process.chdir(dir);
  const sw = readFileSync(env.MIND_SWIN);
  assert.equal(sha(sw), swinHash);
  const reader = prepare(dir);
  const p = player(g, dir, reader, env);
  const rec = recorder(g, env);
  const { ssh } = rec;
  const output = async (cmd, opts = {}) =>
    String(await ssh(cmd, { capture: true, ...opts })).trim();
  const invocation = async (unit) => {
    const id = await output('systemctl show lamp-' + unit + '.service -p InvocationID --value');
    assert(/^[a-f0-9]{32}$/.test(id));
    return id;
  };
  const clock = async () => {
    const value = await output('date +%s%3N');
    assert(/^\d{13}$/.test(value));
    return Number(value);
  };
  const tid = await invocation('tasks'),
    vid = await invocation('voice');
  const select = choice(ssh, tid),
    api = tasks(ssh);
  const from = await clock();
  let arm = 'autonomous',
    seq = 0;
  json('child.json', { tid, vid, from, ns: rec.ns, mark: select.mark });
  const stable = async () => {
    await select.check(arm);
    assert.equal(await invocation('voice'), vid);
  };
  const result = await series(g, {
    preflight: async () => {
      p.verify();
      await stable();
      await api.hermes();
    },
    start: async () => {
      await select.begin();
      await rec.start();
    },
    stop: rec.stop,
    restore: select.restore,
    clock,
    select: async (prev, next) => {
      assert.equal(prev, arm);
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
      const batch = await p.play(spec);
      if (batch.length) await closeWindow(g, clock, batch.at(-1).end, pause);
      await stable();
      return batch;
    },
    taskReady: () => p.ready('task'),
    task: () => probe(api, p.task, stable),
    lookReady: () => p.ready('look'),
    record: (data) => json('progress-' + ++seq + '.json', data),
  });
  json('collection.json', result);
  if (g.uncertain() || result.code === 2) return 2;
  if (!result.blocks.length) return 1;
  // The player and recorder are stopped before any bulk reads. Do the
  // numerical join offline so scoring cannot block restoration.
  try {
    assert.equal(await invocation('voice'), vid);
    const to = await clock();
    mkdirSync('bus');
    for (const topic of ['turn', 'timing', 'playout']) {
      const payload = await rec.pull(topic);
      assert(payload.length);
      put(join('bus', 'voice_' + topic + '.jsonl'), payload);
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
    json('numeric-stages.json', stages);
    const lines = await output(
      'sudo -n journalctl --no-pager -q -u lamp-voice.service _SYSTEMD_INVOCATION_ID=' +
        vid +
        ' --since=@' +
        Math.floor(from / 1000) +
        ' --until=@' +
        Math.ceil(to / 1000) +
        " -o json --output-fields=MESSAGE,_SYSTEMD_INVOCATION_ID --grep='^lamp-voice second: loopback chat (answered|fallback [0-9]+)$'",
      { timeout: 20000 },
    );
    const receipts = markers(lines, vid);
    json('voice.json', receipts);
    if (!receipts.length || !stages.length) return 1;
    return g.uncertain() ? 2 : result.code;
  } catch {
    return g.uncertain() ? 2 : 1;
  }
}
try {
  const code = await main();
  process.exitCode = code;
} catch {
  process.exitCode = 2;
}
