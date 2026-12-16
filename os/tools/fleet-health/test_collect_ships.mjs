import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import E from './experience.js';
import {collectShips,parseReceipt,writeCollection,CONTRACT_HASHES} from './collect_ships.mjs';

const root=path.dirname(fileURLToPath(import.meta.url));
const repo=path.resolve(root,'../../..');
const clone=value=>JSON.parse(JSON.stringify(value));
const digest=value=>createHash('sha256').update(value).digest('hex');
const SENTINEL='PRIVATE_SOURCE_CANARY_DO_NOT_COPY';
const HEAD='a'.repeat(40),ENVELOPE='b'.repeat(64);
const JOB='lampOS — promote a tested release to the stable feed';
const STEP='verify the published release and replace the stable envelope';
let checks=0;
async function test(name,run) {await run();checks++;console.log(`PASS ${name}`);}
function runRow(id=11,current=false,attempts=1) {
  return {id,workflow_id:384179159,run_number:id,run_attempt:attempts,head_sha:HEAD,event:'workflow_dispatch',head_branch:'lamp-voice',
    status:'completed',conclusion:'success',created_at:'2026-11-28T01:00:00Z',updated_at:current?'2026-11-30T02:15:00Z':'2026-11-28T02:00:00Z',
    repository:{full_name:'autonomous-ai/physical-ai'},head_repository:{full_name:'autonomous-ai/physical-ai'},actor:{login:SENTINEL}};
}
function receipt(attempt=1,outcome='promoted') {
  return {outcome,sequence:100,commit:HEAD,source_run:1001,source_attempt:1,promotion_run:11,promotion_attempt:attempt,
    previous_asset:outcome==='unchanged'?20:19,stable_asset:20,envelope_sha256:ENVELOPE};
}
function fixture({current=false,skipped=false,attempts=1,outcome='promoted',runCount=1,mutate=()=>{}}={}) {
  const calls=[],times={};
  const stable={id:9,tag_name:'lampos-stable',draft:false,body:SENTINEL,assets:[{name:'lampos-manifest.json',id:20,size:500,
    state:'uploaded',digest:`sha256:${ENVELOPE}`,updated_at:current&&outcome==='promoted'&&!skipped?'2026-11-30T01:59:59Z':'2026-11-28T02:00:00Z',uploader:{login:SENTINEL}}]};
  const all=Array.from({length:runCount},(_,index)=>runRow(11+index,current,attempts));
  const transport=async(endpoint,kind)=>{
    calls.push({endpoint,kind});times[endpoint]=(times[endpoint]||0)+1;
    let data;
    if(endpoint.includes('/actions/workflows/')) {
      const page=Number(new URL(`https://example.invalid/${endpoint}`).searchParams.get('page'));
      data={total_count:all.length,workflow_runs:clone(all.slice((page-1)*100,page*100))};
    } else if(endpoint.includes('/releases/tags/'))data=clone(stable);
    else if(endpoint.includes('/contents/')) {
      const filename=endpoint.split('/contents/')[1].split('?')[0],bytes=fs.readFileSync(path.join(repo,filename));
      assert.equal(digest(bytes),CONTRACT_HASHES[filename],'Pinned producer contract changed; review it before updating the pin.');
      data={encoding:'base64',content:bytes.toString('base64'),size:bytes.length,download_url:SENTINEL};
    } else if(endpoint.includes('/attempts/')) {
      const attempt=Number(endpoint.split('/attempts/')[1].split('/')[0]);
      const runId=Number(endpoint.split('/runs/')[1].split('/')[0]);
      data={total_count:1,jobs:[{id:600+attempt,run_id:runId,head_sha:HEAD,name:JOB,status:'completed',conclusion:skipped?'skipped':'success',runner_name:SENTINEL,
        steps:skipped?[]:[{name:STEP,number:5,status:'completed',conclusion:'success',started_at:`2026-11-30T02:0${attempt-1}:00Z`,completed_at:`2026-11-30T02:0${attempt-1}:30Z`}]}]};
    } else if(endpoint.endsWith('/logs')) {
      const attempt=Number(endpoint.split('/jobs/')[1].split('/')[0])-600;
      const value=receipt(attempt,attempt>1?'unchanged':outcome);
      data=`2026-11-30T02:00:00Z ${SENTINEL}\n2026-11-30T02:0${attempt-1}:30.9999999Z ${JSON.stringify(value)}\n`;
    } else throw new Error('Unexpected synthetic endpoint');
    const response={data,date:'2026-11-30T03:00:00.000Z'};
    mutate(endpoint,response,times[endpoint]);return response;
  };
  return {transport,calls};
}
const metric=result=>E.validate(result.measurements,[]).records[0];
const status=result=>E.evaluate(E.validate(result.measurements,[]),{now:Date.parse(metric(result).measuredAt),lampIds:[]}).find(row=>row.id==='ships').status;

await test('complete pagination produces a source-timed zero without private API fields',async()=>{
  const f=fixture({runCount:201}),r=await collectShips(f.transport);
  assert.equal(r.source.runs.length,201);assert.equal(metric(r).events,0);assert.equal(status(r),'below_target');
  assert.equal(metric(r).measuredAt,'2026-11-30T03:00:00.000Z');
  assert.equal(metric(r).source.sha256,digest(r.sourceBytes));
  assert.ok(!JSON.stringify(r).includes(SENTINEL));
  assert.equal(f.calls.filter(call=>call.endpoint.includes('/actions/workflows/')).length,6);
});
await test('an actual receipt counts once; an unchanged retry does not count again',async()=>{
  const r=await collectShips(fixture({current:true,attempts:2}).transport);
  assert.equal(metric(r).events,1);assert.equal(status(r),'met');assert.equal(r.source.attempts.length,2);
});
await test('a successful unchanged job is zero; a skipped promotion also stays zero',async()=>{
  assert.equal(metric(await collectShips(fixture({current:true,outcome:'unchanged'}).transport)).events,0);
  assert.equal(metric(await collectShips(fixture({current:true,skipped:true}).transport)).events,0);
});
await test('a later workflow/job failure does not erase a verified promotion step',async()=>{
  const f=fixture({current:true,mutate:(endpoint,r)=>{
    if(endpoint.includes('/actions/workflows/'))r.data.workflow_runs[0].conclusion='failure';
    if(endpoint.includes('/attempts/'))r.data.jobs[0].conclusion='failure';
  }});
  assert.equal(metric(await collectShips(f.transport)).events,1);
});
await test('weekends and explicit owner holidays share the existing scoring rules',async()=>{
  const sunday=fixture({mutate:(_,r)=>{r.date='2026-11-29T13:00:00.000Z';}});
  assert.equal(status(await collectShips(sunday.transport)),'not_due');
  assert.equal(status(await collectShips(fixture().transport,{holidays:['2026-11-30']})),'not_due');
  assert.equal(status(await collectShips(fixture({current:true}).transport,{holidays:['2026-11-30']})),'met');
  await assert.rejects(collectShips(fixture().transport,{holidays:['2026-02-30']}));
});
await test('closed receipt schema binds the run, attempt, asset, hash and step time',async()=>{
  const step={started_at:'2026-11-30T02:00:00Z',completed_at:'2026-11-30T02:00:30Z'};
  const log=value=>`2026-11-30T02:00:30.9999999Z ${JSON.stringify(value)}\n`;
  assert.equal(parseReceipt(log(receipt()),{id:11},1,step).outcome,'promoted');
  for(const change of [{promotion_run:12},{promotion_attempt:2},{stable_asset:19},{commit:SENTINEL},{envelope_sha256:SENTINEL},
    {sequence:0},{source_attempt:1.5},{outcome:'success'},{extra:SENTINEL}]) {
    assert.throws(()=>parseReceipt(log({...receipt(),...change}),{id:11},1,step));
  }
  assert.throws(()=>parseReceipt(log(receipt())+log(receipt()),{id:11},1,step));
  assert.throws(()=>parseReceipt(log(receipt()).replace('02:00:30.9999999','02:00:31.0000000'),{id:11},1,step));
  assert.throws(()=>parseReceipt(`${'x'.repeat(4*1024*1024)}x`,{id:11},1,step));
});
await test('failed, missing, ambiguous or altered receipts never become zero',async()=>{
  for(const change of ['failed','missing','ambiguous','wrong_hash','wrong_chain','new_contract']) {
    const f=fixture({current:true,attempts:change==='wrong_chain'?2:1,mutate:(endpoint,r)=>{
      if(endpoint.includes('/attempts/')&&change==='failed')r.data.jobs[0].steps[0].conclusion='failure';
      if(endpoint.endsWith('/logs')) {
        if(change==='missing')r.data=SENTINEL;
        if(change==='ambiguous')r.data+=r.data;
        if(change==='wrong_hash')r.data=r.data.replace(ENVELOPE,'c'.repeat(64));
        if(change==='wrong_chain'&&endpoint.includes('/602/'))r.data=r.data.replace('"previous_asset":20','"previous_asset":21');
      }
      if(endpoint.includes('/contents/')&&change==='new_contract')r.data.content=Buffer.from(SENTINEL).toString('base64');
    }});
    await assert.rejects(collectShips(f.transport));
  }
});
await test('truncated, duplicated, unsettled or unsupported run inventories refuse',async()=>{
  for(const change of ['limit','truncated','duplicate','unsettled','wrong_branch','wrong_workflow','attempt_limit']) {
    const f=fixture({runCount:2,mutate:(endpoint,r)=>{
      if(!endpoint.includes('/actions/workflows/'))return;
      if(change==='limit')r.data.total_count=1000;
      if(change==='truncated')r.data.workflow_runs.pop();
      if(change==='duplicate')r.data.workflow_runs[1]=clone(r.data.workflow_runs[0]);
      if(change==='unsettled')r.data.workflow_runs[0].status='in_progress';
      if(change==='wrong_branch')r.data.workflow_runs[0].head_branch='main';
      if(change==='wrong_workflow')r.data.workflow_runs[0].workflow_id=42;
      if(change==='attempt_limit')r.data.workflow_runs[0].run_attempt=11;
    }});
    await assert.rejects(collectShips(f.transport));
  }
});
await test('the request budget is bounded and UTC midnight does not reset the GMT+7 day',async()=>{
  await assert.rejects(collectShips(fixture({current:true,skipped:true,runCount:20,attempts:10}).transport),{message:'limit'});
  const f=fixture({mutate:(_,r)=>{r.date='2026-11-29T18:00:00.000Z';}});
  const result=await collectShips(f.transport);
  assert.equal(metric(result).day,'2026-11-30');
  assert.equal(metric(result).windowStart,'2026-11-29T17:00:00.000Z');
  assert.equal(metric(result).workingDay,true);
});
await test('source races, future times, midnight changes and unaccounted stable changes refuse',async()=>{
  for(const change of ['race','stable_race','future','midnight','clock_span','asset_without_receipt','duplicate_asset','missing_digest']) {
    const f=fixture({mutate:(endpoint,r,n)=>{
      if(change==='race'&&endpoint.includes('/actions/workflows/')&&n===2)r.data.workflow_runs[0].conclusion='failure';
      if(change==='future'&&endpoint.includes('/actions/workflows/'))r.data.workflow_runs[0].updated_at='2026-11-30T04:00:00Z';
      if(change==='midnight'&&n===2)r.date='2026-11-30T17:00:00.000Z';
      if(change==='clock_span'&&n===2)r.date='2026-11-30T03:03:00.000Z';
      if(endpoint.includes('/releases/')) {
        if(change==='stable_race'&&n===2)r.data.assets[0].id=21;
        if(change==='asset_without_receipt')r.data.assets[0].updated_at='2026-11-30T02:00:00Z';
        if(change==='duplicate_asset')r.data.assets.push(clone(r.data.assets[0]));
        if(change==='missing_digest')r.data.assets[0].digest=null;
      }
    }});
    await assert.rejects(collectShips(f.transport));
  }
});
await test('source output is private, separate from the dashboard, immutable and symlink-safe',async()=>{
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'ships-output-'));
  try {
    const r=await collectShips(fixture().transport),name=writeCollection(r,dir);
    const measured=path.join(dir,name),source=path.join(path.dirname(measured),'source.json');
    assert.equal(fs.statSync(measured).mode&0o777,0o600);assert.equal(fs.statSync(source).mode&0o777,0o600);
    assert.equal(digest(fs.readFileSync(source)),metric(r).source.sha256);
    assert.equal(fs.existsSync(path.join(dir,'data/local/dashboard.json')),false);
    assert.throws(()=>writeCollection(r,dir));
    const alias=path.join(dir,'alias');fs.mkdirSync(alias);fs.symlinkSync(path.join(dir,'data'),path.join(alias,'data'));
    assert.throws(()=>writeCollection(r,alias));
  } finally {fs.rmSync(dir,{recursive:true,force:true});}
});
await test('the CLI and its alias use GET only and never print rejected source text',async()=>{
  const dir=fs.mkdtempSync(path.join(os.tmpdir(),'ships-cli-'));
  try {
    const script=path.join(dir,'collect_ships.mjs'),alias=path.join(dir,'alias.mjs'),bin=path.join(dir,'bin');
    fs.copyFileSync(path.join(root,'collect_ships.mjs'),script);fs.symlinkSync(script,alias);fs.mkdirSync(bin);
    const stable={id:9,tag_name:'lampos-stable',draft:false,assets:[{id:20,name:'lampos-manifest.json',state:'uploaded',size:100,digest:`sha256:${ENVELOPE}`,updated_at:'2026-11-28T02:00:00Z'}]};
    const fake=`#!/usr/bin/env node\nconst args=process.argv.slice(2);if(args[0]!=='api'||args[args.indexOf('--method')+1]!=='GET')process.exit(2);if(process.env.SHIPS_TEST_FAIL){console.error(${JSON.stringify(SENTINEL)});process.exit(1);}const body=args.at(-1).includes('/actions/workflows/')?{total_count:0,workflow_runs:[]}:${JSON.stringify(stable)};body.private=${JSON.stringify(SENTINEL)};process.stdout.write('HTTP/2.0 200 OK\\nDate: Mon, 30 Nov 2026 03:00:00 GMT\\n\\n'+JSON.stringify(body));\n`;
    fs.writeFileSync(path.join(bin,'gh'),fake,{mode:0o700});
    const env={...process.env,PATH:`${bin}${path.delimiter}${process.env.PATH}`};
    const invoke=(file,args=[],extra={})=>spawnSync(process.execPath,[file,...args],{env:{...env,...extra},encoding:'utf8',timeout:15000});
    const good=invoke(alias);assert.equal(good.status,0);assert.ok(good.stdout.includes('data/local/ships/'));
    for(const [args,extra] of [[[],{SHIPS_TEST_FAIL:'1'}],[['--holiday','2026-02-30'],{}],[['--output',SENTINEL],{}]]) {
      const result=invoke(script,args,extra);assert.equal(result.status,1);assert.ok(!`${result.stdout}${result.stderr}`.includes(SENTINEL));
    }
  } finally {fs.rmSync(dir,{recursive:true,force:true});}
});
console.log(`${checks} Ships collector groups passed.`);
