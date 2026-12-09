import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, readFileSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { once } from 'node:events';
import { fixture } from './fixture.mjs';
import { pack } from './eval.mjs';
import { privacyTemplate } from './privacy.mjs';
import { session, summarizeHuman, ratingServer } from './human.mjs';
const cleared=b=>{const r=privacyTemplate(b);r.pairs.forEach(p=>Object.assign(p,{disposition:'clear',reason_code:'public_synthetic',reviewer:'fixture screen',reviewed_at:'2026-12-08T00:00:00Z',confirmer:'fixture holder',confirmer_non_author:true,confirmed_at:'2026-12-08T00:01:00Z',approval_ref:'synthetic test only'}));return r;};
const bundle=()=>{const {manifest,collection}=fixture();collection.records.forEach(r=>r.reply+=r.system==='lamp'?' First variant.':' Second variant.');return pack(manifest,collection);};
const vote=(b,rater,item)=>({rater,packet_sha256:b.data.packet.sha256,pair_id:item.id,choice:item.left.reply===b.data.packet.data.answers.find(a=>a.id===b.data.pairMap[item.id].lamp_answer).reply?'left':'right',identity_known:false,human:true,elapsed_ms:1000});
test('seven sets of30 cover200 primary pairs exactly once, with ten secondary votes',()=>{
 const b=bundle(),all=Array.from({length:7},(_,i)=>session(b,i+1).items).flat();
 assert.equal(all.length,210);assert.equal(all.filter(p=>p.primary).length,200);
 assert.equal(new Set(all.filter(p=>p.primary).map(p=>p.id)).size,200);
 for(let r=1;r<=7;r++)assert.equal(new Set(session(b,r).items.map(p=>p.id)).size,30);
 assert.throws(()=>session(b,8));assert.throws(()=>session(b,1.2));
});
test('primary human coverage required; secondary cannot replace missing primary',()=>{
 const b=bundle(),votes=[];
 for(let r=1;r<=7;r++)for(const item of session(b,r).items)votes.push(vote(b,r,item));
 let result=summarizeHuman(b,votes);
 assert.equal(result.wins,200);assert.equal(result.secondary_votes,10);assert.equal(result.target_met,true);
 assert.deepEqual(result.secondary_agreement,{agreed:10,compared:10});
 for(const c of Object.values(result.by_category))assert.deepEqual(c,{wins:40,reviewed:40,denominator:40});
 votes.splice(0,1);result=summarizeHuman(b,votes);
 assert.equal(result.wins,199);assert.equal(result.missing,1);assert.equal(result.target_met,false);
 assert.throws(()=>summarizeHuman(b,[votes[0],votes[0]]),/duplicate/);
});
test('human ties, identity disclosure, unknown and unassigned pairs are visible',()=>{
 const b=bundle(),item=session(b,1).items[0],v=vote(b,1,item);v.choice='tie';v.identity_known=true;
 const r=summarizeHuman(b,[v]);assert.equal(r.wins,0);assert.equal(r.ties,1);assert.equal(r.identity_known,1);assert.equal(r.denominator,200);
 assert.throws(()=>summarizeHuman(b,[{...v,human:false}]));
 assert.throws(()=>summarizeHuman(b,[{...v,rater:2}]));
 assert.throws(()=>summarizeHuman(b,[{...v,packet_sha256:'different'}]));
});
test('HTTP form serves no key, saves once, resumes, rejects wrong origin and stale packet',async()=>{
 const b=bundle(),dir=mkdtempSync(join(tmpdir(),'reply-human-'));
 const receipt=cleared(b);const server=ratingServer(b,dir,receipt);server.listen(0,'127.0.0.1');await once(server,'listening');
 const url=`http://127.0.0.1:${server.address().port}`;
 try{
  const page=await fetch(url);assert.equal(page.status,200);assert.match(await page.text(),/Which reply would you rather hear/);
  for(const path of ['/private.json','/api/report','/../private.json'])assert.equal((await fetch(url+path)).status,404);
  let s=await(await fetch(url+'/api/session?rater=1')).json();
  assert.equal(s.items.length,30);assert.equal(s.saved.length,0);
  const body=JSON.stringify({...vote(b,1,s.items[0]),export_sha256:s.export_sha256});
  const submit=(origin,payload=body)=>fetch(url+'/api/rating',{method:'POST',headers:{Origin:origin,'Content-Type':'application/json'},body:payload});
  assert.equal((await submit('https://other.example')).status,400);
  assert.equal((await submit(url)).status,201);assert.equal((await submit(url)).status,409);
  s=await(await fetch(url+'/api/session?rater=1')).json();assert.equal(s.saved.length,1);
  const output=JSON.stringify(s);assert.ok(!output.includes('lamp-fixture'));assert.ok(!output.includes('synthetic comparator'));assert.ok(!output.includes('expected'));
  assert.equal((await submit(url,JSON.stringify({...vote(b,1,s.items[1]),packet_sha256:'old'}))).status,400);
  assert.equal(readdirSync(dir).filter(n=>n.startsWith('vote-')).length,1);
  assert.throws(()=>ratingServer(b,dir,{...receipt,pairs:receipt.pairs.map((p,i)=>i===0?{...p,disposition:'withhold',reason_code:'personal'}:p)}),/another packet/);
  const saved=JSON.parse(readFileSync(join(dir,readdirSync(dir).find(n=>n.startsWith('vote-')))));
  assert.equal(saved.rater,1);assert.equal(saved.human,true);
 }finally{server.close();server.closeAllConnections();await once(server,'close');rmSync(dir,{recursive:true,force:true});}
});

test('human sides are stable on reload and independently assigned by rater',()=>{
 const b=bundle();
 assert.deepEqual(session(b,1),session(b,1));
 for(const rater of [1,7]){const s=session(b,rater);const serialized=JSON.stringify(s);
  for(const field of ['lamp_side','swap','system','evidence_ref'])assert.ok(!serialized.includes('"'+field+'"'));
 }
 const all=[];for(let r=1;r<=7;r++)for(const item of session(b,r).items)all.push(vote(b,r,item));
 const report=summarizeHuman(b,all);assert.equal(report.wins,200);assert.deepEqual(report.secondary_agreement,{agreed:10,compared:10});
});

test('report cannot certify human preference while comparator attempts are unrun',()=>{
 const {manifest,collection}=fixture();
 collection.records=collection.records.filter(r=>!(r.system==='comparator'&&Number(r.request_id.slice(1))<50));
 collection.records.forEach(r=>r.reply+=r.system==='lamp'?' First variant.':' Second variant.');
 const b=pack(manifest,collection),votes=[];
 for(let r=1;r<=7;r++)for(const item of session(b,r).items)votes.push(vote(b,r,item));
 const result=summarizeHuman(b,votes);assert.equal(result.reviewed,150);assert.equal(result.wins,150);assert.equal(result.missing,50);
 assert.equal(result.denominator,200);assert.equal(result.not_run_pairs,50);assert.equal(result.collection_complete,false);assert.equal(result.target_met,false);
});

test('unrun pairs are never served, refuse votes, and stay in the 200 as missing',async()=>{
 const {manifest,collection}=fixture();
 collection.records=collection.records.filter(r=>!(r.system==='lamp'&&Number(r.request_id.slice(1))<20));
 collection.records.forEach(r=>r.reply+=r.system==='lamp'?' First variant.':' Second variant.');
 const b=pack(manifest,collection);
 const unrun=new Set(Object.entries(b.data.pairMap).filter(([,p])=>b.data.answerMap[p.lamp_answer].status==='not_run').map(([id])=>id));
 assert.equal(unrun.size,20);
 let served=0,unrunAssigned=0;
 for(let r=1;r<=7;r++){const s=session(b,r);served+=s.items.length;unrunAssigned+=s.unrun_assigned;
  for(const item of s.items)assert.ok(!unrun.has(item.id));
  assert.ok(!JSON.stringify(s).includes('not_run'));}
 assert.equal(unrunAssigned+served,210);
 const unrunPair=[...unrun][0];
 assert.throws(()=>summarizeHuman(b,[{rater:1,packet_sha256:b.data.packet.sha256,pair_id:unrunPair,choice:'left',identity_known:false,human:true,elapsed_ms:1}]),/not assigned/);
 const dir=mkdtempSync(join(tmpdir(),'reply-human-unrun-'));
 const server=ratingServer(b,dir,cleared(b));server.listen(0,'127.0.0.1');await once(server,'listening');
 try{const s=await(await fetch(`http://127.0.0.1:${server.address().port}/api/session?rater=1`)).json();
  assert.ok(s.items.every(item=>!unrun.has(item.id)));}
 finally{server.close();server.closeAllConnections();await once(server,'close');rmSync(dir,{recursive:true,force:true});}
 const votes=[];for(let r=1;r<=7;r++)for(const item of session(b,r).items)votes.push(vote(b,r,item));
 const result=summarizeHuman(b,votes);assert.equal(result.denominator,200);assert.equal(result.missing,20);
 assert.equal(result.wins,180);assert.equal(result.not_run_pairs,20);assert.equal(result.target_met,false);
});

test('human report labels host slots and cannot certify a host headline',()=>{
 const {manifest,collection}=fixture();collection.scope='host_typed';collection.scope_note='host, typed, 18217';
 collection.records.forEach(r=>r.reply+=r.system==='lamp'?' First variant.':' Second variant.');
 const b=pack(manifest,collection),votes=[];
 for(let r=1;r<=7;r++)for(const item of session(b,r).items)votes.push(vote(b,r,item));
 const result=summarizeHuman(b,votes);assert.equal(result.wins,200);assert.equal(result.scope,'host_typed');
 assert.equal(result.scope_note,collection.scope_note);assert.equal(result.by_lamp,null);assert.equal(result.by_slot[1].wins,100);assert.equal(result.target_met,false);
});
