// The virtual desktop lamp in one command: starts `lamp-sim` (the real
// lamp-control and lamp-body on a simulated body, docs/simulator-lamp.md),
// pairs this computer with it in a keyring of its own, and opens the twin
// on it. The twin, the SDK and lamp-mcp then see a lamp like any other.
//
//   node examples/twin/virtual-lamp.js [--lamp-sim PATH] [--bin-dir DIR] [--dir DIR]
//        [--port N] [--twin-port N] [--glb PATH] [--camera|--camera=always] [--microphone] [--no-open] [--browser] [--try]
//
// --lamp-sim PATH   the lamp-sim binary (default: `pai-sim` on the PATH)
// --bin-dir DIR     where lamp-body and lamp-control are (default: beside lamp-sim)
// --dir DIR         the lamp's folder, short and private (default ~/.lampsim/virtual)
// --port N          the lamp's door, on 127.0.0.1 (default 7731)
// --door-host ADDR  the address the door listens on (default 127.0.0.1; the container gives 0.0.0.0 and publishes the port on the host's loopback only)
// --twin-port N     the twin's page (default 8737)
// --glb PATH        the rigged CAD for the twin (default: the repository's, which needs `git lfs pull`)
// --body mujoco     the lamp's body is MuJoCo (tools/mujoco): `python mujoco_body.py` starts first (physics, the head camera's pictures, the
//                   person stand-in, DIR/world.sock), then lamp-sim takes it with --mujoco; the real lamp-body, lamp-control, skills and
//                   voice run on it unchanged. --mujoco-python PATH (default python3: needs tools/mujoco/requirements.txt), --mujoco-body
//                   PATH and --mujoco-xml PATH (the built lamp.xml; tools/virtual-lamp.sh --body mujoco builds all of it). Default is --body sim.
//                   --render-nice N (default 10): the body starts N nicer than the voice (0: not niced), so the render cannot starve the voice's microphone.
//                   --stand-in: the person stand-in walks in the room (the body's people file stays 0 without it; the page draws no person without it).
//                   --screen-camera DEV: the room's front wall shows the laptop camera (a v4l2 device such as /dev/video0; `lavfi:SOURCE` is an ffmpeg test pattern). Off by
//                   default and PRIVATE: the body keeps only its newest picture in memory and hands it to the page over DIR/screen-out.sock; nothing is written to disk.
//                   Without it the wall takes pictures a page sends (a Mac's browser camera, on a click and a grant) on DIR/screen-feed.sock, and is a plain wall until then.
// --try             the try-it app (see try.js): the page on the LAN too, with a control panel, stimuli and
//                   an event log; no camera or microphone unless --camera / --microphone is given
// --browser         open the default browser's tab, not a window of its own (the default is a
//                   chromeless Chrome/Chromium/Edge window, the browser's own tab when none is installed)
// It pairs a fresh keyring under DIR/sdk each start (the lamp makes a new
// certificate then); to drive the lamp from your own program too, run it with
// LAMPOS_HOME=DIR/sdk. Ctrl-C stops the twin and the lamp.
import { spawn } from 'node:child_process';
import { chmodSync, closeSync, existsSync, mkdirSync, openSync, readSync, rmSync, writeFileSync } from 'node:fs';
import { createConnection, createServer } from 'node:net';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Keyring, Lamp } from '../../src/index.js';

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const GRANTS = 'body,light,speak,look,hear,sound,air,device,notes,camera,microphone';
// The try-it app's lamp has no camera or microphone grant unless that is asked for (`--camera`, `--microphone`):
// a picture of the room would sit on the LAN page. It has `speech`, so the log shows each line the lamp says
// (lamp.said).
export const TRY_GRANTS = 'body,light,speak,look,hear,sound,air,device,notes,skills,speech';
// The try-it app's lamp also takes a computer's own sound (`speaker.stream`, played on this computer) unless `--no-speaker`: it is
// what an app that plays sound needs, and it plays only on this computer's own speakers.
export function grantsFor(flags, tryApp) {
  if (!tryApp) return GRANTS;
  const camera = flags.some((f) => f === '--camera' || f.startsWith('--camera='));
  return [TRY_GRANTS, ...(flags.includes('--no-speaker') ? [] : ['speaker']), ...(camera ? ['camera'] : []), ...(flags.includes('--microphone') ? ['microphone'] : [])].join(',');
}

export function parseArguments(args) {
  const out = { flags: [] };
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === '--no-open' || arg === '--browser' || arg === '--try' || arg === '--microphone' || arg === '--page-audio' || arg === '--controls' || arg === '--real-voice' || arg === '--real-voice=second' || arg === '--stand-in' || arg === '--tasks-outside' || arg === '--services-outside' || arg === '--lan' || arg === '--no-speaker' || arg === '--camera' || arg.startsWith('--camera=')) out.flags.push(arg);
    else if (arg.startsWith('--') && args[i + 1] !== undefined) out[arg.slice(2)] = args[++i];
    else throw new Error(`unknown argument ${arg}`);
  }
  return out;
}

// What "Add a computer" gives a program on this computer unless asked otherwise (`pair --grants a,b`): everything an app needs to drive the lamp, and NOT
// the camera, the microphone or the speaker (those are asked for).
export const PAIR_GRANTS = 'body,light,speak,speech,look,hear,sound,air,device,notes,skills';
export const PAIR_VALID_MS = 5 * 60 * 1000;   // a code lives five minutes, as on a real lamp (docs/control.md)
const PAIR_NAME = /^[A-Za-z0-9._-]{1,32}$/;
const PAIR_GRANT = /^[a-z]+(,[a-z]+)*$/;
/** The ONE command that pairs a computer with a lamp, real or virtual (tools/sim-control/README.md, `lamp pair`). */
export function pairingLine({ code, pin, host = '127.0.0.1', port, name = 'my-computer' }) {
  if (!PAIR_NAME.test(name)) throw new Error('a computer name is letters, digits, . _ - (32 at most)');
  return `lamp pair ${code} --pin ${pin} --host ${host} --port ${port} --name ${name}`;
}
/** A fresh code and pin from the running lamp (`lamp-sim code`, the lamp-control that owns the door). NEVER logged: the caller shows it to one person. */
export async function mintPairing(lampSim, dir, binDir, grants = PAIR_GRANTS) {
  if (!PAIR_GRANT.test(grants)) throw new Error('grants are lowercase names separated by commas');
  return pairingFrom(await outputOf(lampSim, ['code', dir, ...binDir, '--grants', grants]));
}
/** The lamp folder's own note of where its door is and which lamp-sim minted it (no secret in it): what `pair` reads. */
export function writePairInfo(dir, info) { writeFileSync(join(dir, 'pair-info.json'), JSON.stringify(info), { mode: 0o600 }); }

// Whether the real voice has the keys its route needs, from `lamp-sim voice-keys` (it names each key and says `set` or `not set`, never a value):
// `--real-voice` (the Live route) needs `main.gemini`; `--real-voice=second` needs the relay key, or the three own ones (`own.deepseek`,
// `own.deepgram` and `own.elevenlabs` or `own.openai`). A lamp told `--real-voice` without them has no voice, whatever the flag says.
export function voiceKeySet(text, route = 'second') {
  const set = (name) => new RegExp(`^${name.replace('.', '\\.')}: set`, 'm').test(String(text));
  if (route === 'live') return set('main.gemini');
  return set('relay.key') || (set('own.deepseek') && set('own.deepgram') && (set('own.elevenlabs') || set('own.openai')));
}

// The pairing code and pin, from what `lamp-sim code` printed.
export function pairingFrom(text) {
  const given = JSON.parse(text.trim().split('\n').pop());
  if (typeof given.code !== 'string' || typeof given.pin !== 'string') throw new Error('no pairing code in what lamp-sim printed');
  return { code: given.code, pin: given.pin };
}

// Whether nothing listens on `port` of 127.0.0.1 now.
export const portFree = (port) => new Promise((resolve) => {
  const probe = createServer();
  probe.once('error', () => resolve(false));
  probe.listen(port, '127.0.0.1', () => probe.close(() => resolve(true)));
});

async function listening(port, timeoutMs) {
  const until = Date.now() + timeoutMs;
  while (Date.now() < until) {
    const open = await new Promise((resolve) => {
      const socket = createConnection({ port, host: '127.0.0.1' }, () => { socket.destroy(); resolve(true); });
      socket.on('error', () => resolve(false));
    });
    if (open) return;
    await sleep(250);
  }
  throw new Error(`the lamp did not open its door on 127.0.0.1:${port} in ${timeoutMs / 1000} s`);
}

function outputOf(program, args) {
  return new Promise((resolve, reject) => {
    const child = spawn(program, args, { stdio: ['ignore', 'pipe', 'inherit'] });
    let out = '';
    child.stdout.on('data', (chunk) => { out += chunk; });
    child.on('error', reject);
    child.on('close', (code) => (code === 0 ? resolve(out) : reject(new Error(`${program} ${args[0]} exited ${code}`))));
  });
}

// A chromeless window (`--app`) when a Chromium-based browser is installed, else the default browser.
const APP_BROWSERS = {
  linux: ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser', 'microsoft-edge'],
  darwin: ['Google Chrome', 'Chromium', 'Microsoft Edge'],
  win32: ['chrome', 'msedge'],
};

export function appCommands(url, platform = process.platform) {
  const flags = [`--app=${url}`, '--window-size=1100,720'];
  const browsers = APP_BROWSERS[platform] ?? [];
  if (platform === 'darwin') return browsers.map((name) => ['open', ['-na', name, '--args', ...flags]]);
  if (platform === 'win32') return browsers.map((name) => ['cmd', ['/c', 'start', '', name, ...flags]]);
  return browsers.map((name) => [name, flags]);
}

function spawned(program, args) {
  return new Promise((resolve) => {
    const child = spawn(program, args, { stdio: 'ignore', detached: true });
    child.on('error', () => resolve(false));
    // A program that is not there fails at once; one that is keeps running (or hands over and exits 0).
    child.on('exit', (code) => resolve(code === 0));
    setTimeout(() => { child.unref(); resolve(true); }, 800);
  });
}

async function openBrowser(url, { window = true } = {}) {
  if (window) for (const [program, args] of appCommands(url)) if (await spawned(program, args)) return;
  const [program, ...rest] = process.platform === 'darwin' ? ['open'] : process.platform === 'win32' ? ['cmd', '/c', 'start', ''] : ['xdg-open'];
  await spawned(program, [...rest, url]);
}

// Whether `path` is a glTF file (a clone without `git lfs pull` has a pointer text in its place).
export function riggedCad(path) {
  if (!existsSync(path)) return false;
  const fd = openSync(path, 'r');
  try { const head = Buffer.alloc(4); readSync(fd, head, 0, 4, 0); return head.toString('latin1') === 'glTF'; } finally { closeSync(fd); }
}

export async function start(options, log = console.log) {
  // The twin needs the rigged CAD: say so before anything starts, not as the twin's exit code.
  const cad = options.glb ?? fileURLToPath(new URL('../../../../../robots/lamp/hardware/cad/glb/lamp.glb', import.meta.url));
  if (!riggedCad(cad)) throw new Error(`${cad}: no rigged CAD here (a clone needs \`git lfs pull\`); give --glb PATH`);
  const lampSim = options['lamp-sim'] ?? 'pai-sim';
  // A real voice runs behind the page's speaker only with --real-voice AND a key for it (else lamp-sim says it needs one and goes on without): the page is told so.
  const voiceRoute = options.flags.includes('--real-voice=second') ? 'second' : options.flags.includes('--real-voice') ? 'live' : null;
  const realVoice = voiceRoute !== null && voiceKeySet(await outputOf(lampSim, ['voice-keys']).catch(() => ''), voiceRoute); // a failed call is no voice
  const dir = options.dir ?? join(homedir(), '.lampsim', 'virtual');
  const port = Number(options.port ?? 7731);
  const binDir = options['bin-dir'] ? ['--bin-dir', options['bin-dir']] : [];
    // `--models DIR`: where lamp-sim keeps the models it fetches once (the same-voice check's, the faces'), so a run's own folder going does not lose them.
    const models = options.models ? ['--models', options.models] : [];
  // Both ports are taken before anything starts, so a busy one says so instead of ending in a stack.
  for (const [what, number] of [['the lamp\'s door', port], ['the twin\'s page', Number(options['twin-port'] ?? 8737)]]) {
    if (!(await portFree(number))) throw new Error(`${what} port ${number} is in use on 127.0.0.1: give another ${what.includes('door') ? '--port' : '--twin-port'}`);
  }
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  chmodSync(dir, 0o700);
  const tryApp = options.flags.includes('--try');
  // The camera wall draws the picture the page asks the twin for, which the twin gives to a lamp that has the camera grant: with the MuJoCo body that
  // camera is the body's own head camera (lamp-sim opens no host camera), so asking for it adds nothing a page could not see.
  if (options.body === 'mujoco' && options['screen-camera'] && !options.flags.some((f) => f === '--camera' || f.startsWith('--camera='))) options.flags.push('--camera=always');
  const lanOn = options.flags.includes('--lan') || options['lan-address'] !== undefined;
  if (options.body !== undefined && options.body !== 'sim' && options.body !== 'mujoco') throw new Error(`--body is sim or mujoco, not ${options.body}`);
  const children = [];
  const stop = () => { for (const child of children) child.kill('SIGTERM'); };
  try {
    let mujoco = [];
    let screenSock;
    let bodyEnded = new Promise(() => {});
    if (options.body === 'mujoco') {
      const bodyPy = options['mujoco-body'] ?? fileURLToPath(new URL('../../../../tools/mujoco/world/mujoco_body.py', import.meta.url));
      const xml = options['mujoco-xml'] ?? fileURLToPath(new URL('../../../../tools/mujoco/lamp/build/lamp.xml', import.meta.url));
      for (const [what, path] of [['the MuJoCo body', bodyPy], ['the lamp model (tools/mujoco/lamp/build_assets.py builds it)', xml]]) {
        if (!existsSync(path)) throw new Error(`--body mujoco: ${what} is not at ${path}`);
      }
      // --screen-camera DEV: the wall shows the laptop's camera (PRIVATE, off by default): the body textures it for the lamp's own eyes and hands its newest picture to the page from memory (DIR/screen-out.sock).
      const screen = options['screen-camera'];
      screenSock = screen ? join(dir, 'screen-out.sock') : undefined;
      // The render (and the laptop-camera feed it runs) starts 10 nicer than the real voice: on a loaded computer the voice's capture loop fell 80 ms behind its speaker clock and the voice ended
      // (ReferenceBacklog). `nice` execs the program, so the child is the body itself. --render-nice 0 leaves it alone; Windows has no `nice`.
      const niceBy = options['render-nice'] === undefined ? 10 : Number(options['render-nice']);
      const [bodyProgram, bodyHead] = niceBy > 0 && process.platform !== 'win32' ? ['nice', ['-n', String(niceBy)]] : [undefined, []];
      const python = options['mujoco-python'] ?? 'python3';
      const body = spawn(bodyProgram ?? python, [...bodyHead, ...(bodyProgram ? [python] : []), bodyPy, '--dir', dir, '--lamp-xml', xml, ...(screen ? ['--screen-camera', screen] : ['--screen-feed']), ...(options.flags.includes('--stand-in') ? ['--stand-in'] : [])], {
        env: { ...process.env, MUJOCO_GL: process.env.MUJOCO_GL ?? 'egl' }, stdio: ['ignore', 'pipe', 'inherit'],
      });
      children.push(body);
      bodyEnded = new Promise((_, reject) => body.on('close', (code) => reject(new Error(`the MuJoCo body ended (${code})`))));
      bodyEnded.catch(() => {});
      // It listens for lamp-sim on DIR/world.sock once its model is loaded and its renderers are warm.
      let late;
      try {
        await Promise.race([new Promise((resolve) => {
          let text = '';
          body.stdout.on('data', (chunk) => { text += chunk; if (/listening on/.test(text)) resolve(); });
        }), bodyEnded, new Promise((_, reject) => { late = setTimeout(() => reject(new Error('the MuJoCo body did not say it was listening in 120 s')), 120_000); })]);
      } finally { clearTimeout(late); }
      mujoco = ['--mujoco', join(dir, 'world.sock')];
    }
    const lamp = spawn(lampSim, ['run', dir, ...binDir, '--listen', `${options['door-host'] ?? '127.0.0.1'}:${port}`, ...mujoco, ...models, ...options.flags.filter((f) => f !== '--no-open' && f !== '--browser' && f !== '--try' && f !== '--no-speaker' && f !== '--stand-in' && f !== '--lan')], { stdio: ['ignore', 'inherit', tryApp ? 'pipe' : 'inherit'], env: tryApp && !options.flags.includes('--no-speaker') ? { LAMP_CONTROL_SPEAKER: 'on', ...process.env } : process.env });
    children.push(lamp);
    // The lamp's journal (lamp-control's lines on its standard error) is still ours to see, and the try-it app's twin gets each
    // line on its standard input, to show in the corner what a program asked of the lamp (agent-feed.js). Lines before the twin is up are not kept.
    let toTwin = null;
    if (tryApp) {
      let partial = '';
      lamp.stderr.on('data', (chunk) => {
        process.stderr.write(chunk);
        partial += chunk;
        const lines = partial.split('\n');
        partial = lines.pop().slice(-4096);
        if (toTwin) for (const line of lines) if (/^(?:pai|lamp)-control: c_/.test(line)) toTwin.write(`${line}\n`, () => {});
      });
    }
    const ended = new Promise((_, reject) => lamp.on('close', (code) => reject(new Error(`lamp-sim ended (${code})`))));
    ended.catch(() => {});
    await Promise.race([listening(port, 60_000), ended, bodyEnded]);
    // lamp-control answers on its admin socket a moment after its door opens.
    const grants = grantsFor(options.flags, tryApp);
    const given = pairingFrom(await outputOf(lampSim, ['code', dir, ...binDir, '--grants', grants]));
    // The try-it app shows what OTHER programs ask of the lamp (agent-feed.js tells them from the viewer by the client id, the hash of a
    // keyring's one key). A program run the documented way, with LAMPOS_HOME=<dir>/sdk, must not share the viewer's key, so the viewer
    // pairs in a keyring of its own and `sdk` gets a pairing (same grants) for the programs. Without the try-it app there is no caption
    // and one keyring.
    const home = join(dir, 'sdk');
    rmSync(home, { recursive: true, force: true });
    const viewerHome = tryApp ? join(dir, 'viewer') : home;
    if (tryApp) rmSync(viewerHome, { recursive: true, force: true });
    const pairing = await Lamp.pair(given.code, '127.0.0.1', { pin: given.pin, port, name: 'virtual lamp viewer', keyring: new Keyring(viewerHome) });
    if (tryApp) {
      const yours = pairingFrom(await outputOf(lampSim, ['code', dir, ...binDir, '--grants', grants]));
      await Lamp.pair(yours.code, '127.0.0.1', { pin: yours.pin, port, name: 'your programs', keyring: new Keyring(home) });
    }
    log(`paired with ${pairing.name} as ${pairing.client}; your own programs: LAMPOS_HOME=${home}, or pair them as with a real lamp (\`pair\` prints the command)`);
    // From here a code can be asked for (`pair`): lamp-control keeps ONE pending code, so one asked for while the page pairs itself would undo the page's.
    writePairInfo(dir, { port, lampSim, binDir: options['bin-dir'] ?? null });
    const twin = spawn(process.execPath, [fileURLToPath(new URL('server.js', import.meta.url)), '--port', String(options['twin-port'] ?? 8737), ...(options.glb ? ['--glb', options.glb] : []),
      ...(screenSock ? ['--screen-camera', '--screen-sock', screenSock] : []),
      ...(options.flags.includes('--stand-in') ? ['--stand-in'] : []),
      ...(tryApp ? ['--door-port', String(port), ...(options['bin-dir'] ? ['--bin-dir', options['bin-dir']] : [])] : []),
      // The page is for this computer only and needs no key, unless --lan (or --lan-address) puts it on the network: then it keeps its key.
      // In a container (--publish-on its own address) Docker's published port reaches the page there: the Host and Origin checks stay loopback's.
      ...(lanOn ? ['--lan', ...(options['lan-address'] ? ['--lan-address', options['lan-address']] : [])] : ['--no-key', ...(options['publish-on'] ? ['--publish-on', options['publish-on']] : [])]),
      // The lamp's own reach map, the file lamp-sim wrote for its body (crates/sim/src/reach.rs): the panel shows what the map allows each joint at
      // the pose the lamp is in (the pitch at this arm, the yaw and the roll from its turn runs), not only the body's widest bounds.
      ...(tryApp && existsSync(join(dir, 'reach-map.json')) ? ['--reach-map', join(dir, 'reach-map.json')] : []),
      ...(tryApp ? ['--stim-dir', dir, '--agent-feed', pairing.client, ...(options.flags.includes('--page-audio') ? ['--page-audio-sock', join(dir, 'page-audio.sock'), '--page-audio-voice', realVoice ? 'yes' : 'no'] : []), '--lamp-sim', lampSim, '--ring-file', join(dir, 'ring.json')] : [])], {
      env: { ...process.env, LAMPOS_HOME: viewerHome }, stdio: [tryApp ? 'pipe' : 'ignore', 'pipe', 'inherit'],
    });
    children.push(twin);
    if (tryApp) { toTwin = twin.stdin; toTwin.on('error', () => { toTwin = null; }); }
    // The twin prints its local URL, and with --lan the one on this computer's network too.
    const urls = await new Promise((resolve, reject) => {
      let text = '';
      let timer;
      twin.stdout.on('data', (chunk) => {
        text += chunk;
        const local = /http:\/\/localhost:\d+\/(?:\?t=\S+)?(?=\s)/.exec(text)?.[0];
        const network = /on your network: (http:\/\/[\d.]+:\d+\/\?t=\S+)/.exec(text)?.[1];
        if (local && (network || !lanOn)) resolve({ local, network });
        else if (local) timer ??= setTimeout(() => resolve({ local }), 1500);
      });
      twin.on('close', (code) => reject(new Error(`the twin ended (${code})`)));
    });
    const url = urls.local;
    log(`the virtual lamp: ${url}`);
    if (!options.flags.includes('--no-open')) openBrowser(url, { window: !options.flags.includes('--browser') }).catch(() => {});
    // Rejects when the lamp or the twin ends; a caller that stops them itself need not look.
    const closed = Promise.race([ended, bodyEnded, new Promise((_, reject) => twin.on('close', () => reject(new Error('the twin ended'))))]);
    closed.catch(() => {});
    return { url, network: urls.network, home, stop, closed };
  } catch (error) {
    stop();
    throw error;
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  let options;
  try { options = parseArguments(process.argv.slice(2)); } catch (error) { console.error(`${error.message}\nusage: see the top of this file`); process.exit(2); }
  try {
    const running = await start(options);
    process.on('SIGINT', () => { running.stop(); process.exit(0); });
    process.on('SIGTERM', () => { running.stop(); process.exit(0); });
    await running.closed;
  } catch (error) {
    console.error(`virtual-lamp: ${error.message}`);
    process.exit(1);
  }
}
