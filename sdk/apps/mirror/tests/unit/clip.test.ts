import { test } from 'node:test';
import assert from 'node:assert/strict';
import { addCue, cueAt, MIN_US, runSpan, trim, type Cue, type Run } from '../../src/clip-pick.ts';
import { cardAlpha, score } from '../../src/clip-card.ts';
import { silentIn } from '../../src/clip-pick.ts';

const span = { start: 0, end: 60_000_000 };

test("a moment's run is clipped whole, from its story to its result, inside what was captured", () => {
  const run: Run = { id: 'b', title: 'Focus timer', start: 14_000_000, end: 50_000_000, met: 3, total: 3 };
  assert.deepEqual(runSpan(span, run), { start: 13_500_000, end: 51_500_000 });
  // Capture began with the run and ended with its tail: clamp to the pictures.
  assert.deepEqual(runSpan({ start: 14_000_000, end: 51_000_000 }, run), { start: 14_000_000, end: 51_000_000 });
});

test('trim handles stay inside the replay and keep a second selected', () => {
  let picked = { start: 10_000_000, end: 30_000_000 };
  picked = trim(span, picked, 'start', -5);
  assert.equal(picked.start, 0);
  picked = trim(span, picked, 'start', 29_800_000);
  assert.equal(picked.start, 30_000_000 - MIN_US);
  picked = trim(span, picked, 'end', 1);
  assert.equal(picked.end, picked.start + MIN_US);
  picked = trim(span, picked, 'end', Infinity);
  assert.equal(picked.end, span.end);
});

test('a selection is silent when no sound fell inside it, even if the recording had some', () => {
  const audible = [1_000_000, 1_250_000, 1_500_000];
  assert.equal(silentIn([], { start: 0, end: 10_000_000 }), true);
  assert.equal(silentIn(audible, { start: 0, end: 10_000_000 }), false);
  // Trimmed past the only sound: silent.
  assert.equal(silentIn(audible, { start: 2_000_000, end: 10_000_000 }), true);
  // A quarter second of sound that starts just before the selection still counts.
  assert.equal(silentIn(audible, { start: 1_600_000, end: 3_000_000 }), false);
  assert.equal(silentIn(audible, { start: 0, end: 1_000_000 }), true);
});

test('a caption shows its latest words for a few seconds, then clears', () => {
  const cues = [
    { t: 1_000_000, text: 'Twenty', who: 'robot' as const },
    { t: 1_400_000, text: 'Twenty-five minutes', who: 'robot' as const },
    { t: 9_000_000, text: 'Thanks', who: 'person' as const },
  ];
  assert.equal(cueAt(cues, 900_000), undefined);
  assert.equal(cueAt(cues, 1_200_000)?.text, 'Twenty');
  assert.equal(cueAt(cues, 5_000_000)?.text, 'Twenty-five minutes');
  assert.equal(cueAt(cues, 7_000_000), undefined);
  assert.equal(cueAt(cues, 9_100_000)?.who, 'person');
});

test('the title card opens the clip, leaves, and returns for the result on longer clips', () => {
  // The first picture is the thumbnail: the card is already there.
  assert.equal(cardAlpha(0, 20), 1);
  assert.equal(cardAlpha(1, 20), 1);
  assert.equal(cardAlpha(6, 20), 0);
  assert.equal(cardAlpha(19.5, 20), 1);
  assert.equal(cardAlpha(5.5, 6), 0);
  assert.equal(score({ name: 'Lumi', met: 3, total: 3 }), '✓ 3/3');
  assert.equal(score({ name: 'Lumi', met: 2, total: 3 }), '2/3');
  assert.equal(score({ name: 'Lumi' }), '');
});

test("the ears' report of a stage line is not captioned twice; replies and other lines stay", () => {
  // The stage's line, then voice/heard with exactly its words: skipped.
  const cues: Cue[] = [{ t: 0, text: 'You: Yes!', who: 'person', said: 'Yes!' }];
  assert.equal(addCue(cues, { t: 100_000, text: 'Yes!', who: 'person' }, true), false);
  // A robot reply with the same words is the robot speaking: kept, in its own colour.
  assert.equal(addCue(cues, { t: 600_000, text: 'Yes!', who: 'robot' }), true);
  assert.equal(cues.at(-1)!.who, 'robot');
  // A shorter or different heard line is kept; so is the same words long after.
  const stage: Cue[] = [{ t: 0, text: 'You: Yes, ship it!', who: 'person', said: 'Yes, ship it!' }];
  assert.equal(addCue(stage, { t: 200_000, text: 'Yes', who: 'person' }, true), true);
  const later: Cue[] = [{ t: 0, text: 'You: Yes!', who: 'person', said: 'Yes!' }];
  assert.equal(addCue(later, { t: 3_000_000, text: 'Yes!', who: 'person' }, true), true);
  // A story line is not an utterance: a heard line after it always shows.
  const story: Cue[] = [{ t: 0, text: 'The build passed', who: 'story' }];
  assert.equal(addCue(story, { t: 100_000, text: 'The build passed', who: 'person' }, true), true);
});
