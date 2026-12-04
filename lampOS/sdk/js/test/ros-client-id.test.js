// `ros.clientId` (and `lamp.clientId`): the id the lamp names a connection's own `app/<id>/` topics with, so a program
// can build its own topic names. A pairing's own id; an app's and a skill run's as lamp-control makes them from the name
// (`c_` and 16 hex of the SHA-256 of `app:<name>` or `skill-run:<run>`, app_socket.rs and runs.rs).
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { Lamp, appClient, runClient } from '../src/client.js';
import { connect } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !check(); i += 1) await sleep(10); assert.ok(check(), `never: ${what}`); };

test('an app\'s and a run\'s client id are lamp-control\'s: c_ and 16 hex of the name\'s SHA-256', () => {
  // The values lamp-control's own rule gives (sha256 of "app:fake-app" and "skill-run:run-1", first 8 bytes).
  assert.equal(appClient('fake-app'), 'c_15c2e33084c090f8');
  assert.equal(runClient('run-1'), runClient('run-1'));
  assert.match(runClient('run-1'), /^c_[0-9a-f]{16}$/);
  assert.notEqual(runClient('run-1'), appClient('run-1'), 'an app and a run of one name are two clients');
});

test('a pairing\'s ros.clientId is its own id, and app/<clientId>/ is its own namespace on the bus', async (t) => {
  const fake = await FakeLamp.start();
  t.after(() => fake.stop());
  const ros = await fake.connectRos();
  t.after(() => ros.close());
  const pairing = [...fake.clients.keys()].at(-1);
  assert.equal(ros.clientId, pairing);
  assert.equal(ros.lamp.clientId, pairing, 'the Lamp it was switched from says the same');
  const other = await fake.connectRos();
  t.after(() => other.close());
  assert.notEqual(other.clientId, ros.clientId, 'each pairing its own');
  // Built from it, the topic is this program's: taken, listed here, hidden from the other pairing.
  const topic = `app/${ros.clientId}/state`;
  ros.publish(topic, { on: true }, { latest: true });
  await ros.flush();
  await until(() => ros.topics().some((x) => x.topic === topic), 'listed for its own pairing');
  assert.ok(!ros.statuses().some((x) => /not|refused/i.test(x.text)), JSON.stringify(ros.statuses()));
  await sleep(100);
  assert.ok(!other.topics().some((x) => x.topic === topic), 'another pairing does not see it');
});

test('an app\'s ros.clientId is lamp-control\'s id for its name, and its app/<clientId>/ is taken', async (t) => {
  const fake = await FakeLamp.start({ app: true, appGrants: ['speak', 'bus'] });
  t.after(() => fake.stop());
  const lamp = await Lamp.connectApp({ path: fake.appPath });
  assert.equal(lamp.clientId, appClient('fake-app'));
  const ros = await connect(lamp);
  t.after(() => ros.close());
  assert.equal(ros.clientId, appClient('fake-app'));
  const topic = `app/${ros.clientId}/count`;
  ros.publish(topic, { n: 1 }, { latest: true });
  await ros.flush();
  await until(() => ros.topics().some((x) => x.topic === topic), 'the app\'s own topic listed');
});

test('a skill run\'s lamp.clientId is lamp-control\'s id for the run', async (t) => {
  const fake = await FakeLamp.start({ local: true });
  t.after(() => fake.stop());
  const token = fake.mintToken(['speak'], 'run-7');
  const lamp = await Lamp.local(token, { path: fake.localPath });
  t.after(() => lamp.close());
  assert.equal(lamp.run, 'run-7');
  assert.equal(lamp.clientId, runClient('run-7'));
});
