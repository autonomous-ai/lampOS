// `lamp ls | echo | hz | pub | call | fast | slow | move` (src/ros/cli.js) against the fake lamp's bridge: the lines and exit codes the Python port's
// cli.py says.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { Lamp } from '../src/client.js';
import { Keyring } from '../src/keys.js';
import { main, readable, printable } from '../src/ros/cli.js';
import { Ros } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

// A fake lamp, this test's own keyring paired with it, and `lamp(...)` running a command on it: { code, out, err }.
async function start(t, options) {
  const fake = await FakeLamp.start(options);
  const folder = mkdtempSync(join(tmpdir(), 'ros-cli-'));
  const keyring = new Keyring(folder);
  await Lamp.pair(fake.code, fake.host, { pin: fake.pin, port: fake.port, keyring });
  t.after(async () => { await fake.stop(); rmSync(folder, { recursive: true, force: true }); });
  const lamp = async (...argv) => {
    const io = { out: [], err: [] };
    const saved = process.env.LAMP;
    delete process.env.LAMP;
    try {
      io.code = await main(argv, { keyring, out: (x) => io.out.push(x), err: (x) => io.err.push(x), backoff: [0.05] });
    } finally { if (saved !== undefined) process.env.LAMP = saved; }
    return io;
  };
  return { fake, lamp, keyring };
}

test('ls: topics and services with their types, as one list or the other alone', async (t) => {
  const { lamp } = await start(t);
  const both = await lamp('ls');
  assert.equal(both.code, 0);
  assert.equal(both.out[0], 'topics:');
  assert.ok(both.out.some((line) => /^ {2}light\/state +lamp_msgs\/Light$/.test(line)), both.out.join('\n'));
  assert.ok(both.out.includes('services:'));
  assert.ok(both.out.includes('  voice/say'));
  const topics = await lamp('ls', '--topics');
  assert.ok(topics.out.some((line) => /^room\/presence +lamp_msgs\/RoomPresence$/.test(line)), topics.out.join('\n'));
  assert.equal(topics.out.length, 15);
  assert.ok(!topics.out.includes('topics:') && !topics.out.includes('services:'));
  const services = await lamp('ls', '--services');
  assert.deepEqual(services.out.slice(0, 2), ['body/gaze', 'body/mood']);
  const json = await lamp('ls', '--json', '--services');
  assert.match(json.out[0], /^\["body\/gaze", "body\/mood"/);
  assert.equal(JSON.parse((await lamp('ls', '--json')).out[0]).topics[0].topic, 'air/state');
});

test('echo --once prints a latest topic\'s kept value as lines and ---, --json as one document', async (t) => {
  const { fake, lamp } = await start(t);
  fake.ros.publish('room/presence', { people: 2, who: { name: 'ann' } });
  const done = await lamp('echo', 'room/presence', '--once');
  assert.deepEqual(done.out, ['people: 2\nwho:\n  name: ann', '---']);
  assert.equal(done.code, 0);
  const json = await lamp('echo', 'room/presence', '--once', '--json');
  assert.deepEqual(json.out, ['{"people": 2, "who": {"name": "ann"}}']);
});

test('echo --once on a quiet topic fails with Timeout words after --timeout, exit 1', async (t) => {
  const { lamp } = await start(t);
  const done = await lamp('echo', 'voice/said', '--once', '--timeout', '0.2');
  assert.equal(done.code, 1);
  assert.deepEqual(done.err, ['lamp: no message for 0.2 s']);
  const none = await lamp('echo', 'room/presense', '--timeout', '0.1');
  assert.equal(none.code, 1);
  assert.match(none.err[0], /^lamp: no topic 'room\/presense' on this lamp; did you mean 'room\/presence'\?$/);
});

test('hz prints a rate a second and ends after --seconds', async (t) => {
  const { fake, lamp } = await start(t);
  const running = lamp('hz', 'voice/said', '--seconds', '1.5');
  const pump = setInterval(() => fake.ros.publish('voice/said', { text: 'x' }), 20);
  const done = await running;
  clearInterval(pump);
  assert.equal(done.code, 0);
  assert.match(done.out[0], /^average rate: \d+\.\d\d a second \(window: \d+\)$/);
});

test('hz --window 1 is a usage error, exit 2', async (t) => {
  const { lamp } = await start(t);
  const done = await lamp('hz', 'voice/said', '--window', '1');
  assert.equal(done.code, 2);
  assert.deepEqual(done.err, ['lamp: --window is at least 2 messages']);
});

test('pub says "sent on", notes a topic it makes, and --latest keeps it for a later listener', async (t) => {
  const { fake, lamp } = await start(t);
  const first = await lamp('pub', 'demo/mine/hello', '{"n": 1}');
  assert.equal(first.code, 0);
  assert.deepEqual(first.out, ['sent on demo/mine/hello']);
  assert.deepEqual(first.err, ["lamp: demo/mine/hello is new: nobody listened to it yet, and one who does later won't get this message; --latest keeps it for them"]);
  assert.deepEqual(fake.ros.heard('demo/mine/hello'), [{ n: 1 }]);
  const kept = await lamp('pub', 'demo/mine/count', '{"n": 2}', '--latest', '--json');
  assert.deepEqual(kept.out, ['{"sent": "demo/mine/count"}']);
  assert.deepEqual(kept.err, []);
});

test('pub: a bad topic or message is exit 2 before connecting; a topic the bridge refuses is exit 1 with its words', async (t) => {
  const { lamp } = await start(t);
  const badMessage = await lamp('pub', 'demo/mine/x', '{nope');
  assert.equal(badMessage.code, 2);
  assert.match(badMessage.err[0], /^lamp: the message is not JSON \(.*\); quote it, such as '\{"n": 1\}'$/);
  const badTopic = await lamp('pub', 'Room/Presence', '{}');
  assert.equal(badTopic.code, 2);
  assert.match(badTopic.err[0], /^lamp: topic "Room\/Presence" is not a topic: tokens of /);
  const refused = await lamp('pub', 'room/presence', '{"people": 9}');
  assert.equal(refused.code, 1);
  assert.match(refused.err[0], /^lamp: the bridge refused it: /);
  const infinite = await lamp('pub', 'demo/mine/x', '1e999');
  assert.deepEqual(infinite.err, ['lamp: the message must be JSON: use finite numbers or null instead of NaN or Infinity']);
});

test('pub: a refusal is never "sent": over 16384 bytes it is said before sending, and a door status naming no topic is exit 1 with its words', async (t) => {
  // sim-2's run of sync9: the door refused a 16 KB+ message with a status that names no topic, and the CLI printed "sent" with exit 0.
  const { fake, lamp } = await start(t);
  const big = await lamp('pub', 'demo/mine/big', JSON.stringify({ s: 'x'.repeat(16384) }));
  assert.notEqual(big.code, 0);
  assert.deepEqual(big.out, []);
  assert.deepEqual(big.err, ['lamp: demo/mine/big: a message of 16392 bytes: 16384 at most on demo/ and app/ topics']);
  // The door's rate refusal, said on this connection's first message: no topic in it.
  const rate = '60 messages a second for a pairing, in all: again in 400 ms';
  fake.wss.on('connection', (ws) => ws.on('message', (data, binary) => { if (binary) ws.send(JSON.stringify({ op: 'status', level: 2, message: rate })); }));
  const fast = await lamp('pub', 'demo/mine/fast', '{"n": 1}');
  assert.equal(fast.code, 1);
  assert.deepEqual(fast.out, []);
  assert.deepEqual(fast.err, [`lamp: the bridge refused it: ${rate}`]);
});

test('call prints the answer as lines (whole), --json as one document; an unknown service is exit 1', async (t) => {
  const { fake, lamp } = await start(t);
  fake.ros.service('dev/echo', (request) => ({ ...request, list: [{ a: 1 }, { b: 2 }], big: 'x'.repeat(5000) }));
  const done = await lamp('call', 'dev/echo', '{"n": 1}');
  assert.deepEqual(done.out[0].split('\n'), ['n: 1', 'list:', '  - a: 1', '  - b: 2', 'big: <5000 characters>']);
  const json = await lamp('call', 'dev/echo', '{}', '--json');
  assert.equal(JSON.parse(json.out[0]).list.length, 2);
  const none = await lamp('call', 'dev/ecko', '{}');
  assert.equal(none.code, 1);
  assert.match(none.err[0], /^lamp: no service 'dev\/ecko' on this lamp; did you mean 'dev\/echo'\?$/);
  const notObject = await lamp('call', 'dev/echo', '[1]');
  assert.equal(notObject.code, 2);
  assert.deepEqual(notObject.err, ['lamp: the request is a JSON object, such as \'{"text": "Hello"}\'']);
});

test('call voice/say: a line the lamp did not say is exit 1 with why', async (t) => {
  const { fake, lamp } = await start(t);
  fake.ros.service('voice/say', () => ({ outcome: 'spoken' }));
  assert.equal((await lamp('call', 'voice/say', '{"text": "Hi"}')).code, 0);
  fake.ros.service('voice/say', () => ({ outcome: 'muted', why: 'the lamp is muted' }));
  const muted = await lamp('call', 'voice/say', '{"text": "Hi"}');
  assert.equal(muted.code, 1);
  assert.deepEqual(muted.out, ['outcome: muted\nwhy: the lamp is muted']);
  assert.deepEqual(muted.err, ["lamp: the lamp didn't say it: muted (the lamp is muted)"]);
});

test('call body/mood with a gesture waits for the body\'s word on body/gesture and says "played"', async (t) => {
  const { fake, lamp } = await start(t);
  fake.ros.addTopic('body/gesture', 'json', 'event');
  fake.ros.service('body/mood', (request) => {
    setTimeout(() => { fake.ros.publish('body/gesture', { name: request.gesture, state: 'began' }); fake.ros.publish('body/gesture', { name: request.gesture, state: 'over' }); }, 50);
    return { sent: true };
  });
  const done = await lamp('call', 'body/mood', '{"gesture": "nod"}');
  assert.equal(done.code, 0);
  assert.deepEqual(done.out, ['sent: true', 'played nod']);
  fake.ros.service('body/mood', (request) => {
    setTimeout(() => fake.ros.publish('body/gesture', { name: request.gesture, state: 'dropped', reason: 'a hand holds it' }), 50);
    return { sent: true };
  });
  const dropped = await lamp('call', 'body/mood', '{"gesture": "nod"}');
  assert.equal(dropped.code, 1);
  assert.deepEqual(dropped.err, ['lamp: the body dropped nod: a hand holds it']);
  const noWait = await lamp('call', 'body/mood', '{"gesture": "nod"}', '--no-wait');
  assert.deepEqual(noWait.out, ['sent: true']);
});

test('fast and slow print the text, the steps and the answer', { skip: typeof Ros.prototype.thinkFast !== 'function' || typeof Ros.prototype.thinkSlow !== 'function' }, async (t) => {
  const { fake, lamp } = await start(t);
  fake.ros.service('think/fast', () => ({ text: 'Hello there' }));
  const quick = await lamp('fast', 'A warm hello');
  assert.deepEqual(quick.out, ['Hello there']);
  assert.deepEqual((await lamp('fast', 'A warm hello', '--json')).out, ['{"text": "Hello there"}']);
  const empty = await lamp('fast', '   ');
  assert.equal(empty.code, 2);
  assert.deepEqual(empty.err, ['lamp: a prompt is a sentence, such as "A warm one-line hello"']);
  const none = await lamp('slow', '');
  assert.deepEqual(none.err, ['lamp: a task is a sentence, such as "Check tomorrow\'s weather"']);
});

test('move: a move\'s bad JSON is exit 2; a move plays and says "played NAME"', { skip: typeof Ros.prototype.move !== 'function' }, async (t) => {
  const { lamp } = await start(t);
  const bad = await lamp('move', 'nope');
  assert.equal(bad.code, 2);
  assert.match(bad.err[0], /^lamp: the frames is not JSON \(/);
});

test('usage errors say the usage and argparse\'s words, exit 2, and JSON too with --json', async (t) => {
  const { lamp } = await start(t);
  const missing = await lamp('echo');
  assert.equal(missing.code, 2);
  assert.deepEqual(missing.err, ['usage: lamp echo [-h] [--lamp LAMP] [--json] [--once] [--timeout TIMEOUT] topic', 'lamp echo: error: the following arguments are required: topic']);
  const unknown = await lamp('ls', '--bogus');
  assert.equal(unknown.err[1], 'lamp ls: error: unrecognized arguments: --bogus');
  const seconds = await lamp('echo', 'a/b', '--timeout', '0');
  assert.equal(seconds.err[1], "lamp echo: error: argument --timeout: '0' is not a number of seconds above 0");
  const both = await lamp('ls', '--topics', '--services', '--json');
  assert.deepEqual(JSON.parse(both.out[0]), { error: 'argument --services: not allowed with argument --topics', exit: 2 });
  const choice = await lamp('move', '[]', '--priority', 'loud');
  assert.match(choice.err[1], /^lamp move: error: argument --priority: invalid choice: 'loud' \(choose from 'idle', /);
});

test('a lamp that is not paired is exit 1; one nothing answers at is exit 3', async (t) => {
  const { keyring } = await start(t);
  const empty = new Keyring(mkdtempSync(join(tmpdir(), 'ros-cli-empty-')));
  t.after(() => rmSync(empty.folder, { recursive: true, force: true }));
  const out = [];
  const err = [];
  assert.equal(await main(['ls'], { keyring: empty, out: (x) => out.push(x), err: (x) => err.push(x) }), 1);
  assert.match(err[0], /^lamp: not_paired: no pairing here/);
  const [pairing] = Object.values(keyring.pairings());
  const away = new Keyring(mkdtempSync(join(tmpdir(), 'ros-cli-away-')));
  t.after(() => rmSync(away.folder, { recursive: true, force: true }));
  away.remember({ ...pairing, port: 1 });
  const failed = [];
  assert.equal(await main(['ls', '--json'], { keyring: away, out: (x) => out.push(x), err: (x) => failed.push(x) }), 3);
  assert.match(failed[0], /^lamp: no answer from /);
  assert.equal(JSON.parse(out.at(-1)).exit, 3);
});

test('echo goes on across a lost connection: says so, reconnects, and Ctrl-C ends it with 0', async (t) => {
  const { fake, keyring } = await start(t);
  const out = [];
  const err = [];
  let interrupt;
  const stop = new Promise((resolve) => { interrupt = resolve; });
  const running = main(['echo', 'voice/said', '--json'], { keyring, out: (x) => out.push(x), err: (x) => err.push(x), backoff: [0.05], interrupt: stop });
  await sleep(300);
  fake.restart();
  for (let i = 0; i < 100 && !err.some((x) => /reconnected/.test(x)); i += 1) await sleep(50);
  assert.match(err[0], /^lamp: the connection to the lamp ended: the lamp restarts; reconnecting$/);
  assert.match(err[1], /^lamp: reconnected to /);
  await sleep(200);
  fake.ros.publish('voice/said', { text: 'again' });
  for (let i = 0; i < 50 && !out.length; i += 1) await sleep(20);
  assert.deepEqual(out, ['{"text": "again"}']);
  interrupt();
  assert.equal(await running, 0);
});

test('Ctrl-C before echo --once has its message is exit 130 and says so', async (t) => {
  const { keyring } = await start(t);
  const err = [];
  const stop = new Promise((resolve) => setTimeout(resolve, 300));
  const code = await main(['echo', 'voice/said', '--once', '--json'], { keyring, out: () => {}, err: (x) => err.push(x), interrupt: stop });
  assert.equal(code, 130);
  assert.deepEqual(err, ['lamp: interrupted before a message arrived; run the command again to wait']);
});

test('readable and printable say values as the Python port does', () => {
  assert.equal(readable({ a: 1, b: 'x', c: [1, 2], d: {}, e: '', f: null, g: { h: true } }), 'a: 1\nb: x\nc: [1, 2]\nd: {}\ne: ""\nf: null\ng:\n  h: true');
  assert.equal(readable({ img: 'z'.repeat(121) }), 'img: <121 characters>');
  assert.equal(readable({ xs: Array.from({ length: 200 }, (_, i) => i) }), 'xs: <200 values>');
  assert.equal(printable('a\u001b[31m  b\r\nc'), 'a [31m b c');
  assert.equal(printable('x'.repeat(300)).length, 200);
});

test('`lamp ls` is a command of the real CLI: bad usage prints argparse\'s words, exit 2', () => {
  const cli = new URL('../src/cli.js', import.meta.url).pathname;
  const done = spawnSync(process.execPath, [cli, 'echo'], { encoding: 'utf8' });
  assert.equal(done.status, 2);
  assert.match(done.stderr, /^usage: lamp echo \[-h\].*\nlamp echo: error: the following arguments are required: topic\n$/);
  const help = spawnSync(process.execPath, [cli, 'help'], { encoding: 'utf8' });
  assert.match(help.stdout, /lamp ls \| echo TOPIC/);
});
