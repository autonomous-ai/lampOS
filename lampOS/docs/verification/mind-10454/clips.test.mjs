import assert from 'node:assert/strict';
import test from 'node:test';
import { endpoints, pcm, sha, table } from './clips.mjs';

test('per-play offset and last voiced frame keep nanosecond precision', () => {
  const raw =
    'n\tid\tstart_ns\tend_ns\tlamp_minus_mac_ns\n1\tA0\t1800000000000000007\t1800000002345678987\t-50\n';
  const clips = [{ id: 'A0', ms: '2346', last_word_ms: '2220' }];
  const [p] = endpoints(raw, clips, 1);
  assert.equal(p.start, '1799999999.999999957');
  assert.equal(p.end, '1800000002.345678937');
  assert.equal(p.last, 2220);
  assert.equal(p.length_differs, false);
  assert.throws(() => endpoints(raw.replace('A0', 'A1'), clips, 1));
  assert.throws(() => table('n\tn\n1\t1', ['n']));
});
test('raw PCM identity ignores WAV headers and rejects wrong rate or truncation', () => {
  const b = Buffer.from(
    '524946462600000057415645666d74201000000001000100803e0000007d00000200100064617461020000001234',
    'hex',
  );
  assert.equal(pcm(b), sha(Buffer.from('1234', 'hex')));
  assert.throws(() => pcm(b.subarray(0, 45)));
  b.writeUInt32LE(48000, 24);
  assert.throws(() => pcm(b));
});
