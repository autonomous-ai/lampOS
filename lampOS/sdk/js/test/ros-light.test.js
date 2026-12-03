// `ros.light()` (src/ros/light.js), ported from the kit's test_light.py: the ring's light asked for on light/request with a claim on the
// lamp's own clock, renewed while held, given back by release(), each light its own claim, and the ring's word on it.
import assert from 'node:assert/strict';
import { setTimeout as sleep } from 'node:timers/promises';
import { test } from 'node:test';
import { COLOURS, Glow, ServiceError, lightClaimName, lightTuning } from '../src/ros/index.js';
import { FakeLamp } from '../src/testing.js';

process.env.LAMP_APP = 'move';
const RUN = 'a1b2c3';
const CLOCK = 5_000_000_000;
const until = async (check, what, ms = 3000) => { for (let i = 0; i < ms / 10 && !(await check()); i += 1) await sleep(10); assert.ok(await check(), `never: ${what}`); };
const asked = (fake) => fake.ros.heard('light/request');

// The fake bus has light/request as a command topic of the lamp's light op, so nothing is allowed here any more: `allowLight` is kept as the
// place the tests name it.
function allowLight() {}

// A lamp with a clock (expression/state's stamp, still unless `ticking`), and the options of the test.
async function start(t, { clock = true, tune = {} } = {}) {
  const saved = { ...lightTuning };
  Object.assign(lightTuning, { run: RUN }, tune);
  const fake = await FakeLamp.start();
  allowLight(fake);
  // The fake lamp has a ring's words and a clock by default; these tests say which they want.
  for (const topic of ['light/reached', 'light/outranked', ...(clock ? [] : ['expression/state'])]) fake.ros.removeTopic(topic);
  if (clock) fake.ros.addTopic('expression/state', 'lamp_msgs/ExpressionState', 'latest', { stamp: { clock_id: 'boot-1203', at_us: CLOCK } });
  const ros = await fake.connectRos();
  const others = [];
  t.after(async () => { Object.assign(lightTuning, saved); for (const each of [ros, ...others]) await each.close().catch(() => {}); await fake.stop(); });
  return { fake, ros, other: async () => { const each = await fake.connectRos(); others.push(each); return each; } };
}

// The lamp's clock going on (every 5 ms), so a claim lapses on it.
function ticking(t, fake) {
  const began = performance.now();
  const timer = setInterval(() => {
    const channel = fake.ros.channels.get('expression/state');
    channel.kept = { stamp: { ...channel.kept.stamp, at_us: CLOCK + Math.trunc((performance.now() - began) * 1000) } };
  }, 5);
  t.after(() => clearInterval(timer));
}

// The ring's word on each light asked for: light/reached once shown, light/outranked when held under another (lamp-voice's ring worker).
class FakeRing {
  constructor(fake, { says = 'reached', by = 'skill:dance' } = {}) {
    this.fake = fake; this.says = says; this.by = by;
    this.held = new Map(); this.places = 0;
    fake.ros.addTopic('light/reached', 'lamp_msgs/LightReached', 'event');
    fake.ros.addTopic('light/outranked', 'lamp_msgs/LightOutranked', 'event');
    this.say = fake.ros.publish.bind(fake.ros);
    // What the lamp's light op takes of a claim on light/request is what this ring is asked.
    const taken = fake.ros.commands.get('light/request');
    fake.ros.command('light/request', (message, context) => { const why = taken(message, context); if (!why) this.heard(message); return why; });
  }

  now() { return this.fake.ros.channels.get('expression/state').kept.stamp.at_us; }

  shown(now) {
    for (const [source, held] of this.held) if (held.until <= now) this.held.delete(source);
    const all = [...this.held.entries()].sort((a, b) => b[1].priority - a[1].priority || b[1].place - a[1].place);
    return all.length ? [all[0][0], all[0][1].light] : null;
  }

  heard({ claim = {}, light }) {
    const { source, until } = claim;
    const now = this.now();
    let holds;
    if (until <= now + 100_000) { this.held.delete(source); holds = false; } else {
      const priority = ['idle', 'skill', 'conversation', 'safety', 'person'].indexOf(claim.priority);
      this.places += 1;
      this.held.set(source, { priority: Math.max(priority, 0), place: this.held.get(source)?.place ?? this.places, light, until });
      holds = true;
    }
    const shown = this.shown(now);
    if (!holds || !this.says) return;
    let said;
    if (this.says === 'outranked') said = ['light/outranked', { source, by: this.by }];
    else if (shown !== null && shown[0] === source) said = ['light/reached', { source, light }];
    else said = ['light/outranked', { source, by: shown ? shown[0] : this.by }];
    setTimeout(() => this.say(...said), 50);
  }
}

test('a light is asked for with a claim on the lamp\'s clock, and given back by release()', async (t) => {
  const { fake, ros } = await start(t);
  const glow = await ros.light('pink', 4, { seconds: 2 });
  assert.ok(glow instanceof Glow);
  await until(() => asked(fake).length, 'the request');
  const [request] = asked(fake);
  assert.deepEqual(request.light, { on: true, colour: 'pink', level: 4 });
  const { claim } = request;
  assert.match(claim.source, /^skill:move#a1b2c3-\d+$/);
  assert.deepEqual([claim.priority, claim.clock_id], ['skill', 'boot-1203']);
  assert.ok(CLOCK + 2_000_000 <= claim.until_us && claim.until_us < CLOCK + 2_500_000, `held 2 s on the lamp's clock: ${claim.until_us}`);
  assert.equal(glow.held, true);
  await glow.release();
  await until(() => asked(fake).length === 2, 'the give-back');
  assert.ok(asked(fake)[1].claim.until_us < CLOCK + 500_000 && !glow.held, 'until now: it no longer holds');
  await glow.release();      // again: nothing more
  await sleep(100);
  assert.equal(asked(fake).length, 2);
});

test('a light held long is asked again, and given back by its async dispose (what an await using block calls)', async (t) => {
  // No `await using` here: engines says node >= 20.11, which cannot parse it; the block's end
  // calls exactly this method.
  const { fake, ros } = await start(t, { tune: { hold: 300, renew: 100 } });
  const kept = await ros.light('warm', 3, { source: 'skill:moth', priority: 'conversation' });
  try {
    await until(() => asked(fake).length >= 3, 'asked again');
    assert.equal(kept.held, true);
  } finally {
    await kept[Symbol.asyncDispose ?? Symbol.for('Symbol.asyncDispose')]();
  }
  await until(() => asked(fake).at(-1).claim.until_us < CLOCK + 200_000, 'given back');
  const count = asked(fake).length;
  const last = asked(fake).at(-1).claim;
  assert.equal(last.source, kept.claim.source);
  assert.match(last.source, /^skill:moth#a1b2c3-\d+$/);
  assert.equal(last.priority, 'conversation');
  await sleep(300);
  assert.equal(asked(fake).length, count, 'released: asked for no more');
});

test('a light the lamp cannot show is refused before anything is sent', async (t) => {
  const { fake, ros } = await start(t);
  for (const [colour, level, said] of [
    ['magenta', 3, "a colour is one of yellow, red, green, blue, cyan, purple, orange, pink, white, warm; not 'magenta'"],
    ['Warm', 3, 'a colour is one of'],
    ['warm', 0, 'a level is 1 (the dimmest) to 5'],
    ['warm', 6, 'a level is 1'],
    ['warm', true, 'a level is 1'],
  ]) await assert.rejects(ros.light(colour, level), (e) => e instanceof RangeError && e.message.includes(said), said);
  await assert.rejects(ros.light('warm', 3, { source: 'skill:\u0085' }), /a source names who asks/);
  await assert.rejects(ros.light('warm', 3, { seconds: 0 }), /seconds is a number above 0/);
  await assert.rejects(ros.light('warm', 3, { priority: 'loud' }), /a priority is one of idle, skill, conversation, safety, person, lowest first/);
  assert.deepEqual(asked(fake), []);
  assert.equal(COLOURS.length, 10);
});

test('a lamp with no clock says so', async (t) => {
  const { ros } = await start(t, { clock: false });
  await assert.rejects(ros.light('warm', 3), (e) => e instanceof ServiceError && /says no clock/.test(e.why));
});

// The ring's light requests as lamp-voice keeps them: one request a source, its newest; the highest priority held shows, the newest
// claim of equal priority, a renewal keeping its claim's place.
class Ring {
  constructor() { this.held = new Map(); this.taken = 0; }
  static holds(request, now) { return now < request.claim.until_us && request.claim.until_us <= now + 30_000_000; }

  take(request, now) {
    const { source } = request.claim;
    const before = this.held.get(source);
    this.held.delete(source);
    const renewed = before && Ring.holds(before.request, now) ? before : null;
    if (!Ring.holds(request, now)) return;       // given back
    for (const [each, kept] of this.held) if (!Ring.holds(kept.request, now)) this.held.delete(each);
    if (this.held.size >= 16) return;
    if (!renewed) this.taken += 1;
    this.held.set(source, { request, place: renewed ? renewed.place : this.taken });
  }

  shown(now) {
    const priorities = ['idle', 'skill', 'conversation', 'safety', 'person'];
    const holding = [...this.held.values()].filter((h) => Ring.holds(h.request, now));
    if (!holding.length) return null;
    holding.sort((a, b) => priorities.indexOf(b.request.claim.priority) - priorities.indexOf(a.request.claim.priority) || b.place - a.place);
    return holding[0].request.light.colour;
  }
}

// What the ring shows now of every light/request this connection has sent, each taken just after the latest time on the lamp's clock that
// this program had read when it went: after its own, as the ring takes what was asked before it.
function ringed(ros) {
  const sent = [];
  let latest = 0;
  const publish = ros.publish.bind(ros);
  const lampNow = ros.lampNow.bind(ros);
  ros.lampNow = async () => { const [clock, at] = await lampNow(); latest = Math.max(latest, at); return [clock, latest]; };
  ros.publish = (topic, message, options) => { if (topic === 'light/request') sent.push([latest + 1, message]); return publish(topic, message, options); };
  const shown = async () => {
    const ring = new Ring();
    for (const [at, request] of [...sent]) ring.take(request, at);
    return ring.shown((await ros.lampNow())[1] + 1);
  };
  shown.sent = sent;
  return shown;
}

test('a light released under another shows the one under it again', async (t) => {
  const { fake, ros } = await start(t);
  ticking(t, fake);
  const shown = ringed(ros);
  const outer = await ros.light('warm', 3, { seconds: 8 });
  const inner = await ros.light('red', 5);
  assert.equal(await shown(), 'red');
  assert.notEqual(outer.claim.source, inner.claim.source);
  assert.match(outer.claim.source, /^skill:move#a1b2c3-\d+$/);
  await inner.release();
  assert.equal(await shown(), 'warm');
  assert.equal(outer.held, true);
  await outer.release();
  assert.equal(await shown(), null);
});

test('lights held at once keep their places at each renewal', async (t) => {
  const { fake, ros } = await start(t, { tune: { hold: 400, renew: 50 } });
  ticking(t, fake);
  const shown = ringed(ros);
  const first = await ros.light('warm', 3);
  const second = await ros.light('red', 5);
  const seen = new Set();
  const deadline = Date.now() + 500;
  while (Date.now() < deadline) { seen.add(await shown()); await sleep(10); }
  assert.deepEqual([...seen], ['red']);
  assert.ok(shown.sent.length >= 8, `renewed: ${shown.sent.length}`);
  await second.release();
  assert.equal(await shown(), 'warm');
  await first.release();
});

test('a release after a light is over takes nothing', async (t) => {
  const { fake, ros } = await start(t);
  ticking(t, fake);
  const shown = ringed(ros);
  const over = await ros.light('warm', 3, { seconds: 0.1 });
  await sleep(200);
  assert.equal(over.held, false);
  const newer = await ros.light('red', 5);
  const count = shown.sent.length;
  await over.release();
  assert.equal(shown.sent.length, count);
  assert.equal(await shown(), 'red');
  await newer.release();
  assert.equal(await shown(), null);
});

test('a light of a source another holds replaces it', async (t) => {
  const { fake, ros } = await start(t, { tune: { hold: 400, renew: 50 } });
  ticking(t, fake);
  const shown = ringed(ros);
  const older = await ros.light('warm', 3, { source: 'skill:moth' });
  const newer = await ros.light('red', 5, { source: 'skill:moth' });
  assert.equal(older.held, false);
  assert.equal(newer.held, true);
  const count = shown.sent.length;
  await older.release();       // given back already: nothing more
  await sleep(300);
  assert.equal(await shown(), 'red');
  assert.ok(shown.sent.slice(count).every(([, request]) => request.light.colour === 'red'));
  await newer.release();
  assert.equal(await shown(), null);
});

test('a light held past the lamp\'s close lapses quietly', async (t) => {
  const { ros } = await start(t, { tune: { renew: 50 } });
  const warned = t.mock.method(console, 'warn', () => {});
  const glow = await ros.light('warm', 3);
  await ros.close();
  await sleep(200);
  assert.deepEqual(warned.mock.calls.filter((c) => String(c.arguments[0]).includes('light')), []);
  await Promise.race([glow.renewing, sleep(1000).then(() => assert.fail('the renewal never ended'))]);
});

test('a light says whether the ring showed it', async (t) => {
  const { fake, ros } = await start(t, { tune: { seen: 300 } });
  const ring = new FakeRing(fake);
  await until(() => ros.topics().some((x) => x.topic === 'light/reached') || ros.channelOf.has('light/reached'), 'the ring\'s topics');
  const first = await ros.light('cyan', 4);
  assert.deepEqual([first.shown, first.outrankedBy], [true, null]);
  await first.release();
  ring.says = 'outranked';
  const second = await ros.light('cyan', 4, { seconds: 2 });
  assert.deepEqual([second.shown, second.outrankedBy], [false, 'skill:dance']);
  await second.release();
  ring.says = null;       // said neither, as while the lamp talks: not known, after a little while
  let started = Date.now();
  const third = await ros.light('cyan', 4);
  const took = Date.now() - started;
  assert.ok(third.shown === null && took > 250 && took < 1000, `${third.shown} after ${took} ms`);
  await third.release();
  ring.says = 'reached';
  started = Date.now();
  const fourth = await ros.light('cyan', 4, { wait: false });
  assert.ok(fourth.shown === null && Date.now() - started < 200);
  await fourth.release();
  await until(() => asked(fake).length === 8, 'each asked and given back');
});

test('a lamp without the ring\'s word is not waited on', async (t) => {
  const { ros } = await start(t);
  const started = Date.now();
  const glow = await ros.light('warm', 2, { seconds: 1 });
  assert.ok(glow.shown === null && Date.now() - started < 300);
  await glow.release();
});

// A light asked without waiting, its receipt from the ring on its way, then red 5 at skill:probe, which the ring says nothing of; the
// lamp's clock read just after the new listener subscribed, slowed so that the old receipt is in its inbox before the new request goes out.
async function replacedWhileItsReceiptIsInFlight(t, { oldSource, old = ['warm', 3] }) {
  const world = await start(t, { tune: { seen: 400 } });
  const { fake, ros } = world;
  const ring = new FakeRing(fake);
  await until(() => ros.channelOf.has('light/reached'), 'the ring\'s topics');
  const earlier = await ros.light(...old, { seconds: 5, source: oldSource, wait: false });
  await until(() => asked(fake).length === 1, 'the first request');
  ring.says = null;       // nothing for the new light: only the earlier one's receipt is coming
  const clock = ros.lampNow.bind(ros);
  ros.lampNow = async () => {
    await until(() => [...fake.ros.sessions.values()].some((s) => [...s.subs.values()].includes('light/reached')), 'the new listener subscribed');
    await sleep(120);
    return clock();
  };
  const newer = await ros.light('red', 5, { seconds: 5, source: 'skill:probe' });
  return { earlier, newer };
}

test('an earlier light\'s receipt never confirms its replacement', async (t) => {
  const { earlier, newer } = await replacedWhileItsReceiptIsInFlight(t, { oldSource: 'skill:probe' });
  assert.deepEqual([earlier.held, newer.shown, newer.light.colour], [false, null, 'red']);
});

test('another source\'s earlier receipt is no word on this light', async (t) => {
  const { earlier, newer } = await replacedWhileItsReceiptIsInFlight(t, { oldSource: 'skill:other' });
  assert.deepEqual([earlier.held, newer.shown], [true, null]);
});

test('a fresh light is confirmed by its own receipt, and none is unknown', async (t) => {
  const { fake, ros } = await start(t, { tune: { seen: 400 } });
  const ring = new FakeRing(fake);
  await until(() => ros.channelOf.has('light/reached'), 'the ring\'s topics');
  assert.equal((await ros.light('red', 5, { seconds: 5, source: 'skill:control' })).shown, true);
  ring.says = null;
  assert.equal((await ros.light('red', 5, { seconds: 5, source: 'skill:quiet' })).shown, null);
});

test('each light is known by its own word, whatever its owner asked before', async (t) => {
  const { fake, ros } = await start(t, { tune: { seen: 400 } });
  const ring = new FakeRing(fake);
  await until(() => ros.channelOf.has('light/reached'), 'the ring\'s topics');
  assert.equal((await ros.light('red', 5, { seconds: 5, source: 'skill:again' })).shown, true);
  assert.equal((await ros.light('red', 5, { seconds: 5, source: 'skill:again' })).shown, true);
  assert.equal((await ros.light('blue', 2, { seconds: 5, source: 'skill:again' })).shown, true);
  ring.says = 'outranked';
  const glow = await ros.light('cyan', 4, { seconds: 5, source: 'skill:again' });
  assert.deepEqual([glow.shown, glow.outrankedBy], [false, 'skill:dance']);
});

// Each light asked for, as the fake hears it (give-backs left out); when the `at`-th comes, the ring's receipt of the first, late.
function lateReceiptOfTheFirst(fake, ring, at) {
  const asks = [];
  const taken = fake.ros.commands.get('light/request');
  fake.ros.command('light/request', (payload, context) => {
    const why = taken(payload, context);
    if (why) return why;
    if (payload.claim.until_us <= fake.ros.channels.get('expression/state').kept.stamp.at_us + 100_000) return null;      // a give-back
    asks.push(payload);
    if (asks.length === at) ring.say('light/reached', { source: asks[0].claim.source, light: asks[0].light });
    return null;
  });
  return asks;
}

for (const [first, second] of [[['red', 5], ['blue', 2]], [['warm', 3], ['red', 5]]]) {
  test(`a late receipt of the same light two lights ago is not this one's (${first[0]}, ${second[0]}, ${first[0]})`, async (t) => {
    const { fake, ros } = await start(t, { tune: { seen: 400 } });
    const ring = new FakeRing(fake, { says: null });      // the ring says nothing of these: only the late receipt comes
    await until(() => ros.channelOf.has('light/reached'), 'the ring\'s topics');
    const asks = lateReceiptOfTheFirst(fake, ring, 3);
    await ros.light(...first, { seconds: 5, source: 'skill:aba', wait: false });
    await ros.light(...second, { seconds: 5, source: 'skill:aba', wait: false });
    const third = await ros.light(...first, { seconds: 5, source: 'skill:aba' });
    assert.deepEqual(asks.map((each) => each.light.colour), [first[0], second[0], first[0]]);
    assert.equal(third.shown, null, 'the first\'s receipt is the first\'s: none of its own');
    await third.release();
  });
}

test('a late receipt of another connection\'s light is not this one\'s', async (t) => {
  const { fake, ros, other } = await start(t, { tune: { seen: 400 } });
  const ring = new FakeRing(fake, { says: null });
  const second = await other();
  await until(() => ros.channelOf.has('light/reached') && second.channelOf.has('light/reached'), 'the ring\'s topics');
  lateReceiptOfTheFirst(fake, ring, 3);      // red, blue, red
  await (await ros.light('red', 5, { source: 'skill:moved', wait: false })).release();
  await second.light('blue', 2, { seconds: 5, source: 'skill:moved', wait: false });
  assert.equal((await second.light('red', 5, { seconds: 5, source: 'skill:moved' })).shown, null);
});

test('a late receipt never confirms a light however often its owner came back', async (t) => {
  const { fake, ros } = await start(t, { tune: { seen: 400 } });
  const ring = new FakeRing(fake, { says: null });
  await until(() => ros.channelOf.has('light/reached'), 'the ring\'s topics');
  lateReceiptOfTheFirst(fake, ring, 5);      // red, green, green, blue, red
  await ros.light('red', 5, { seconds: 10, source: 'skill:evicted', wait: false });
  for (const owner of ['skill:churn-1', 'skill:churn-2']) await ros.light('green', 1, { seconds: 10, source: owner, wait: false });
  await ros.light('blue', 2, { seconds: 10, source: 'skill:evicted', wait: false });
  assert.equal((await ros.light('red', 5, { seconds: 10, source: 'skill:evicted' })).shown, null);
});

test('two connections never both take one source', async (t) => {
  const { ros, other } = await start(t);
  const second = await other();
  const results = await Promise.allSettled([
    ros.light('red', 5, { source: 'skill:shared', wait: false }),
    second.light('blue', 5, { source: 'skill:shared', wait: false }),
  ]);
  const held = results.filter((r) => r.status === 'fulfilled');
  const refused = results.filter((r) => r.status === 'rejected');
  assert.equal(held.length, 1);
  assert.equal(refused.length, 1);
  assert.ok(refused[0].reason instanceof RangeError);
  assert.ok(refused[0].reason.message.includes("holds a light of source 'skill:shared': one source per program"));
  await held[0].value.release();
});

test('a late give-back takes only its own light', async (t) => {
  const { fake, ros, other } = await start(t);
  const second = await other();
  const red = await ros.light('red', 5, { seconds: 10, source: 'skill:handed', wait: false });
  await until(() => asked(fake).length === 1, 'the first request');
  // The give-back is held up (its clock read waits) while another connection takes the owner and asks for blue.
  let open;
  const gate = new Promise((resolve) => { open = resolve; });
  const clock = ros.lampNow.bind(ros);
  ros.lampNow = async () => { await gate; return clock(); };
  const releasing = red.release();
  await sleep(50);
  const blue = await second.light('blue', 2, { seconds: 10, source: 'skill:handed', wait: false });
  await until(() => asked(fake).length === 2, 'blue asked');
  open();
  await releasing;
  await until(() => asked(fake).length === 3, 'the give-back');
  const [redAsk, blueAsk, redBack] = asked(fake);
  assert.deepEqual([redAsk, blueAsk, redBack].map((each) => each.light.colour), ['red', 'blue', 'red']);
  assert.equal(redBack.claim.source, redAsk.claim.source);
  assert.notEqual(redBack.claim.source, blueAsk.claim.source);
  assert.equal(blue.held, true);
  await blue.release();
});

test('a light that could not be asked lets its source go', async (t) => {
  const { ros } = await start(t);
  const clockless = await FakeLamp.start();
  allowLight(clockless);
  clockless.ros.removeTopic('expression/state');
  const other = await clockless.connectRos();
  t.after(async () => { await other.close().catch(() => {}); await clockless.stop(); });
  await assert.rejects(other.light('red', 5, { source: 'skill:given-back', wait: false }), /no clock/);
  const glow = await ros.light('red', 5, { source: 'skill:given-back', wait: false });
  assert.equal(glow.held, true);
  await glow.release();
});

for (const inFlight of ['renewal', 'release']) {
  test(`replacements of one owner leave one light held and the rest given back (${inFlight} in flight)`, async (t) => {
    const { fake, ros } = await start(t);
    const owner = `skill:race-${inFlight}`;
    const warm = await ros.light('warm', 3, { source: owner, wait: false });
    const unlock = await warm.lock.acquire();       // its renewal (or release) under way
    const replacements = ['red', 'pink'].map((colour) => ros.light(colour, 5, { source: owner, wait: false }));
    await sleep(200);       // the first asked, waiting to give warm back; the second waiting its turn
    const [clock, now] = await ros.lampNow();
    ros.publish('light/request', { claim: { ...warm.claim, clock_id: clock, until_us: now + (inFlight === 'renewal' ? 4_000_000 : 0) }, light: warm.light });
    unlock();
    const glows = await Promise.all(replacements);
    const held = glows.filter((each) => each.held);
    assert.equal(held.length, 1, 'one held: the newest');
    await sleep(300);       // all that is going out, gone out
    const last = new Map();
    for (const payload of asked(fake)) last.set(payload.claim.source, payload);
    const mine = [warm, ...glows];
    const givenBack = Object.fromEntries(mine.map((glow) => [glow.claim.source, last.get(glow.claim.source).claim.until_us <= now + 500_000]));
    assert.deepEqual(givenBack, Object.fromEntries(mine.map((glow) => [glow.claim.source, !glow.held])));
    await held[0].release();
  });
}

test('one light source per program', async (t) => {
  const { fake, ros, other } = await start(t);
  const second = await other();
  const warm = await ros.light('warm', 3, { source: 'skill:shared', wait: false });
  await assert.rejects(second.light('red', 5, { source: 'skill:shared', wait: false }), (e) => e instanceof RangeError && e.message.includes("another connection of this program holds a light of source 'skill:shared': one source per program"));
  await warm.release();
  const red = await second.light('red', 5, { source: 'skill:shared', wait: false });      // let go: its own now
  assert.equal(red.held, true);
  await red.release();
  const claims = [warm.claim.source, red.claim.source];
  const shared = () => asked(fake).filter((p) => claims.includes(p.claim.source)).map((p) => [p.claim.source, p.light.colour]);
  await until(() => shared().length === 4, 'four requests');
  assert.notEqual(claims[0], claims[1]);
  assert.deepEqual(shared(), [[claims[0], 'warm'], [claims[0], 'warm'], [claims[1], 'red'], [claims[1], 'red']]);
  const lingering = await second.light('blue', 2, { source: 'skill:closing', wait: false });
  await second.close();       // a closed connection holds nothing
  assert.equal(lingering.held, true);
  assert.equal((await ros.light('blue', 2, { source: 'skill:closing', wait: false })).held, true);
});

test('two runs never share a claim on the ring', async (t) => {
  // The kit tests this with two processes; here the run's nonce is what keeps them apart: the same owner and number in another run
  // names another claim (and the nonce is random, three bytes, per process).
  const saved = lightTuning.run;
  t.after(() => { lightTuning.run = saved; });
  assert.match(saved, /^[0-9a-f]{6}$/);
  const one = lightClaimName('skill:independent-red', 1);
  lightTuning.run = 'ffffff';
  assert.notEqual(lightClaimName('skill:independent-red', 1), one);
});

test('a claim\'s name keeps within the body\'s source bounds', () => {
  const saved = lightTuning.run;
  lightTuning.run = '3fa9c1';
  try {
    const owner = `skill:${'é'.repeat(29)}`;      // 64 bytes
    for (const number of [1, 12, 123456789]) {
      const name = lightClaimName(owner, number);
      assert.ok(Buffer.byteLength(name) <= 64 && name.endsWith(`#3fa9c1-${number}`));
      assert.ok(name.startsWith('skill:é') && !name.includes('�'));
    }
    assert.equal(lightClaimName('skill:red', 2), 'skill:red#3fa9c1-2');
  } finally { lightTuning.run = saved; }
});
