// The moves taught at the school come out of a backend's log (scripts/export-taught.mjs). The tool that keeps one is
// keep_move; in a log from before it was keep_skill, and such a log is still read.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const tilt = { parts: [{ keys: [{ at: 0.6, pitch: 12, roll: 10 }, { at: 1.4, pitch: 0, roll: 0 }] }, { hold: 0.4 }], light: [{ at: 0, color: '#3df2ff', effect: 'candle', speed: 0.3 }] };
const nod = { parts: [{ clip: 'nod', size: 1.5 }] };
const said = (chat: string, tool: string, given: unknown, answered: string) => `[tool] ${chat} ${tool} ${JSON.stringify(given)}\n[tool]   answered: ${answered}`;

test('a log is read whichever name the keeping tool had: a move kept as keep_move, and one kept as keep_skill before', () => {
  const folder = mkdtempSync(join(tmpdir(), 'lamp-school-export-'));
  try {
    const log = join(folder, 'backend.log'), out = join(folder, 'taught.json');
    writeFileSync(log, [
      'Lamp School\'s backend is on http://127.0.0.1:8811',
      said('chatOld1', 'try_move', nod, 'Try 1 is playing on their screen now. It passed the lamp\'s checks.'),
      said('chatOld1', 'keep_skill', { label: 'Big yes', title: 'Nods once, big', mark: 'nod' }, 'Kept try 1 as "Big yes". It is among their skills now.'),
      said('chatNew1', 'try_move', { parts: [{ hold: 2 }] }, 'Try 1 is playing on their screen now. It passed the lamp\'s checks.'),
      said('chatNew1', 'try_move', tilt, 'Try 2 is playing on their screen now. It passed the lamp\'s checks.'),
      said('chatNew1', 'keep_move', { label: 'Head tilt', title: 'Tips its head and looks up', mark: 'tilt' }, 'Kept try 2 as "Head tilt". It is among their moves now.'),
      // (a try the checks refused, and a keeping that was refused, are not moves)
      `[tool] chatNew2 try_move ${JSON.stringify(nod)}\n[tool]   refused: Not played.`,
      `[tool] chatNew2 keep_move ${JSON.stringify({ label: 'Nothing', title: 'Nothing', mark: 'spark' })}\n[tool]   refused: Nothing has been tried in this chat yet`,
      '',
    ].join('\n'));
    const printed = execFileSync(process.execPath, ['scripts/export-taught.mjs', log, '--out', out], { cwd: root, encoding: 'utf8' });
    assert.match(printed, /2 move\(s\) written/);
    const moves = JSON.parse(readFileSync(out, 'utf8')) as { name: string; label: string; title: string; mark: string; draft: unknown }[];
    assert.deepEqual(moves.map((one) => [one.name, one.label, one.title, one.mark]), [['big_yes', 'Big yes', 'Nods once, big', 'nod'], ['head_tilt', 'Head tilt', 'Tips its head and looks up', 'tilt']]);
    assert.deepEqual(moves[0].draft, nod);
    assert.deepEqual(moves[1].draft, tilt);                               // (the try that was kept, not the one before it)
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
});
