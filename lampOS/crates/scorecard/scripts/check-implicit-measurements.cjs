// Check actual Rust output against a separately reviewed consumer checkout.
// Usage: node check-implicit-measurements.cjs CONSUMER_DIR CONTRACT_SHA < counts.json
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const assert = require('node:assert/strict');
const [directory, expectedHash] = process.argv.slice(2);
assert.ok(directory && /^[a-f0-9]{64}$/.test(expectedHash || ''), 'consumer directory and pinned SHA-256 required');
const bytes = fs.readFileSync(path.join(directory, 'contract.json'));
assert.equal(crypto.createHash('sha256').update(bytes).digest('hex'), expectedHash);
const E = require(path.resolve(directory, 'experience.js'));
assert.deepEqual(E.contract, JSON.parse(bytes));
const text = fs.readFileSync(0, 'utf8');
assert.ok(Buffer.byteLength(text) <= 16384);
for (const privateValue of ['SYNTHETIC_PRIVATE_CANARY', 'MESSAGE', '__CURSOR', '_BOOT_ID', 'lamp-voice second:']) {
  assert.ok(!text.includes(privateValue));
}
const raw = JSON.parse(text);
const lamps = new Set(['fixture-lamp']);
const valid = value => E.validate(value, lamps);
const data = valid(raw);
assert.equal(data.records.length, 8);
const metrics = ['cut_ins', 'stops', 'repeats', 'pull_aways', 'false_starts', 'engagement'];
assert.deepEqual(data.records.slice(2).map(row => row.metric), metrics);
assert.deepEqual(data.records.slice(2).map(row => row.events), [2, 1, 0, 0, 1, 1]);
const options = {lampIds: [...lamps], now: Date.parse('2026-11-30T12:00:00.000Z')};
const envelope = records => ({schema: raw.schema, records});
for (const row of data.records.slice(2)) {
  assert.equal(row.method, `journal_${row.metric}_v1`);
  assert.equal(E.contract.methods[row.method].qualification, null);
  assert.equal(row.source.kind, 'nightly_export');
  assert.ok(!row.complete && !row.clockTrusted && row.unknown >= 1);
  assert.equal(row.durationSeconds, null);
  assert.equal(E.diagnosticInfo(row, options.now).rates, null);
  assert.equal(E.diagnosticInfo(row, options.now).rateReason, 'usage');
}
assert.deepEqual(E.evaluate(data, options), E.evaluate(envelope(data.records.slice(0, 2)), options));
const diagnosticRows = E.evaluateDiagnostics(data, options);
assert.deepEqual(diagnosticRows.map(row => row.id), metrics);
assert.ok(diagnosticRows.every(row => row.history.length === 1 && row.diagnostics.length === 1));
// Even a producer falsely claiming complete, trusted, measured exposure must
// not turn these method names into any of the eight headline measurements.
const promoted = raw.records.slice(2).map(row => ({...row, complete: true, clockTrusted: true, unknown: 0, durationSeconds: 3600}));
assert.deepEqual(E.evaluate(valid(envelope(promoted)), options), E.evaluate(envelope([]), options));
for (const row of promoted) {
  for (const definition of E.definitions) {
    assert.throws(() => valid(envelope([{...row, metric: definition.id}])));
  }
  assert.throws(() => valid(envelope([{...row, privateWords: 'SYNTHETIC_PRIVATE_CANARY'}])));
}
console.log(JSON.stringify({records: data.records.length, diagnosticRows: diagnosticRows.length,
  contractSha256: expectedHash, headlineMutationChecks: promoted.length * E.definitions.length,
  unknownUsagePreserved: true, privateFieldsRefused: true}));
