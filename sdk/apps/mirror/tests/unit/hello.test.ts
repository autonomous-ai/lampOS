import assert from 'node:assert/strict';
import { test } from 'node:test';
import { introduce, micGranted } from '../../src/hello.ts';

function browser(query: () => Promise<{ state: string }>) {
  const seen = { inputs: 0 };
  Object.defineProperty(globalThis, 'navigator', { configurable: true, value: {
    permissions: { query },
    mediaDevices: { getUserMedia: async () => { seen.inputs += 1; } },
  } });
  return seen;
}

for (const [button, value] of [['Done', { name: 'Pip', skin: 'walnut' }], ['Skip', { name: 'Lamp', skin: 'original' }]] as const) {
  for (const state of ['prompt', 'granted', 'denied']) {
    test(`${button} takes the speaker, saves, and requests no camera or microphone (mic: ${state})`, async () => {
      const seen = browser(async () => ({ state }));
      const calls: unknown[] = [];
      const link = { call: async (name: string, request: object) => { calls.push([name, request]); return {}; } };
      await introduce(link as never, async () => { calls.push('speaker'); return true; }, value);
      assert.deepEqual(calls, ['speaker', ['sim/lamp', { ...value, introduce: true, hears: state === 'granted' }]]);
      assert.equal(seen.inputs, 0);
    });
  }
}

test('a browser that cannot say whether the microphone is allowed counts as not allowed', async () => {
  const seen = browser(async () => { throw new TypeError('no such permission'); });
  assert.equal(await micGranted(), false);
  assert.equal(seen.inputs, 0);
});
