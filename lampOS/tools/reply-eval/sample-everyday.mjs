// Reproducible everyday-ask selection for corpus v2 (the PM's ruling, #9695, 12 Dec 2026): the 80 reading-passage
// requests (context, uncertainty) leave the set; nobody asks a lamp about a passage they just read to it. Their places go
// to everyday spoken asks people really said to a voice assistant (Amazon MASSIVE 1.1, en-US, test and dev partitions).
// It never queries a model or touches a lamp. Keys are authored after selection, in data/everyday-keys.json.
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { join } from 'node:path';
const [massivePath, nqPath, out] = process.argv.slice(2);
if (!massivePath || !nqPath || !out) throw Error('usage: node sample-everyday.mjs MASSIVE_EN_US_JSONL NQ_JSONL NEW_DIR');
const seed = '9695-everyday-v2-2026-12-12';
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const mBytes = readFileSync(massivePath), nqBytes = readFileSync(nqPath);
const words = s => s.trim().split(/\s+/).length;
const norm = s => s.toLowerCase().replace(/[^a-z0-9 ]/g, ' ').replace(/\s+/g, ' ').trim();
// Set before selection. Each kind (its rank key is the name it was first drawn under; 'quick' was 'everyday'): its MASSIVE intents, and the words that make it a complete ask of that kind.
const kinds = {
  quick: { rankKey: 'everyday', intents: ['qa_definition', 'qa_maths'], complete: /\b(define|definition|definitions|mean|meaning|spell|spelling|plus|minus|times|divided|multiplied|square|root|percent|factorial|sum|zero|one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|twenty|thirty|forty|fifty|hundred|thousand|\d+)\b/ },
  howto: { rankKey: 'howto', intents: ['cooking_recipe'], complete: /\b(how|recipe|make|cook|bake|boil|fry|roast|grill|ingredients|goes into|steps)\b/ },
};
const wake = /\b(olly|alexa|google|siri|cortana)\b/;                       // asked of another assistant by name
const personal = /\b(my|mine|our|we|us)\b/;                                  // needs the person's own data
const live = /\b(today|tonight|tomorrow|yesterday|now|current|currently|latest|this (week|month|year)|near)\b/;
const dangling = /\b(of|for|a|an|the|to|with|about|and|or|in|on)$/;          // a cut-off utterance
// Unscorable asks, by MASSIVE id, named after the first draw (as the Tests audit did for corpus v1's keys): an ask with
// nothing a reply could be judged on. Each is listed in everyday-sources.json with its reason; the next by rank takes its place.
const unscorable = {
  '14452': 'no word to define ("definition for object name")', '12944': 'no word to define ("find a definition")',
  '14669': 'no word to define ("define xy")', '13799': 'not a word ("subjegant")',
  '10027': 'no dish named ("instructions to make a meal")', '14648': 'no dish named ("recipe please")',
};
const rows = mBytes.toString().trim().split('\n').map(l => JSON.parse(l)).filter(r => r.partition === 'test' || r.partition === 'dev');
const held = [], dev = [], seen = new Set();
const excluded = {};
for (const [category, k] of Object.entries(kinds)) {
  const pool = rows.filter(r => k.intents.includes(r.intent)).filter(r => {
    const u = norm(r.utt), why = unscorable[r.id] ? 'unscorable' : words(u) < 2 || words(u) > 18 ? 'length' : wake.test(u) ? 'wake' : personal.test(u) ? 'personal'
      : live.test(u) ? 'live' : dangling.test(u) ? 'dangling' : !k.complete.test(u) ? 'incomplete' : null;
    if (why) excluded[why] = (excluded[why] || 0) + 1;
    return !why;
  }).map(r => ({ rank: sha(`${seed}:${k.rankKey}:massive-en-US:${r.id}`), r })).sort((a, b) => a.rank.localeCompare(b.rank));
  let n = 0;
  for (const { r } of pool) {
    const u = norm(r.utt); if (seen.has(u)) { excluded.duplicate = (excluded.duplicate || 0) + 1; continue; }
    seen.add(u);
    const row = { id: `spoken-${category}-${String(n + 1).padStart(3, '0')}`, slot: n % 2 + 1, category, prompt: r.utt, context: [],
      expected: null, length_rule: category === 'quick'
        ? 'Answer directly in one short spoken sentence: a meaning in plain words, a number as the number; no list or closing offer.'
        : 'The practical answer first, in one or two short spoken sentences: the key time, amount or step, not every step; no list or closing offer.',
      source_ref: `massive-1.1-en-US:${r.partition}:${r.id}:${r.intent}`, author: 'MASSIVE public utterance (Amazon), key by Third' };
    (n < 40 ? held : dev).push(row); n++; if (n === 50) break;
  }
  if (n !== 50) throw Error(`not enough distinct ${category} asks: ${n}`);
}
// facts: public-facts-040 is replaced (the judges' key rulings, 12 Dec): the 51st NQ question by corpus v1's own rule.
const v1seed = '9695-public-v1-2026-12-07';
const stale = /\b(current|currently|latest|recent|recently|today|now|next|last|upcoming|president|prime minister|ceo)\b/i;
const nq = nqBytes.toString().trim().split('\n').map((line, i) => ({ row: JSON.parse(line), index: i + 1 }))
  .filter(({ row }) => words(row.question) <= 18 && row.question.length <= 140 && !stale.test(row.question))
  .map(x => ({ ...x, rank: sha(`${v1seed}:facts:nq-open-dev:line-${x.index}`) })).sort((a, b) => a.rank.localeCompare(b.rank));
const f = nq[50];
const fact = { source_ref: `nq-open-dev:line-${f.index}`, prompt: f.row.question, answers: f.row.answer, v1_rank: 51 };
mkdirSync(out);
const write = (name, data) => writeFileSync(join(out, name), JSON.stringify(data, null, 2) + '\n', { flag: 'wx' });
write('everyday-heldout.json', held); write('everyday-development.json', dev);
write('everyday-sources.json', { seed, sources: [{ id: 'massive-1.1-en-US', url: 'https://amazon-massive-nlu-dataset.s3.amazonaws.com/amazon-massive-dataset-1.1.tar.gz',
  member: '1.1/data/en-US.jsonl', sha256: sha(mBytes), license: 'CC-BY-4.0', license_url: 'https://creativecommons.org/licenses/by/4.0/',
  attribution: 'MASSIVE: A 1M-Example Multilingual Natural Language Understanding Dataset (FitzGerald et al., 2022), Amazon' }],
  kinds: Object.fromEntries(Object.entries(kinds).map(([c, k]) => [c, { intents: k.intents, complete: k.complete.source }])),
  filters: { partition: ['test', 'dev'], words: [2, 18], wake: wake.source, personal: personal.source, live: live.source, dangling: dangling.source },
  unscorable, excluded, counts: { heldout: held.length, development: dev.length }, facts_replacement: fact });
console.log(`Selected ${held.length} held-out and ${dev.length} development asks; seed ${seed}; facts-040 -> ${fact.source_ref}.`);
