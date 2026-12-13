import { mkdtempSync, rmSync, readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { extras } from './extras.mjs';
import { measure, sha } from './clips.mjs';
import { guard } from './guard.mjs';
import { prepare } from './scorer.mjs';
process.umask(0o077);
const dir = mkdtempSync(join(tmpdir(), 'extra-check-'));
try {
  const bank = extras(process.env.MIND_EXTRA, null);
  const t = Math.floor(Date.now() / 1000);
  await measure(dir, bank, prepare(dir), guard(t, t + 18000));
  console.log(
    'Verified',
    bank.length,
    'extra targets. Seal',
    sha(readFileSync(join(process.env.MIND_EXTRA, 'extra-seal.json'))),
  );
} finally {
  rmSync(dir, { recursive: true });
}
