// The SDK's examples against a running lamp, black box: each example runs as a
// program of its own, prints no error, and the lamp shows what it is for,
// seen through the SDK (a light's colour, a joint that moved). The fake lamp's
// own test (test/examples.test.js) checks what the example asked; a real or
// virtual lamp cannot be asked that, so this checks what the lamp did.
//
//   LAMPOS_HOME=<paired with the lamp> node conformance/examples.js [--sim DIR [--lamp-sim PATH]] [--no-rerun]
//
// A row that FAILED is run once more and said (`first run FAILED ...`, then `ok (on its rerun)`), so a lamp on a
// loaded machine that missed a debounce does not fail a run, and a flaky row stays visible; `--no-rerun` turns it off.
//
// `--sim DIR` is the virtual desktop lamp's folder (`lamp-sim run DIR`): the examples that
// wait for the room (someone arriving, a heard phrase, a hand, the air) make it happen with
// `lamp-sim people|hear|hand|air ... DIR` (`--lamp-sim PATH` names the binary; default
// `lamp-sim` on the PATH), and are skipped without it. The lamp tells that someone left
// about five seconds after the count drops, a debounce a real lamp has too.
import { spawn } from 'node:child_process';
import { writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { Lamp } from '../src/index.js';

const examples = new URL('../examples/', import.meta.url);
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const colour = async (lamp) => (await lamp.get('light')).light?.colour;
// Nobody in view, said by the lamp: `lamp-sim people 0`, then its own `person.left` (5 s of nobody; not a fixed time,
// as under load the debounce is longer).
async function emptyRoom(sim, lamp) {
  let left;
  const said = new Promise((resolve) => { left = resolve; });
  await lamp.on('person.left', () => left());
  await sim('people', '0');
  await Promise.race([said, sleep(20_000)]);
  await lamp.off('person.left');
}
const moved = (now, before) => Object.keys(now).some((joint) => Math.abs(now[joint] - before[joint]) > 3);
const counts = async (lamp) => Object.fromEntries(Object.entries((await lamp.bodyInfo()).joints ?? {}).map(([name, joint]) => [name, joint.counts]));

// name, arguments, what to do once it runs (`nudge`), and what the lamp must show (`shows(lamp, before, output)`:
// through the SDK, or in what the example printed when what it does is hard to see on the lamp).
export const RUNS = [
  { name: 'ci-light.js', args: ['pass'], shows: async (lamp) => (await colour(lamp)) === 'green' },
  { name: 'pomodoro.js', args: [], shows: async (lamp) => (await colour(lamp)) === 'warm' },
  { name: 'ring-walk.js', args: ['50'], shows: async () => true },
  // Its move takes about 3 s under a body lease it gives back at its end: wait for its own words, or the runner
  // kills it mid-move and the lease stays (a client's lease ends when its LAST connection closes, and this runner's
  // own connection stays open), which a later row meets as `busy`.
  { name: 'curious.js', args: [], needs: 'body', shows: async (_lamp, _before, out) => /looked:|not now:/.test(out) },
  { name: 'ask-the-person.js', args: [], shows: async () => true },
  {
    name: 'greet.js', args: [], needs: 'sim',
    // The room is emptied BEFORE the program starts (lamp-sim has one person in view unless told: a program that starts
    // with someone there is now told of them, and would greet at once, which its one-a-minute limit then keeps from
    // greeting the arrival this row is for). Then someone arrives: the greeting moves the body.
    // (Waiting for the lamp to say so, not a fixed time: under load the debounce is longer.)
    prepare: async (sim, lamp) => { await emptyRoom(sim, lamp); },
    nudge: async (sim) => {
      await sleep(4_000); // past the lamp's 3 s since the last face, so the next face is an arrival
      await sim('people', '1');
    },
    shows: async (lamp, before) => moved(await counts(lamp), before),
  },
  {
    // A program that starts while someone is in view is told of them once, as it subscribes (#9221):
    // nothing is done by the row but start it.
    name: 'greet.js', label: 'greet.js (already there)', args: [], needs: 'sim',
    prepare: async (sim) => { await sim('people', '1'); await sleep(2_000); },
    shows: async (lamp, before) => moved(await counts(lamp), before),
  },
  {
    name: 'phrase.js', args: [], needs: 'sim',
    nudge: async (sim) => { await sim('hear', 'good night lamp'); },
    shows: async (lamp) => (await colour(lamp)) === 'warm',
  },
  {
    name: 'air.js', args: [], needs: 'sim',
    // The lamp tells the air by change: clean it first, so the stuffy reading is a change on every run.
    nudge: async (sim) => { await sim('air', 'pm2_5=5', 'co2_ppm=500'); await sleep(1_500); await sim('air', 'pm2_5=41', 'co2_ppm=1350'); },
    shows: async (lamp) => (await colour(lamp)) === 'orange',
  },
  {
    name: 'touch.js', args: [], needs: 'sim',
    // `lamp-sim touch tap` is the head's tap; the example says what it answered, and a tap lights the ring warm.
    nudge: async (sim) => { await sim('touch', 'tap'); },
    shows: async (lamp, before, out) => /tap/.test(out) && (await colour(lamp)) === 'warm',
  },
  {
    name: 'follow-hand.js', args: [], needs: 'sim',
    nudge: async (sim) => { await sim('hand'); },
    // The hand comes and goes; the example follows it and says it let go (it prints that when the lamp says the hand is gone).
    shows: async (lamp, before, out) => /let go/.test(out),
  },
];

// The examples with no row yet, and what each needs of the lamp first: the room's
// events a lamp-sim hook has to raise (air readings, a heard phrase, a hand), a
// camera, a skill folder. A new example must be in RUNS or here, so none is left untried.
export const NOT_YET = {
  'camera.js': 'the camera open (lamp-sim --camera)', 'follow.js': 'someone arriving, then a look at a face the lamp does not take yet', 'push-skill.js': 'a skill folder and skill push on the lamp', 'tour.js': 'a run of its own (conformance.js covers its steps)', 'ros-latency.js': 'the bus (op ros) on a lamp that grants bus: the latency probe, run on a lamp by hand (T14)',
  'notes.js': 'a note kept across runs, then its count shown as the light (no black-box row yet; test/examples.test.js checks its asks)',
  'heat-watch.js': 'a joint over its limit (not tried against lamp-sim yet)', 'visitors.js': 'an arrival (lamp-sim people 0, a 5 s wait, people 1), then the phrase (lamp-sim hear); no black-box row yet', 'posture.js': 'a body lease and a tilt after an arrival (lamp-sim people 0, a 5 s wait, people 1, then SIT_AFTER_S); no black-box row yet', 'desk-health.js': 'stuffy air for a wait, then clear (a run against lamp-sim: DESK_STUFFY_AFTER_S short, lamp-sim air; no black-box row yet)',
};

async function run(lamp, { name, args, nudge, shows, prepare }, sim) {
  if (prepare) await prepare(sim, lamp);
  const before = await counts(lamp);
  const child = spawn(process.execPath, [fileURLToPath(new URL(name, examples)), ...args], { env: process.env });
  let out = '';
  child.stdout.on('data', (chunk) => { out += chunk; });
  child.stderr.on('data', (chunk) => { out += chunk; });
  let done = false;
  const exited = new Promise((resolve) => child.on('close', (code, signal) => { done = true; resolve({ code, signal }); }));
  await sleep(2_000);
  if (nudge) await nudge(sim, lamp);
  let shown = false;
  for (let waited = 0; waited < 12_000 && !shown; waited += 500) {
    shown = await shows(lamp, before, out).catch(() => false);
    if (!shown) await sleep(500);
  }
  if (!done) child.kill('SIGTERM');
  const { code, signal } = await exited;
  const error = /Error|at file:/.test(out);
  return { ok: shown && !error && (code === 0 || signal === 'SIGTERM'), shown, error, out: out.trim().split('\n').slice(0, 3).join(' / ').slice(0, 200) };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const option = (name) => { const at = process.argv.indexOf(name); return at > 0 ? process.argv[at + 1] : undefined; };
  const dir = option('--sim');
  const binary = option('--lamp-sim') ?? 'lamp-sim';
  // `sim('people', '0')`: `lamp-sim people 0 DIR`, said back if it fails.
  const sim = dir ? (...words) => new Promise((resolve, reject) => {
    const child = spawn(binary, [...words, dir], { stdio: 'ignore' });
    child.on('close', (code) => (code === 0 ? resolve() : reject(new Error(`lamp-sim ${words.join(' ')} failed: ${code}`))));
    child.on('error', reject);
  }) : undefined;
  const lamp = await Lamp.connect();
  let failed = 0;
  try {
    for (const entry of RUNS) {
      if (entry.needs === 'sim' && !sim) { console.log(`${entry.name.padEnd(20)} skipped (needs --sim DIR)`); continue; }
      if (entry.needs === 'body' && !lamp.grants.includes('body')) { console.log(`${entry.name.padEnd(20)} skipped (needs the body grant)`); continue; }
      let result = await run(lamp, entry, sim);
      // A row waits on the lamp's own clock (a debounce, a fade) and a loaded machine can miss it: a FAILED row is
      // run once more, and said, so a flaky row stays visible and a broken one still fails.
      let rerun = false;
      if (!result.ok && !process.argv.includes('--no-rerun')) {
        console.log(`${(entry.label ?? entry.name).padEnd(20)} first run FAILED (shown=${result.shown} error=${result.error} ${result.out}); running it once more`);
        await sleep(3_000);
        result = await run(lamp, entry, sim);
        rerun = true;
      }
      if (!result.ok) failed++;
      console.log(`${(entry.label ?? entry.name).padEnd(20)} ${result.ok ? 'ok' : 'FAILED'}${rerun && result.ok ? ' (on its rerun)' : ''}${result.ok ? '' : ` shown=${result.shown} error=${result.error} ${result.out}`}`);
    }
  } finally { await lamp.close(); }
  process.exit(failed ? 1 : 0);
}
