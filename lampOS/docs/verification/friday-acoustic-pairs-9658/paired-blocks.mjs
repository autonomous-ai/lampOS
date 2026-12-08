import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, realpathSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { paired } from './paired.mjs';

// The operator's receipt binds arm observations and local play numbers to the
// exact exports from that recording. Off/on blocks can use identical clip orders.
function verifiedReport(base, spec) {
  const bytes = readFileSync(resolve(base, spec.file));
  assert.equal(
    createHash('sha256').update(bytes).digest('hex'),
    spec.sha256,
    'block report digest mismatch',
  );
  return JSON.parse(bytes);
}

export function readBlocks(indexFile) {
  const index = JSON.parse(readFileSync(indexFile, 'utf8'));
  assert(Array.isArray(index), 'expected a list of recording receipts');
  return index.map((file) => {
    const path = resolve(dirname(indexFile), file);
    const receipt = JSON.parse(readFileSync(path, 'utf8'));
    const base = dirname(path);
    const facts = receipt.facts == null ? { rows: [] } : verifiedReport(base, receipt.facts);
    if (facts.room_sha256 != null) assert.equal(facts.room_sha256, receipt.room.sha256);
    return {
      plays: receipt.plays,
      room: verifiedReport(base, receipt.room),
      facts,
    };
  });
}

export function pairedBlocks(order, blocks) {
  const plays = [],
    facts = [];
  const factBoots = new Map();
  const seenAttempts = new Set(),
    verdicts = new Map();
  for (const { plays: local, room, facts: quality } of blocks) {
    assert.equal(room.segment, 's0');
    assert.equal(room.scorer, '5657c4f81');
    assert.equal(room.played, local.length, 'missing execution receipt');
    assert(Number.isSafeInteger(room.unplayed) && room.unplayed >= 0);
    const mapping = new Map();
    for (const r of local) {
      assert(Number.isSafeInteger(r.local_play) && r.local_play > 0);
      assert(!mapping.has(r.local_play), 'duplicate local play');
      assert(!seenAttempts.has(r.attempt), 'repeated Friday attempt');
      mapping.set(r.local_play, r);
      seenAttempts.add(r.attempt);
      plays.push({ attempt: r.attempt, clip: r.clip, arm: r.arm });
    }
    const localVerdicts = new Set(),
      localFacts = new Map();
    for (const source of room.answered) {
      assert(typeof source.boot === 'string' && source.boot.length > 0);
      assert(Number.isSafeInteger(source.verdict_seq) && Number.isSafeInteger(source.request));
      const key = JSON.stringify([source.boot, source.verdict_seq]);
      assert(!localVerdicts.has(key), 'duplicate verdict inside a recording');
      localVerdicts.add(key);
      const prior = verdicts.get(key);
      if (prior) assert.equal(prior.request, source.request, 'conflicting request for verdict');
      if (source.play == null) {
        assert.equal(source.reason, 'outside_play_window');
        if (!prior) verdicts.set(key, source);
        continue;
      }
      const execution = mapping.get(source.play);
      assert(execution, 'unmapped room play');
      assert.equal(source.clip, execution.clip);
      const factID = JSON.stringify([source.play, source.request, source.verdict_seq]);
      if (!factBoots.has(factID)) factBoots.set(factID, new Set());
      factBoots.get(factID).add(source.boot);
      if (!localFacts.has(factID)) localFacts.set(factID, new Set());
      localFacts.get(factID).add(source.boot);
      assert(prior?.play == null, 'one verdict attributed to multiple Friday attempts');
      verdicts.set(key, { ...source, play: execution.attempt });
    }
    const qualitySeen = new Set();
    for (const f of quality.rows) {
      const execution = mapping.get(f.play);
      assert(execution, 'unmapped quality play');
      const id = JSON.stringify([f.play, f.request, f.verdict_seq]);
      assert(!qualitySeen.has(id), 'duplicate quality row');
      qualitySeen.add(id);
      assert(['expected', 'contradicted', 'unresolved'].includes(f.whole_emitted));
      const boots = localFacts.get(id);
      assert(boots && boots.size === 1, 'missing or ambiguous local quality verdict');
      if (f.boot != null) assert(boots.has(f.boot), 'quality publisher mismatch');
      facts.push({ id, row: { ...f, play: execution.attempt } });
    }
  }
  const bound = facts.filter(({ id, row }) => row.boot != null || factBoots.get(id).size === 1);
  const result = paired(
    order,
    plays,
    {
      segment: 's0',
      scorer: '5657c4f81',
      played: plays.length,
      unplayed: order.length - plays.length,
      answered: [...verdicts.values()],
    },
    { rows: bound.map((f) => f.row) },
  );
  return { ...result, ambiguous_quality_rows: facts.length - bound.length };
}

if (process.argv[1] && import.meta.url === pathToFileURL(realpathSync(process.argv[1])).href) {
  assert.equal(process.argv.length, 4, 'expected ORDER.json BLOCK-INDEX.json');
  const order = JSON.parse(readFileSync(process.argv[2], 'utf8'));
  console.log(JSON.stringify(pairedBlocks(order, readBlocks(process.argv[3])), null, 2));
}
