import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';
import { checklist, describeGoal, jsHint, momentCaption, pcmSamples, rankVoices, sayStep, score, simVoiceName, spokenWords, voiceFor, type Rule } from '../../src/moment-text.ts';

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
  assert.equal(momentCaption('Maya walks to dance-2'), 'Maya walks over');
  assert.equal(momentCaption('You walks to aisle-right'), 'You walk over');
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
  assert.equal(describeGoal({ say: 'x', from: 5, to: 9, topic: 'voice/said', words: ['1204', 'Wi-Fi'], not_says: 'sorry', after: 'photo/take' }, 20),
    'Expected voice/said between 5 s and 9 s, saying any of “1204”, “Wi-Fi”, never saying “sorry”, after photo/take.');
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
  // A local voice beats a network one in the same language.
  assert.equal(voiceFor(0, [{ name: 'Google español', lang: 'es-ES', localService: false },
    { name: 'Mónica', lang: 'es-ES', localService: true }], 'es-ES')!.name, 'Mónica');
  assert.equal(voiceFor(0, [{ name: 'Daniel', lang: 'en-GB', localService: true },
    { name: 'Microsoft Aria Online (Natural) - English (United States)', lang: 'en-US', localService: false }], 'en-US')!.name, 'Daniel');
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

test('the simulator gets a plain local voice name per person, never a remote or unnamed one', () => {
  const voices = [
    { name: 'Samantha', lang: 'en-US', localService: true, default: true },
    { name: 'Daniel', lang: 'en-GB', localService: true },
    { name: 'Eddy (English (United States))', lang: 'en-US', localService: true },
    { name: 'Google US English', lang: 'en-US', localService: false },
    { name: 'Kyoko', lang: 'ja-JP', localService: true }, { name: 'Google 日本語', lang: 'ja-JP', localService: false }];
  assert.equal(simVoiceName(0, voices), 'Daniel');
  assert.equal(simVoiceName(1, voices), 'Daniel');
  assert.equal(simVoiceName(0, voices, 'ja-JP'), 'Kyoko');
  assert.equal(simVoiceName(0, voices, 'ko-KR'), undefined);
});

test('16-bit little-endian samples decode to -1..1', () => {
  const bytes = new Uint8Array([0x00, 0x80, 0xff, 0x7f, 0x00, 0x00]);
  const samples = pcmSamples(Buffer.from(bytes).toString('base64'));
  assert.deepEqual([...samples].map(x => Math.round(x * 1000) / 1000), [-1, 1, 0]);
});

test('hints read in JavaScript for a learner writing JavaScript', () => {
  assert.equal(jsHint('It never turned red: when work/build says "failed", call pai.light("red", 3), which asks on light/request.'),
    'It never turned red: when work/build says "failed", call robot.light("red", 3), which asks on light/request.');
  assert.equal(jsHint('No wave: call pai.gesture("greeting") when humans/familiar says level "new".'),
    'No wave: call robot.call("body/mood", { gesture: "greeting" }) when humans/familiar says level "new".');
  assert.equal(jsHint('No break signal: after 25 room minutes (pai.sleep follows the room clock), call pai.say or pai.gesture.'),
    'No break signal: after 25 room minutes (a wait on sim/clock follows the room clock), call robot.call("voice/say", …) or robot.call("body/mood", …).');
  assert.equal(jsHint('A step with timer_s starts a timer: pai.sleep(step["timer_s"]) runs on room time, then say so.'),
    'A step with timer_s starts a timer: a wait of step["timer_s"] room seconds on sim/clock runs on room time, then say so.');
  assert.equal(jsHint('Read it with pai.latest("work/docs").'), 'Read it with robot.latest("work/docs").');
});
