// The MuJoCo virtual lamp's demo script (sim only): through the real lamp-control and lamp-body of
// `lamp-sim run DIR --mujoco SOCKET`, the lamp plays the recorded nod and greeting, and once the person
// stand-in has stopped in front of the desk, it makes ONE look toward it and settles (no scan).
// Usage: node demo.mjs SDK_DIR LAMP_DIR BIN_DIR PORT LOOK_YAW LOOK_PITCH
// The pairing code is read here from `lamp-sim code` and never printed.
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
const [sdk, dir, bin, port, yaw, pitch] = process.argv.slice(2);
const { Keyring, Lamp } = await import(join(sdk, 'src/index.js'));
const { pairingFrom } = await import(join(sdk, 'examples/twin/virtual-lamp.js'));
const t0 = Date.now();
const say = (...words) => console.log(`demo +${((Date.now() - t0) / 1000).toFixed(1)}s`, ...words);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const given = pairingFrom(execFileSync(join(bin, 'lamp-sim'), ['code', dir, '--bin-dir', bin, '--grants', 'body'], { encoding: 'utf8' }));
const keyring = new Keyring(join(dir, 'sdk-demo'));
const pairing = await Lamp.pair(given.code, '127.0.0.1', { pin: given.pin, port: Number(port), name: 'mujoco-demo', keyring });
const lamp = await Lamp.connect(pairing.lamp, { keyring });
say('paired; waiting for the lamp to stand');
await sleep(Number(process.env.DEMO_STAND_MS ?? 9000));
for (const name of ['nod', 'greeting']) {
  try {
    const done = await lamp.gesture(name, { wait: true });
    say(`gesture ${name}:`, JSON.stringify(done));
  } catch (e) { say(`gesture ${name} refused:`, e.code, e.message); }
  await sleep(1200);
}
// The stand-in stops in front of the desk at the bridge's --walk end; look once it is there.
await sleep(Math.max(0, Number(process.env.DEMO_LOOK_AT_S ?? 24) * 1000 - (Date.now() - t0)));
try {
  await lamp.withLease(['body'], async () => {
    const done = await lamp.look({ yaw: Number(yaw), pitch: Number(pitch) }, { wait: true });
    say('look:', JSON.stringify(done));
    await sleep(8000); // settle, held where it looked, to the end of the video
  });
} catch (e) { say('look refused:', e.code, e.message); }
say('end');
process.exit(0);
