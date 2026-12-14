// Rebuild the Saturday input subset. Never connect to a lamp or play audio.
import { createHash } from 'node:crypto'
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'

const [mode, root] = process.argv.slice(2)
assert(['render', 'verify'].includes(mode) && root, 'Use render NEW_DIR or verify KIT_DIR')
const read = name => readFileSync(new URL(name, import.meta.url), 'utf8')
const hash = bytes => createHash('sha256').update(bytes).digest('hex')
const pins = JSON.parse(read('source-hashes.json'))
const corpus = JSON.parse(read('../data/frozen-v1.json')).data.corpus
const rows = read('inventory.tsv').trimEnd().split('\n').slice(1)
const files = new Map()
const cases = []
const counts = new Map()
let offset = 0
for (let position = 1; position <= 100; position++) {
  const [, slot, id] = rows[offset].split('\t')
  assert(/^[a-z0-9-]+$/.test(id) && /^[12]$/.test(slot))
  const pool = corpus.requests.filter(r => r.slot === Number(slot))
  const n = pool.findIndex(r => r.id === id)
  assert(n >= 0 && !cases.some(c => c.id === id))
  const item = pool[n]
  cases.push({id, slot: Number(slot)})
  counts.set(item.category, (counts.get(item.category) || 0) + 1)
  const lines = ['Hey Lamp.', ...item.context, item.prompt]
  for (const [i, text] of lines.entries()) {
    const role = i === 0 ? 'wake' : i === lines.length - 1 ? 'target' : 'context'
    const fields = rows[offset++].split('\t')
    assert.deepEqual(fields.slice(0, 8), [String(position), slot, id, item.category,
      String(i), role, String(n % 2), hash(text)])
    assert.equal(fields.length, 9)
    const name = `reply-assets/slot-${slot}/${id}-${i}.aiff`
    files.set(name, {text, voice: ['Samantha', 'Daniel'][n % 2], digest: fields[8]})
  }
}
assert.equal(offset, rows.length)
assert.equal(files.size, 244)
assert.deepEqual([...counts.values()], [20, 20, 20, 20, 20])
const rendering = mode === 'render'
if (rendering) mkdirSync(root, {mode: 0o700})
const members = {}
function metadata(name, value) {
  const path = join(root, name)
  const bytes = JSON.stringify(value, null, 2) + '\n'
  if (rendering) writeFileSync(path, bytes, {flag: 'wx', mode: 0o600})
  assert.equal(hash(readFileSync(path)), hash(bytes), name)
  members[name] = hash(bytes)
}
if (rendering) mkdirSync(join(root, 'reply-inputs'), {mode: 0o700})
for (const slot of [1, 2]) {
  const name = `reply-inputs/slot-${slot}.json`
  const requests = corpus.requests.filter(r => r.slot === slot)
    .map(({id, category, context, prompt}) => ({id, category, context, prompt}))
  const playlist = {schema: 'reply-eval-spoken-playlist/1',
    request_freeze_sha256: corpus.request_freeze_sha256, slot, requests}
  metadata(name, playlist)
  assert.equal(members[name], pins[name], name)
  if (rendering) mkdirSync(join(root, 'reply-assets', 'slot-' + slot), {recursive: true, mode: 0o700})
}
metadata('selection.json', {schema: 'full100-set/1', cases})
for (const [name, {text, voice, digest}] of files) {
  const path = join(root, name)
  if (rendering) execFileSync('/usr/bin/say', ['-v', voice, '-r', '170', '-o', path, '-f', '-'],
    {input: text, stdio: ['pipe', 'ignore', 'pipe']})
  assert.equal(hash(readFileSync(path)), digest, name)
  members[name] = digest
}
metadata('CAMPAIGN-SEAL.json', {schema: 'sealed-100-subset/1', members})
console.log('Verified 100 requests, 244 audio files and two playlists.')
