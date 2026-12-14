import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { isAbsolute, join } from 'node:path';
import { readFileSync, writeFileSync, mkdirSync, statSync, realpathSync } from 'node:fs';

export const sha = (b) => createHash('sha256').update(b).digest('hex');
export const categories = ['facts', 'context', 'uncertainty', 'tools', 'social'];
export const setHash = '70a5af62b2ff01dc74e8e5e6ce81165db2367c20659e1630546c49553f1ccb30';
export const sealHash = '59e96dfb71426829486f44c2b73ef286d521d8003765a77b760963885ee4e995';
const slotHashes = [
  '2aa633509f397917ab3d7396ab30636f1aa420f70be1b2fcd93388e3e6472ea7',
  '6c2c0fa3bfaa700201a4b9a1bba22f1a77e06942aa23488cd31864ee9cb299d2',
];
function checked(file, digest) {
  const raw = readFileSync(file);
  assert.equal(sha(raw), digest);
  return JSON.parse(raw);
}
export function verifyFile(clip) {
  assert(statSync(clip.file).isFile() && statSync(clip.file).size < 16000000);
  assert.equal(sha(readFileSync(clip.file)), clip.digest);
}
export function inventory({ MIND_KIT: kit, MIND_SET: set }) {
  assert(isAbsolute(kit) && isAbsolute(set));
  const root = realpathSync(kit);
  const { members } = checked(join(root, 'CAMPAIGN-SEAL.json'), sealHash);
  const { cases } = checked(set, setHash);
  assert.equal(cases.length, 100);
  assert.equal(new Set(cases.map((c) => c.id)).size, 100);
  assert.equal(cases.filter((c) => c.slot === 1).length, 12);
  const slots = slotHashes.map(
    (digest, i) =>
      checked(join(root, 'reply-inputs', 'slot-' + (i + 1) + '.json'), digest).requests,
  );
  const bank = cases.map(({ id, slot }, i) => {
    assert(/^[a-zA-Z0-9_-]+$/.test(id) && [1, 2].includes(slot));
    const matches = slots[slot - 1].filter((c) => c.id === id);
    assert.equal(matches.length, 1);
    const { category, context, prompt } = matches[0];
    assert(
      Array.isArray(context) && context.length <= 1 && typeof prompt === 'string' && prompt.trim(),
    );
    assert.equal(category, categories[Math.floor(i / 20)]);
    function clip(n) {
      const key = 'reply-assets/slot-' + slot + '/' + id + '-' + n + '.aiff';
      const file = join(root, key);
      assert.equal(realpathSync(file), file);
      const item = { file, digest: members[key] };
      verifyFile(item);
      return item;
    }
    const hasContext = Array.isArray(context) ? context.length > 0 : !!context;
    return {
      id,
      category,
      prompt,
      wake: clip(0),
      context: hasContext ? clip(1) : null,
      target: clip(hasContext ? 2 : 1),
    };
  });
  assert.equal(bank.filter((c) => c.context).length, 44);
  return bank;
}

// last_voiced counts 10 ms frames using floor(rate/100) samples per
// frame. At 22,050 Hz its last label can outlast the rounded WAV length.
// Allow just the 1 ms observed at sealed position 22. Preserve the label.
export function validFrame(ms, last) {
  return (
    Number.isSafeInteger(ms) &&
    ms > 0 &&
    Number.isSafeInteger(last) &&
    last > 0 &&
    last % 10 === 0 &&
    last <= ms + 1
  );
}

// Convert only for the last-voiced measurement. Play the original sealed AIFF.
export async function measure(dir, bank, reader, g) {
  const wav = join(dir, 'target-pcm');
  mkdirSync(wav, { mode: 0o700 });
  const lines = [];
  for (const c of bank) {
    const file = join(wav, c.id + '.wav');
    assert(!/[\t\n\r]/.test(file));
    verifyFile(c.target);
    await g.run('/usr/bin/afconvert', ['-f', 'WAVE', '-d', 'LEI16', c.target.file, file]);
    lines.push(c.id + '\t' + file);
  }
  const path = join(dir, 'targets.tsv');
  writeFileSync(path, lines.join('\n') + '\n', { flag: 'wx' });
  const [header, ...rows] = reader('last_voiced', path).trim().split('\n');
  assert.equal(header, 'id\tsha256\tms\tlast_word_ms');
  assert.equal(rows.length, bank.length);
  rows.forEach((row, i) => {
    const [id, digest, ms, last] = row.split('\t');
    assert(id === bank[i].id && digest === sha(readFileSync(join(wav, id + '.wav'))));
    assert(validFrame(+ms, +last));
    Object.assign(bank[i], { last: +last, ms: +ms });
  });
}
