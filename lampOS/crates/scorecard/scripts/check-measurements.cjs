// Validate the Rust synthetic envelope through the existing closed contract.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const contract = require('../../../tools/fleet-health/experience.js');
const raw = JSON.parse(fs.readFileSync(0, 'utf8'));
const result = contract.validate(raw, new Set(['fixture-lamp'])).records;
assert.equal(result.length, 2);
assert.equal(result[0].method, 'journal_setup_diagnostics_v1');
assert.equal(result[0].opportunities, 0);
assert.equal(result[1].method, 'journal_presence_markers_v1');
assert.equal(result[1].durationSeconds, null);
assert.equal(result[1].unknown, 1);
assert.ok(result.every(row => !row.complete && !row.clockTrusted));
console.log('Rust measurement envelope: closed fleet-health contract passed');
