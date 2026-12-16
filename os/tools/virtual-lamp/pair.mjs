// `pair`: a fresh pairing code for a program on this computer, in the command a REAL lamp takes (tools/sim-control/README.md, `lamp pair`):
//   node pair.mjs [--name NAME] [--grants a,b]       (tools/virtual-lamp.sh pair, tools/virtual-lamp-docker.sh pair)
// The line is the only thing on stdout, one line, so it copies and pastes; the note goes to stderr. The code and pin are shown to whoever ran this and
// nowhere else: not logged, not written to a file. The default grants are "Add a computer"'s (no camera, microphone or speaker: ask with --grants).
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { PAIR_GRANTS, PAIR_VALID_MS, mintPairing, pairingLine } from '../../tools/sim-control/examples/twin/virtual-lamp.js';

const args = process.argv.slice(2);
const opt = (name) => { const i = args.indexOf(`--${name}`); return i >= 0 ? args[i + 1] : undefined; };
for (const a of args) if (a.startsWith('--') && !['--name', '--grants'].includes(a)) { console.error(`pair: unknown option ${a} (usage: pair [--name NAME] [--grants a,b])`); process.exit(2); }
// (a container: the entrypoint's link; `docker exec` has the image's HOME, not the lamp's)
const homes = [homedir(), '/lamp/current', '/home/lamp/run/current'].filter((h) => existsSync(h));
const found = homes.flatMap((home) => readdirSync(home).filter((n) => n.startsWith('.lampsim-try-') && existsSync(join(home, n, 'pair-info.json'))).map((n) => join(home, n)))
  .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0];
if (!found) { console.error('pair: no virtual lamp is running (start it first: tools/virtual-lamp.sh or tools/virtual-lamp-docker.sh)'); process.exit(1); }
const info = JSON.parse(readFileSync(join(found, 'pair-info.json'), 'utf8'));
try {
  const given = await mintPairing(info.lampSim, found, info.binDir ? ['--bin-dir', info.binDir] : [], opt('grants') ?? PAIR_GRANTS);
  console.log(pairingLine({ ...given, port: info.port, name: opt('name') }));
  console.error(`(valid ${PAIR_VALID_MS / 60000} minutes, for one computer: run it where the program is${opt('grants') ? '' : '; no camera, microphone or speaker: add --grants to ask for them'})`);
} catch (error) { console.error(`pair: ${error.message}`); process.exit(1); }
