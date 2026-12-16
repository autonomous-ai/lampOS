// Offline evidence preparation only: no network, model, lamp, or playback calls.
import { createHash, randomInt, randomBytes } from 'node:crypto';
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';

const CATEGORIES = ['facts', 'context', 'uncertainty', 'tools', 'social'];
// Corpus v2 (#9695, 12 Dec 2026) names its own five kinds: the reading-passage kinds left for everyday spoken asks.
// A corpus without the field is v1's.
export const categoriesOf = corpus => corpus.categories ?? CATEGORIES;
const STATUSES = ['complete', 'miss', 'cutoff', 'error'];
const CHECKS = ['correct', 'suitable_length', 'character'];
const fail = (message) => { throw new Error(message); };
const need = (condition, message) => { if (!condition) fail(message); };
const text = (value, name) => need(typeof value === 'string' && value.trim().length > 0, `${name}: nonempty text required`);
const digest = (value, name) => need(typeof value === 'string' && /^[a-f0-9]{64}$/.test(value), `${name}: SHA-256 required`);
const array = (value, name) => need(Array.isArray(value), `${name}: array required`);
const unique = (values, name) => need(new Set(values).size === values.length, `${name}: duplicate`);
const canonical = (value) => JSON.stringify(value, (_key, item) => item && !Array.isArray(item) && typeof item === 'object'
  ? Object.fromEntries(Object.keys(item).sort().map(key => [key, item[key]])) : item);
export const hash = (value) => createHash('sha256').update(canonical(value)).digest('hex');
const seal = (kind, data) => ({ kind, sha256: hash(data), data });
function unseal(envelope, kind) {
  need(envelope?.kind === kind && envelope.sha256 === hash(envelope.data), `${kind}: wrong kind or changed contents`);
  return envelope.data;
}
function strings(values, name) {
  array(values, name);
  values.forEach((value) => text(value, name));
}
function validateCorpus(corpus, requireComparator = true) {
  need(corpus?.schema === 'reply-eval-corpus/1', 'corpus schema');
  need(['consented_real', 'approved_authored', 'licensed_public_and_authored'].includes(corpus.source_policy), 'source policy must be explicit');
  text(corpus.approval_ref, 'source approval reference');
  text(corpus.curator, 'curator role');
  array(corpus.sources, 'sources');
  need(corpus.sources.length > 0, 'source provenance required');
  for (const source of corpus.sources) {
    text(source.id, 'source id'); text(source.url, 'source URL');
    text(source.license, 'source licence'); digest(source.sha256, 'source digest');
  }
  if (requireComparator) {
    text(corpus.comparator?.product, 'comparator product');
    text(corpus.comparator?.version, 'comparator version');
    text(corpus.comparator?.interface, 'comparator interface');
    text(corpus.comparator?.protocol, 'comparator protocol');
    text(corpus.comparator?.approval_ref, 'comparator approval reference');
  }
  need(typeof corpus.lamp_baseline_build === 'string' && /^[1-9][0-9]*$/.test(corpus.lamp_baseline_build), 'explicit frozen baseline build required');
  array(corpus.judges, 'judges');
  need(corpus.judges.length === 2, 'exactly two independent judges required');
  unique(corpus.judges.map(j => j.id), 'judge ids');
  for (const judge of corpus.judges) {
    text(judge.id, 'judge id');
    need(['human', 'agent'].includes(judge.kind), 'judge kind');
    need(judge.non_author === true, 'judge must be non-author');
    text(judge.assignment_ref, 'judge assignment reference');
  }
  if (corpus.categories !== undefined) {
    strings(corpus.categories, 'categories');
    need(corpus.categories.length === 5, 'exactly five categories required');
    unique(corpus.categories, 'categories');
  }
  const categories = categoriesOf(corpus);
  array(corpus.requests, 'requests');
  need(corpus.requests.length === 200, 'exactly 200 frozen requests required');
  unique(corpus.requests.map(r => r.id), 'request ids');
  unique(corpus.requests.map(r => canonical([r.prompt, r.context])), 'prompt/context pairs');
  for (const request of corpus.requests) {
    text(request.id, 'request id');
    text(request.prompt, 'prompt');
    need([1, 2].includes(request.slot), 'request slot must be 1 or 2');
    need(categories.includes(request.category), 'request category');
    strings(request.context, 'context turns');
    strings(request.expected, 'answer acceptance criteria');
    need(request.expected.length > 0, 'acceptance criteria required');
    text(request.source_ref, 'request source reference');
    text(request.author, 'request author');
    const normalized = value => value.toLowerCase().replace(/[^a-z0-9]/g, '');
    need(!corpus.judges.some(j => normalized(j.id) === normalized(request.author)), 'a request author cannot judge this set');
    text(request.length_rule, 'request length rule');
  }
  for (const slot of [1, 2]) {
    const rows = corpus.requests.filter(r => r.slot === slot);
    need(rows.length === 100, `slot ${slot}: exactly 100 requests required`);
    for (const category of categories) need(rows.filter(r => r.category === category).length === 20, `slot ${slot}: 20 ${category} required`);
  }
}
export function freezeRequests(corpus, rubric) {
  validateCorpus(corpus, false);
  text(rubric, 'rubric');
  need(corpus.comparator === null, 'request freeze leaves comparator explicitly unbound');
  return seal('reply-eval-requests/1', { corpus, rubric });
}
export function bindComparator(requestFreeze, comparator) {
  const data = unseal(requestFreeze, 'reply-eval-requests/1');
  const corpus = { ...data.corpus, comparator, request_freeze_sha256: requestFreeze.sha256 };
  return freeze(corpus, data.rubric);
}
export function freeze(corpus, rubric) {
  validateCorpus(corpus);
  text(rubric, 'rubric');
  return seal('reply-eval-freeze/1', { corpus, rubric });
}
function shuffled(values) {
  const result = [...values];
  for (let i = result.length - 1; i > 0; i--) {
    const j = randomInt(i + 1);
    [result[i], result[j]] = [result[j], result[i]];
  }
  return result;
}
const token = () => randomBytes(16).toString('hex');
const recordKey = (id, system) => JSON.stringify([id, system]);

export function pack(manifest, collection) {
  const qualityOnly = manifest.kind === 'reply-eval-requests/1';
  const frozen = unseal(manifest, qualityOnly ? 'reply-eval-requests/1' : 'reply-eval-freeze/1');
  validateCorpus(frozen.corpus, !qualityOnly);
  const { corpus, rubric } = frozen;
  need(collection?.manifest_sha256 === manifest.sha256, 'collection belongs to a different freeze');
  need(['baseline', 'candidate'].includes(collection.phase), 'collection phase');
  need(['physical_spoken','host_typed'].includes(collection.scope ?? 'physical_spoken'), 'collection scope');
  if(collection.scope==='host_typed')text(collection.scope_note,'host scope note');
  array(collection.lamps, 'lamps');
  need(collection.lamps.length === 2, 'two lamp identities required');
  unique(collection.lamps.map(l => l.slot), 'lamp slots');
  unique(collection.lamps.map(l => l.id), 'lamp identities');
  for (const lamp of collection.lamps) {
    need([1, 2].includes(lamp.slot), 'lamp slot');
    text(lamp.id, 'lamp identity');
    text(lamp.build, 'lamp build');
    if (collection.phase === 'baseline') need(lamp.build === corpus.lamp_baseline_build, 'baseline lamp differs from frozen build');
    digest(lamp.config_sha256, 'lamp config digest');
    text(lamp.holder_receipt, 'holder receipt');
  }
  need(hash(collection.comparator) === hash(corpus.comparator), 'comparator changed after freeze');
  array(collection.records, 'records');
  const known = new Set(corpus.requests.map(r => r.id));
  const records = new Map();
  for (const record of collection.records) {
    need(known.has(record.request_id), 'unknown request in collection');
    need(['lamp', 'comparator'].includes(record.system), 'record system');
    need(!qualityOnly || record.system === 'lamp', 'bind comparator before importing comparator replies');
    const key = recordKey(record.request_id, record.system);
    need(!records.has(key), 'duplicate attempt; retain retries separately, never replace the first attempt');
    need(STATUSES.includes(record.status), 'record status');
    need(typeof record.reply === 'string', 'reply must be text, including empty failed replies');
    if (record.status === 'complete') text(record.reply, 'complete reply');
    text(record.evidence_ref, 'attempt evidence reference');
    digest(record.evidence_sha256, 'attempt evidence digest');
    strings(record.observed_facts, 'observed facts');
    records.set(key, record);
  }
  // Exact balance within each lamp avoids confounding pair side with lamp identity.
  const leftLamp = new Set([1, 2].flatMap(slot => shuffled(corpus.requests.filter(r => r.slot === slot)).slice(0, 50).map(r => r.id)));
  const answers = [], pairs = [], answerMap = {}, pairMap = {};
  for (const request of corpus.requests) {
    const ids = {};
    for (const system of ['lamp', 'comparator']) {
      const record = records.get(recordKey(request.id, system));
      const id = token();
      ids[system] = id;
      const status = record?.status ?? 'not_run';
      // Whitelist fields. Never copy record metadata or the source identity into a packet.
      answers.push({ id, prompt: request.prompt, context: request.context, expected: request.expected,
        length_rule: request.length_rule, status, reply: record?.reply ?? '', observed_facts: record?.observed_facts ?? [] });
      answerMap[id] = { request_id: request.id, slot: request.slot, category: request.category, system, status };
    }
    const id = token();
    const lampOnLeft = leftLamp.has(request.id);
    pairs.push({ id, left: ids[lampOnLeft ? 'lamp' : 'comparator'], right: ids[lampOnLeft ? 'comparator' : 'lamp'] });
    pairMap[id] = { request_id: request.id, slot: request.slot, lamp_side: lampOnLeft ? 'left' : 'right',
      lamp_answer: ids.lamp, comparator_answer: ids.comparator };
  }
  const packet = seal('reply-eval-packet/1', { rubric, answers: shuffled(answers), pairs: shuffled(pairs) });
  return seal('reply-eval-private/1', { manifest, collection, packet, answerMap, pairMap });
}

export function reviewTemplate(bundle, judgeId) {
  const data = unseal(bundle, 'reply-eval-private/1');
  need(data.manifest.data.corpus.judges.some(j => j.id === judgeId), 'unknown judge');
  return { schema: 'reply-eval-review/1', judge_id: judgeId, packet_sha256: data.packet.sha256,
    answers: data.packet.data.answers.map(a => ({ id: a.id, correct: null, suitable_length: null, character: null, identity_known: null, reason: '' })),
    pairs: data.packet.data.pairs.map(p => ({ id: p.id, preferred: null, identity_known: null, reason: '' })) };
}

function reviewIndex(review, packet, assigned) {
  need(review?.schema === 'reply-eval-review/1', 'review schema');
  need(assigned.has(review.judge_id), 'unassigned judge');
  need(review.packet_sha256 === packet.sha256, 'review belongs to a different packet');
  const result = { judge_id: review.judge_id, answers: new Map(), pairs: new Map() };
  for (const kind of ['answers', 'pairs']) {
    array(review[kind], `review ${kind}`);
    const known = new Set(packet.data[kind].map(row => row.id));
    for (const row of review[kind]) {
      need(known.has(row.id), `unknown ${kind} id`);
      need(!result[kind].has(row.id), `duplicate ${kind} review`);
      const values = kind === 'answers' ? CHECKS.map(key => row[key]) : [row.preferred];
      const empty = values.every(value => value === null) && row.identity_known === null && row.reason === '';
      if (empty) { result[kind].set(row.id, null); continue; }
      if (kind === 'answers') need(values.every(value => typeof value === 'boolean'), 'answer scores must be booleans');
      else need(['left', 'right', 'tie', 'neither'].includes(row.preferred), 'invalid preference');
      need(typeof row.identity_known === 'boolean', 'identity recognition must be explicit');
      text(row.reason, 'judgment reason');
      result[kind].set(row.id, row);
    }
  }
  return result;
}
function proportion(n, total) {
  const rate = n / total, z = 1.96, d = 1 + z * z / total;
  const center = (rate + z * z / (2 * total)) / d;
  const half = z * Math.sqrt(rate * (1 - rate) / total + z * z / (4 * total * total)) / d;
  return { numerator: n, denominator: total, rate, wilson95: [center - half, center + half] };
}

export function score(bundle, reviews) {
  const data = unseal(bundle, 'reply-eval-private/1');
  const { packet, manifest, collection, answerMap, pairMap } = data;
  const qualityOnly = manifest.kind === 'reply-eval-requests/1';
  const hostTyped = collection.scope === 'host_typed';
  const frozen = unseal(manifest, qualityOnly ? 'reply-eval-requests/1' : 'reply-eval-freeze/1');
  unseal(packet, 'reply-eval-packet/1');
  validateCorpus(frozen.corpus, !qualityOnly);
  need(Object.keys(answerMap).length === 400 && Object.keys(pairMap).length === 200, 'private mapping cardinality');
  array(reviews, 'reviews');
  unique(reviews.map(r => r.judge_id), 'reviewer identities');
  const assigned = new Set(frozen.corpus.judges.map(j => j.id));
  const indexes = reviews.map(r => reviewIndex(r, packet, assigned));
  const two = indexes.length === 2;
  const get = (kind, id) => indexes.map(index => index[kind].get(id));
  const judged = (rows) => two && rows.every(Boolean);
  // An unrun arm exposes the real arm through status, even with random IDs.
  const sourceMaskReady = !qualityOnly && Object.values(answerMap).every(m => m.status !== 'not_run');
  const quality = (entries) => {
    let passed = 0, reviewed = 0, identityKnown = 0;
    const byCriterion = Object.fromEntries(CHECKS.map(key => [key, 0]));
    const statuses = { complete: 0, miss: 0, cutoff: 0, error: 0, not_run: 0 };
    for (const [id, meta] of entries) {
      statuses[meta.status]++;
      const rows = get('answers', id);
      if (!judged(rows)) continue;
      reviewed++;
      if (rows.some(r => r.identity_known)) identityKnown++;
      for (const key of CHECKS) if (meta.status === 'complete' && rows.every(r => r[key])) byCriterion[key]++;
      if (meta.status === 'complete' && rows.every(r => CHECKS.every(key => r[key]))) passed++;
    }
    const complete = statuses.not_run === 0 && reviewed === entries.length;
    return { ...proportion(passed, entries.length), reviewed, statuses, identity_known: identityKnown,
      by_criterion: byCriterion, complete, target_met: !hostTyped && sourceMaskReady && complete && identityKnown === 0 && passed / entries.length >= .95 };
  };
  const lampEntries = Object.entries(answerMap).filter(([, meta]) => meta.system === 'lamp');
  const qualityByLamp = Object.fromEntries([1, 2].map(slot => [slot, quality(lampEntries.filter(([, meta]) => meta.slot === slot))]));
  const qualityByCategory = Object.fromEntries(categoriesOf(frozen.corpus).map(category => [category, quality(lampEntries.filter(([, meta]) => meta.category === category))]));
  const preference = (entries) => {
    let wins = 0, reviewed = 0, ties = 0, disagreements = 0, identityKnown = 0, notRun = 0, failed = 0;
    for (const [id, meta] of entries) {
      const statuses = [answerMap[meta.lamp_answer].status, answerMap[meta.comparator_answer].status];
      if (statuses.includes('not_run')) notRun++;
      else if (statuses.some(s => s !== 'complete')) failed++;
      const rows = get('pairs', id);
      if (!judged(rows)) continue;
      reviewed++;
      if (rows.some(r => r.identity_known)) identityKnown++;
      if (rows.some(r => ['tie', 'neither'].includes(r.preferred))) ties++;
      if (rows[0].preferred !== rows[1].preferred) disagreements++;
      // Missing or failed collection cannot win via a forced choice against a blank.
      if (statuses.every(s => s === 'complete') && rows.every(r => r.preferred === meta.lamp_side)) wins++;
    }
    return { ...proportion(wins, entries.length), reviewed, ties_or_neither: ties, disagreements,
      identity_known: identityKnown, not_run: notRun, failed_pairs: failed,
      complete: reviewed === entries.length && notRun === 0 };
  };
  const pref = preference(Object.entries(pairMap));
  const preferenceBySlot = Object.fromEntries([1, 2].map(slot => [slot, preference(Object.entries(pairMap).filter(([, meta]) => meta.slot === slot))]));
  const humans = frozen.corpus.judges.every(j => j.kind === 'human');
  return { schema: 'reply-eval-score/1', manifest_sha256: manifest.sha256, packet_sha256: packet.sha256,
    comparator_bound: !qualityOnly, source_mask_ready: sourceMaskReady,
    quality_status: sourceMaskReady ? 'pooled_source_masked' : 'provisional_unblinded', phase: collection.phase, lamps: collection.lamps, judges: frozen.corpus.judges,
    scope: collection.scope ?? 'physical_spoken', scope_note: collection.scope_note ?? null,
    quality_by_lamp: hostTyped ? null : qualityByLamp, quality_by_slot: qualityByLamp, quality_by_category: qualityByCategory,
    quality_target_met: !hostTyped && Object.values(qualityByLamp).every(q => q.target_met),
    preference_measure: humans ? 'human_judged' : 'agent_or_mixed_proxy',
    preference: pref,
    preference_by_lamp: hostTyped ? null : preferenceBySlot, preference_by_slot: preferenceBySlot,
    human_preference_target_met: humans ? !hostTyped && pref.complete && pref.identity_known === 0 && pref.rate >= .5 : null,
    note: 'Descriptive fixed-set results. Checksums do not prove collection, judge independence, consent or successful identity blinding.' };
}

const read = (path) => JSON.parse(readFileSync(path, 'utf8'));
const writeNew = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + '\n', { mode: 0o600, flag: 'wx' });
function main(args) {
  const [command, ...paths] = args;
  if (command === 'freeze-requests' && paths.length === 3) writeNew(paths[2], freezeRequests(read(paths[0]), readFileSync(paths[1], 'utf8')));
  else if (command === 'bind-comparator' && paths.length === 3) writeNew(paths[2], bindComparator(read(paths[0]), read(paths[1])));
  else if (command === 'freeze' && paths.length === 3) writeNew(paths[2], freeze(read(paths[0]), readFileSync(paths[1], 'utf8')));
  else if (command === 'pack' && paths.length === 3) {
    const bundle = pack(read(paths[0]), read(paths[1]));
    mkdirSync(paths[2], { mode: 0o700 }); // Refuse to overwrite an existing run.
    writeNew(join(paths[2], 'private.json'), bundle);
    writeNew(join(paths[2], 'packet.json'), bundle.data.packet);
    bundle.data.manifest.data.corpus.judges.forEach((judge, i) => writeNew(join(paths[2], `review-${i + 1}.json`), reviewTemplate(bundle, judge.id)));
  } else if (command === 'score' && paths.length === 4) writeNew(paths[3], score(read(paths[0]), [read(paths[1]), read(paths[2])]));
  else fail('usage: node eval.mjs freeze-requests CORPUS RUBRIC OUT | bind-comparator REQUESTS COMPARATOR OUT | freeze CORPUS RUBRIC OUT | pack FREEZE COLLECTION NEW_DIR | score PRIVATE REVIEW1 REVIEW2 OUT');
}
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try { main(process.argv.slice(2)); } catch (error) { process.stderr.write(`${error.message}\n`); process.exitCode = 1; }
}
