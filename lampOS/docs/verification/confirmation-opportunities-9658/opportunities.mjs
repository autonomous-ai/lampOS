import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

const [root, ordinaryPairs, output] = process.argv.slice(2);
const clips = JSON.parse(readFileSync(join(root, 'index.json'), 'utf8'));
const ordinary = new Map();
for (const line of readFileSync(ordinaryPairs, 'utf8').trim().split('\n')) {
  const r = JSON.parse(line);
  ordinary.set(JSON.stringify([r.clip, r.turn]), r);
}
const manifests = { vad: [], raw_quiet: [], retrospective: [] };
for (const [index, clip] of clips.entries()) {
  const sha = createHash('sha256').update(readFileSync(clip.wav)).digest('hex');
  assert.equal(sha, clip.pcm_file_sha256);
  const name = join(root, 'frames', String(index));
  const vad = readFileSync(name + '.vad');
  const pcm = readFileSync(name + '.pcm');
  assert.equal(pcm.length, 320 * vad.length);
  const turns = { vad: [], raw_quiet: [], retrospective: [] };
  for (const [i, turn] of clip.stock.turns.entries()) {
    const frame = (ms) => (ms + 600) / 10;
    const first = frame(turn.start_ms), last = frame(turn.end_ms);
    assert(Number.isInteger(first) && Number.isInteger(last) && first >= 0 && last < vad.length);
    const stock = ordinary.get(JSON.stringify([clip.id, i]));
    assert.equal(stock.end_ms, turn.end_ms);
    let voiced = 0, firstEnough = null, lastLoud = first, lastVoiced = null;
    let vadQuiet = 0, rawQuiet = 0, vadAt = null, rawAt = null;
    for (let k = first; k <= last; k++) {
      assert(vad[k] === 0 || vad[k] === 1);
      let energy = 0;
      for (let sample = 0; sample < 160; sample++) {
        energy += pcm.readInt16LE(320 * k + 2 * sample) ** 2;
      }
      if (Math.sqrt(energy / 160) > 32.8) {
        lastLoud = k;
        rawQuiet = 0;
      } else {
        rawQuiet++;
      }
      voiced += vad[k];
      vadQuiet = vad[k] ? 0 : vadQuiet + 1;
      if (vad[k]) lastVoiced = k;
      if (voiced >= 50) {
        firstEnough ??= k;
        if (k < last && vadQuiet === 10) vadAt ??= k;
        if (k < last && rawQuiet >= 10) rawAt ??= k;
      }
      if (k < last && k * 10 - 600 === stock.flush_ms) rawAt ??= k;
    }
    assert.equal(lastVoiced * 10 - 600, turn.end_ms - turn.silence_ms);
    // This case uses future audio to find the earliest frame that satisfies
    // the unchanged no-later-sound guard. It cannot be used on a live turn.
    const ideal = firstEnough == null ? null : Math.max(firstEnough, lastLoud);
    for (const [policy, k] of Object.entries({ vad: vadAt, raw_quiet: rawAt, retrospective: ideal })) {
      turns[policy].push({ start_ms: turn.start_ms, end_ms: turn.end_ms,
        long_wait_flush_ms: k != null && k < last ? 10 * k - 600 : null });
    }
  }
  for (const policy of Object.keys(manifests)) {
    manifests[policy].push({ clip: clip.id, pcm: name + '.pcm', turns: turns[policy] });
  }
}
for (const [policy, rows] of Object.entries(manifests)) {
  writeFileSync(join(output, policy + '.jsonl'), rows.map((r) => JSON.stringify(r)).join('\n') + '\n');
}
