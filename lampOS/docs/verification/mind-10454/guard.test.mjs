import test from 'node:test';
import assert from 'node:assert/strict';
import { guard, recorder } from './guard.mjs';
import { spawnSync } from 'node:child_process';

const env = { LAMP_SSH: 'lamp-dbda', MIND_ROOT: '/run/lamp', MIND_BUS: '/tmp/kit/lamp-bus-lv' };
const now = Math.floor(Date.now() / 1000);
test('time comes from the holder start, with a protected cleanup interval', async () => {
  assert.throws(() => guard(now, now + 15000));
  assert.throws(() => guard(now - 18000, now));
  const g = guard(now - 17980, now + 20);
  await assert.rejects(g.run('true', []));
  await g.run('true', [], { cleanup: true });
});
test('recorder pins the topics, hash, namespace and stop proof', async () => {
  const calls = [];
  const fake = { left: () => 120000, run: (cmd, args, opts) => calls.push({ cmd, args, opts }) };
  for (const changes of [
    { LAMP_SSH: '-ofoo' },
    { MIND_ROOT: '/run/b;echo' },
    { MIND_BUS: '/../lamp-bus-lv' },
  ])
    assert.throws(() => recorder(fake, { ...env, ...changes }));
  const r = recorder(fake, env);
  assert.notEqual(r.ns, recorder(fake, env).ns);
  await r.start();
  await r.stop();
  for (const { cmd, args, opts } of calls) {
    assert.equal(cmd, 'ssh');
    assert.equal(args.at(-1), 'sudo -n sh -s');
    assert(opts.input.includes(r.ns + '/bus'));
    assert.equal(spawnSync('sh', ['-n'], { input: opts.input }).status, 0);
  }
  assert.match(
    calls[0].opts.input,
    /voice\/turn voice\/timing voice\/playout --seconds 102 --max-mb 200/,
  );
  assert.match(calls[1].opts.input, /\[ "\$rc" = 1 \] && \[ "\$n" = 0 \]/);
  assert.throws(() => r.pull('heard'));
  await r.tap('voice/state', () => {});
  await r.pull('turn');
  assert.equal(calls[3].args.at(-1), 'sudo -n cat ' + r.ns + '/bus/voice_turn.jsonl');
  const tap = calls[2].args.at(-1);
  assert(tap.startsWith('exec sudo -n '));
  const pattern = new RegExp(calls[1].opts.input.match(/pattern='([^']+)'/)[1]);
  const record = env.MIND_BUS + ' --root ' + env.MIND_ROOT + ' record ' + r.ns + '/bus voice/turn';
  for (const child of [record, tap.slice('exec sudo -n '.length)]) {
    assert(pattern.test(child));
    assert(!pattern.test('sudo -n ' + child));
    assert(!pattern.test('sh -c ' + child));
    assert(!pattern.test(child.replace(r.ns, 'other').replace(r.tapName, 'other')));
  }
});
test('timeouts stop a player group and do not leave its child', async () => {
  const g = guard(now, now + 18000);
  await assert.rejects(g.run('sh', ['-c', 'sleep 60 & wait'], { timeout: 150 }));
  assert.equal(g.uncertain(), false);
  assert.equal(String(await g.run('cat', [], { input: '123', capture: true })), '123');
  await assert.rejects(g.run('false', []));
  await assert.rejects(g.run('cat', [], { input: '123', capture: true, limit: 2 }));
  g.abort();
  assert.equal(g.uncertain(), true);
  await assert.rejects(g.run('true', []));
  await g.run('true', [], { cleanup: true });
});
