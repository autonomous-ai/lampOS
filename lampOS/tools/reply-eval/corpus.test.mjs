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
test('corpus v2 (#9695, 12 Dec): everyday spoken asks in place of the reading passages; its freeze reproduces',async()=>{
 const {buildCorpusV2}=await import('./build-corpus-v2.mjs');
 const v1=read('corpus.json'),v2=read('corpus-v2.json'),frozen=read('requests-v2.json');
 assert.deepEqual(buildCorpusV2(),v2);
 assert.deepEqual(freezeRequests(v2,readFileSync(new URL('RUBRIC.md',import.meta.url),'utf8')),frozen);
 assert.equal(frozen.sha256,'1f678ab69c6b1fe892d05ba6491652fc43677c13777454bac8fdf4c9fc07c168');
 assert.deepEqual(v2.categories,['facts','quick','howto','tools','social']);
 assert.ok(!v2.requests.some(r=>r.context.some(t=>t.startsWith('Use only this passage'))),'no reading passage is left');
 // tools and social are v1's byte for byte; facts are v1's but for the ruled keys
 const byId=new Map(v1.requests.map(r=>[r.id,r])),ruled=new Set(Object.keys(read('facts-key-rulings-v2.json').rulings));
 for(const r of v2.requests.filter(r=>['tools','social'].includes(r.category)))assert.deepEqual(r,byId.get(r.id));
 for(const r of v2.requests.filter(r=>r.category==='facts'&&!ruled.has(r.id)&&byId.has(r.id)))assert.deepEqual(r,byId.get(r.id));
 const dev=read('everyday-development.json'),ids=new Set(v2.requests.map(r=>r.id)),inputs=new Set(v2.requests.map(r=>hash([r.prompt,r.context])));
 assert.equal(dev.length,20);
 for(const r of dev){assert.ok(!ids.has(r.id));assert.ok(!inputs.has(hash([r.prompt,r.context])));}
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
