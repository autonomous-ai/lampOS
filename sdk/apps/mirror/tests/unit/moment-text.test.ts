import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { checklist, describeGoal, momentCaption, rankVoices, sayStep, score, spokenWords, voiceFor, type Rule } from '../../src/moment-text.ts';

test('the visitor "You" reads in the second person and quoted words stay as spoken', () => {
  assert.equal(momentCaption('You walks to the chair'), 'You walk to the chair');
  assert.equal(momentCaption('You types'), 'You type');
  assert.equal(momentCaption('You stretches'), 'You stretch');
  assert.equal(momentCaption('You sits down'), 'You sit down');
  assert.equal(momentCaption('You leans in'), 'You lean in');
  assert.equal(momentCaption('You claps'), 'You clap');
  assert.equal(momentCaption('You pats the lamp'), 'You pat the lamp');
  assert.equal(momentCaption('You walk to the chair'), 'You walk to the chair');
  assert.equal(momentCaption('Sam walks to the chair'), 'Sam walks to the chair');
  assert.equal(momentCaption('You says: My code says: hello.'), 'You: My code says: hello.');
  assert.equal(momentCaption('You say: Hello!'), 'You: Hello!');
  assert.equal(spokenWords('You says: My code says: hello.'), 'My code says: hello.');
});

test('mechanism lines keep the previous caption instead of showing a bare word', () => {
  for (const line of ['screen', 'sound', 'Clock x1', 'work/build running', 'work/review requested', 'room/presence '])
    assert.equal(momentCaption(line), '', line);
  assert.equal(momentCaption('Clock x180'), '');
  assert.equal(momentCaption('The build failed: 3 tests'), 'The build failed: 3 tests');
});

test('grouped goals tick as one plain line and a miss carries its own hint', () => {
  const rules: Rule[] = [
    { say: 'Show red', group: 'Turn red', hint: 'publish red', topic: 'light/drawn', from: 10, to: 13 },
    { say: 'React', group: 'Turn red', hint: 'gesture', topic: 'body/gesture', from: 10, to: 13 },
    { say: 'Show green', group: 'Celebrate', topic: 'light/drawn', is: { colour: 'green' }, from: 29, to: 32 },
    { say: 'Restore the light', at: 45, same: ['light/drawn', 'light/state'] },
  ];
  const playing = checklist(rules, [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'pending' },
    { say: 'Show green', status: 'pending' }, { say: 'Restore the light', status: 'pending' }], 45);
  assert.deepEqual(playing.map(item => [item.say, item.status]),
    [['Turn red', 'pending'], ['Celebrate', 'pending'], ['Restore the light', 'pending']]);
  const after = checklist(rules, [
    { say: 'Show red', status: 'met' }, { say: 'React', status: 'missed' },
    { say: 'Show green', status: 'missed' }, { say: 'Restore the light', status: 'met' }], 45);
  assert.deepEqual(after, [
    { say: 'Turn red', status: 'missed', hint: 'gesture' },
    { say: 'Celebrate', status: 'missed', hint: 'Expected light/drawn with colour green between 29 s and 32 s.' },
    { say: 'Restore the light', status: 'met', hint: '' },
  ]);
  assert.deepEqual(score(after), { met: 1, total: 3, all: false });
});

test('fallback hints name the topic and its window', () => {
  assert.equal(describeGoal({ say: 'x', from: 5, to: 11, hold: 21, topic: 'light/drawn', is: { colour: 'white', level: 3 } }, 46),
    'Expected light/drawn with colour white, level 3 between 5 s and 11 s, held until 21 s.');
  assert.equal(describeGoal({ say: 'x', from: 33, never: ['voice/said'] }, 42), 'Nothing on voice/said between 33 s and 42 s.');
  assert.equal(describeGoal({ say: 'x', same: ['light/drawn', 'light/state'] }, 45), 'At the end, light/drawn and light/state should match.');
});

// Every moment of a room in the gallery opens the same card, so each one carries the card's data.
const gallery = ['home-office-morning', 'open-office', 'meeting-room', 'kitchen-counter', 'hotel-front-desk', 'office-reception',
  'music-corner', 'poker-night', 'house-party', 'home-gym', 'study-desk', 'bedside-table', 'living-room',
  'photo-booth', 'cat-desk', 'shop-counter', 'museum-exhibit'];
test('every gallery room\'s moment fits the card: a story, at most three goals with hints, and starter code', () => {
  const folder = new URL('../../../../scenes/', import.meta.url);
  for (const name of readdirSync(folder).filter(file => file.endsWith('.json'))) {
    const file = JSON.parse(readFileSync(new URL(name, folder), 'utf8'));
    const room = file.in ?? file.name;
    if (!gallery.includes(room)) continue;
    for (const moment of file.moments ?? []) {
      const where = `${name}: ${moment.name}`;
      assert.ok(moment.story, where);
      assert.ok(Array.isArray(moment.starter) && moment.starter.every((line: unknown) => typeof line === 'string'), where);
      if (moment.starter_js) assert.ok(moment.starter_js.every((line: unknown) => typeof line === 'string'), where);
      if (moment.level) assert.ok(['easy', 'normal', 'expert'].includes(moment.level), where);
      const groups = new Set(moment.goals.map((goal: Rule) => goal.group || goal.say));
      assert.ok(groups.size <= 3, where);
      assert.ok(moment.goals.every((goal: Rule) => goal.hint), where);
      // The simulator refuses control characters and links inside scene strings.
      assert.ok(!JSON.stringify(moment).includes('://') && !/\\[nrt]/.test(JSON.stringify(moment)), where);
      for (const step of moment.steps) if (['event', 'screen', 'sound'].includes(step.do)) assert.ok(step.caption, `${where} at ${step.at}`);
    }
  }
});

test('people get distinct natural voices in their own language, never a novelty voice or the robot\'s', () => {
  const voices = [
    { name: 'Samantha', lang: 'en-US', localService: true, default: true }, { name: 'Bubbles', lang: 'en-US', localService: true },
    { name: 'Daniel', lang: 'en-GB', localService: true }, { name: 'Grandpa (English (US))', lang: 'en-US', localService: true },
    { name: 'Ava (Premium)', lang: 'en-US', localService: true }, { name: 'Kyoko', lang: 'ja-JP', localService: true }];
  assert.deepEqual(rankVoices(voices).map(voice => voice.name), ['Ava (Premium)', 'Daniel', 'Grandpa (English (US))']);
  assert.equal(voiceFor(0, voices)!.name, 'Ava (Premium)');
  assert.equal(voiceFor(1, voices)!.name, 'Daniel');
  assert.equal(voiceFor(3, voices)!.name, 'Ava (Premium)');
  assert.equal(voiceFor(0, voices, 'ja-JP')!.name, 'Kyoko');
  assert.equal(voiceFor(0, voices, 'ko-KR'), undefined);
  assert.equal(voiceFor(0, [voices[0]])!.name, 'Samantha');
});

test('a line comes from the scene step, with its own locale and caption', () => {
  const steps = [
    { at: 2, do: 'say', who: 'kenji', text: 'こんばんは', locale: 'ja-JP', caption: 'Kenji: Good evening.' },
    { at: 9, do: 'if', then: [{ at: 9, do: 'say', who: 'kenji', text: 'Thanks' }], else: [] },
    { at: 4, do: 'say', who: 'maya', text: 'Hi' }];
  assert.equal(sayStep(steps, 'kenji', 2)?.locale, 'ja-JP');
  assert.equal(sayStep(steps, 'kenji', 9.01)?.text, 'Thanks');
  assert.equal(sayStep(steps, 'maya', 3), undefined);
});
