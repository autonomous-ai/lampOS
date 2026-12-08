import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {freezeRequests,hash} from './eval.mjs';
const read=name=>JSON.parse(readFileSync(new URL('data/'+name,import.meta.url),'utf8'));
test('checked-in request freeze reproduces from corpus and rubric; original author bytes match',()=>{
 const corpus=read('corpus.json'),frozen=read('requests-v1.json');
 assert.deepEqual(freezeRequests(corpus,readFileSync(new URL('RUBRIC.md',import.meta.url),'utf8')),frozen);
 const bytes=readFileSync(new URL('data/lamp-only-prompts.json',import.meta.url));
 assert.equal(createHash('sha256').update(bytes).digest('hex'),read('lamp-author-manifest.json').prompt_sha256);
 assert.equal(frozen.sha256,'f33f20d18d170352452b64840b52723641307c8c95b9be3f0820daf3e0c4479e');
 assert.deepEqual(corpus.requests,[...read('public-heldout.json'),...JSON.parse(bytes)]);
 assert.equal(corpus.comparator,null);
});
test('public development questions remain disjoint by ID and spoken input',()=>{
 const corpus=read('corpus.json'),dev=read('public-development.json');
 const ids=new Set(corpus.requests.map(r=>r.id)),inputs=new Set(corpus.requests.map(r=>hash([r.prompt,r.context])));
 assert.equal(dev.length,30);
 for(const r of dev){assert.ok(!ids.has(r.id));assert.ok(!inputs.has(hash([r.prompt,r.context])));}
});
test('bound comparator preserves the frozen requests and matches the successful synthetic probe',async()=>{
 const {bindComparator}=await import('./eval.mjs');
 const requests=read('requests-v1.json'),comparator=read('comparator-v1.json'),frozen=read('frozen-v1.json');
 assert.deepEqual(bindComparator(requests,comparator),frozen);
 assert.equal(frozen.data.corpus.request_freeze_sha256,requests.sha256);
 assert.ok(read('comparator-probes.json').probes.some(p=>p.status===200&&p.nonempty_reply&&p.finish_reason==='stop'&&p.returned_model===comparator.version));
});
