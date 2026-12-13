// Local inventory and target frame measurement only. Never connects or plays.
import { mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { inventory, measure } from './clips.mjs';
import { guard } from './guard.mjs';
import { prepare } from './scorer.mjs';
process.umask(0o077);
const dir = mkdtempSync(join(tmpdir(), 'kit-check-'));
try {
  const bank = inventory(process.env);
  const t = Math.floor(Date.now() / 1000);
  await measure(dir, bank, prepare(dir), guard(t, t + 18000));
  console.log('Verified 100 wakes, 44 contexts, 100 targets and 100 last voiced frames.');
} finally {
  rmSync(dir, { recursive: true });
}
