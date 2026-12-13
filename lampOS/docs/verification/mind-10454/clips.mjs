import { readFileSync, writeFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

export const sha = (b) => createHash('sha256').update(b).digest('hex');
export const v2 = 'a85941f74c8dc889c515dbffb53fe721ef1a181d0231682cf252044088808d8f';

export function table(raw, required) {
  const [first, ...rows] = raw.replace(/(\r?\n)+$/, '').split(/\r?\n/);
  const keys = first.split('\t');
  assert(new Set(keys).size === keys.length && required.every((k) => keys.includes(k)));
  return rows.map((line) => {
    const values = line.split('\t');
    assert(values.length === keys.length);
    return Object.fromEntries(keys.map((k, i) => [k, values[i]]));
  });
}

// The holder inventory hashes raw mono PCM, not WAV metadata.
export function pcm(bytes) {
  assert(bytes.toString('latin1', 0, 4) === 'RIFF' && bytes.toString('latin1', 8, 12) === 'WAVE');
  assert(bytes.readUInt32LE(4) + 8 === bytes.length);
  let format = false,
    data;
  for (let pos = 12; pos < bytes.length;) {
    const key = bytes.toString('latin1', pos, pos + 4),
      size = bytes.readUInt32LE(pos + 4);
    pos += 8;
    assert(pos + size <= bytes.length);
    if (key === 'fmt ') {
      assert(
        !format &&
          size >= 16 &&
          bytes.readUInt16LE(pos) === 1 &&
          bytes.readUInt16LE(pos + 2) === 1 &&
          bytes.readUInt32LE(pos + 4) === 16000 &&
          bytes.readUInt16LE(pos + 12) === 2 &&
          bytes.readUInt16LE(pos + 14) === 16,
      );
      format = true;
    } else if (key === 'data') {
      assert(format && !data && size > 0 && size % 2 === 0);
      data = bytes.subarray(pos, pos + size);
    }
    pos += size + (size % 2);
  }
  assert(data);
  return sha(data);
}

export function checkClips(dir, reader, ids, inventory, leg) {
  const raw = readFileSync(inventory);
  assert.equal(sha(raw), { talk: v2, look: lookHash, task: taskHash }[leg]);
  const rows = table(raw.toString(), ['wav', 'pcm_sha256']);
  const seen = new Set();
  const plan = ids.map((id) => {
    assert(/^[ALT]\d+$/.test(id));
    const file = join(dir, 'clips', id + '.wav');
    assert(statSync(file).size <= 2000000 && !/[\t\r\n]/.test(file));
    const digest = pcm(readFileSync(file));
    assert(!seen.has(digest));
    seen.add(digest);
    assert.equal(rows.filter((r) => r.wav === id + '.wav' && r.pcm_sha256 === digest).length, 1);
    return id + '\t' + file;
  });
  const path = join(dir, leg + '-inputs.tsv');
  writeFileSync(path, plan.join('\n') + '\n', { flag: 'wx' });
  const clips = table(reader('last_voiced', path), ['id', 'sha256', 'ms', 'last_word_ms']);
  assert(clips.length === ids.length);
  for (const [i, c] of clips.entries()) {
    assert(
      c.id === ids[i] &&
        Number.isInteger(+c.last_word_ms) &&
        +c.last_word_ms > 0 &&
        +c.last_word_ms <= +c.ms,
    );
  }
  return clips;
}

function seconds(ns) {
  return String(ns / 1000000000n) + '.' + String(ns % 1000000000n).padStart(9, '0');
}
export function endpoints(raw, clips, block) {
  const rows = table(raw, ['n', 'id', 'start_ns', 'end_ns', 'lamp_minus_mac_ns']);
  assert(rows.length <= clips.length);
  return rows.map((r, i) => {
    const c = clips[i];
    assert(c.id === r.id && /^\d+$/.test(r.n));
    assert(
      /^\d{19}$/.test(r.start_ns) &&
        /^\d{19}$/.test(r.end_ns) &&
        /^-?\d+$/.test(r.lamp_minus_mac_ns),
    );
    const start = BigInt(r.start_ns),
      end = BigInt(r.end_ns),
      offset = BigInt(r.lamp_minus_mac_ns);
    assert(end > start);
    return {
      block,
      id: c.id,
      last: +c.last_word_ms,
      start: seconds(start + offset),
      end: seconds(end + offset),
      mac_ms: Number(start / 1000000n),
      length_differs: Math.abs(Number(end - start) / 1e6 - Number(c.ms)) > 100,
    };
  });
}
export const lookHash = 'de8e9e11290c84a8a64f138b1cea4c6255a1f4dd722018a48f9b3faf4e0fa4f5';
export const taskHash = 'a48ff2f08a7c7893c5bb098871c8ed173cc7e5dc362932428c88842a6e79b275';
