// A camera picture's age by the lamp's clock, the light the lamp shows, and a publish refusal named by the bridge
// (`npm test`).

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LIGHT_LASTS_MS, LampClock, ShownLight, ago, captureAge, lightOf } from '../../src/fresh.ts';
import { refers } from '../../src/link.ts';

const WALL = 1_796_000_000_000; // this computer's time, ms since 1970
const ns = (ms: number) => BigInt(Math.round(ms)) * 1_000_000n;
const stamp = (ms: number) => ({ sec: Math.floor(ms / 1000), nsec: Math.round((ms % 1000) * 1e6) });

test('the lamp is ten minutes ahead: a picture just captured is fresh, not ten minutes in the future', () => {
  const clock = new LampClock();
  const ahead = 600_000;
  // (messages sent by the lamp's clock, arriving 30 to 80 ms later by this computer's)
  for (const delay of [80, 30, 55]) clock.note(ns(WALL - delay + ahead), WALL);
  const lampNow = clock.lampNowMs(WALL)!;
  assert.ok(Math.abs(lampNow - (WALL + ahead - 30)) < 1);
  const age = captureAge(stamp(WALL + ahead - 200), lampNow, WALL);
  assert.equal(age.basis, 'lamp');
  assert.ok(age.seconds !== null && age.seconds < 0.3, `age ${age.seconds}`);
});

test('an old capture that arrives now is old', () => {
  const clock = new LampClock();
  clock.note(ns(WALL - 20), WALL);
  const age = captureAge(stamp(WALL - 3_600_000), clock.lampNowMs(WALL), WALL);
  assert.ok(age.seconds !== null && Math.abs(age.seconds - 3600) < 0.1);
  assert.equal(ago(age.seconds!), '1.0 h');
});

test('a capture time that is missing or no time is said, not taken as fresh', () => {
  for (const bad of [undefined, null, {}, { sec: 0, nsec: 0 }, { sec: -5 }, { sec: Number.NaN }, { sec: '1796000000' }, { sec: 1_796_000_000, nsec: 1e9 },
    { sec: 1_796_000_000, nsec: -1 }]) {
    const age = captureAge(bad, WALL, WALL);
    assert.equal(age.seconds, null, JSON.stringify(bad));
    assert.equal(age.why, 'no capture time');
  }
});

test("a capture time ahead of the lamp's own clock is said, not taken as fresh", () => {
  const age = captureAge(stamp(WALL + 5000), WALL, WALL);
  assert.equal(age.seconds, null);
  assert.match(age.why, /^capture time 5\.0 s ahead of the lamp's clock$/);
});

test("before any message, this computer's clock is used, and said to be", () => {
  const age = captureAge(stamp(WALL - 1500), null, WALL);
  assert.equal(age.basis, 'computer');
  assert.ok(age.seconds !== null && Math.abs(age.seconds - 1.5) < 1e-6);
  assert.match(captureAge(stamp(WALL + 60_000), null, WALL).why, /this computer's clock/);
});

test('the clock keeps the quickest delivery of the last minute only', () => {
  const clock = new LampClock();
  clock.note(ns(WALL - 10), WALL);           // (quick, but more than a minute before the next reads)
  clock.note(ns(WALL + 61_000 - 500), WALL + 61_000);
  assert.ok(Math.abs(clock.lampNowMs(WALL + 61_000)! - (WALL + 61_000 - 500)) < 1);
  assert.equal(new LampClock().lampNowMs(WALL), null);
  const zero = new LampClock();
  zero.note(0n, WALL);
  assert.equal(zero.lampNowMs(WALL), null, 'a frame with no time says nothing of the clock');
});

test("a bridge's refusal is matched to the topic or the channel it names", () => {
  assert.equal(refers('invalid//topic: not a topic name', 'invalid//topic', 3), true);
  assert.equal(refers('channel 7 was not advertised', 'my/topic', 7), true);
  assert.equal(refers('channel 70 was not advertised', 'my/topic', 7), false);
  assert.equal(refers('channel 17: only json is taken, not cbor', 'my/topic', 7), false);
  assert.equal(refers('a message on my/topic is not JSON', 'my/topic', 1), true);
  assert.equal(refers('a message on my/topic/deeper is not JSON', 'my/topic', 1), false);
  assert.equal(refers('lamp-bridge does not serve fetchAsset', 'my/topic', 1), false);
});

const person = { on: true, colour: 'warm', level: 3 };
const glow = { on: true, colour: 'purple', level: 4 };
const blue = { on: true, colour: 'blue', level: 2 };
const T = LIGHT_LASTS_MS;

test('a light is taken only as the lamp says one: on a bool, one of the ten colours, a level from 1 to 5', () => {
  assert.deepEqual(lightOf(person), person);
  assert.deepEqual(lightOf({ on: false, colour: 'warm', level: 1, extra: 'kept out' }), { on: false, colour: 'warm', level: 1 });
  for (const bad of [null, undefined, 0, 'warm', [], {}, { on: true }, { on: 'yes', colour: 'warm', level: 3 }, { on: true, colour: 'magenta', level: 3 },
    { on: true, colour: 'warm', level: 0 }, { on: true, colour: 'warm', level: 6 }, { on: true, colour: 'warm', level: 2.5 },
    { on: true, colour: 'warm', level: '3' }, { on: true, colour: 'Warm', level: 3 }]) {
    assert.equal(lightOf(bad), null, JSON.stringify(bad));
  }
});

test("the ring shows what it drew while that is current: a glow over the person's light", () => {
  const shown = new ShownLight();
  assert.equal(shown.now(0), null, 'nothing heard yet');
  shown.fromState(person, 0n, 0);
  assert.deepEqual(shown.now(10), { light: person, source: 'light/state', stale: false });
  shown.fromDrawn(glow, ns(WALL), 100);
  assert.deepEqual(shown.now(200, WALL + 100), { light: glow, source: 'light/drawn', stale: false });
});

test('a state arriving while the drawn light is current does not cover it, and is shown once that lapses', () => {
  const shown = new ShownLight();
  shown.fromDrawn(glow, 0n, 0);
  shown.fromState(blue, 0n, 1000);
  assert.equal(shown.now(1500)?.source, 'light/drawn');
  assert.deepEqual(shown.now(T + 1), { light: blue, source: 'light/state', stale: false });
});

test('a drawn light alone, not said again, goes out of date with no message, and is said to be', () => {
  const shown = new ShownLight();
  shown.fromDrawn(glow, 0n, 0);
  assert.deepEqual(shown.now(T), { light: glow, source: 'light/drawn', stale: false });
  assert.deepEqual(shown.now(T + 1), { light: glow, source: 'light/drawn', stale: true });
});

test('the person\'s light going out of date too is said to be, and still shown', () => {
  const shown = new ShownLight();
  shown.fromState(person, 0n, 0);
  shown.fromDrawn(glow, 0n, 0);
  assert.deepEqual(shown.now(T + 500), { light: person, source: 'light/state', stale: true });
});

test('a null, an empty or a wrong drawn light neither covers the person\'s light nor blocks a new one', () => {
  const shown = new ShownLight();
  shown.fromState(person, 0n, 0);
  for (const bad of [null, {}, { on: true, colour: 'magenta', level: 9 }]) {
    assert.equal(shown.fromDrawn(bad, 0n, 10), false, JSON.stringify(bad));
    assert.deepEqual(shown.now(20), { light: person, source: 'light/state', stale: false });
  }
  assert.equal(shown.fromState(blue, 0n, 30), true);
  assert.deepEqual(shown.now(40), { light: blue, source: 'light/state', stale: false });
  assert.equal(shown.fromState({}, 0n, 50), false, 'a wrong state is passed over too');
  assert.deepEqual(shown.now(60)?.light, blue);
});

test("a light the bridge kept from long ago is not current, by the lamp's clock", () => {
  const shown = new ShownLight();
  shown.fromState(person, ns(WALL), 0);
  shown.fromDrawn(glow, ns(WALL - 10_000), 0);   // (arrived just now, said ten seconds ago)
  assert.equal(shown.now(10, WALL)?.source, 'light/state');
  assert.equal(shown.now(10, null)?.source, 'light/drawn', "before the lamp's clock is known, only its arrival counts");
  shown.fromDrawn(glow, 0n, 0);                   // (a frame with no time: only its arrival counts)
  assert.equal(shown.now(10, WALL)?.source, 'light/drawn');
  shown.fromState(person, ns(WALL - 10_000), 20);
  shown.fromDrawn(glow, ns(WALL - 10_000), 20);
  assert.deepEqual(shown.now(30, WALL), { light: person, source: 'light/state', stale: true });
});
