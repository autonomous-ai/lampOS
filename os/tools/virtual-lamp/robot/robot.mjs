// CI only. A fresh, unprivileged container without keys, devices or network.
import assert from 'node:assert/strict';
import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { once } from 'node:events';
import { closeSync, existsSync, lstatSync, mkdirSync, openSync, readdirSync, readFileSync } from 'node:fs';
import { createConnection } from 'node:net';
import { createInterface } from 'node:readline';
import { setTimeout as sleep } from 'node:timers/promises';

const hardware = ['voice', 'ears', 'eyes', 'body', 'light', 'air', 'expression', 'controls'];
const expected = new Set(['voice', 'ears']);
const root = process.cwd();
const units = new Map();
const options = { encoding: 'utf8', timeout: 5000 };
const read = path => readFileSync(path, 'utf8');

function start(name, args = [], env = {}, stderr = 'inherit') {
  const child = spawn(name, args, { env: { ...process.env, ...env }, stdio: ['ignore', 'inherit', stderr] });
  units.set(name, child);
}

function checkUnits() {
  for (const [name, child] of units) {
    assert(child.pid && child.exitCode === null && child.signalCode === null,
      `${name} exited: ${child.signalCode ?? child.exitCode}`);
  }
}

async function waitFor(description, probe, timeout = 20_000) {
  const deadline = performance.now() + timeout;
  do {
    checkUnits();
    const result = probe();
    if (result) return result;
    await sleep(100);
  } while (performance.now() < deadline);
  assert.fail(`Timed out waiting for ${description}`);
}

function checkUnitConditions() {
  // Evaluate the product's hardware triggers with systemd itself, without
  // running a privileged init. Setup completion is independent of hardware.
  const selected = new Set();
  for (const name of ['voice', 'name', 'phonon', 'ears', 'eyes', 'eyes-camera.socket', 'eyes-camera@',
    'seen', 'body', 'body-port', 'waking', 'air', 'air-clock', 'expression', 'controls']) {
    const unit = 'lamp-' + name + (name.endsWith('.socket') ? '' : '.service');
    const triggers = read('/opt/product/' + unit).split('\n').filter(line => /^Condition\w+=\|/.test(line));
    assert(triggers.some(line => line.includes('/etc/lampOS/parts/')), unit);
    const result = spawnSync('systemd-analyze', ['condition', ...triggers], options);
    if (result.status === 0) selected.add(name);
    else assert.equal(result.status, 1, unit + ': ' + (result.error ?? result.stderr));
  }
  // The name listener and Phonon share voice's marker. The stand-in
  // replaces this whole group in a keyless virtual robot.
  assert.deepEqual(selected, new Set(['voice', 'name', 'phonon', 'ears']));
  console.log('Selected hardware units:', [...selected]);
}

function health() {
  const result = spawnSync('lamp-health', ['show', '--json'], options);
  // Missing parts yield 3 at startup. The host board can warn in a container.
  assert([0, 1, 2, 3].includes(result.status), String(result.error ?? result.stderr));
  return JSON.parse(result.stdout).health;
}

function ready() {
  const report = health();
  if (!report) return false;
  const items = new Map(report.items.map(item => [item.name, item.level]));
  for (const name of items.keys()) assert(name === 'board' || expected.has(name), name);
  return report.missing.length === 0 && [...expected].every(part => items.get(part) === 'ok');
}

function checkSkills() {
  // The CLI keeps excluded packages visible with the first missing part.
  const listing = execFileSync('lamp-skills', ['list', '--dir', '/opt/skills'], options);
  const rows = new Map();
  for (const line of listing.trimEnd().split('\n').slice(1)) {
    if (line.startsWith('The skills here')) break;
    const [, name, status] = line.match(/^(\S+)\s+\S+\s+\S+\s+(.+)$/);
    assert(!rows.has(name), line);
    rows.set(name, status);
  }
  const manifests = JSON.parse(read('manifests.json'));
  assert.deepEqual(new Set(rows.keys()), new Set(Object.keys(manifests)));
  const eligible = [], tools = new Set();
  for (const [name, skill] of Object.entries(manifests)) {
    const missing = (skill.needs ?? []).find(part => !expected.has(part));
    if (missing) {
      assert.equal(rows.get(name), 'not loaded: needs ' + missing, name);
    } else {
      assert.doesNotMatch(rows.get(name), /not loaded/, name);
      if (skill.enabled === false) continue;
      eligible.push(name);
      if (skill.tool) tools.add(skill.tool);
      if (skill.stop?.tool) tools.add(skill.stop.tool);
    }
  }
  assert(eligible.includes('faq') && eligible.length < rows.size && tools.has('lamp_help'));
  // Trigger-only skills do not appear in tools.json. Check each actual load too.
  const prefix = 'lamp-skills: loaded ';
  const loads = read('skills.log').split('\n').filter(line => line.startsWith(prefix));
  assert(loads.length > 0, 'no inventory from lamp-skills');
  for (const line of loads) assert.deepEqual(JSON.parse(line.slice(prefix.length)).sort(), eligible.sort());
  const offered = JSON.parse(read('tools/tools.json')).tools.map(tool => tool.name);
  assert.deepEqual(offered.sort(), [...tools].sort());
  console.log('Eligible skills:', eligible, 'of', rows.size);
}

async function ask(path, request, count) {
  const socket = createConnection(path);
  socket.setTimeout(10_000, () => socket.destroy(new Error(path + ' timed out')));
  const lines = createInterface({ input: socket });
  try {
    const replies = [];
    socket.write(JSON.stringify(request) + '\n');
    for await (const line of lines) {
      replies.push(JSON.parse(line));
      if (replies.length === count) return replies;
    }
    assert.fail(path + ' closed before its reply');
  } finally {
    lines.close();
    socket.destroy();
  }
}

async function main() {
  execFileSync('robot-parts', [], options);
  const parts = readdirSync('/etc/lampOS/parts');
  assert.deepEqual(new Set(parts), expected);
  for (const part of parts) {
    const marker = lstatSync('/etc/lampOS/parts/' + part);
    assert(marker.isFile() && marker.size === 0, part);
  }
  checkUnitConditions();
  for (const dir of ['bus', 'tasks', 'state', 'tools']) mkdirSync(dir, { mode: 0o700 });
  process.env.LAMP_BUS_ROOT = root + '/bus';
  // Give health all eight hardware candidates. Only the product filter
  // knows which to remove. Check before either part can report.
  start('lamp-health', ['serve', ...hardware.flatMap(part => ['--expect', part])]);
  const initial = await waitFor('initial health', health);
  assert.deepEqual(new Set(initial.missing), expected);
  console.log('Health expects:', initial.missing);
  start('robot-voice', ['/opt/skills'], { LAMP_SIM_SPEAKER: 'silent' });
  start('lamp-ears', ['--device', 'bus:mic1'], { LAMP_PRIVACY_CONTROLS: 'no-slide' });
  start('node', ['/opt/think-standin.mjs', 'think.sock', 'tasks']);
  const log = openSync('skills.log', 'w');
  start('lamp-skills', ['--dir', '/opt/skills', '--bus-root', root + '/bus', '--say-socket', root + '/say.sock',
    '--tools-dir', root + '/tools', '--state-dir', root + '/state', '--utc-offset-minutes', '0'],
    { LAMP_SKILLS_ASK: 'skip' }, log);
  closeSync(log);
  const files = ['tools/tools.json', 'tools/call.sock', 'think.sock', 'say.sock', 'manifests.json'];
  await waitFor('skills and voice sockets', () => files.every(path => existsSync(path)));
  await waitFor('ears/level', () => existsSync('ears-ready'), 45_000);
  await waitFor('voice and ears health', ready);
  checkSkills();
  const [answer] = await ask('think.sock', { prompt: 'Give me one short desk-break tip.' }, 1);
  assert.equal(answer.text, 'Time for a short walk.');
  const [startEvent, end] = await ask('say.sock', { skill: 'bridge', text: answer.text, exact: true }, 2);
  assert.equal(startEvent.event, 'begun');
  assert.equal(end.outcome, 'spoken');
  assert.equal(read('spoken'), answer.text, 'voice/line');
  assert(ready(), JSON.stringify(health()));
  checkUnits();
  console.log('Virtual robot answered:', answer.text);
}

try {
  await main();
} catch (error) {
  if (existsSync('skills.log')) console.error(read('skills.log').slice(-2000));
  throw error;
} finally {
  await Promise.all([...units.values()].map(async child => {
    if (child.exitCode === null && child.signalCode === null && child.pid) {
      const exited = once(child, 'exit');
      child.kill();
      await exited;
    }
  }));
}
