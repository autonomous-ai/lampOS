import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkpoint } from './gate.mjs';
import { sha } from './clips.mjs';

test('no stale, missing, late, mismatched or under-eight release opens block 3', async (t) => {
  for (const mode of [
    'changed',
    'missing',
    'late',
    'mismatch',
    'old',
    'low',
    'fraction',
    'over',
    'signal',
    'budget',
    'stop',
    'yes',
  ]) {
    const root = mkdtempSync(join(tmpdir(), 'gate-'));
    t.after(() => rmSync(root, { recursive: true, force: true }));
    const put = (key, obj) => writeFileSync(join(root, key + '.json'), JSON.stringify(obj));
    put('collection', {});
    const counts = {
      claude: { low: 7, fraction: 8.5, over: 11 }[mode] ?? 8,
      collection_sha256: sha('{}'),
    };
    const decision = { ...counts, decision: mode === 'stop' ? 'stop' : 'continue' };
    if (mode === 'old') decision.collection_sha256 = sha('old');
    if (mode === 'mismatch') decision.claude = 9;
    let clock = 0;
    const g = {
      left: () => (mode === 'budget' ? 1000 : 1000000),
      uncertain: () => mode === 'signal',
    };
    const result = checkpoint(
      root,
      g,
      () => {},
      () => clock,
      async () => {
        clock += ['late', 'missing'].includes(mode) ? 900000 : 500;
        if (mode === 'changed') put('collection', { changed: true });
        if (mode !== 'missing') {
          put('counts', counts);
          put('decision', decision);
        }
      },
    );
    if (mode === 'yes') await result;
    else await assert.rejects(result);
  }
});
