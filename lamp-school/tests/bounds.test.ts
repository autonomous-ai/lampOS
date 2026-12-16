// A draft is read before anything is made of it (src/lamp/motion.ts `sound`, BOUNDS): one whose numbers no move has is
// refused at once, with no pose laid, whatever it says; one too long for the lamp is refused from its steps alone; and
// what a move can really hold passes, with room. A draft comes from a model, over the tools' door (server/mcp.ts), and
// the making of a move runs on the backend's one thread: these are that door's bounds, and the tools' schemas say the
// same numbers.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { BOUNDS, LONGEST, made, posesLaid, seconds, sound, type Draft } from '../src/lamp/motion.ts';
import { TOOLS } from '../server/mcp.ts';
import { EXAMPLES } from '../server/prompt.ts';

const QUICK = 50;      // ms: a draft refused costs well under one; this is the most any one may take, with room for a busy computer
/** A draft that is refused: at once, with no pose laid, in few words that say `why`. */
function refused(draft: unknown, why: RegExp, what: string): void {
  const before = posesLaid(), began = performance.now();
  const { motion, report } = made(draft as Draft);
  const took = performance.now() - began;
  assert.equal(motion, null, what);
  assert.equal(report.ok, false, what);
  assert.match(report.problems.join(' '), why, what);
  assert.equal(posesLaid(), before, `${what}: no pose is laid`);
  assert.ok(took < QUICK, `${what}: refused in ${took.toFixed(1)} ms`);
  assert.ok(report.problems.length <= 8 && report.problems.join(' ').length < 4000, `${what}: said in few words`);
}
const keys = (...list: unknown[]) => ({ parts: [{ keys: list }] });
const many = (count: number, one: (i: number) => unknown) => Array.from({ length: count }, (_, i) => one(i));

test('a time no move has is refused before anything is made of it', () => {
  // (the first two are the review's own: a key a million seconds in asked for 25,000,000 poses, and 1e308 for a count without end)
  refused(keys({ at: 1_000_000, pitch: 5 }), /Part 1, key 1: at is its time in seconds from the start of the part, from 0 to 10\./, 'a key a million seconds in');
  refused(keys({ at: 1e308, pitch: 5 }), /at is its time in seconds/, 'a key at 1e308');
  refused(JSON.parse('{"parts":[{"keys":[{"at":1e999,"pitch":5}]}]}'), /at is its time in seconds/, 'a key at 1e999, which JSON reads as a number without end');
  refused(keys({ at: Number.NaN, pitch: 5 }), /at is its time in seconds/, 'a key at no number');
  refused(keys({ at: -1, pitch: 5 }), /at is its time in seconds/, 'a key before its part begins');
  refused(keys({ at: '1', pitch: 5 }), /at is its time in seconds/, 'a key whose time is a string');
  refused(keys({ at: 2, pitch: 5 }, { at: 1, pitch: 0 }), /Part 1, key 2: its time, 1 s, is before the key before it/, 'keys out of the order of their times');
  refused({ parts: [{ hold: 1e9 }] }, /Part 1: a hold of 1000000000 s is longer than a whole move, which is 10 s at most/, 'a hold of a billion seconds');
  refused({ parts: [{ hold: Infinity }] }, /a hold is a number of seconds above 0/, 'a hold without end');
  refused({ parts: [{ hold: '2' }] }, /a hold is a number of seconds above 0/, 'a hold that is a string');
  refused({ parts: [{ hold: 0 }] }, /a hold is a number of seconds above 0/, 'a hold of nothing');
  refused({ parts: [{ hold: 1 }], light: [{ at: 1e308, color: '#ffffff' }] }, /Light 1: at is its time in seconds into the move, from 0 to 10/, 'a light at 1e308');
  refused({ parts: [{ hold: 1 }], light: [{ color: '#ffffff', speed: 'fast' }] }, /Light 1: speed is a number above 0/, 'a light whose speed is a word');
  refused({ parts: [{ hold: 1 }], sounds: [{ at: Number.NaN, sound: 'chirp' }] }, /Sound 1: at is its time in seconds into the move/, 'a sound at no number');
});

test('an angle no joint has is refused, and with it the time its distance would have asked for', () => {
  // (a key with no time is gone to in the time its distance asks for: an angle without bound was a time without bound)
  refused(keys({ at: 0, yaw: 1e308 }), /Part 1, key 1: yaw is a number of degrees from standing/, 'a turn of 1e308 degrees with no time given');
  refused(keys({ at: 1, pitch: 1e308 }), /pitch is a number of degrees from standing/, 'a pitch of 1e308 degrees');
  refused(keys({ at: 1, pitch: Infinity }), /pitch is a number of degrees from standing/, 'a pitch without end');
  refused(keys({ at: 1, pitch: Number.NaN }), /pitch is a number of degrees from standing/, 'a pitch that is no number');
  refused(keys({ at: 1, pitch: '15' }), /pitch is a number of degrees from standing/, 'a pitch that is a string');
  refused(keys({ at: 1, elbow: {} }), /elbow is a number of degrees from standing/, 'an elbow that is no number at all');
  refused(keys({ at: 1, roll: 400 }), /roll is a number of degrees from standing/, 'a roll of more than a whole turn');
});

test("a clip's numbers are held to what the lamp is told they may be", () => {
  refused({ parts: [{ clip: 'nod', repeat: 1e9 }] }, /Part 1: repeat is a whole number from 1 to 8\./, 'a clip a billion times over');
  refused({ parts: [{ clip: 'nod', repeat: 2.5 }] }, /repeat is a whole number from 1 to 8/, 'a clip two and a half times over');
  refused({ parts: [{ clip: 'nod', repeat: 0 }] }, /repeat is a whole number from 1 to 8/, 'a clip no times over');
  refused({ parts: [{ clip: 'nod', repeat: '2' }] }, /repeat is a whole number from 1 to 8/, 'a repeat that is a string');
  refused({ parts: [{ clip: 'nod', speed: 1e-9 }] }, /speed is from 0\.25 to 3/, 'a clip a billion times slower');
  refused({ parts: [{ clip: 'nod', speed: 100 }] }, /speed is from 0\.25 to 3/, 'a clip a hundred times faster');
  refused({ parts: [{ clip: 'nod', speed: Number.NaN }] }, /speed is from 0\.25 to 3/, 'a speed that is no number');
  refused({ parts: [{ clip: 'nod', size: 1e6 }] }, /size is from 0 to 4/, 'a clip a million times bigger');
  refused({ parts: [{ clip: 'nod', size: -1 }] }, /size is from 0 to 4/, 'a clip of less than no size');
  refused({ parts: [{ clip: 'nod', from: -5 }] }, /from is a number of seconds into the clip, which is 3\.\d+ s long/, 'a piece that begins before its clip');
  refused({ parts: [{ clip: 'nod', to: 1e308 }] }, /to is a number of seconds into the clip/, 'a piece that ends at 1e308');
  refused({ parts: [{ clip: 'nod', from: Number.NaN }] }, /from is a number of seconds into the clip/, 'a piece that begins at no number');
  refused({ parts: [{ clip: 'nod', mirror: 'yes' }] }, /mirror is true or false/, 'a mirror that is a word');
  refused({ parts: [{ clip: 'constructor' }] }, /the lamp has no clip called "constructor"/, 'a clip named after something every object has');
  refused({ parts: [{ clip: 7 }] }, /the lamp has no clip called 7/, 'a clip that is a number');
  refused({ parts: [{ clip: 'x'.repeat(100_000) }] }, /the lamp has no clip called "x{32}"/, 'a clip with a name of a hundred thousand letters');
});

test('a draft holds so much and no more, and what is past that is not gone through', () => {
  refused({ parts: many(10_000, () => ({ hold: 0.001 })) }, /^A move is 32 parts at most, and this has 10000\./, 'ten thousand parts');
  refused({ parts: [{ keys: many(10_000, (i) => ({ at: i / 1000, pitch: 1 })) }] }, /Part 1 has 10000 keys\. A part is 60 keys at most\./, 'ten thousand keys in a part');
  refused({ parts: [{ hold: 1 }], light: many(10_000, () => ({ color: '#ffffff' })) }, /A move has 12 lights at most, and this has 10000\./, 'ten thousand lights');
  refused({ parts: [{ hold: 1 }], sounds: many(10_000, () => ({ at: 0, sound: 'chirp' })) }, /A move has 12 sounds at most, and this has 10000\./, 'ten thousand sounds');
  refused(keys(Object.fromEntries(many(10_000, (i) => [`joint${i}`, 1]) as [string, number][])), /Part 1, key 1 names 10000 things\./, 'a key that names ten thousand joints');
  refused({ parts: [null] }, /Part 1 is not a part/, 'a part that is nothing');
  refused({ parts: ['nod'] }, /Part 1 is not a part/, 'a part that is a word');
  refused({ parts: [[1, 2]] }, /Part 1 is not a part/, 'a part that is a list');
  refused({ parts: [{ keys: [7] }] }, /Part 1, key 1 is not a key/, 'a key that is a number');
  refused({ parts: [{ keys: 'up' }] }, /Part 1: keys is empty/, 'keys that are a word');
  refused({ parts: [{ hold: 1 }], light: 'red' }, /light is a list/, 'a light that is a word');
  refused({ parts: [{ hold: 1 }], sounds: [null] }, /Sound 1 is not one/, 'a sound that is nothing');
  refused(null, /A move needs parts/, 'no draft at all');
  refused('x'.repeat(1_000_000), /A move needs parts/, 'a draft that is a million letters');
  refused({ parts: 'x'.repeat(1_000_000) }, /A move needs parts/, 'parts that are a million letters');
  // (a draft wrong in every one of its places says the first few, not all of them)
  const wrong = made({ parts: many(BOUNDS.parts, () => ({ keys: many(BOUNDS.keys, () => ({ at: -1, pitch: 'up' })) })) } as unknown as Draft);
  assert.equal(wrong.report.problems.length, 8);
});

test('a draft too long for the lamp is refused from its steps alone: its own seconds, and the seconds its joints need', () => {
  refused({ parts: many(11, () => ({ hold: 1 })) }, /^It lasts 11 s or more\. A move is 10 s at most on the lamp/, 'eleven seconds of holding still');
  refused({ parts: [{ clip: 'scanning', repeat: 8 }] }, /^It lasts 7\d(\.\d+)? s or more\. A move is 10 s at most/, 'a clip of nine seconds, eight times over');
  refused({ parts: [{ clip: 'idle', speed: 0.25 }] }, /^It lasts 39(\.\d+)? s or more/, 'a clip of ten seconds at a quarter of its speed');
  // (sixty swings of the base from one side to the other with no time given: each takes the time its distance asks for)
  refused(keys(...many(60, (i) => ({ at: 0, yaw: i % 2 ? -90 : 90 }))), /^It lasts \d{3}(\.\d+)? s or more/, 'sixty swings, each in the time its distance asks for');
  // (and ten of them written into one second: no joint goes that fast, so it would be slowed to twice the longest move)
  refused(keys(...many(10, (i) => ({ at: (i + 1) / 10, yaw: i % 2 ? -90 : 90 }))), /^It lasts 2\d(\.\d+)? s or more/, 'ten swings written into one second');
  // (the same swings past the base's reach are flattened at it, and are still too long: the time is that of the poses the lamp would be sent)
  refused(keys(...many(10, (i) => ({ at: (i + 1) / 10, yaw: i % 2 ? -300 : 300 }))), /^It lasts 2\d(\.\d+)? s or more/, 'ten swings past the reach, written into one second');
  // (too long only once every pose between its keys is slowed to what the joint may do: that takes the poses to know,
  // so it is refused then, with how long it came to, having laid no more of them than a move has)
  const before = posesLaid();
  const slowed = made(keys({ at: 0.46, yaw: 40 }, ...many(9, (i) => ({ at: 0.46 + (i + 1) * 0.92, yaw: i % 2 ? 40 : -40 }))) as Draft);
  assert.equal(slowed.motion, null);
  assert.match(slowed.report.problems[0], /^It lasts 11\.\d+ s\. A move is 10 s at most on the lamp/);
  assert.ok(posesLaid() - before <= 251, `${posesLaid() - before} poses laid`);
});

test('what a move can really hold passes, with room', () => {
  // the most parts a draft may have, with the most lights and sounds: small nods of the head and stillness between them
  const parts = many(BOUNDS.parts, (i) => (i % 2 ? { hold: 0.1 } : { keys: [{ at: 0.15, pitch: i % 4 ? 4 : -4 }] }));
  const light = many(BOUNDS.lights, (i) => ({ at: i * 0.3, color: i % 2 ? '#ffb347' : '#3db4ff' }));
  const sounds = many(BOUNDS.sounds, (i) => ({ at: i * 0.3, sound: 'chirp' }));
  const full = made({ parts, light, sounds } as Draft);
  assert.ok(full.report.ok, full.report.problems.join(' '));
  assert.ok(seconds(full.motion!) <= LONGEST);
  // the most keys a part may have
  const keyed = made(keys(...many(BOUNDS.keys, (i) => ({ at: (i + 1) * 0.15, pitch: i % 2 ? 3 : -3 }))) as Draft);
  assert.ok(keyed.report.ok, keyed.report.problems.join(' '));
  assert.equal(keyed.motion!.frames.length <= 251, true);
  // a key with no time, what is left out given as nothing, and a piece of a clip named a little past its end, are taken as before
  assert.ok(made(keys({ pitch: 10 }, { pitch: 0 }) as Draft).report.ok);
  assert.ok(made({ parts: [{ keys: [{ at: 1, pitch: 10, elbow: null, ease: null }] }, { clip: 'nod', from: null, to: null, speed: null, size: null, repeat: null, mirror: null }], light: [{ at: null, color: '#ffffff', speed: null }], sounds: [{ at: null, sound: 'chirp' }] } as unknown as Draft).report.ok);
  assert.ok(made({ parts: [{ clip: 'nod', from: 0, to: 3.5 }] }).report.ok);
  // every move taught at the school, and each of the examples the lamp is shown, is sound, and none comes near a bound
  const taught = JSON.parse(readFileSync(new URL('../src/lamp/taught.json', import.meta.url), 'utf8')) as { label: string; draft: Draft }[];
  const drafts = [...taught.map((one) => [one.label, one.draft] as const), ...EXAMPLES.map((one, i) => [`example ${i + 1}`, one.draft] as const)];
  for (const [label, draft] of drafts) {
    assert.deepEqual(sound(draft), [], label);
    assert.ok(draft.parts.length <= BOUNDS.parts * 0.7, `${label}: ${draft.parts.length} parts`);
    for (const part of draft.parts) assert.ok((part.keys?.length ?? 0) <= BOUNDS.keys * 0.7, `${label}: ${part.keys?.length} keys in a part`);
    assert.ok((draft.light?.length ?? 0) <= BOUNDS.lights * 0.7, `${label}: ${draft.light?.length} lights`);
    assert.ok((draft.sounds?.length ?? 0) <= BOUNDS.sounds * 0.7, `${label}: ${draft.sounds?.length} sounds`);
  }
});

test("the tools' schemas say the same bounds the code holds a draft to", () => {
  type Schema = { maxItems?: number; minimum?: number; maximum?: number; exclusiveMinimum?: number; items?: { properties: Record<string, Schema> }; properties?: Record<string, Schema> };
  const tryMove = (TOOLS.find((tool) => tool.name === 'try_move')!.inputSchema as unknown as { properties: Record<string, Schema> }).properties;
  const part = tryMove.parts.items!.properties, key = part.keys.items!.properties;
  assert.equal(tryMove.parts.maxItems, BOUNDS.parts);
  assert.equal(part.keys.maxItems, BOUNDS.keys);
  assert.equal(tryMove.light.maxItems, BOUNDS.lights);
  assert.equal(tryMove.sounds.maxItems, BOUNDS.sounds);
  assert.deepEqual([key.at.minimum, key.at.maximum], [0, LONGEST]);
  assert.deepEqual([part.hold.exclusiveMinimum, part.hold.maximum], [0, LONGEST]);
  assert.deepEqual([part.speed.minimum, part.speed.maximum], [...BOUNDS.speed]);
  assert.deepEqual([part.size.minimum, part.size.maximum], [...BOUNDS.size]);
  assert.deepEqual([part.repeat.minimum, part.repeat.maximum], [1, BOUNDS.repeat]);
  for (const when of [part.from, part.to, tryMove.light.items!.properties.at, tryMove.sounds.items!.properties.at]) assert.deepEqual([when.minimum, when.maximum], [0, LONGEST]);
  for (const joint of ['pitch', 'roll', 'yaw', 'shoulder', 'elbow']) assert.deepEqual([key[joint].minimum, key[joint].maximum], [-BOUNDS.degrees, BOUNDS.degrees]);
  const lookAt = (TOOLS.find((tool) => tool.name === 'look_at')!.inputSchema as unknown as { properties: Record<string, Schema> }).properties;
  for (const when of [lookAt.from, lookAt.to]) assert.deepEqual([when.minimum, when.maximum], [0, LONGEST]);
});
