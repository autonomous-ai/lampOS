import { test } from 'node:test';
import assert from 'node:assert/strict';
import { Mix, RATE, ReplayBuffer, WINDOW_US } from '../../src/replay-buffer.ts';

const sample = (timestamp: number, type = 'key', byteLength = 1000) => ({timestamp,type,byteLength});
type Frame = ReturnType<typeof sample>;

test('replay begins on a decodable frame, never keeps a partial old GOP and aligns audio', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  for (let i=0;i<650;i++) {
    ring.pushVideo(sample(i*100000,i%10 ? 'delta':'key'));
    ring.pushAudio(sample(i*100000));
  }
  assert.equal(ring.video[0].timestamp,35_000_000);
  assert.equal(ring.video[0].type,'key');
  assert.equal(ring.audio[0].timestamp,ring.video[0].timestamp);
  assert.ok(ring.video.at(-1)!.timestamp-ring.video[0].timestamp < WINDOW_US);
  ring.expire(100_000_000);
  assert.deepEqual([ring.video.length,ring.audio.length,ring.bytes],[0,0,0]);
});

test('a memory limit drops whole groups and reset forgets both tracks', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  ring.pushVideo(sample(0,'key',9_000_000));
  ring.pushVideo(sample(1,'delta',8_000_000));
  assert.equal(ring.bytes,0);
  ring.pushVideo(sample(2));
  ring.pushAudio(sample(2));
  ring.clear();
  assert.deepEqual([ring.video.length,ring.audio.length,ring.bytes],[0,0,0]);
});

test('mix resamples mic and speaker to the same clock, limits amplitude and cancels pending sound', () => {
  const mix = new Mix();
  mix.append('mic',Float32Array.of(.5,.25),RATE/2,0);
  mix.append('speaker',Float32Array.of(.75,.5,.5),RATE,1);
  assert.deepEqual([...mix.take(3)],[.5,1,.75]);
  mix.append('speaker',new Float32Array(),0,3);
  assert.deepEqual([...mix.take(2)],[.25,0]);
});
