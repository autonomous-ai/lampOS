// README.md names every public call of `lampos/ros` and every command and option of the bus's `lamp` commands, as the Python README's
// test does for its own: a call or a flag added without a line in the README fails here.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import * as ros from '../src/ros/index.js';
import { ROS_COMMANDS, SPECS } from '../src/ros/cli.js';

const readme = readFileSync(new URL('../README.md', import.meta.url), 'utf8');
const bus = readme.slice(readme.indexOf('## The ROS-style bus'), readme.indexOf('## Reference'));
const commands = readme.slice(readme.indexOf('### The `lamp` command'));

test('every public call of Ros, Glow, SlowTask and Subscription is in the bus section', () => {
  const internal = new Set(['constructor', 'open', 'checkOpen', 'kindOf', 'attach', 'appear', 'detach', 'sync', 'control', 'write', 'onMessage', 'onText',
    'maybeReady', 'offering', 'onAdvertise', 'onUnadvertise', 'onBinary', 'finish', 'lampNow', 'ask', 'renew', 'forget', 'replaced', 'end', 'toString', 'loop']);
  for (const cls of [ros.Ros, ros.Glow, ros.SlowTask, ros.Subscription]) {
    for (const name of Object.getOwnPropertyNames(cls.prototype)) {
      if (internal.has(name)) continue;
      assert.ok(bus.includes(name), `${cls.name}.${name}`);
    }
  }
});

test('every export of lampos/ros that a program uses is named in the bus section', () => {
  for (const name of ['connect', 'choose', 'topicProblem', 'wire', 'COLOURS', 'GESTURES', 'MOVE_JOINTS', 'moveCounts', 'moveRequest', 'Glow', 'SlowTask', 'SlowAnswer',
    'Subscription', 'RosError', 'NotConnected', 'Timeout', 'UnknownTopic', 'UnknownService', 'ServiceError']) {
    assert.ok(name in ros, `${name} is exported`);
    assert.ok(bus.includes(name), name);
  }
});

test('every bus command and every option of it is in the README\'s lamp table', () => {
  for (const command of ROS_COMMANDS) {
    assert.ok(commands.includes(`lamp ${command}`), `lamp ${command}`);
    for (const option of Object.keys(SPECS[command].options)) assert.ok(commands.includes(`--${option}`), `lamp ${command} --${option}`);
  }
  for (const option of ['--lamp', '--json']) assert.ok(commands.includes(option), option);
});

test('the bus section\'s first example runs on the fake as it stands: say, light, gesture, presence, latest', async (t) => {
  const { FakeLamp } = await import('../src/testing.js');
  const fake = await FakeLamp.start();
  const bus = await fake.connectRos();
  t.after(async () => { await bus.close(); await fake.stop(); });
  assert.ok(bus.topics().length >= 14 && bus.services().includes('voice/say'));
  assert.deepEqual(await bus.call('voice/say', { text: 'Hello' }), { outcome: 'spoken' });
  assert.deepEqual((await (await bus.listen('room/presence', { seconds: 0.3 })).next()).value, { someone: true, nobody_s: 0, by: 'face' });
  assert.deepEqual(await bus.latest('light/state'), { on: true, colour: 'orange', level: 2 });
  const glow = await bus.light('warm', 3);
  await bus.gesture('nod');
  await glow.release();
  for (const topic of bus.topics().map((x) => x.topic)) assert.ok(bus.topics().length && readme.includes('`' + topic + '`'), `${topic} is named in the README's fake paragraph`);
});
