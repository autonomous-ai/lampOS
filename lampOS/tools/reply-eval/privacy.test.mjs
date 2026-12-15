import test from 'node:test';
import assert from 'node:assert/strict';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fixture } from './fixture.mjs';
import { pack } from './eval.mjs';
import { privacyTemplate, validatePrivacy } from './privacy.mjs';
import { session, summarizeHuman, ratingServer } from './human.mjs';
function prepared() {
  const {manifest,collection}=fixture();
  collection.records.forEach(r=>r.reply+=` Unique ${r.request_id} ${r.system} fixture.`);
  const bundle=pack(manifest,collection), receipt=privacyTemplate(bundle);
  for(const row of receipt.pairs)Object.assign(row,{disposition:'clear',reason_code:'public_synthetic',reviewer:'fixture operator',reviewed_at:'2026-12-08T00:00:00Z',confirmer:'fixture holder',confirmer_non_author:true,confirmed_at:'2026-12-08T00:01:00Z',approval_ref:'fixture only'});
  return {bundle,receipt};
}
function vote(bundle,s,item){
  const lamp=bundle.data.packet.data.answers.find(a=>a.id===bundle.data.pairMap[item.id].lamp_answer);
  return {rater:s.rater,packet_sha256:s.packet_sha256,export_sha256:s.export_sha256,pair_id:item.id,choice:item.left.reply===lamp.reply?'left':'right',identity_known:false,human:true,elapsed_ms:1000};
}
test('blank privacy template is private metadata only and cannot authorize a server',()=>{
 const {bundle}=prepared(),receipt=privacyTemplate(bundle),serialized=JSON.stringify(receipt);
 assert.equal(receipt.pairs.length,200);assert.ok(!serialized.includes('fixture.'));
 assert.throws(()=>validatePrivacy(bundle,receipt),/pending/);
 assert.throws(()=>ratingServer(bundle,'unused'),/privacy receipt/);
});
test('receipt rejects missing, duplicate, unknown, changed, pending and unconfirmed decisions',()=>{
 const {bundle,receipt}=prepared();
 for(const mutate of [r=>r.pairs.pop(),r=>r.pairs[1]=r.pairs[0],r=>r.pairs[0].pair_id='unknown',r=>r.pairs[0].pair_sha256='0'.repeat(64),r=>r.source_bundle_sha256='0'.repeat(64),r=>r.pairs[0].disposition='pending',r=>r.pairs[0].confirmer=r.pairs[0].reviewer,r=>r.pairs[0].confirmer_non_author=false,r=>r.pairs[0].confirmed_at='',r=>r.pairs[0].approval_ref='',r=>r.pairs[0].reason_code='automatic keyword clearance']){
  const copy=structuredClone(receipt);mutate(copy);assert.throws(()=>validatePrivacy(bundle,copy));
 }
});
test('whole-pair withholding preserves assignment and denominator without substitute votes',()=>{
 const {bundle,receipt}=prepared(),original=JSON.stringify(bundle),first=receipt.pairs[0];
 Object.assign(first,{disposition:'withhold',reason_code:'personal'});
 const votes=[];
 for(let r=1;r<=7;r++){
  const s=session(bundle,r,receipt),unfiltered=session(bundle,r);
  assert.deepEqual(s.items.map(i=>i.id),unfiltered.items.filter(i=>i.id!==first.pair_id).map(i=>i.id));
  for(const item of s.items)votes.push(vote(bundle,s,item));
 }
 const report=summarizeHuman(bundle,votes,receipt);
 assert.equal(report.denominator,200);assert.equal(report.withheld_pairs,1);assert.equal(report.wins,199);assert.equal(report.missing,1);assert.equal(report.target_met,false);
 assert.equal(JSON.stringify(bundle),original);
 const old=session(bundle,1),bad=vote(bundle,old,old.items[0]);bad.export_sha256=validatePrivacy(bundle,receipt).sha256;
 assert.throws(()=>summarizeHuman(bundle,[bad],receipt),/not assigned/);
});
test('changed privacy export rejects earlier votes even when the original packet is unchanged',()=>{
 const {bundle,receipt}=prepared(),s=session(bundle,1,receipt),v=vote(bundle,s,s.items[0]);
 receipt.pairs[199].approval_ref='different receipt';
 assert.throws(()=>summarizeHuman(bundle,[v],receipt),/wrong privacy export/);
});
test('all withheld yields no exposed item and zero wins against all 200 requests',()=>{
 const {bundle,receipt}=prepared();receipt.pairs.forEach(r=>Object.assign(r,{disposition:'withhold',reason_code:'ambiguous'}));
 for(let r=1;r<=7;r++)assert.equal(session(bundle,r,receipt).items.length,0);
 const report=summarizeHuman(bundle,[],receipt);assert.equal(report.withheld_pairs,200);assert.equal(report.missing,200);assert.equal(report.rate,0);assert.equal(report.target_met,false);
});
test('a packet whose collected pairs are all withheld never opens for rating',()=>{
 const {manifest,collection}=fixture();collection.records.pop();const b=pack(manifest,collection);
 const receipt=prepared().receipt,template=privacyTemplate(b);
 Object.assign(receipt,{source_bundle_sha256:b.sha256,packet_sha256:b.data.packet.sha256});
 receipt.pairs=template.pairs.map((r,i)=>({...receipt.pairs[i],...r,disposition:'withhold',reason_code:'ambiguous',reviewer:'operator',confirmer:'holder',confirmer_non_author:true,reviewed_at:'2026-12-08T00:00:00Z',confirmed_at:'2026-12-08T00:01:00Z',approval_ref:'fixture'}));
 assert.throws(()=>ratingServer(b,'unused',receipt),/no collected, unwithheld pair to rate/);
});
test('HTTP never serves either side or privacy reason of a withheld pair and rejects its vote',async()=>{
 const {bundle,receipt}=prepared();const withheld=receipt.pairs[0];Object.assign(withheld,{disposition:'withhold',reason_code:'personal'});
 const directory=mkdtempSync(join(tmpdir(),'pair-privacy-')),server=ratingServer(bundle,directory,receipt);
 // Mutating the caller's object must not open a withheld pair after binding.
 receipt.pairs[0].disposition='clear';receipt.pairs[0].reason_code='public_synthetic';
 server.listen(0,'127.0.0.1');await once(server,'listening');const url=`http://127.0.0.1:${server.address().port}`;
 try{
  const s=await(await fetch(url+'/api/session?rater=1')).json();
  assert.equal(s.items.length,29);assert.ok(!s.items.some(i=>i.id===withheld.pair_id));
  const pair=bundle.data.packet.data.pairs.find(p=>p.id===withheld.pair_id);
  for(const id of [pair.left,pair.right])assert.ok(!JSON.stringify(s).includes(bundle.data.packet.data.answers.find(a=>a.id===id).reply));
  const serialized=JSON.stringify(s);for(const secret of ['reason_code','reviewer','confirmer','approval_ref','personal'])assert.ok(!serialized.includes(secret));
  const raw=session(bundle,1),v={...vote(bundle,raw,raw.items[0]),export_sha256:s.export_sha256};
  const result=await fetch(url+'/api/rating',{method:'POST',headers:{Origin:url,'Content-Type':'application/json'},body:JSON.stringify(v)});assert.equal(result.status,400);
  const valid=vote(bundle,s,s.items[0]);assert.equal((await fetch(url+'/api/rating',{method:'POST',headers:{Origin:url,'Content-Type':'application/json'},body:JSON.stringify(valid)})).status,201);
 }finally{server.close();server.closeAllConnections();await once(server,'close');rmSync(directory,{recursive:true,force:true});}
});
