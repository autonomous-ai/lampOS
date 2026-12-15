// Local attestations bind the exact pair; this tool does not judge privacy.
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { hash, score } from './eval.mjs';
const need = (yes, message) => { if (!yes) throw Error(message); };
const text = value => typeof value === 'string' && value.trim().length > 0;
const instant = value => typeof value === 'string' && /^\d{4}-\d{2}-\d{2}T.*Z$/.test(value) && Number.isFinite(Date.parse(value));
function pairHashes(bundle) {
  score(bundle, []);
  const answers = new Map(bundle.data.packet.data.answers.map(a => [a.id, a]));
  return new Map(bundle.data.packet.data.pairs.map(pair => [pair.id,
    hash({ pair, left: answers.get(pair.left), right: answers.get(pair.right) })]));
}
export function privacyTemplate(bundle) {
  return { schema: 'reply-eval-privacy/1', source_bundle_sha256: bundle.sha256,
    packet_sha256: bundle.data.packet.sha256,
    pairs: [...pairHashes(bundle)].map(([pair_id, pair_sha256]) => ({ pair_id, pair_sha256,
      disposition: 'pending', reviewer: '', reviewed_at: '', reason_code: '',
      confirmer: '', confirmer_non_author: false, confirmed_at: '', approval_ref: '' })) };
}
export function validatePrivacy(bundle, receipt) {
  need(receipt?.schema === 'reply-eval-privacy/1', 'privacy receipt required');
  need(receipt.source_bundle_sha256 === bundle.sha256 && receipt.packet_sha256 === bundle.data.packet.sha256, 'privacy receipt belongs to another bundle');
  const known = pairHashes(bundle), seen = new Set(), withheld = new Set();
  need(Array.isArray(receipt.pairs) && receipt.pairs.length === 200, 'privacy decisions required for all 200 pairs');
  for (const row of receipt.pairs) {
    need(known.has(row.pair_id) && !seen.has(row.pair_id), 'unknown or duplicate privacy pair');
    seen.add(row.pair_id);
    need(row.pair_sha256 === known.get(row.pair_id), 'privacy pair contents changed');
    need(['clear', 'withhold'].includes(row.disposition), 'pending privacy decision');
    need(text(row.reviewer) && text(row.confirmer) && row.reviewer.trim().toLowerCase() !== row.confirmer.trim().toLowerCase() && row.confirmer_non_author === true, 'independent non-author confirmation required');
    need(instant(row.reviewed_at) && instant(row.confirmed_at) && Date.parse(row.confirmed_at) >= Date.parse(row.reviewed_at), 'privacy review timestamps required');
    need(text(row.approval_ref), 'privacy approval reference required');
    need(row.disposition === 'clear' ? row.reason_code === 'public_synthetic' : ['personal', 'ambiguous'].includes(row.reason_code), 'privacy reason code');
    if (row.disposition === 'withhold') withheld.add(row.pair_id);
  }
  return { sha256: hash(receipt), withheld };
}
if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    const [command, input, output] = process.argv.slice(2);
    need(command === 'template' && input && output, 'usage: node privacy.mjs template PRIVATE OUTPUT');
    const bundle = JSON.parse(readFileSync(input, 'utf8'));
    writeFileSync(output, JSON.stringify(privacyTemplate(bundle), null, 2) + '\n', { flag: 'wx', mode: 0o600 });
  } catch (error) { process.stderr.write(error.message + '\n'); process.exitCode = 1; }
}
