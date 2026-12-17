import assert from 'node:assert/strict';
import { test } from 'node:test';
import { browserSenses } from '../../src/browser.ts';
import { bindRelay, mountDevices, selectInputs } from '../../src/devices.ts';
import type { Link } from '../../src/link.ts';

test('header mute drops live, pending and encoding mic audio. Only Send calls sim/listen', async () => {
  const calls: string[] = [];
  let stopped = 0;
  let permission: Promise<unknown> = Promise.resolve();
  let render: Promise<unknown> = Promise.resolve();
  let tap!: {onmessage: ((event: {data: Float32Array}) => void) | null};
  const mic = {
    dataset: { device: 'mic' }, getAttribute: () => 'Microphone', setAttribute() {},
    onclick() {},
  };
  const send = { hidden: true, disabled: true, async onclick() {} };
  const link = {
    services: new Map([[1, { name: 'sim/listen' }]]),
    async call(name: string) { calls.push(name); return {}; },
  };
  const buffer = {copyToChannel() {}, getChannelData: () => new Float32Array(128)};
  const globals = {
    document: { querySelectorAll: () => [mic] },
    navigator: {mediaDevices: {async getUserMedia(options: MediaStreamConstraints) {
      if (!options.audio) throw new Error('No camera');
      await permission;
      return {getTracks: () => [{stop() { stopped++; }}]};
    }}},
    AudioContext: class {
      sampleRate = 16000;
      audioWorklet = {async addModule() {}};
      async resume() {}
      async close() {}
      createMediaStreamSource() { return {connect() {}}; }
    },
    AudioWorkletNode: class {
      port = tap = {onmessage: null};
      connect() {}
    },
    OfflineAudioContext: class {
      createBuffer() { return buffer; }
      createBufferSource() { return {connect() {}, start() {}}; }
      async startRendering() { await render; return buffer; }
    },
  };
  const saved = Object.getOwnPropertyDescriptors(globalThis);
  const tick = () => new Promise<void>(resolve => setImmediate(resolve));
  const speak = () => tap.onmessage!({data: new Float32Array(128)});
  try {
    for (const [key,value] of Object.entries(globals)) Object.defineProperty(globalThis,key,{configurable:true,value});
    selectInputs('live');
    mountDevices(() => {});
    bindRelay(browserSenses(link as unknown as Link, send as unknown as HTMLButtonElement, () => {}));
    await tick();
    speak();
    mic.onclick();
    await tick();
    assert.equal(stopped, 1);
    assert.equal(tap.onmessage, null);
    assert.equal(send.hidden, true);
    assert.deepEqual(calls, []);

    let allow!: () => void;
    permission = new Promise<void>(done => { allow = done; });
    mic.onclick();
    mic.onclick();
    allow();
    await tick();
    assert.equal(stopped, 2);
    assert.equal(send.hidden, true);

    mic.onclick();
    await tick();
    speak();
    render = new Promise<void>(done => { allow = done; });
    const pending = send.onclick();
    mic.onclick();
    allow();
    await pending;
    assert.deepEqual(calls, []);

    mic.onclick();
    await tick();
    speak();
    await send.onclick();
    assert.deepEqual(calls, ['sim/listen']);
    bindRelay();
    selectInputs('simulated');
    assert.equal(stopped, 4);
  } finally {
    for (const key of Object.keys(globals)) {
      if (saved[key]) Object.defineProperty(globalThis,key,saved[key]);
      else Reflect.deleteProperty(globalThis,key);
    }
  }
});
