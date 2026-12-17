import { ReplayClock } from '../../src/replay-clock.ts';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BUDGET, Mix, RATE, ReplayBuffer, RoomTone, WINDOW_US } from '../../src/replay-buffer.ts';

const sample = (timestamp: number, type = 'key', byteLength = 1000) => ({timestamp,type,byteLength});
type Frame = ReturnType<typeof sample> & {duration?: number};

test('replay begins on a decodable frame, never keeps a partial old GOP and aligns audio', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  for (let i=0;i<950;i++) {
    ring.pushVideo(sample(i*100000,i%10 ? 'delta':'key'));
    ring.pushAudio(sample(i*100000));
  }
  assert.equal(ring.video[0].timestamp,30_000_000);
  assert.equal(ring.video[0].type,'key');
  assert.equal(ring.audio[0].timestamp,ring.video[0].timestamp);
  assert.ok(ring.video.at(-1)!.timestamp-ring.video[0].timestamp < WINDOW_US);
  ring.expire(200_000_000);
  assert.deepEqual([ring.video.length,ring.audio.length,ring.bytes],[0,0,0]);
});

test('a memory limit drops whole groups and reset forgets both tracks', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  ring.pushVideo(sample(0,'key',BUDGET/2+1));
  ring.pushVideo(sample(1,'delta',BUDGET/2));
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

test('budget eviction removes matching audio before considering the next keyframe', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  ring.pushVideo(sample(0));
  ring.pushAudio(sample(0,'key',BUDGET-2000));
  ring.pushVideo(sample(1_000_000));
  ring.pushVideo(sample(1_100_000,'delta'));
  assert.equal(ring.video[0].timestamp,1_000_000);
  assert.equal(ring.bytes,2000);
});

test('full frames stay inside the window even after many rollovers', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  for (let i=0;i<20000;i++) {
    const timestamp = Math.round(i*1e6/30);
    ring.pushVideo({...sample(timestamp,i%30 ? 'delta':'key',11000),duration:33333});
    ring.pushAudio(sample(timestamp));
    assert.ok(timestamp+33333-ring.video[0].timestamp <= WINDOW_US);
    assert.ok(ring.video.length <= WINDOW_US*30/1e6 && ring.audio.length <= WINDOW_US*30/1e6);
    assert.equal(ring.video[0].type,'key');
  }
});

test('60 Hz draws with jitter give a steady 30 fps for 30 seconds', () => {
  const pace = new ReplayClock();
  const frames: number[] = [];
  for (let i=0;i<1800;i++) {
    const sample = pace.next(i*1e6/60 + (i%3-1)*800,0);
    if (sample) frames.push(sample.timestamp);
  }
  assert.equal(frames.length,900);
  for (let i=1;i<frames.length;i++) assert.ok(Math.abs(frames[i]-frames[i-1]-1e6/30)<1);
});

test('pace backs off before compositing, recovers and never catches up in bursts', () => {
  const pace = new ReplayClock();
  pace.next(0,0);
  for (let i=1;i<=3;i++) assert.equal(pace.next(i*34000,2),undefined);
  assert.equal(pace.interval,1e6/24);
  for (let i=7;i<300;i++) pace.next(i*1e6/60,0);
  assert.equal(pace.interval,1e6/30);
  assert.equal(pace.next(8e6,0)?.timestamp,8e6);
  assert.equal(pace.next(8e6+1000,0),undefined);
});

test('pending AAC survives delayed video, trims to the first keyframe and clears on mute', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  for (let i=0;i<200;i++) ring.pushAudio(sample(i*20000));
  ring.pushVideo(sample(100000,'delta'));
  ring.pushVideo(sample(305000));
  assert.equal(ring.audio[0].timestamp,320000);
  assert.equal(ring.audio.at(-1)!.timestamp,3980000);
  assert.equal(ring.bytes,185000);
  ring.clear();
  ring.pushAudio(sample(0));
  assert.equal(ring.bytes,1000);
});

test('pending audio respects both caps and old video cannot rewind them', () => {
  const ring = new ReplayBuffer<Frame,Frame>();
  ring.pushAudio(sample(0,'key',BUDGET/2+1));
  ring.pushAudio(sample(1,'key',BUDGET/2+1));
  assert.equal(ring.bytes,BUDGET/2+1);
  ring.pushAudio(sample(WINDOW_US+2));
  ring.pushVideo(sample(1));
  assert.equal(ring.bytes,1000);
  assert.equal(ring.video.length,0);
  assert.equal(ring.audio[0].timestamp,WINDOW_US+2);
});

test('slower room draws keep a steady cadence instead of skipping every other picture', () => {
  for (const [drawHz,fps] of [[12,10],[18,15],[24,24],[25,24],[30,30]]) {
    const pace = new ReplayClock();
    const stamps: number[] = [];
    for (let i=0;i<drawHz*12;i++) {
      const frame = pace.next(i*1e6/drawHz,0);
      if (frame && i>=drawHz*2) stamps.push(frame.timestamp);
    }
    assert.equal(stamps.length,fps*10);
    for (let i=1;i<stamps.length;i++) assert.ok(Math.abs(stamps[i]-stamps[i-1]-1e6/fps)<1);
  }
});

test('a 60 fps clock follows a 60 Hz room with jitter and holds 60', () => {
  const pace = new ReplayClock(60);
  const stamps: number[] = [];
  for (let i=0;i<600;i++) {
    const frame = pace.next(i*1e6/60 + [0,1500,-1200,2400,-800][i%5],0);
    if (frame) stamps.push(frame.timestamp);
  }
  assert.equal(pace.fps,60);
  assert.ok(stamps.length >= 595, String(stamps.length));
});

test('a 60 fps clock settles at 30 on a room that draws 30 times a second', () => {
  const pace = new ReplayClock(60);
  for (let i=0;i<300;i++) pace.next(i*1e6/30,0);
  assert.equal(pace.fps,30);
});

test('one long stall, such as an encoder starting, does not lower the rate', () => {
  const pace = new ReplayClock();
  pace.next(0,0);
  pace.next(33_333,0);
  pace.next(5_100_000,0);
  for (let i=1;i<120;i++) pace.next(5_100_000+i*1e6/60,0);
  assert.equal(pace.fps,30);
  // A room that really slows down still steps the rate down.
  for (let i=0;i<120;i++) pace.next(7_200_000+i*70_000,0);
  assert.ok(pace.fps < 30);
});

test('the room tone is quiet air: about -50 dBFS, no peaks, faded in, and steady', () => {
  const tone = new RoomTone();
  const sound = new Float32Array(RATE * 4);
  for (let i = 0; i < sound.length; i += 1024) tone.addTo(sound.subarray(i, i + 1024));
  const rms = (from: number, to: number) => Math.sqrt(sound.slice(from, to).reduce((s, x) => s + x * x, 0) / (to - from));
  const level = rms(RATE, RATE * 4);
  assert.ok(level > 0.0015 && level < 0.0045, String(level));
  let peak = 0;
  for (const x of sound) peak = Math.max(peak, Math.abs(x));
  assert.ok(peak < 0.03, String(peak));
  assert.ok(rms(0, 200) < level / 10);  // no click at the start
  assert.ok(Math.abs(rms(RATE, RATE * 2) - rms(RATE * 3, RATE * 4)) < level / 2);  // no swells
});
