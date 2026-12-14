// Aggregate only. Keep the private mapping and individual votes off the console.
import assert from 'node:assert/strict'
import {readFileSync} from 'node:fs'

const fields = ['correct', 'short', 'in_character']
const result = JSON.parse(readFileSync(process.argv[2], 'utf8'))
const rows = result.cases
const planned = readFileSync(new URL('inventory.tsv', import.meta.url), 'utf8')
  .trimEnd().split('\n').slice(1).map(line => line.split('\t')).filter(r => r[5] === 'wake')
assert.equal(Object.keys(rows).length, 100)
function passed(entry) {
  assert(entry && Object.hasOwn(entry, 'reply'))
  if (entry.reply === null) return false
  assert(typeof entry.reply === 'string' && entry.reply.trim())
  const checks = ['j1','j2'].flatMap(j => fields.map(field => entry.votes[j][field]))
  assert(checks.every(x => typeof x === 'boolean'))
  return checks.every(Boolean)
}
function exact(b, c) {
  const n = b + c
  let term = 1, sum = 1
  for (let i = 1; i <= Math.min(b, c); i++) {
    term *= (n - i + 1) / i
    sum += term
  }
  return Math.min(1, 2 * sum / 2 ** n)
}
const counts = {}
for (const [,,id,category] of planned) {
  const a = passed(rows[id].autonomous)
  const b = passed(rows[id].claude)
  for (const group of ['all', category]) {
    const row = counts[group] ??= {both:0, lampOnly:0, agentOnly:0, neither:0}
    row[a ? (b ? 'both' : 'lampOnly') : (b ? 'agentOnly' : 'neither')]++
  }
}
for (const row of Object.values(counts)) row.p = exact(row.lampOnly, row.agentOnly)
console.log(JSON.stringify({dry:result.dry, counts}, null, 2))
