// The launcher starts a lamp-sim, pairs with it and opens the twin on it; here
// the lamp-sim is a stub (a script that runs the SDK's fake lamp behind the
// door's port and prints its pairing code), so no Rust binary is needed.
import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { appCommands, parseArguments, pairingFrom, portFree, riggedCad, start } from '../examples/twin/virtual-lamp.js';
import { Keyring } from '../src/index.js';
import { freePort, onFreePort } from './free-port.js';

const testing = new URL('../src/testing.js', import.meta.url).href;

const STUB = `#!${process.execPath}
// CommonJS on purpose: a file with no extension is a script, not a module, on every Node the SDK supports.
const { writeFileSync, readFileSync } = require('node:fs');
const { createConnection, createServer } = require('node:net');
const { join } = require('node:path');
(async () => {
  const [, , what, dir, ...rest] = process.argv;
  if (what === 'run') {
    const { FakeLamp } = await import(${JSON.stringify(testing)});
    const fake = await FakeLamp.start({ grants: ['body', 'light', 'speak', 'look'] });
    writeFileSync(join(dir, 'stub.json'), JSON.stringify({ code: fake.code, pin: fake.pin }));
    const door = Number(rest[rest.indexOf('--listen') + 1].split(':')[1]);
    // The door's port forwards to the fake's own.
    createServer((client) => { const to = createConnection(fake.port, '127.0.0.1'); client.pipe(to); to.pipe(client); to.on('error', () => client.destroy()); client.on('error', () => to.destroy()); }).listen(door, '127.0.0.1');
    process.on('SIGTERM', () => process.exit(0));
  } else if (what === 'code') {
    console.log('some words on the way');
    console.log(readFileSync(join(dir, 'stub.json'), 'utf8'));
  }
})();
`;

const closed = (port) => new Promise((resolve) => { const probe = createServer(); probe.once('error', () => resolve(false)); probe.listen(port, '127.0.0.1', () => probe.close(() => resolve(true))); });

test('the launcher reads its arguments and the pairing code it is given', () => {
  const options = parseArguments(['--lamp-sim', '/x/lamp-sim', '--port', '7740', '--no-open', '--camera=always', '--microphone']);
  assert.equal(options['lamp-sim'], '/x/lamp-sim');
  assert.equal(options.port, '7740');
  assert.deepEqual(options.flags, ['--no-open', '--camera=always', '--microphone']);
  // The real voice and its controls go to lamp-sim run as flags, in the order given; any other --real-voice= value is not one.
  assert.deepEqual(parseArguments(['--page-audio', '--controls', '--real-voice=second']).flags, ['--page-audio', '--controls', '--real-voice=second']);
  assert.deepEqual(parseArguments(['--tasks-outside', '--services-outside']).flags, ['--tasks-outside', '--services-outside']);
  assert.throws(() => parseArguments(['--real-voice=first']), /unknown argument/);
  assert.throws(() => parseArguments(['--wat']), /unknown argument/);
  assert.deepEqual(pairingFrom('words\n{"code":"12345678","pin":"ab"}\n'), { code: '12345678', pin: 'ab' });
  assert.throws(() => pairingFrom('{"nope":1}'), /no pairing code/);
});

test('the twin opens in a window of its own where a Chromium-based browser can be asked for one', () => {
  const url = 'http://localhost:8737/?t=abc';
  const linux = appCommands(url, 'linux');
  assert.deepEqual(linux[0], ['google-chrome', [`--app=${url}`, '--window-size=1100,720']]);
  assert.ok(linux.some(([program]) => program === 'chromium'));
  assert.deepEqual(appCommands(url, 'darwin')[0], ['open', ['-na', 'Google Chrome', '--args', `--app=${url}`, '--window-size=1100,720']]);
  assert.equal(appCommands(url, 'win32')[0][0], 'cmd');
  assert.deepEqual(appCommands(url, 'plan9'), [], 'no window where nothing is known: the default browser opens it');
  assert.deepEqual(parseArguments(['--browser']).flags, ['--browser']);
});

test('one command: the lamp, the pairing and the twin on it, and all of it stops together', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  writeFileSync(stub, STUB);
  chmodSync(stub, 0o755);
  let port;
  let twinPort;
  // The twin wants the rigged CAD (an LFS file a clean clone does not have): any file that says it is a glTF will do for the page.
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  // The two ports are probed free and closed before the launcher binds them: tried again on new ports if one was taken in between.
  const running = await onFreePort((lampPort, pagePort) => {
    [port, twinPort] = [lampPort, pagePort];
    return start({ 'lamp-sim': stub, dir: join(folder, 'lamp'), port: String(port), 'twin-port': String(twinPort), glb, flags: ['--no-open'] }, () => {});
  }, { ports: 2 });
  try {
    assert.match(running.url, new RegExp(`^http://localhost:${twinPort}/`));
    const page = await fetch(running.url);
    assert.equal(page.status, 200);
    assert.match(await page.text(), /Lamp twin/);
    assert.doesNotMatch(running.url, /\?t=/, 'the virtual lamp\'s page needs no key');
    assert.equal((await fetch(`http://localhost:${twinPort}/`, { headers: { origin: 'https://evil.example' } })).status, 403, 'but not for another website');
  } finally {
    running.stop();
  }
  for (let waited = 0; waited < 5_000 && !(await closed(twinPort) && await closed(port)); waited += 100) await new Promise((r) => setTimeout(r, 100));
  assert.ok(await closed(twinPort), 'the twin stopped');
  assert.ok(await closed(port), 'the lamp stopped');
});

test('a twin without its rigged CAD is said before anything starts', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-cad-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const pointer = join(folder, 'lamp.glb');
  writeFileSync(pointer, 'version https://git-lfs.github.com/spec/v1\noid sha256:00\nsize 1\n');
  assert.equal(riggedCad(pointer), false);
  assert.equal(riggedCad(join(folder, 'nope.glb')), false);
  await assert.rejects(start({ 'lamp-sim': '/no/such/lamp-sim', glb: pointer, flags: ['--no-open'] }, () => {}), /no rigged CAD here.*git lfs pull/);
});

test('a busy port is said before anything starts', async (t) => {
  // A stub rigged CAD: the check for the real one (an LFS file CI doesn't pull) comes first.
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-port-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const holder = createServer();
  const port = await new Promise((resolve) => holder.listen(0, '127.0.0.1', () => resolve(holder.address().port)));
  try {
    assert.equal(await portFree(port), false);
    await assert.rejects(start({ 'lamp-sim': '/no/such/lamp-sim', port: String(port), glb, flags: ['--no-open'] }, () => {}), /door port \d+ is in use.*--port/);
    await assert.rejects(start({ 'lamp-sim': '/no/such/lamp-sim', 'twin-port': String(port), port: String(await freePort()), glb, flags: ['--no-open'] }, () => {}), /page port \d+ is in use.*--twin-port/);
  } finally { await new Promise((resolve) => holder.close(resolve)); }
  assert.equal(await portFree(port), true);
});

test('--body mujoco starts the MuJoCo body first and gives lamp-sim its socket', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-mj-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  // The lamp-sim stub notes the arguments it was started with (and when) next to the body's note of its own start.
  writeFileSync(stub, STUB.replace("const door = Number(", "writeFileSync(join(dir, 'sim-args.json'), JSON.stringify({ rest, at: Date.now(), bodyAt: existsSync(join(dir, 'body-started')) })); const door = Number(").replace("const { writeFileSync, readFileSync } = require('node:fs');", "const { writeFileSync, readFileSync, existsSync } = require('node:fs');"));
  chmodSync(stub, 0o755);
  // A body stub: notes its start, says it is listening, and stays until killed; BODY_EXIT makes it end soon after.
  const body = join(folder, 'mujoco_body.py');
  writeFileSync(body, `#!${process.execPath}
const { writeFileSync } = require('node:fs'); const { join } = require('node:path');
const args = process.argv.slice(2); const dir = args[args.indexOf('--dir') + 1];
writeFileSync(join(dir, 'body-started'), JSON.stringify(args));
writeFileSync(join(dir, 'body-nice'), require('node:child_process').execFileSync('ps', ['-o', 'ni=', '-p', String(process.pid)]).toString().trim());
console.log('mujoco-body: listening on ' + join(dir, 'world.sock'));
if (process.env.BODY_EXIT) setTimeout(() => process.exit(3), 1500);
process.on('SIGTERM', () => process.exit(0)); setInterval(() => {}, 1000);
`);
  chmodSync(body, 0o755);
  const xml = join(folder, 'lamp.xml');
  writeFileSync(xml, '<mujoco/>');
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const dir = join(folder, 'lamp');
  let port;
  let twinPort;
  const running = await onFreePort((lampPort, pagePort) => {
    [port, twinPort] = [lampPort, pagePort];
    // The "python" is the body stub itself (a node script): it is given the script path first, which it ignores as its own argv[1].
    return start({ 'lamp-sim': stub, dir, port: String(port), 'twin-port': String(twinPort), glb, body: 'mujoco', 'mujoco-python': process.execPath, 'mujoco-body': body, 'mujoco-xml': xml, flags: ['--no-open'] }, () => {});
  }, { ports: 2 });
  try {
    const note = JSON.parse(readFileSync(join(dir, 'sim-args.json'), 'utf8'));
    assert.equal(note.bodyAt, true, 'the body had started before lamp-sim did');
    assert.deepEqual(note.rest.slice(note.rest.indexOf('--mujoco'), note.rest.indexOf('--mujoco') + 2), ['--mujoco', join(dir, 'world.sock')]);
    const given = JSON.parse(readFileSync(join(dir, 'body-started'), 'utf8'));
    assert.equal(given[given.indexOf('--lamp-xml') + 1], xml);
    assert.ok(!given.includes('--screen-camera'), 'the camera wall is off unless asked for');
    assert.ok(given.includes('--screen-feed'), 'the wall listens for a page\'s pictures (plain until one comes)');
    // The render and the camera feed it runs must not take the CPU from the real voice's capture loop (it falls 80 ms behind the speaker clock and ends): the body runs 10 nicer than this program.
    if (process.platform !== 'win32') {
      const mine = Number(execFileSync('ps', ['-o', 'ni=', '-p', String(process.pid)]).toString().trim());
      assert.equal(Number(readFileSync(join(dir, 'body-nice'), 'utf8')), Math.min(19, mine + 10), 'the MuJoCo body is started 10 nicer');
    }
  } finally {
    running.stop();
  }
});

test('--body mujoco --screen-camera is off by default, and when given goes to the body with the private picture file and to the twin', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-mj4-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  // The lamp-sim stub notes the arguments it was started with (and when) next to the body's note of its own start.
  writeFileSync(stub, STUB.replace("const door = Number(", "writeFileSync(join(dir, 'sim-args.json'), JSON.stringify({ rest, at: Date.now(), bodyAt: existsSync(join(dir, 'body-started')) })); const door = Number(").replace("const { writeFileSync, readFileSync } = require('node:fs');", "const { writeFileSync, readFileSync, existsSync } = require('node:fs');"));
  chmodSync(stub, 0o755);
  // A body stub: notes its start, says it is listening, and stays until killed; BODY_EXIT makes it end soon after.
  const body = join(folder, 'mujoco_body.py');
  writeFileSync(body, `#!${process.execPath}
const { writeFileSync } = require('node:fs'); const { join } = require('node:path');
const args = process.argv.slice(2); const dir = args[args.indexOf('--dir') + 1];
writeFileSync(join(dir, 'body-started'), JSON.stringify(args));
console.log('mujoco-body: listening on ' + join(dir, 'world.sock'));
if (process.env.BODY_EXIT) setTimeout(() => process.exit(3), 1500);
process.on('SIGTERM', () => process.exit(0)); setInterval(() => {}, 1000);
`);
  chmodSync(body, 0o755);
  const xml = join(folder, 'lamp.xml');
  writeFileSync(xml, '<mujoco/>');
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const dir = join(folder, 'lamp');
  let port;
  let twinPort;
  const running = await onFreePort((lampPort, pagePort) => {
    [port, twinPort] = [lampPort, pagePort];
    // The "python" is the body stub itself (a node script): it is given the script path first, which it ignores as its own argv[1].
    return start({ 'lamp-sim': stub, dir, port: String(port), 'twin-port': String(twinPort), glb, body: 'mujoco', 'screen-camera': 'lavfi:testsrc', 'mujoco-python': process.execPath, 'mujoco-body': body, 'mujoco-xml': xml, flags: ['--no-open'] }, () => {});
  }, { ports: 2 });
  try {
    const given = JSON.parse(readFileSync(join(dir, 'body-started'), 'utf8'));
    assert.equal(given[given.indexOf('--screen-camera') + 1], 'lavfi:testsrc');
    assert.ok(!readFileSync(join(dir, 'sim-args.json'), 'utf8').includes('screen-camera'), 'lamp-sim is not given it');
    assert.ok(readFileSync(join(dir, 'sim-args.json'), 'utf8').includes('--camera=always'), 'the page may ask for the wall\'s picture');
  } finally {
    running.stop();
  }
});

test('--body mujoco ending is said as such: the closed promise rejects with it', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-mj3-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  // The lamp-sim stub notes the arguments it was started with (and when) next to the body's note of its own start.
  writeFileSync(stub, STUB.replace("const door = Number(", "writeFileSync(join(dir, 'sim-args.json'), JSON.stringify({ rest, at: Date.now(), bodyAt: existsSync(join(dir, 'body-started')) })); const door = Number(").replace("const { writeFileSync, readFileSync } = require('node:fs');", "const { writeFileSync, readFileSync, existsSync } = require('node:fs');"));
  chmodSync(stub, 0o755);
  // A body stub: notes its start, says it is listening, and stays until killed; BODY_EXIT makes it end soon after.
  const body = join(folder, 'mujoco_body.py');
  writeFileSync(body, `#!${process.execPath}
const { writeFileSync } = require('node:fs'); const { join } = require('node:path');
const args = process.argv.slice(2); const dir = args[args.indexOf('--dir') + 1];
writeFileSync(join(dir, 'body-started'), JSON.stringify(args));
console.log('mujoco-body: listening on ' + join(dir, 'world.sock'));
if (process.env.BODY_EXIT) setTimeout(() => process.exit(3), 1500);
process.on('SIGTERM', () => process.exit(0)); setInterval(() => {}, 1000);
`);
  chmodSync(body, 0o755);
  const xml = join(folder, 'lamp.xml');
  writeFileSync(xml, '<mujoco/>');
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const dir = join(folder, 'lamp');
  process.env.BODY_EXIT = '1';
  let port;
  let twinPort;
  // The body ends 1.5 s after it says it is listening: before start() returns (a slow machine) or after; either way it is said as the body ending.
  let running;
  try {
    running = await onFreePort((lampPort, pagePort) => {
      [port, twinPort] = [lampPort, pagePort];
      return start({ 'lamp-sim': stub, dir, port: String(port), 'twin-port': String(twinPort), glb, body: 'mujoco', 'mujoco-python': process.execPath, 'mujoco-body': body, 'mujoco-xml': xml, flags: ['--no-open'] }, () => {});
    }, { ports: 2 });
  } catch (error) {
    assert.match(error.message, /the MuJoCo body ended \(3\)/);
    delete process.env.BODY_EXIT;
    return;
  }
  try {
    await assert.rejects(running.closed, /the MuJoCo body ended \(3\)/);
  } finally {
    running.stop();
    delete process.env.BODY_EXIT;
  }
});

test('--body mujoco names what is missing, and --body takes sim or mujoco only', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-mj2-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const base = { 'lamp-sim': join(folder, 'no-lamp-sim'), dir: join(folder, 'lamp'), glb, port: String(await freePort()), 'twin-port': String(await freePort()), flags: ['--no-open'] };
  await assert.rejects(start({ ...base, body: 'mujoco', 'mujoco-body': join(folder, 'nope.py'), 'mujoco-xml': join(folder, 'nope.xml') }, () => {}), /the MuJoCo body is not at .*nope\.py/);
  await assert.rejects(start({ ...base, body: 'gazebo' }, () => {}), /--body is sim or mujoco/);
  assert.ok(!existsSync(join(folder, 'lamp', 'world.sock')));
});

test('the try-it app pairs the viewer in a keyring of its own, so a program run with LAMPOS_HOME=<dir>/sdk has another id and is captioned', async (t) => {
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  writeFileSync(stub, STUB);
  chmodSync(stub, 0o755);
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const lines = [];
  const running = await onFreePort((lampPort, pagePort) => start({ 'lamp-sim': stub, dir: join(folder, 'lamp'), port: String(lampPort), 'twin-port': String(pagePort), glb, flags: ['--no-open', '--try'] }, (line) => lines.push(line)), { ports: 2 });
  try {
    const viewer = /as (c_[0-9a-f]+);/.exec(lines.join('\n'))?.[1];
    assert.ok(viewer, lines.join('\n'));
    const mine = new Keyring(running.home).pairing()?.client;
    assert.ok(mine, 'the sdk folder holds a pairing for the programs');
    assert.notEqual(mine, viewer, "a program in the sdk folder has the viewer's id");
    // The viewer's pairing is in its own folder, with its own key: sharing `sdk` would leave that folder empty.
    const theirs = new Keyring(join(folder, 'lamp', 'viewer'));
    assert.equal(theirs.pairing()?.client, viewer, 'the viewer is paired in a folder of its own');
    assert.notDeepEqual(new Keyring(running.home).public(), theirs.public(), 'two keys');
  } finally {
    running.stop();
  }
});

test('--models reaches lamp-sim, and the flags after it stay flags', async (t) => {
  // The container's own order: the voice's flags, --models DIR, then more flags.
  const read = parseArguments(['--page-audio', '--real-voice=second', '--models', '/models', '--services-outside']);
  assert.equal(read.models, '/models');
  assert.deepEqual(read.flags, ['--page-audio', '--real-voice=second', '--services-outside']);
  const folder = mkdtempSync(join(tmpdir(), 'vlamp-models-'));
  t.after(() => rmSync(folder, { recursive: true, force: true }));
  const stub = join(folder, 'lamp-sim');
  writeFileSync(stub, STUB.replace('const door = Number(', "writeFileSync(join(dir, 'sim-args.json'), JSON.stringify(rest)); const door = Number("));
  chmodSync(stub, 0o755);
  const glb = join(folder, 'lamp.glb');
  writeFileSync(glb, Buffer.from('glTF\x02\x00\x00\x00\x0c\x00\x00\x00'));
  const dir = join(folder, 'lamp');
  const running = await onFreePort((lampPort, pagePort) => start({ 'lamp-sim': stub, dir, port: String(lampPort), 'twin-port': String(pagePort), glb, models: '/models', flags: ['--no-open'] }, () => {}), { ports: 2 });
  try {
    const rest = JSON.parse(readFileSync(join(dir, 'sim-args.json'), 'utf8'));
    assert.deepEqual(rest.slice(rest.indexOf('--models'), rest.indexOf('--models') + 2), ['--models', '/models']);
  } finally {
    running.stop();
  }
});
