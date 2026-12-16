// Pairs a program on the HOST with this lamp, into the mounted folder, so the SDK, lamp-mcp and OpenClaw there can use it with
// LAMPOS_HOME=<folder>/sdk. Run by the entrypoint after the lamp is up: `node pair-host.mjs CODE PIN PORT KEYRING_DIR`.
import { Keyring, Lamp } from '/opt/lampos/lampOS/tools/sim-control/src/index.js';
const [code, pin, port, dir] = process.argv.slice(2);
const pairing = await Lamp.pair(code, '127.0.0.1', { pin, port: Number(port), name: 'program on this computer', keyring: new Keyring(dir) });
console.log(`paired ${pairing.name} as ${pairing.client}`);
