#!/usr/bin/env node
// Read-only public GitHub source. No workflow dispatch, device or browser access.
import fs from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';

const ROOT=path.dirname(fileURLToPath(import.meta.url));
const REPO='repos/autonomous-ai/physical-ai';
const WORKFLOW=384179159;
const ZONE='Asia/Ho_Chi_Minh';
const JOB='lampOS — promote a tested release to the stable feed';
const STEP='verify the published release and replace the stable envelope';
const QUERY=`${REPO}/actions/workflows/${WORKFLOW}/runs?event=workflow_dispatch&branch=lamp-voice&per_page=100`;
const MAX_BYTES=4*1024*1024, MAX_SCAN_MS=120000, MAX_READS=100;
// These pin the receipt and workflow contract, not the safety of a release.
export const CONTRACT_HASHES=Object.freeze({
  '.github/tools/lampos-promote/src/main.rs':'81c2ef83df98576fef590895a4586d77bff03d056e4ac8af6ff60df85a5b4be6',
  '.github/tools/lampos-promote/src/lib.rs':'9396870b753dae76b973d0ccd278cc12d01ad86e19fb6b3a2f5117db7d63115e',
  '.github/workflows/lampos-arm64.yml':'d778986a13fcb9a984fe08f96257ab1568e23fe68f66382eeeca2f4d8370accd'
});
const CONCLUSIONS=new Set(['success','failure','cancelled','skipped','neutral','timed_out','action_required','stale','startup_failure']);
const RECEIPT_KEYS=['outcome','sequence','commit','source_run','source_attempt','promotion_run','promotion_attempt','previous_asset','stable_asset','envelope_sha256'];
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
const iso=at=>new Date(at).toISOString();
const dayAt=at=>iso(at+7*3600000).slice(0,10);
function requireThat(value,code='schema') {if(!value)throw new Error(code);}
function count(value,min=0,max=Number.MAX_SAFE_INTEGER) {
  requireThat(Number.isSafeInteger(value)&&value>=min&&value<=max);return value;
}
function hash(value,size=64) {requireThat(typeof value==='string'&&new RegExp(`^[a-f0-9]{${size}}$`).test(value));return value;}
function stamp(value) {
  requireThat(typeof value==='string'&&/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,9})?Z$/.test(value));
  const at=Date.parse(value);requireThat(Number.isFinite(at)&&iso(at).slice(0,19)===value.slice(0,19));return at;
}
function date(value) {
  requireThat(typeof value==='string'&&/^\d{4}-\d{2}-\d{2}$/.test(value),'calendar');
  requireThat(iso(stamp(`${value}T00:00:00Z`)).slice(0,10)===value,'calendar');return value;
}
function parse(text) {try{return JSON.parse(text);}catch{throw new Error('schema');}}

// Only a timestamped, closed-schema receipt from the named successful step counts.
// Step end times have second precision; log timestamps may have nanoseconds.
export function parseReceipt(log,run,attempt,step) {
  requireThat(typeof log==='string'&&Buffer.byteLength(log)<=MAX_BYTES,'limit');
  const candidates=[];
  for(const line of log.split('\n')) {
    const match=line.match(/^(\S+)\s+(\{.*)$/);
    if(!match||!match[2].includes('"outcome"'))continue;
    const value=parse(match[2]);
    requireThat(value&&typeof value==='object'&&!Array.isArray(value)&&same(Object.keys(value).sort(),[...RECEIPT_KEYS].sort()),'receipt');
    requireThat(['promoted','unchanged'].includes(value.outcome),'receipt');
    const at=stamp(match[1]);
    requireThat(at>=stamp(step.started_at)&&at<stamp(step.completed_at)+1000,'receipt');
    for(const key of ['sequence','source_run','source_attempt','promotion_run','promotion_attempt','stable_asset'])count(value[key],1);
    if(value.previous_asset!==null)count(value.previous_asset,1);
    hash(value.commit,40);hash(value.envelope_sha256);
    requireThat(value.promotion_run===run.id&&value.promotion_attempt===attempt,'receipt');
    requireThat(value.outcome==='unchanged'?value.previous_asset===value.stable_asset:value.previous_asset!==value.stable_asset,'receipt');
    candidates.push({at:iso(at),...Object.fromEntries(RECEIPT_KEYS.map(key=>[key,value[key]]))});
  }
  requireThat(candidates.length===1,'receipt');return candidates[0];
}

function runRow(value) {
  requireThat(value.workflow_id===WORKFLOW&&value.event==='workflow_dispatch'&&value.head_branch==='lamp-voice');
  requireThat(value.repository?.full_name==='autonomous-ai/physical-ai'&&value.head_repository?.full_name==='autonomous-ai/physical-ai');
  requireThat(value.status==='completed'&&CONCLUSIONS.has(value.conclusion),'unsettled');
  const created=stamp(value.created_at),updated=stamp(value.updated_at);
  requireThat(created<=updated);
  return {id:count(value.id,1),number:count(value.run_number,1),attempt:count(value.run_attempt,1,10),head:hash(value.head_sha,40),
    createdAt:iso(created),updatedAt:iso(updated),status:'completed',conclusion:value.conclusion};
}
function stableRow(value) {
  requireThat(value.tag_name==='lampos-stable'&&value.draft===false&&Array.isArray(value.assets));
  // Refuse truncated embedded inventories rather than assuming the first page is all.
  requireThat(value.assets.length<100,'limit');
  const found=value.assets.filter(asset=>asset.name==='lampos-manifest.json');
  requireThat(found.length===1&&found[0].state==='uploaded','stable');
  const asset=found[0];requireThat(typeof asset.digest==='string'&&asset.digest.startsWith('sha256:'),'stable');
  return {release:count(value.id,1),asset:count(asset.id,1),size:count(asset.size,1,1024*1024),sha256:hash(asset.digest.slice(7)),updatedAt:iso(stamp(asset.updated_at))};
}

// The transport returns {data, date}; only API Date headers establish observation
// time. It is injected for offline failure controls. No raw API body is retained.
export async function collectShips(transport,{holidays=[]}={}) {
  requireThat(Array.isArray(holidays)&&holidays.length<=366,'calendar');
  const exceptions=[...new Set(holidays.map(date))].sort(),dates=[];
  const started=performance.now();let reads=0;
  async function read(endpoint,kind='json') {
    requireThat(++reads<=MAX_READS&&performance.now()-started<MAX_SCAN_MS,'limit');
    const timeoutMs=Math.max(1,Math.min(15000,Math.floor(MAX_SCAN_MS-(performance.now()-started))));
    const result=await transport(endpoint,kind,{timeoutMs});
    const at=stamp(result.date);dates.push(at);
    requireThat(performance.now()-started<MAX_SCAN_MS&&Math.max(...dates)-Math.min(...dates)<=MAX_SCAN_MS,'clock');
    requireThat(dates.every(value=>dayAt(value)===dayAt(dates[0])),'clock');
    return result.data;
  }
  async function runs() {
    const first=await read(`${QUERY}&page=1`),total=count(first.total_count,0,999),all=[];
    for(let page=1;page<=Math.max(1,Math.ceil(total/100));page++) {
      const result=page===1?first:await read(`${QUERY}&page=${page}`);
      requireThat(result.total_count===total&&Array.isArray(result.workflow_runs),'coverage');
      requireThat(result.workflow_runs.length===Math.min(100,Math.max(0,total-(page-1)*100)),'coverage');
      all.push(...result.workflow_runs.map(runRow));
    }
    requireThat(all.length===total&&new Set(all.map(row=>row.id)).size===total,'coverage');
    return all.sort((a,b)=>a.id-b.id);
  }
  const before=await runs(),day=dayAt(Math.min(...dates)),start=Date.parse(`${day}T00:00:00+07:00`);
  const stable=stableRow(await read(`${REPO}/releases/tags/lampos-stable`));
  const touched=before.filter(run=>stamp(run.updatedAt)>=start);
  requireThat(touched.length<=20,'limit');
  const checked=new Set(),attempts=[];
  for(const run of touched) {
    if(!checked.has(run.head)) {
      for(const [filename,expected] of Object.entries(CONTRACT_HASHES)) {
        const content=await read(`${REPO}/contents/${filename}?ref=${run.head}`);
        requireThat(content.encoding==='base64'&&typeof content.content==='string'&&content.content.length<=MAX_BYTES,'contract');
        const bytes=Buffer.from(content.content,'base64');
        requireThat(bytes.length===count(content.size,1,MAX_BYTES)&&sha(bytes)===expected,'contract');
      }
      checked.add(run.head);
    }
    for(let attempt=1;attempt<=run.attempt;attempt++) {
      const result=await read(`${REPO}/actions/runs/${run.id}/attempts/${attempt}/jobs?per_page=100`);
      requireThat(Array.isArray(result.jobs)&&count(result.total_count,1,100)===result.jobs.length,'coverage');
      requireThat(new Set(result.jobs.map(job=>count(job.id,1))).size===result.jobs.length,'coverage');
      const jobs=result.jobs.filter(job=>job.name===JOB);
      requireThat(jobs.length===1,'coverage');const job=jobs[0];
      requireThat(job.run_id===run.id&&job.head_sha===run.head&&job.status==='completed'&&CONCLUSIONS.has(job.conclusion),'unsettled');
      if(job.conclusion==='skipped') {attempts.push({run:run.id,attempt,job:job.id,status:'skipped',receipt:null});continue;}
      requireThat(Array.isArray(job.steps),'schema');
      const steps=job.steps.filter(step=>step.name===STEP);
      requireThat(steps.length===1&&steps[0].status==='completed'&&steps[0].conclusion==='success','unsettled');
      const step=steps[0];count(step.number,1,1000);
      requireThat(stamp(step.started_at)<=stamp(step.completed_at),'schema');
      const log=await read(`${REPO}/actions/jobs/${job.id}/steps/${step.number}/logs`,'text');
      const receipt=parseReceipt(log,run,attempt,step);
      requireThat(stamp(receipt.at)>=stamp(run.createdAt)&&stamp(receipt.at)<stamp(run.updatedAt)+1000,'receipt');
      attempts.push({run:run.id,attempt,job:job.id,status:'receipt',receipt});
    }
  }
  const after=await runs(),stableAfter=stableRow(await read(`${REPO}/releases/tags/lampos-stable`));
  requireThat(same(before,after)&&same(stable,stableAfter),'changed');
  const cutoff=Math.min(...dates);
  requireThat(before.every(run=>stamp(run.updatedAt)<=cutoff)&&stamp(stable.updatedAt)<=cutoff,'changed');
  const receipts=attempts.flatMap(item=>item.receipt?[item.receipt]:[]).sort((a,b)=>stamp(a.at)-stamp(b.at));
  requireThat(receipts.every(receipt=>stamp(receipt.at)<=cutoff),'changed');
  const promoted=receipts.filter(receipt=>receipt.outcome==='promoted');
  requireThat(new Set(promoted.map(receipt=>receipt.stable_asset)).size===promoted.length,'receipt');
  for(let index=1;index<receipts.length;index++) {
    requireThat(receipts[index].previous_asset===receipts[index-1].stable_asset,'receipt');
  }
  const last=receipts.at(-1);
  if(last)requireThat(last.stable_asset===stable.asset&&last.envelope_sha256===stable.sha256,'stable');
  if(stamp(stable.updatedAt)>=start) {
    const lastPromotion=promoted.at(-1);
    requireThat(lastPromotion&&stamp(lastPromotion.at)>=start&&lastPromotion.stable_asset===stable.asset,'stable');
  }
  const events=promoted.filter(receipt=>stamp(receipt.at)>=start).length;
  // Current-day evidence is a cumulative observation as of cutoff, not a forecast
  // for the remainder of the working day or a claim of installation on a lamp.
  const weekday=new Date(`${day}T00:00:00Z`).getUTCDay();
  const workingDay=weekday!==0&&weekday!==6&&!exceptions.includes(day);
  const source={schema:'lamp-ships-source/1',workflow:WORKFLOW,day,timezone:ZONE,observedAt:iso(cutoff),windowStart:iso(start),
    apiDates:dates.map(iso),calendar:{policy:'mon_fri_gmt7_owner_holidays_v1',holidays:exceptions,workingDay},
    contractHashes:CONTRACT_HASHES,checkedHeads:[...checked].sort(),runs:before,stable,attempts,events};
  const sourceBytes=JSON.stringify(source)+'\n',digest=sha(sourceBytes);
  const record={id:`stable-day-${day}-${digest.slice(0,16)}`,metric:'ships',lampId:null,sample:false,channel:'current',
    measuredAt:iso(cutoff),windowStart:iso(start),windowEnd:iso(cutoff),clockTrusted:true,complete:true,build:'not_applicable',
    cohort:'github_stable_promotions_receipts_v1',method:'stable_promotion',source:{kind:'promotion_workflow',sha256:digest,reference:null},
    events,day,timezone:ZONE,workingDay};
  return {source,sourceBytes,measurements:{schema:'lamp-scorecard-measurements/1',records:[record]}};
}

export function githubRead(endpoint,kind='json',{timeoutMs=15000}={}) {
  // All endpoints are assembled above, under one public repository. gh owns its
  // existing authentication; neither credentials nor raw stderr enter output.
  requireThat(endpoint.startsWith(`${REPO}/`)&&!endpoint.includes('..'),'endpoint');
  count(timeoutMs,1,15000);
  const result=spawnSync('gh',['api','--method','GET','--include','-H','X-GitHub-Api-Version: 2026-03-10',endpoint],
    {encoding:'utf8',maxBuffer:MAX_BYTES,timeout:timeoutMs,stdio:['ignore','pipe','pipe']});
  requireThat(!result.error&&result.status===0,'network');
  const text=result.stdout.replace(/\r\n/g,'\n'),end=text.indexOf('\n\n');
  requireThat(end>0,'network');
  const header=text.slice(0,end),body=text.slice(end+2);
  const dateHeaders=header.split('\n').filter(line=>/^date:/i.test(line));
  requireThat(/^HTTP\/\S+ 200\b/.test(header)&&dateHeaders.length===1,'network');
  const at=Date.parse(dateHeaders[0].slice(5).trim());requireThat(Number.isFinite(at),'clock');
  return {data:kind==='text'?body:parse(body),date:iso(at)};
}

export function writeCollection(collection,root=ROOT) {
  let parent=root;
  for(const name of ['data','local','ships']) {
    parent=path.join(parent,name);
    if(!fs.existsSync(parent))fs.mkdirSync(parent,{mode:0o700});
    requireThat(!fs.lstatSync(parent).isSymbolicLink()&&fs.lstatSync(parent).isDirectory(),'output');
  }
  const digest=sha(collection.sourceBytes),day=date(collection.source.day);
  const destination=path.join(parent,`${day}-${digest.slice(0,16)}`);
  const content=JSON.stringify(collection.measurements)+'\n';
  requireThat(Buffer.byteLength(collection.sourceBytes)<=MAX_BYTES&&Buffer.byteLength(content)<=MAX_BYTES,'limit');
  requireThat(!fs.existsSync(destination),'output');
  const temporary=fs.mkdtempSync(path.join(parent,'.collect-'));
  try {
    for(const [name,bytes] of [['source.json',collection.sourceBytes],['measurements.json',content]]) {
      const file=fs.openSync(path.join(temporary,name),'wx',0o600);
      try {fs.writeFileSync(file,bytes);fs.fsyncSync(file);}finally{fs.closeSync(file);}
    }
    fs.renameSync(temporary,destination);
  } catch(error) {fs.rmSync(temporary,{recursive:true,force:true});throw error;}
  return path.relative(root,path.join(destination,'measurements.json'));
}

function main() {
  try {return process.argv[1]&&fs.realpathSync(process.argv[1])===fs.realpathSync(fileURLToPath(import.meta.url));}catch{return false;}
}
if(main()) {
  const args=process.argv.slice(2);
  if(args.length===1&&args[0]==='--help') {
    console.log('Usage: node collect_ships.mjs [--holiday YYYY-MM-DD ...]\nReads public GitHub evidence for today in GMT+7 with the existing gh login. Writes a new ignored data/local/ships observation. Import its measurements.json with import_measurements.mjs. No dashboard replacement or network writes.');
  } else {
    try {
      requireThat(args.length<=732&&args.length%2===0,'arguments');
      const holidays=[];
      for(let index=0;index<args.length;index+=2) {requireThat(args[index]==='--holiday','arguments');holidays.push(date(args[index+1]));}
      const collection=await collectShips(githubRead,{holidays});
      console.log(`Collected current-day Ships evidence: ${writeCollection(collection)}`);
    } catch {
      // Never print rejected JSON, logs, authentication diagnostics or paths.
      console.error('Ships collection refused: source unavailable, incomplete, changed or unsupported; no dashboard change.');
      process.exitCode=1;
    }
  }
}
