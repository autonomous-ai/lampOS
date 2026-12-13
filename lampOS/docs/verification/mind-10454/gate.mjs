import assert from 'node:assert/strict';
import { existsSync, lstatSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { performance } from 'node:perf_hooks';
import { setTimeout as sleep } from 'node:timers/promises';
import { sha } from './clips.mjs';
import { stopReserve } from './blocks.mjs';

function read(root, name) {
  const path = join(root, name + '.json');
  const stat = lstatSync(path);
  assert(stat.isFile() && stat.nlink === 1 && stat.size <= 65536);
  return JSON.parse(readFileSync(path, 'utf8'));
}
// The holder alone writes a decision, under lock after the PM's release.
// A failed read or missing release can only stop, never open the next block.
export async function checkpoint(root, g, check, now = () => performance.now(), pause = sleep) {
  const end = now() + 900000;
  const path = join(root, 'collection.json');
  const digest = sha(readFileSync(path));
  while (true) {
    assert(now() < end && g.left() > stopReserve && !g.uncertain());
    check();
    const hasCounts = existsSync(join(root, 'counts.json'));
    const hasDecision = existsSync(join(root, 'decision.json'));
    if (hasCounts || hasDecision) {
      const counts = read(root, 'counts');
      assert(
        counts.collection_sha256 === digest &&
          Number.isInteger(counts.claude) &&
          counts.claude >= 8 &&
          counts.claude <= 10,
      );
      if (hasDecision) {
        const decision = read(root, 'decision');
        assert(
          decision.decision === 'continue' &&
            decision.claude === counts.claude &&
            decision.collection_sha256 === digest,
        );
        assert.equal(sha(readFileSync(path)), digest);
        return;
      }
    }
    await pause(500);
  }
}
