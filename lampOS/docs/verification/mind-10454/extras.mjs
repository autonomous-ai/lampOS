import { join, isAbsolute } from 'node:path';
import { realpathSync } from 'node:fs';
import assert from 'node:assert/strict';
import { fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import { verifyFile, sha } from './clips.mjs';

// Only fabricated facts. Recall prompts never supply either version of a value.
export const facts = [
  ['the gate at my imaginary orchard', 'purple', 'What color is the gate at my imaginary orchard?'],
  [
    'the mascot of my pretend rowing club',
    'a badger',
    'What is the mascot of my pretend rowing club?',
  ],
  [
    'the name of my fictional lighthouse',
    'Copper Moon',
    'What did I name my fictional lighthouse?',
  ],
  ['the prize in my imaginary race', 'a silver spoon', 'What is the prize in my imaginary race?'],
  ['the flag on my model ship', 'orange', 'What color is the flag on my model ship?'],
  [
    'the meeting day of my pretend chess club',
    'Tuesday',
    'Which day does my pretend chess club meet?',
  ],
  ['the name of my imaginary island', 'Willow Bay', 'What is the name of my imaginary island?'],
  ['the number of seats in my toy theater', 'seventeen', 'How many seats are in my toy theater?'],
  ['the fruit in my invented festival', 'a pineapple', 'Which fruit is in my invented festival?'],
  ['the animal on my fictional stamp', 'a penguin', 'Which animal is on my fictional stamp?'],
];
const cutStories = [
  ['a red balloon', 'a balloon'],
  ['a glass violin', 'a violin'],
  ['a tiny submarine', 'a submarine'],
  ['a paper crown', 'a crown'],
  ['a wooden horse', 'a horse'],
  ['a blue suitcase', 'a suitcase'],
  ['a golden bell', 'a bell'],
  ['a flying bicycle', 'a bicycle'],
  ['a green umbrella', 'an umbrella'],
  ['a broken compass', 'a compass'],
];
export const prompts = Object.fromEntries([
  ...facts.flatMap(([subject, value, ask], i) => [
    ['tell' + i, 'For our story, please remember that ' + subject + ' is ' + value + '.'],
    ['ask' + i, ask],
  ]),
  [
    'correct',
    'I have a correction. The gate at my imaginary orchard is now yellow. Please remember that change.',
  ],
  ['forget', 'Please forget which animal is on my fictional stamp.'],
  ...cutStories.flatMap(([object], i) => [
    ['story' + i, 'Tell me a long story in ten sentences about ' + object + ' lost in a city.'],
    ['cut' + i, 'Wait, what object did I just ask you to tell a story about?'],
  ]),
]);
export const objects = cutStories.map(([, value]) => value);

export function extras(dir, wake) {
  assert(isAbsolute(dir));
  const root = realpathSync(dir);
  const seal = readFileSync(fileURLToPath(new URL('./extra-seal.json', import.meta.url)));
  assert.equal(sha(seal), '5a4bfba1acda17e157a64ef8fccc6202a4fc0c4dee9d3d56dc7915cebd0eeb26');
  assert(readFileSync(join(root, 'extra-seal.json')).equals(seal));
  const pins = JSON.parse(seal);
  return Object.entries(prompts).map(([id, prompt]) => {
    const pin = pins[id];
    assert.equal(sha(prompt), pin.text);
    const file = join(root, id + '.aiff');
    assert.equal(realpathSync(file), file);
    const target = { file, digest: pin.audio };
    verifyFile(target);
    return { id, prompt, wake, target, category: /^(story|cut)/.test(id) ? 'interrupt' : 'memory' };
  });
}
