// Synthetic host fixture only; never a scored corpus or a lamp receipt.
import { freeze } from './eval.mjs';
export function fixture() {
  const categories = ['facts', 'context', 'uncertainty', 'tools', 'social'];
  const corpus = { schema: 'reply-eval-corpus/1', source_policy: 'approved_authored',
    approval_ref: 'test fixture only, not an approved real collection', curator: 'fixture-author',
    sources: [{ id: 'fixture', url: 'fixture:synthetic', license: 'repository licence', sha256: 'a'.repeat(64) }],
    lamp_baseline_build: '18217',
    comparator: { product: 'synthetic comparator', version: 'test-1', interface: 'fake', protocol: 'synthetic', approval_ref: 'fixture only' },
    judges: [1, 3].map(n => ({ id: `reviewer-${n}`, kind: 'agent', non_author: true, assignment_ref: 'fixture only' })),
    requests: Array.from({length: 200}, (_, i) => ({ id: `q${i}`, slot: i < 100 ? 1 : 2,
      category: categories[Math.floor(i / 20) % 5], prompt: `Synthetic question ${i}?`, context: [],
      expected: ['Synthetic accepted fact'], length_rule: 'One sentence', source_ref: `fixture:${i}`, author: 'fixture-author' })) };
  const manifest = freeze(corpus, 'Synthetic rubric. Not a real result.');
  const collection = { manifest_sha256: manifest.sha256, phase: 'baseline', comparator: corpus.comparator,
    lamps: [1, 2].map(slot => ({slot, id:`lamp-fixture-${slot}`, build:'18217', config_sha256:'b'.repeat(64), holder_receipt:'fixture only'})),
    records: corpus.requests.flatMap(r => ['lamp', 'comparator'].map(system => ({request_id:r.id,system,status:'complete',reply:`Synthetic answer ${r.id}.`, observed_facts:[],evidence_ref:'fixture only',evidence_sha256:'c'.repeat(64)}))) };
  return {corpus,manifest,collection};
}
