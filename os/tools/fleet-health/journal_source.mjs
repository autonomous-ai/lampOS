// Bounded local journal projection. Raw messages exist only during entry().
import fs from 'node:fs';
import path from 'node:path';
import {createHash} from 'node:crypto';
import {fileURLToPath} from 'node:url';
import Experience from './experience.js';
import {validateGhostEvidence,createGhostEvidenceReducer} from './ghost_evidence.mjs';
import {reduceSetupReceipt} from './setup_evidence.mjs';

export const ROOT=path.dirname(fileURLToPath(import.meta.url));
export const MAX_BYTES=128*1024*1024, MAX_LINE_BYTES=256*1024;
const MAX_LINES=2000000, MAX_MS=30000;
const MIN_US=Date.UTC(2000,0,1)*1000, MAX_US=Date.UTC(2100,0,1)*1000;
// A moved lamp's parts log as pai-*; a lamp not yet moved to the new OS logs as lamp-*.
const UNITS=new Set(['pai-voice','pai-eyes','pai-cloud','pai-skills',
  'lamp-voice','lamp-eyes','lamp-cloud','lamp-skills','systemd','systemd-journald']);
export const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
export function requireThat(value,code='schema') {if(!value)throw new Error(code);}
export function closed(value,keys) {
  requireThat(value!==null&&typeof value==='object'&&!Array.isArray(value));
  requireThat(Object.getPrototypeOf(value)===Object.prototype||Object.getPrototypeOf(value)===null);
  requireThat(Reflect.ownKeys(value).every(key=>{
    const d=Object.getOwnPropertyDescriptor(value,key);
    return typeof key==='string'&&keys.includes(key)&&d.enumerable&&'value'in d;
  }));
  for(const key of keys)if(key in value)requireThat(Object.hasOwn(value,key));
}
const token=value=>typeof value==='string'&&/^[A-Za-z0-9][A-Za-z0-9_.:+-]{0,159}$/.test(value);
const hash=value=>typeof value==='string'&&/^[a-f0-9]{64}$/.test(value);
export const iso=us=>new Date(Math.floor(us/1000)).toISOString();
const READ_FLAGS=fs.constants.O_RDONLY|fs.constants.O_NONBLOCK|(fs.constants.O_NOFOLLOW||0);
function stable(before,after,size) {
  requireThat(size===before.size&&before.size===after.size&&before.mtimeMs===after.mtimeMs
    &&before.ctimeMs===after.ctimeMs&&before.ino===after.ino&&before.dev===after.dev,'input_changed');
}
function readBounded(filename,limit) {
  const fd=fs.openSync(filename,READ_FLAGS);
  try {
    const before=fs.fstatSync(fd);requireThat(before.isFile()&&before.size<=limit,'limit');
    const buffer=Buffer.alloc(limit+1);let size=0;
    for(;;) {
      const read=fs.readSync(fd,buffer,size,buffer.length-size,null);
      size+=read;requireThat(size<=limit,'limit');if(!read)break;
    }
    stable(before,fs.fstatSync(fd),size);return buffer.subarray(0,size);
  } finally {fs.closeSync(fd);}
}

// Keep all six journal fractional digits; truncating to milliseconds could
// incorrectly admit a result just beyond the five-minute boundary.
export function stampUs(value) {
  if(typeof value!=='string')return null;
  const match=value.match(/^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2})(?:\.(\d{1,6}))?(Z|[+-]\d{2}:?\d{2})$/);
  if(!match)return null;
  const zone=match[3];
  let offset=0;
  if(zone!=='Z') {
    const digits=zone.slice(1).replace(':',''),hours=Number(digits.slice(0,2)),minutes=Number(digits.slice(2));
    if(hours>23||minutes>59)return null;
    offset=(hours*60+minutes)*60000*(zone[0]==='+'?1:-1);
  }
  const local=Date.parse(`${match[1]}Z`);
  if(!Number.isFinite(local)||new Date(local).toISOString().slice(0,19)!==match[1])return null;
  const us=(local-offset)*1000+Number((match[2]||'').padEnd(6,'0'));
  return Number.isSafeInteger(us)&&us>=MIN_US&&us<MAX_US?us:null;
}

function program(value) {
  if(typeof value!=='string')return 'other';
  const name=value.endsWith('.service')?value.slice(0,-8):value;
  return UNITS.has(name)?name:'other';
}
export function parseJournalLine(line) {
  if(line.startsWith('{')) {
    let row;try {row=JSON.parse(line);}catch{return null;}
    if(!row||Array.isArray(row)||typeof row.MESSAGE!=='string'||typeof row.__REALTIME_TIMESTAMP!=='string'
      ||!/^\d{15,16}$/.test(row.__REALTIME_TIMESTAMP))return null;
    if(Object.hasOwn(row,'_BOOT_ID')&&(typeof row._BOOT_ID!=='string'||!/^[a-f0-9]{32}$/.test(row._BOOT_ID)))return null;
    const atUs=Number(row.__REALTIME_TIMESTAMP);
    if(!Number.isSafeInteger(atUs)||atUs<MIN_US||atUs>=MAX_US)return null;
    // PID 1 journal messages belong to init.scope, while SYSLOG_IDENTIFIER
    // identifies systemd. Keep its lifecycle records visible to coverage checks.
    const unit=row._SYSTEMD_UNIT==='init.scope'&&row.SYSLOG_IDENTIFIER==='systemd'
      ?'systemd':program(row._SYSTEMD_UNIT??row.SYSLOG_IDENTIFIER);
    return {atUs,unit,
      pid:typeof row._PID==='string'&&/^\d{1,10}$/.test(row._PID)?Number(row._PID):null,message:row.MESSAGE,
      ...(row._BOOT_ID?{bootId:row._BOOT_ID}:{})};
  }
  // journalctl -o short-iso-precise. Hostname and unknown identifiers are
  // deliberately discarded; neither may become source metadata.
  const match=line.match(/^(\S+)\s+\S+\s+([^\s\[:]+)(?:\[(\d{1,10})\])?: (.*)$/);
  if(!match)return null;
  const atUs=stampUs(match[1]);if(atUs===null)return null;
  return {atUs,unit:program(match[2]),pid:match[3]?Number(match[3]):null,message:match[4]};
}

export function scanJournal(filename,window,entry) {
  const fd=fs.openSync(filename,READ_FLAGS),started=performance.now();
  try {
    const before=fs.fstatSync(fd);
    requireThat(before.isFile()&&before.size<=MAX_BYTES,'limit');
    const buffer=Buffer.alloc(65536),digest=createHash('sha256'),decoder=new TextDecoder('utf-8',{fatal:true});
    let carry=Buffer.alloc(0),bytes=0,lines=0,entries=0,inWindow=0,unparsed=0,bootMarkers=0,
      clockReversals=0,unterminatedLines=0,messageLossNotices=0,firstUs=null,lastUs=null,previousUs=null,previousBoot=null;
    function line(value) {
      requireThat(value.length<=MAX_LINE_BYTES&&++lines<=MAX_LINES,'limit');
      let text;try {text=decoder.decode(value);}catch{throw new Error('encoding');}
      if(text.endsWith('\r'))text=text.slice(0,-1);
      if(!text||text==='-- No entries --'||text.startsWith('-- Journal begins at '))return;
      if(/^-- Boot [a-f0-9]{32} --$/.test(text)){bootMarkers++;return;}
      const row=parseJournalLine(text);if(!row){unparsed++;return;}
      entries++;
      if(row.bootId) {
        if(previousBoot!==null&&row.bootId!==previousBoot)bootMarkers++;
        previousBoot=row.bootId;
      }
      if(row.unit==='systemd-journald'&&/^(?:systemd-journald: )?(?:Suppressed [1-9][0-9]* messages|Missed [1-9][0-9]* kernel messages)\b/.test(row.message))messageLossNotices++;
      if(previousUs!==null&&row.atUs<previousUs)clockReversals++;
      previousUs=row.atUs;
      firstUs=firstUs===null?row.atUs:Math.min(firstUs,row.atUs);
      lastUs=lastUs===null?row.atUs:Math.max(lastUs,row.atUs);
      if(row.atUs>=window.startUs&&row.atUs<window.endUs){inWindow++;entry(row);}
    }
    for(;;) {
      const size=fs.readSync(fd,buffer,0,buffer.length,null);if(!size)break;
      bytes+=size;requireThat(bytes<=MAX_BYTES&&performance.now()-started<=MAX_MS,'limit');
      const chunk=buffer.subarray(0,size);digest.update(chunk);
      const pending=carry.length?Buffer.concat([carry,chunk]):chunk;
      let start=0;
      for(let end=pending.indexOf(10,start);end!==-1;end=pending.indexOf(10,start)) {
        line(pending.subarray(start,end));start=end+1;
      }
      requireThat(pending.length-start<=MAX_LINE_BYTES,'limit');
      carry=Buffer.from(pending.subarray(start));
    }
    if(carry.length){unterminatedLines++;line(carry);}
    const after=fs.fstatSync(fd);
    stable(before,after,bytes);
    return {sha256:digest.digest('hex'),bytes,lines,entries,inWindow,unparsed,bootMarkers,clockReversals,unterminatedLines,messageLossNotices,
      firstAt:firstUs===null?null:iso(firstUs),lastAt:lastUs===null?null:iso(lastUs),
      unavailable:fs.existsSync(`${filename}.unavailable`)};
  } finally {fs.closeSync(fd);}
}

export function validateContext(raw,metric) {
  const keys=['schema','metric','id','lampId','build','cohort','sample','channel','windowStart','windowEnd','clockTrusted','sourceReference','journalSha256'];
  closed(raw,[...keys,'evidence','setupReceiptSha256']);requireThat(keys.every(key=>Object.hasOwn(raw,key)));
  requireThat(raw.schema==='lamp-scorecard-journal-context/1'&&raw.metric===metric);
  for(const key of ['id','lampId','build','cohort'])requireThat(token(raw[key]));
  requireThat(typeof raw.sample==='boolean'&&typeof raw.clockTrusted==='boolean');
  requireThat(['current','candidate'].includes(raw.channel)&&hash(raw.journalSha256));
  const startUs=stampUs(raw.windowStart),endUs=stampUs(raw.windowEnd);
  requireThat(startUs!==null&&endUs!==null&&startUs<endUs&&endUs-startUs<=31*86400*1000000);
  // Dashboard timestamps use milliseconds; metadata must not silently round.
  requireThat(startUs%1000===0&&endUs%1000===0&&raw.windowStart.endsWith('Z')&&raw.windowEnd.endsWith('Z'));
  requireThat(raw.sourceReference===null||(typeof raw.sourceReference==='string'&&/^https:\/\/github\.com\/autonomous-ai\/lampOS\/(?:issues\/\d+(?:#issuecomment-\d+)?|pull\/\d+(?:#issuecomment-\d+)?|actions\/runs\/\d+|commit\/[a-f0-9]{40})$/.test(raw.sourceReference)));
  if(Object.hasOwn(raw,'setupReceiptSha256'))requireThat(metric==='setup'&&hash(raw.setupReceiptSha256));
  const value={...raw,windowStart:iso(startUs),windowEnd:iso(endUs)};
  if(Object.hasOwn(raw,'evidence')) {
    requireThat(metric==='ghosts');
    value.evidence=validateGhostEvidence(raw.evidence,{startUs,endUs});
    requireThat(value.evidence===null || value.evidence.journalSha256===raw.journalSha256,'source_mismatch');
  }
  return {value,startUs,endUs};
}

export function readContext(filename,metric) {
  const bytes=readBounded(filename,65536);
  let raw;try {raw=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));}catch{throw new Error('schema');}
  return {...validateContext(raw,metric),sha256:sha(bytes)};
}

export function makeCollection(context,journal,reduction) {
  const c=context.value;requireThat(journal.sha256===c.journalSha256,'source_mismatch');
  const module=c.metric==='setup'?'setup_journal.mjs':'ghost_journal.mjs';
  const source={schema:'lamp-scorecard-journal-source/1',metric:c.metric,
    producer:['labelled_empty_room_episodes_v1','verified_setup_5m'].includes(reduction.fields.method)?'journal_evidence_v1':'journal_diagnostics_v1',contextSha256:context.sha256,
    codeSha256:sha(Buffer.concat(['journal_source.mjs',module,'ghost_evidence.mjs','setup_evidence.mjs','experience.js'].map(name=>fs.readFileSync(path.join(ROOT,name))))),
    context:c,journal,diagnostics:reduction.diagnostics,
    limits:{independentVerification:false,continuousExposure:false,completeOpportunityCensus:false,...reduction.limits}};
  const sourceBytes=JSON.stringify(source,null,2)+'\n';
  const record={id:c.id,metric:c.metric,lampId:c.lampId,sample:c.sample,channel:c.channel,
    measuredAt:c.windowEnd,windowStart:c.windowStart,windowEnd:c.windowEnd,
    clockTrusted:c.clockTrusted&&journal.clockReversals===0&&reduction.clockTrusted!==false,build:c.build,cohort:c.cohort,
    source:{kind:c.metric==='setup'?'setup_export':'nightly_export',sha256:c.setupReceiptSha256??sha(sourceBytes),reference:c.sourceReference},
    ...reduction.fields};
  const measurements=Experience.validate({schema:Experience.schema,records:[record]});
  return {source,sourceBytes,measurements};
}

export function writeCollection(collection,root=ROOT) {
  const checked=Experience.validate(collection.measurements);
  requireThat(checked.records.length===1&&['setup','ghosts'].includes(checked.records[0].metric),'output');
  requireThat(typeof collection.sourceBytes==='string'&&Buffer.byteLength(collection.sourceBytes)<=4*1024*1024,'output');
  const source=JSON.parse(collection.sourceBytes),selected=checked.records[0];
  // Setup points to the entire sealed evaluator receipt. The projected bundle
  // retains that digest without copying private attempt records into output.
  const receipt=selected.metric==='setup'&&selected.attemptHashes?source.context?.setupReceiptSha256:null;
  requireThat((receipt??sha(collection.sourceBytes))===selected.source.sha256,'output');
  requireThat(fs.lstatSync(root).isDirectory()&&!fs.lstatSync(root).isSymbolicLink(),'output');
  let directory=root;
  for(const part of ['data','local','journals']) {
    directory=path.join(directory,part);
    if(!fs.existsSync(directory))fs.mkdirSync(directory,{mode:0o700});
    const stat=fs.lstatSync(directory);requireThat(stat.isDirectory()&&!stat.isSymbolicLink(),'output');
  }
  const record=collection.measurements.records[0];
  const out=path.join(directory,`${record.metric}-${record.measuredAt.slice(0,10)}-${sha(collection.sourceBytes).slice(0,24)}`);
  const files={'source.json':collection.sourceBytes,'measurements.json':JSON.stringify(collection.measurements)+'\n'};
  if(fs.existsSync(out)) {
    requireThat(fs.lstatSync(out).isDirectory()&&!fs.lstatSync(out).isSymbolicLink(),'output');
    for(const [name,bytes] of Object.entries(files)) {
      const file=path.join(out,name),stat=fs.lstatSync(file);
      requireThat(stat.isFile()&&!stat.isSymbolicLink()&&stat.size===Buffer.byteLength(bytes),'output');
      requireThat(readBounded(file,Buffer.byteLength(bytes)).toString('utf8')===bytes,'output');
    }
  } else {
    const temporary=fs.mkdtempSync(path.join(directory,'.journal-'));
    try {
      for(const [name,bytes] of Object.entries(files)) {
        const fd=fs.openSync(path.join(temporary,name),'wx',0o600);
        try {fs.writeFileSync(fd,bytes);fs.fsyncSync(fd);}finally{fs.closeSync(fd);}
      }
      fs.renameSync(temporary,out);
    } finally {if(fs.existsSync(temporary))fs.rmSync(temporary,{recursive:true});}
  }
  return path.join(out,'measurements.json');
}

export function collectJournal(filename,context,factory,setupReceiptFile=null) {
  requireThat(Boolean(context.value.setupReceiptSha256)===Boolean(setupReceiptFile),'setup_receipt_required');
  const reducer=factory();
  const evidence=context.value.metric==='ghosts' && context.value.evidence
    ?createGhostEvidenceReducer(context.value.evidence,context):null;
  const journal=scanJournal(filename,context,row=>{reducer.entry(row);evidence?.entry(row);});
  const reduction=reducer.finish();
  if(evidence) {
    const result=evidence.finish(journal);
    reduction.diagnostics={...reduction.diagnostics,evidence:result.diagnostics.evidence??result.diagnostics};
    if(result.fields)Object.assign(reduction.fields,result.fields);
    reduction.limits=result.limits;
  }
  if(setupReceiptFile) {
    requireThat(context.value.metric==='setup');
    const bytes=readBounded(setupReceiptFile,4*1024*1024);
    requireThat(sha(bytes)===context.value.setupReceiptSha256,'source_mismatch');
    let raw;try {raw=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));}catch{throw new Error('schema');}
    const result=reduceSetupReceipt(raw,context);
    reduction.diagnostics={...reduction.diagnostics,evidence:result.diagnostics};
    reduction.fields=result.fields;reduction.limits=result.limits;reduction.clockTrusted=result.clockTrusted;
    // The retained journal is part of this collection's selected evidence.
    // Keep its uncertainty visible even when the evaluator receipt is complete.
    if(journal.unparsed||journal.bootMarkers||journal.clockReversals||journal.unterminatedLines||journal.messageLossNotices||journal.unavailable) {
      reduction.fields.complete=false;
      reduction.diagnostics.evidence.journalIncomplete=true;
    }
  }
  return makeCollection(context,journal,reduction);
}

export function isMain(meta) {
  if(!process.argv[1])return false;
  try{return fs.realpathSync(fileURLToPath(meta))===fs.realpathSync(process.argv[1]);}catch{return false;}
}
export function runCLI(metric,factory) {
  const args=process.argv.slice(2);
  if((args.length!==2 && !(metric==='setup'&&args.length===3))||args[0]==='--help') {
    console.log(`Usage: node collect_${metric}_journal.mjs JOURNAL CONTEXT.json${metric==='setup'?' [RUN_RECORDS.json]':''}\nReads a retained local journal. Writes numeric diagnostics and a scorecard record with explicit evidence limits to ignored data/local/journals. No network, lamp access or dashboard replacement.`);
    process.exitCode=args[0]==='--help'?0:2;return;
  }
  try {
    const context=readContext(args[1],metric),result=collectJournal(args[0],context,factory,args[2]??null);
    const state=result.measurements.records[0].complete?'evidence attached; dashboard eligibility still applies':'headline remains unqualified';
    console.log(`Journal export; ${state}: ${path.relative(ROOT,writeCollection(result))}`);
  } catch {
    // Never echo filesystem errors, rejected lines, context contents or paths.
    console.error('Journal export refused: invalid, changed, oversized or unavailable local evidence.');
    process.exitCode=1;
  }
}
