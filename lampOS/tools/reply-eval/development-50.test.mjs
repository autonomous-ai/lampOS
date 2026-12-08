import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';

const bytes = name => readFileSync(new URL(name, import.meta.url));
const read = name => JSON.parse(bytes(name));
const sha = value => createHash('sha256').update(value).digest('hex');
const rows = read('data/development-50.json');
const provenance = read('data/development-50-provenance.json');
const publicRows = read('data/public-development.json');
const authored = read('data/lamp-only-prompts.json');
const master = read('data/corpus.json').requests;
const kinds = ['facts', 'context', 'uncertainty', 'tools', 'social'];
const seed = '9695-development-50-v1-2026-12-08';
const canonical = value => {
  if (Array.isArray(value)) return value.map(canonical);
  if (value && typeof value === 'object') {
    return Object.fromEntries(Object.keys(value).sort().map(key => [key, canonical(value[key])]));
  }
  return value;
};

test('development 50 binds portable source files and exact frozen bytes', () => {
  assert.equal(provenance.paths_relative_to, 'lampOS/tools/reply-eval');
  for (const [path, digest] of Object.entries(provenance.source_files_sha256)) {
    assert.ok(!path.startsWith('/') && !path.split('/').includes('..'), path);
    assert.equal(sha(bytes(path)), digest, path);
  }
  assert.equal(provenance.development_file_sha256, 'ba53afc2e37067e41836c0002e0272d97c4c85c4447c8b66427cdb5dcf7ac003');
  assert.equal(sha(bytes('data/development-50.json')), provenance.development_file_sha256);
  assert.equal(sha(JSON.stringify(canonical(rows))), provenance.canonical_requests_sha256);
  assert.equal(provenance.canonical_requests_sha256, '962d0014e603b380f4b8732cfa77b660e9ea35e40c394a2e3be75cae0f8d1955');
});

test('development 50 preserves all original 30 requests and their order', () => {
  assert.equal(publicRows.length, 30);
  assert.deepEqual(rows.slice(0, 30), publicRows);
  const masterIDs = new Set(master.map(row => row.id));
  assert.ok(publicRows.every(row => !masterIDs.has(row.id)));
});

test('the five kinds each retain ten distinct requests', () => {
  assert.equal(rows.length, 50);
  assert.equal(new Set(rows.map(row => row.id)).size, 50);
  const counts = Object.fromEntries(kinds.map(kind => [kind, rows.filter(row => row.category === kind).length]));
  assert.deepEqual(counts, Object.fromEntries(kinds.map(kind => [kind, 10])));
  assert.deepEqual(provenance.counts_by_kind, counts);
  assert.equal(provenance.request_count, 50);
});

test('the added 20 reproduce the fixed category and slot ranking', () => {
  assert.equal(provenance.selection.seed, seed);
  assert.deepEqual(provenance.selection.category_order, ['tools', 'social']);
  assert.deepEqual(provenance.selection.slot_order, [1, 2]);
  assert.equal(provenance.selection.per_category_slot, 5);
  assert.equal(provenance.selection.pool_per_category_slot, 20);
  const expected = [];
  for (const kind of ['tools', 'social']) {
    for (const slot of [1, 2]) {
      const pool = authored.filter(row => row.category === kind && row.slot === slot);
      assert.equal(pool.length, 20);
      const rank = row => sha(`${seed}:${kind}:${slot}:${row.id}`);
      pool.sort((a, b) => rank(a).localeCompare(rank(b)) || a.id.localeCompare(b.id));
      expected.push(...pool.slice(0, 5));
    }
  }
  assert.deepEqual(rows.slice(30), expected);
});

test('authored prompts, context, criteria and all other fields remain unchanged', () => {
  const byAuthor = new Map(authored.map(row => [row.id, row]));
  const byMaster = new Map(master.map(row => [row.id, row]));
  for (const row of rows.slice(30)) {
    assert.deepEqual(row, byAuthor.get(row.id), row.id);
    assert.deepEqual(row, byMaster.get(row.id), row.id);
  }
});

test('all and only the selected master rows are newly development-exposed', () => {
  const exposed = provenance.newly_development_exposed_ids;
  assert.deepEqual(exposed, rows.slice(30).map(row => row.id));
  assert.equal(new Set(exposed).size, 20);
  assert.equal(master.length, 200);
  assert.equal(provenance.historical_master.count, 200);
  assert.equal(master.filter(row => exposed.includes(row.id)).length, 20);
  assert.equal(provenance.historical_master.remaining_rows_not_selected_by_this_extension, 180);
  assert.equal(provenance.historical_master.bytes_unchanged, true);
  assert.equal(provenance.historical_master.historical_results_unchanged, true);
  assert.equal(provenance.historical_master.remaining_count_is_not_a_new_certified_heldout_denominator, true);
  assert.equal(provenance.historical_master.future_all_200_heldout_claim_allowed, false);
  assert.equal(provenance.authority, 'https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7520857673');
});

test('the selected tool prerequisites remain explicit and are not physical results', () => {
  const classification = read('data/host-classification.json');
  const byID = new Map(classification.items.map(row => [row.id, row]));
  const toolRows = rows.filter(row => row.category === 'tools').map(row => byID.get(row.id));
  assert.equal(toolRows.length, 10);
  assert.equal(toolRows.filter(row => row.classification === 'physical_required').length, 3);
  assert.equal(toolRows.filter(row => row.classification === 'host_state_required').length, 4);
  assert.equal(toolRows.filter(row => row.classification === 'host_dialogue').length, 3);
  assert.ok(rows.filter(row => row.category === 'social').every(row => byID.get(row.id)?.classification === 'host_dialogue'));
  assert.equal(classification.frozen_prompts_sha256, provenance.source_files_sha256['data/lamp-only-prompts.json']);
});
