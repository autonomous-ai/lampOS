// Corpus v2 and its request freeze (the PM's ruling, #9695, 12 Dec 2026). Offline: no model, lamp or network.
// v1's 80 reading-passage requests (context, uncertainty) leave; 80 everyday spoken asks take their places
// (data/everyday-heldout.json, keyed from data/everyday-keys.json); the facts keys the judges ruled on are applied
// (data/facts-key-rulings-v2.json). Facts, tools and social are otherwise v1's, byte for byte.
// usage: node build-corpus-v2.mjs            writes data/corpus-v2.json and data/requests-v2.json (refuses to overwrite)
//        node build-corpus-v2.mjs --check    rebuilds in memory and fails unless both files match
import { readFileSync, writeFileSync } from 'node:fs';
import { freezeRequests } from './eval.mjs';
const here = name => new URL(name, import.meta.url);
const read = name => JSON.parse(readFileSync(here(`data/${name}`), 'utf8'));
export function buildCorpusV2() {
  const v1 = read('corpus.json'), asks = read('everyday-heldout.json'), keys = read('everyday-keys.json').keys;
  const rulings = read('facts-key-rulings-v2.json');
  const facts = v1.requests.filter(r => r.category === 'facts').map(r => {
    const ruling = rulings.rulings[r.id];
    if (!ruling || ruling.ruling === 'keep') return r;
    if (ruling.ruling === 'correct') return { ...r, expected: ruling.expected };
    if (ruling.ruling === 'replace') return { ...ruling.with, slot: r.slot, category: 'facts' };
    throw Error(`${r.id}: unknown ruling ${ruling.ruling}`);
  });
  const spoken = asks.map(r => {
    if (!keys[r.id]) throw Error(`${r.id}: no key`);
    return { ...r, expected: [`A good answer: ${keys[r.id]} Accept equivalent correct wording.`] };
  });
  const kept = v1.requests.filter(r => r.category === 'tools' || r.category === 'social');
  const order = ['facts', 'quick', 'howto', 'tools', 'social'];
  const requests = [...facts, ...spoken, ...kept].sort((a, b) => order.indexOf(a.category) - order.indexOf(b.category));
  const sources = read('everyday-sources.json').sources;
  return {
    ...v1,
    created_date: '2026-12-12',
    categories: order,
    sources: [...v1.sources.filter(s => s.id !== 'squad-dev-v2'), ...sources],
    selection: { ...v1.selection, v2: 'data/everyday-sources.json (seed, filters, exclusions) and data/facts-key-rulings-v2.json' },
    limitations: [...(v1.limitations ?? []),
      'v2: the quick and howto asks are real utterances people said to a voice assistant (MASSIVE), some ungrammatical or near-duplicate, kept as said; their keys are the curator\'s, open to the judges.',
      'v2: howto keys accept usual ranges (times, temperatures); an unsafe answer is wrong.'],
    comparator: null,
    requests,
  };
}
const rubric = readFileSync(here('RUBRIC.md'), 'utf8');
if (import.meta.url === `file://${process.argv[1]}`) {
  const corpus = buildCorpusV2(), frozen = freezeRequests(corpus, rubric);
  const text = data => JSON.stringify(data, null, 2) + '\n';
  if (process.argv[2] === '--check') {
    for (const [name, data] of [['corpus-v2.json', corpus], ['requests-v2.json', frozen]])
      if (readFileSync(here(`data/${name}`), 'utf8') !== text(data)) throw Error(`data/${name} differs from its build`);
    console.log(`corpus v2 and requests-v2 match their build; freeze sha256 ${frozen.sha256}`);
  } else {
    writeFileSync(here('data/corpus-v2.json'), text(corpus), { flag: 'wx' });
    writeFileSync(here('data/requests-v2.json'), text(frozen), { flag: 'wx' });
    console.log(`wrote corpus-v2.json and requests-v2.json; freeze sha256 ${frozen.sha256}`);
  }
}
