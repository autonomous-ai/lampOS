import test from 'node:test';
import assert from 'node:assert/strict';
import { freeze, pack, score, reviewTemplate, hash } from './eval.mjs';

import { fixture } from './fixture.mjs';
function allPass(bundle) {
  return bundle.data.manifest.data.corpus.judges.map(j => {
    const review = reviewTemplate(bundle, j.id);
    review.answers.forEach(r => Object.assign(r,{correct:true,suitable_length:true,character:true,identity_known:false,reason:'Synthetic fixture passes.'}));
    review.pairs.forEach(r => Object.assign(r,{preferred:bundle.data.pairMap[r.id].lamp_side,identity_known:false,reason:'Synthetic lamp chosen.'}));
    return review;
  });
}
test('perfect synthetic proxy cannot certify people prefer Lamp', () => {
  const {manifest,collection}=fixture(); const bundle=pack(manifest,collection);
  const report=score(bundle,allPass(bundle));
  assert.equal(report.quality_by_lamp[1].numerator,100);
  assert.equal(report.quality_by_lamp[2].denominator,100);
  assert.equal(report.preference.numerator,200);
  assert.equal(report.human_preference_target_met,null);
  assert.equal(report.preference_measure,'agent_or_mixed_proxy');
});
test('400 anonymous answers, 200 shuffled pairs, balanced sides per lamp; no metadata copied', () => {
  const {manifest,collection}=fixture(); collection.records[0].secret='SHOULD_NOT_LEAK';
  const b=pack(manifest,collection); const str=JSON.stringify(b.data.packet);
  for(const marker of ['SHOULD_NOT_LEAK','lamp-fixture','18217','synthetic comparator','reviewer-1','fixture-author','evidence_ref','config_sha256']) assert.ok(!str.includes(marker),marker);
  assert.equal(b.data.packet.data.answers.length,400);
  assert.equal(b.data.packet.data.pairs.length,200);
  for(const slot of [1,2]) assert.equal(Object.values(b.data.pairMap).filter(p=>p.slot===slot&&p.lamp_side==='left').length,50);
  assert.notEqual(pack(manifest,collection).data.packet.sha256,b.data.packet.sha256);
});
test('miss, cutoff, error and missing attempts keep all planned denominators', () => {
  const {manifest,collection}=fixture();
  ['miss','cutoff','error'].forEach((status,i)=>Object.assign(collection.records[i*2],{status,reply:''}));
  collection.records.splice(6,1);
  const b=pack(manifest,collection); const r=score(b,allPass(b));
  assert.equal(r.quality_by_lamp[1].numerator,96);
  assert.equal(r.quality_by_lamp[1].denominator,100);
  assert.equal(r.quality_by_lamp[1].complete,false);
  assert.equal(r.quality_target_met,false);
  assert.equal(r.preference.numerator,196);
  assert.equal(r.preference.denominator,200);
});
test('all unrun and unreviewed is incomplete, never a measured pass', () => {
  const {manifest,collection}=fixture(); collection.records=[];
  const b=pack(manifest,collection); const r=score(b,[]);
  assert.equal(r.quality_by_lamp[1].statuses.not_run,100);
  assert.equal(r.quality_by_lamp[1].reviewed,0);
  assert.equal(r.preference.not_run,200);
  assert.equal(r.preference.complete,false);
});
test('blank templates and missing judgments earn no credit; same judge twice rejected', () => {
  const {manifest,collection}=fixture(); const b=pack(manifest,collection);
  const blank=b.data.manifest.data.corpus.judges.map(j=>reviewTemplate(b,j.id));
  assert.equal(score(b,blank).quality_by_lamp[1].numerator,0);
  const reviews=allPass(b); reviews[0].answers.pop(); reviews[0].pairs.pop();
  assert.equal(score(b,reviews).preference.numerator,199);
  assert.throws(()=>score(b,[reviews[0],reviews[0]]),/duplicate/);
});
test('one failed criterion or judge disagreement defeats joint pass; ties do not win', () => {
  const {manifest,collection}=fixture(); const b=pack(manifest,collection); const reviews=allPass(b);
  const lampId=Object.entries(b.data.answerMap).find(([,m])=>m.system==='lamp'&&m.slot===1)[0];
  reviews[0].answers.find(a=>a.id===lampId).correct=false;
  reviews[0].pairs[0].preferred='tie'; reviews[1].pairs[1].preferred='neither';
  const r=score(b,reviews);
  assert.equal(r.quality_by_lamp[1].numerator,99);
  assert.equal(r.preference.numerator,198);
  assert.equal(r.preference.ties_or_neither,2);
});
test('identity recognition prevents a blind headline without dropping the row', () => {
  const {manifest,collection}=fixture(); const b=pack(manifest,collection); const reviews=allPass(b);
  reviews[0].answers.forEach(a=>a.identity_known=true);
  assert.equal(score(b,reviews).quality_target_met,false);
  assert.equal(score(b,reviews).quality_by_lamp[1].denominator,100);
});
test('reject wrong version, unknown/duplicate attempts, missing provenance and incomplete replies', () => {
  for(const mutate of [c=>c.lamps[0].build='17946', c=>c.records.push(c.records[0]), c=>c.records[0].request_id='unknown', c=>c.records[0].evidence_sha256='', c=>c.records[0].reply='', c=>c.comparator.version='changed']) {
    const {manifest,collection}=fixture(); const c=structuredClone(collection); mutate(c); assert.throws(()=>pack(manifest,c));
  }
});
test('reject edited freeze, wrong packet, duplicate/unknown reviews and nonboolean scores', () => {
  const {manifest,collection}=fixture(); const wrong=structuredClone(manifest); wrong.data.rubric+=' change';
  assert.throws(()=>pack(wrong,collection),/changed/);
  const b=pack(manifest,collection);
  for(const mutate of [r=>r.packet_sha256='bad',r=>r.answers.push(r.answers[0]),r=>r.answers[0].id='unknown',r=>r.answers[0].correct='true',r=>r.judge_id='author']) {
    const reviews=allPass(b);mutate(reviews[0]);assert.throws(()=>score(b,reviews));
  }
});
test('freeze rejects bad counts, duplicate question/context, unknown category and author judge', () => {
  for(const mutate of [c=>c.requests.pop(),c=>c.requests[0].slot=2,c=>c.requests[0].category='other',c=>c.requests[0].author='Reviewer 3',c=>c.requests[0].source_ref='',c=>c.sources=[],c=>c.requests[1].prompt=c.requests[0].prompt]) {
    const {corpus}=fixture();mutate(corpus);assert.throws(()=>freeze(corpus,'rubric'));
  }
});
test('one weak lamp cannot be hidden by pooled results', () => {
  const {manifest,collection}=fixture();const b=pack(manifest,collection);const reviews=allPass(b);
  const ids=Object.entries(b.data.answerMap).filter(([,m])=>m.slot===2&&m.system==='lamp').slice(0,6).map(([id])=>id);
  reviews.forEach(r=>r.answers.filter(a=>ids.includes(a.id)).forEach(a=>a.character=false));
  const r=score(b,reviews);assert.equal(r.quality_by_lamp[1].target_met,true);assert.equal(r.quality_by_lamp[2].rate,.94);assert.equal(r.quality_target_met,false);
});
test('missing private checksum fails before scoring',()=>{
  const {manifest,collection}=fixture();const b=pack(manifest,collection);b.data.answerMap={};assert.throws(()=>score(b,[]),/changed/);
  assert.equal(hash({a:1,b:2}),hash({b:2,a:1}));
});

test('request freeze allows quality scoring but prevents unbound comparator imports',async()=>{
 const {freezeRequests,bindComparator}=await import('./eval.mjs');
 const {corpus,collection}=fixture();const comparator=corpus.comparator;corpus.comparator=null;
 const requests=freezeRequests(corpus,'unchanged rubric');
 const qualityCollection={...collection,manifest_sha256:requests.sha256,comparator:null,records:collection.records.filter(r=>r.system==='lamp')};
 const qualityBundle=pack(requests,qualityCollection);
 const result=score(qualityBundle,allPass(qualityBundle));
 assert.equal(result.comparator_bound,false);
 assert.equal(result.quality_target_met,false);
 assert.equal(result.quality_status,'provisional_unblinded');
 assert.equal(result.quality_by_lamp[1].numerator,100);
 assert.equal(result.preference.not_run,200);
 assert.equal(result.human_preference_target_met,null);
 assert.throws(()=>pack(requests,{...qualityCollection,records:collection.records}));
 const final=bindComparator(requests,comparator);
 assert.equal(final.data.corpus.request_freeze_sha256,requests.sha256);
 assert.deepEqual(final.data.corpus.requests,requests.data.corpus.requests);
 requests.data.corpus.requests[0].prompt='changed after freeze';
 assert.throws(()=>bindComparator(requests,comparator),/changed/);
});

test('a partially collected comparator cannot certify blind quality',()=>{
 const {manifest,collection}=fixture();collection.records=collection.records.filter(r=>!(r.system==='comparator'&&r.request_id==='q0'));
 const b=pack(manifest,collection),r=score(b,allPass(b));
 assert.equal(r.quality_by_lamp[1].numerator,100);assert.equal(r.source_mask_ready,false);assert.equal(r.quality_target_met,false);
});

test('even perfect typed host results cannot establish the two-lamp spoken goal',()=>{
 const {manifest,collection}=fixture();collection.scope='host_typed';collection.scope_note='host, typed, 18217; no physical lamp';
 const b=pack(manifest,collection),r=score(b,allPass(b));
 assert.equal(r.quality_by_lamp,null);assert.equal(r.quality_by_slot[1].numerator,100);assert.equal(r.quality_target_met,false);
 assert.equal(r.preference_by_lamp,null);assert.equal(r.preference_by_slot[1].denominator,100);
 assert.equal(r.scope,'host_typed');assert.equal(r.human_preference_target_met,null);
 assert.throws(()=>pack(manifest,{...collection,scope_note:''}));
});

test('a new frozen build accepts only its own receipts and preserves the old baseline',()=>{
 const {corpus,manifest,collection}=fixture();
 const next=freeze({...corpus,lamp_baseline_build:'18263'},manifest.data.rubric);
 const newer={...collection,manifest_sha256:next.sha256,lamps:collection.lamps.map(l=>({...l,build:'18263'}))};
 assert.doesNotThrow(()=>pack(next,newer));
 assert.throws(()=>pack(next,{...newer,lamps:collection.lamps}),/frozen build/);
 assert.throws(()=>pack(manifest,{...collection,lamps:newer.lamps}),/frozen build/);
 assert.deepEqual(next.data.corpus.requests,manifest.data.corpus.requests);
 assert.doesNotThrow(()=>pack(manifest,collection));
});
