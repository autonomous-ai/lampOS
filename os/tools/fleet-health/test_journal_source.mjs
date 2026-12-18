import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {spawnSync} from 'node:child_process';
import {pathToFileURL} from 'node:url';
import test from 'node:test';
import Experience from './experience.js';
import {createSetupReducer} from './setup_journal.mjs';
import {createGhostReducer} from './ghost_journal.mjs';
import {
  ROOT,MAX_BYTES,MAX_LINE_BYTES,sha,stampUs,parseJournalLine,scanJournal,
  validateContext,readContext,makeCollection,writeCollection,collectJournal
} from './journal_source.mjs';

// Every input, path and canary below is generated. No retained lamp data is read.
const CANARY='PRIVATE_JOURNAL_CANARY_DO_NOT_COPY';
const HOST='PRIVATE-HOST-CANARY';
const PID='9876543210';
const START='2026-11-29T00:00:00.000Z';
const END='2026-11-29T00:00:10.000Z';
const START_US=Date.parse(START)*1000;
const WINDOW={startUs:START_US,endUs:Date.parse(END)*1000};
const sourceURL=pathToFileURL(path.join(ROOT,'journal_source.mjs')).href;
const ghostURL=pathToFileURL(path.join(ROOT,'ghost_journal.mjs')).href;
const contextValue=(metric,bytes,extra={})=>({
  schema:'lamp-scorecard-journal-context/1',metric,id:`synthetic-${metric}`,lampId:'synthetic-lamp',
  build:'synthetic-build',cohort:'synthetic-journal-v1',sample:true,channel:'current',
  windowStart:START,windowEnd:END,clockTrusted:true,sourceReference:null,journalSha256:sha(bytes),...extra
});
const short=(at,message,unit='lamp-voice')=>`${at} ${HOST} ${unit}[${PID}]: ${message}\n`;
const ack='lamp-cloud: onboarding.done: acked by the broker, at 1795910401000 kept';
const face='lamp-eyes: someone at the lamp (face, 0.21 of the picture tall)';

function directory(t) {
  const root=fs.mkdtempSync(path.join(os.tmpdir(),'journal-source-test-'));
  t.after(()=>fs.rmSync(root,{recursive:true,force:true}));
  return root;
}
function fixture(t,{metric='setup',bytes=short('2026-11-29T00:00:01.123456+0000',ack,'lamp-cloud'),extra={}}={}) {
  const root=directory(t),journalFile=path.join(root,`${CANARY}.journal`),contextFile=path.join(root,`${CANARY}.json`);
  fs.writeFileSync(journalFile,bytes);
  const raw=contextValue(metric,bytes,extra),contextBytes=JSON.stringify(raw)+'\n';
  fs.writeFileSync(contextFile,contextBytes);
  return {root,journalFile,contextFile,raw,contextBytes,bytes};
}
function collect(f) {
  const context=readContext(f.contextFile,f.raw.metric);
  return collectJournal(f.journalFile,context,f.raw.metric==='setup'?createSetupReducer:createGhostReducer);
}
function headline(collection) {
  const record=collection.measurements.records[0];
  return Experience.evaluate(collection.measurements,{now:Date.parse(record.measuredAt),lampIds:[record.lampId],includeSamples:true})
    .find(row=>row.id===record.metric);
}
function noPrivate(value) {
  const text=typeof value==='string'?value:JSON.stringify(value);
  for(const canary of [CANARY,HOST,PID,'lamp-cloud: onboarding.done','lamp-eyes: someone at the lamp'])assert.ok(!text.includes(canary));
}
function child(script,args=[],options={}) {
  return spawnSync(process.execPath,['--max-old-space-size=384',...script,...args],{
    encoding:'utf8',timeout:4000,maxBuffer:1024*1024,...options
  });
}

test('stampUs preserves microseconds and offsets, and refuses invalid calendar stamps',()=>{
  assert.equal(stampUs('2026-11-29T00:00:00.123456Z'),START_US+123456);
  assert.equal(stampUs('2026-11-29T07:00:00.123456+0700'),START_US+123456);
  assert.equal(stampUs('2026-11-29T07:00:00.123456+07:00'),START_US+123456);
  assert.equal(stampUs('2026-11-28T20:30:00.123456-0330'),START_US+123456);
  assert.equal(stampUs('2026-11-29T00:00:00.1Z'),START_US+100000);
  assert.equal(stampUs('2026-11-29T00:05:00.000001Z')-START_US,300000001);
  assert.equal(stampUs('2024-02-29T12:00:00Z'),Date.parse('2024-02-29T12:00:00Z')*1000);
  assert.ok(Number.isSafeInteger(stampUs('2099-12-31T23:59:59.999999Z')));
  for(const value of [null,17,'2026-02-29T00:00:00Z','2026-11-31T00:00:00Z','2026-11-29T24:00:00Z',
    '2026-11-29T00:00:60Z','2026-11-29T00:00:00.0000001Z','2026-11-29T00:00:00+2400',
    '2026-11-29T00:00:00+0760','2026-11-29 00:00:00Z','1999-12-31T23:59:59Z','2100-01-01T00:00:00Z']) {
    assert.equal(stampUs(value),null);
  }
});

test('short-iso-precise and journal JSON keep only transient entry fields',()=>{
  const message=`lamp-voice: ${CANARY}`;
  const parsed=parseJournalLine(short('2026-11-29T07:00:00.123456+0700',message).trimEnd());
  assert.deepEqual(parsed,{atUs:START_US+123456,unit:'lamp-voice',pid:Number(PID),message});
  const json=JSON.stringify({MESSAGE:message,__REALTIME_TIMESTAMP:String(START_US+123456),
    _SYSTEMD_UNIT:'lamp-eyes.service',_PID:PID,_HOSTNAME:HOST,private:CANARY});
  assert.deepEqual(parseJournalLine(json),{atUs:START_US+123456,unit:'lamp-eyes',pid:Number(PID),message});
  assert.deepEqual(parseJournalLine(JSON.stringify({MESSAGE:'synthetic',__REALTIME_TIMESTAMP:String(START_US),
    SYSLOG_IDENTIFIER:'lamp-cloud'})),{atUs:START_US,unit:'lamp-cloud',pid:null,message:'synthetic'});
  assert.equal(parseJournalLine(JSON.stringify({MESSAGE:'Stopped lamp-eyes.service',
    __REALTIME_TIMESTAMP:String(START_US),_SYSTEMD_UNIT:'init.scope',SYSLOG_IDENTIFIER:'systemd'})).unit,'systemd');
  assert.equal(parseJournalLine(short(START,'synthetic',CANARY).trimEnd()).unit,'other');
  for(const value of ['{','[]',JSON.stringify({MESSAGE:7,__REALTIME_TIMESTAMP:String(START_US)}),
    JSON.stringify({MESSAGE:'synthetic',__REALTIME_TIMESTAMP:START_US}),
    JSON.stringify({MESSAGE:'synthetic',__REALTIME_TIMESTAMP:'9999999999999999'}),CANARY])assert.equal(parseJournalLine(value),null);
});

test('scan uses a half-open microsecond window across both input formats',t=>{
  const messages=[
    short('2026-11-28T23:59:59.999999Z','before'),
    short('2026-11-29T00:00:00.000000Z','included-start'),
    JSON.stringify({MESSAGE:'included-end-minus-one',__REALTIME_TIMESTAMP:String(WINDOW.endUs-1),_SYSTEMD_UNIT:'lamp-eyes.service'})+'\n',
    short('2026-11-29T00:00:10.000000Z','excluded-end')
  ].join('');
  const f=fixture(t,{bytes:messages}),seen=[];
  const result=scanJournal(f.journalFile,WINDOW,row=>seen.push(row.message));
  assert.deepEqual(seen,['included-start','included-end-minus-one']);
  assert.equal(result.entries,4);assert.equal(result.inWindow,2);
  assert.equal(result.sha256,sha(messages));assert.equal(result.bytes,Buffer.byteLength(messages));
});

test('unparsed lines, boots, unavailable exports and clock reversals remain visible',t=>{
  const bytes='-- Journal begins at synthetic --\n-- No entries --\n'+`-- Boot ${'a'.repeat(32)} --\n${CANARY}\n`+
    short('2026-11-29T00:00:02.000000Z',ack,'lamp-cloud')+
    short('2026-11-29T00:00:01.000000Z',ack,'lamp-cloud');
  const f=fixture(t,{bytes});fs.writeFileSync(`${f.journalFile}.unavailable`,CANARY);
  const result=collect(f),journal=result.source.journal;
  assert.equal(journal.unparsed,1);assert.equal(journal.bootMarkers,1);
  assert.equal(journal.clockReversals,1);assert.equal(journal.unavailable,true);
  assert.equal(result.measurements.records[0].clockTrusted,false);
  assert.equal(headline(result).status,'no_data');noPrivate(result);
});

test('128 MiB file, 256 KiB line and 64 KiB context bounds fail closed',t=>{
  const f=fixture(t);
  const large=path.join(f.root,'sparse-large'),fd=fs.openSync(large,'wx');
  try {fs.ftruncateSync(fd,MAX_BYTES+1);}finally{fs.closeSync(fd);}
  assert.throws(()=>scanJournal(large,WINDOW,()=>{}),{message:'limit'});
  const lineFile=path.join(f.root,'line-limit');
  fs.writeFileSync(lineFile,'x'.repeat(MAX_LINE_BYTES)+'\n');
  assert.equal(scanJournal(lineFile,WINDOW,()=>{}).unparsed,1);
  fs.writeFileSync(lineFile,'x'.repeat(MAX_LINE_BYTES+1)+'\n');
  assert.throws(()=>scanJournal(lineFile,WINDOW,()=>{}),{message:'limit'});
  const exact=f.contextBytes+' '.repeat(65536-Buffer.byteLength(f.contextBytes));
  fs.writeFileSync(f.contextFile,exact);assert.equal(readContext(f.contextFile,'setup').sha256,sha(exact));
  fs.appendFileSync(f.contextFile,' ');
  assert.throws(()=>readContext(f.contextFile,'setup'),{message:'limit'});
});

test('malformed UTF-8 is refused for journals and context',t=>{
  const f=fixture(t),invalid=Buffer.from([0x66,0x80,0x6f,0x0a]);
  fs.writeFileSync(f.journalFile,invalid);
  assert.throws(()=>scanJournal(f.journalFile,WINDOW,()=>{}),{message:'encoding'});
  fs.writeFileSync(f.contextFile,invalid);
  assert.throws(()=>readContext(f.contextFile,'setup'),{message:'schema'});
});

test('a journal changed during scanning is rejected instead of hashing a mixed observation',t=>{
  const f=fixture(t);let changed=false;
  assert.throws(()=>scanJournal(f.journalFile,WINDOW,()=>{
    if(!changed){changed=true;fs.appendFileSync(f.journalFile,`${CANARY}\n`);}
  }),{message:'input_changed'});
  assert.equal(changed,true);
});

test('FIFO inputs are refused without waiting for a writer',t=>{
  const root=directory(t),fifo=path.join(root,'synthetic-fifo');
  const made=spawnSync('mkfifo',[fifo],{encoding:'utf8',timeout:2000});
  assert.equal(made.status,0);
  for(const operation of ['scanJournal','readContext']) {
    const code=`import {scanJournal,readContext} from ${JSON.stringify(sourceURL)};`+
      `try { ${operation==='scanJournal'?'scanJournal(process.argv[1],{startUs:0,endUs:1},()=>{})':'readContext(process.argv[1],"setup")'}; process.exitCode=2; }`+
      `catch { process.stdout.write('refused'); }`;
    const run=child(['--input-type=module','-e',code],[fifo],{timeout:1500});
    assert.equal(run.error,undefined);assert.equal(run.status,0);assert.equal(run.stdout,'refused');
  }
});

test('metadata is closed, rejects accessors without invocation, and binds provenance hashes',t=>{
  const f=fixture(t),context=readContext(f.contextFile,'setup');
  assert.equal(context.sha256,sha(f.contextBytes));
  for(const patch of [{private:CANARY},{metric:'ghosts'},{sourceReference:`https://example.invalid/${CANARY}`},
    {windowStart:'2026-11-29T00:00:00.000001Z'},{windowEnd:START},{journalSha256:CANARY}]) {
    assert.throws(()=>validateContext({...f.raw,...patch},'setup'),{message:'schema'});
  }
  let invoked=false;
  const accessor={...f.raw};Object.defineProperty(accessor,'id',{enumerable:true,get(){invoked=true;throw new Error(CANARY);}});
  assert.throws(()=>validateContext(accessor,'setup'),{message:'schema'});assert.equal(invoked,false);
  const symbol={...f.raw,[Symbol(CANARY)]:1};assert.throws(()=>validateContext(symbol,'setup'),{message:'schema'});
  const result=collect(f),record=result.measurements.records[0];
  assert.equal(result.source.contextSha256,sha(f.contextBytes));
  assert.equal(result.source.journal.sha256,sha(f.bytes));
  assert.equal(result.source.codeSha256,sha(Buffer.concat(['journal_source.mjs','setup_journal.mjs','ghost_evidence.mjs','setup_evidence.mjs','experience.js'].map(name=>fs.readFileSync(path.join(ROOT,name))))));
  assert.equal(record.source.sha256,sha(result.sourceBytes));
  const wrong={...context,value:{...context.value,journalSha256:'f'.repeat(64)}};
  assert.throws(()=>makeCollection(wrong,result.source.journal,createSetupReducer().finish()),{message:'source_mismatch'});
  noPrivate(result);
});

test('both reducers remain ineligible with broker done, presence, or an empty twelve-hour night',t=>{
  const samples=[
    {metric:'setup',bytes:short('2026-11-29T00:00:01.000000Z',ack,'lamp-cloud')},
    {metric:'ghosts',bytes:short('2026-11-29T00:00:01.000000Z',face,'lamp-eyes')},
    {metric:'ghosts',bytes:'-- No entries --\n',extra:{windowEnd:'2026-11-29T12:00:00.000Z'}},
    {metric:'setup',bytes:''}
  ];
  for(const sample of samples) {
    const result=collect(fixture(t,sample)),record=result.measurements.records[0],row=headline(result);
    assert.equal(record.complete,false);assert.equal(row.status,'no_data');assert.equal(row.value,null);
    assert.deepEqual(result.source.limits,{independentVerification:false,continuousExposure:false,completeOpportunityCensus:false});
    if(sample.metric==='ghosts')assert.equal(record.durationSeconds,null);
    else {assert.equal(record.passed,0);assert.equal(record.opportunities,0);}
    noPrivate(result);
  }
});

function ghostEvidence(bytes,{start=START,end='2026-11-29T09:00:00.000Z',lighting='lit'}={}) {
  return {schema:'lamp-scorecard-ghost-evidence/1',journalSha256:sha(bytes),windows:[{
    start,end,operatorConfirmedEmpty:true,lighting,emptyReceiptSha256:'a'.repeat(64),lightingReceiptSha256:'b'.repeat(64),
    coverage:[{start,end,eyesActive:true,cameraActive:true,journalComplete:true,receiptSha256:'c'.repeat(64)}]
  }]};
}
test('bound lit coverage reaches the ghost target, while dark and unparsed windows do not',t=>{
  const bytes='',end='2026-11-29T09:00:00.000Z';
  const f=fixture(t,{metric:'ghosts',bytes,extra:{windowEnd:end,evidence:ghostEvidence(bytes)}});
  const result=collect(f),record=result.measurements.records[0];
  assert.equal(record.durationSeconds,9*3600);assert.equal(record.events,0);
  assert.equal(record.method,'labelled_empty_room_episodes_v1');assert.equal(headline(result).status,'met');
  assert.deepEqual(record.exposureWindows,[{start:START,end}]);
  assert.equal(result.source.limits.independentVerification,false);
  assert.equal(writeCollection(result,f.root),writeCollection(collect(f),f.root));noPrivate(result);
  for(const lighting of ['dark','unknown']) {
    const dark=collect(fixture(t,{metric:'ghosts',bytes,extra:{windowEnd:end,evidence:ghostEvidence(bytes,{lighting})}}));
    assert.equal(headline(dark).value,null);assert.notEqual(headline(dark).status,'met');
  }
  const bad=CANARY+'\n';
  const incomplete=collect(fixture(t,{metric:'ghosts',bytes:bad,extra:{windowEnd:end,evidence:ghostEvidence(bad)}}));
  assert.equal(headline(incomplete).value,null);noPrivate(incomplete);
  assert.throws(()=>validateContext({...f.raw,evidence:{...f.raw.evidence,journalSha256:'d'.repeat(64)}},'ghosts'),/source_mismatch/);
});
test('a partial final line cannot establish a complete observation',t=>{
  const bytes=short('2026-11-29T00:00:01.000000Z',face,'lamp-eyes').trimEnd();
  const f=fixture(t,{metric:'ghosts',bytes,extra:{windowEnd:'2026-11-29T09:00:00.000Z',evidence:ghostEvidence(bytes)}});
  const result=collect(f);
  assert.equal(result.source.journal.unterminatedLines,1);assert.equal(headline(result).value,null);
});
test('raw journal text, hostnames, errors and PIDs never reach collection artifacts',t=>{
  const bytes=short('2026-11-29T00:00:01.000000Z',`lamp-voice: onboarding: setup_step step touch outcome skipped: refused (${CANARY} /private/synthetic/person)`)+
    short('2026-11-29T00:00:02.000000Z',`lamp-cloud: onboarding.done: acked by the broker, at 1795910401000 not kept (${CANARY}): said again after a restart`,'lamp-cloud')+
    JSON.stringify({MESSAGE:CANARY,_HOSTNAME:HOST,_PID:PID,__REALTIME_TIMESTAMP:String(START_US+3000000),SYSLOG_IDENTIFIER:'lamp-eyes'})+'\n';
  const f=fixture(t,{bytes}),result=collect(f),output=writeCollection(result,f.root);
  noPrivate(result);noPrivate(fs.readFileSync(output,'utf8'));
  noPrivate(fs.readFileSync(path.join(path.dirname(output),'source.json'),'utf8'));
  assert.equal(result.source.diagnostics.toolRefused,1);assert.equal(result.source.diagnostics.cloudDoneAcked,1);
});

test('a moved lamp logs as pai-*: its parts are read and counted as a lamp not yet moved',t=>{
  const lines=name=>short('2026-11-29T00:00:01.000000Z',`${name}-voice: onboarding: setup_step step touch outcome skipped: noted`,`${name}-voice`)+
    short('2026-11-29T00:00:02.000000Z',`${name}-cloud: onboarding.done: acked by the broker, at 1795910401000 kept`,`${name}-cloud`)+
    JSON.stringify({MESSAGE:`${name}-eyes: required-face Admitted { at_us: 5 }`,__REALTIME_TIMESTAMP:String(START_US+3000000),
      _SYSTEMD_UNIT:`${name}-eyes.service`})+'\n';
  const moved=collect(fixture(t,{bytes:lines('pai')})).source.diagnostics;
  assert.deepEqual(moved,collect(fixture(t,{bytes:lines('lamp')})).source.diagnostics);
  assert.equal(moved.toolNoted,1);assert.equal(moved.cloudDoneAcked,1);assert.equal(moved.faceAdmitted,1);
  assert.equal(parseJournalLine(short(START,'synthetic','pai-skills').trimEnd()).unit,'pai-skills');
});

test('atomic output rolls back a second-file write failure and supports an identical retry',t=>{
  const f=fixture(t),result=collect(f),open=fs.openSync,write=fs.writeFileSync;
  const measurementFDs=new Set();let injected=false;
  fs.openSync=function(name,...args) {
    const fd=open.call(fs,name,...args);
    if(typeof name==='string'&&path.basename(name)==='measurements.json')measurementFDs.add(fd);
    return fd;
  };
  fs.writeFileSync=function(file,...args) {
    if(measurementFDs.has(file)){injected=true;throw new Error('synthetic_write_failure');}
    return write.call(fs,file,...args);
  };
  try {assert.throws(()=>writeCollection(result,f.root),{message:'synthetic_write_failure'});}
  finally {fs.openSync=open;fs.writeFileSync=write;}
  assert.equal(injected,true);
  const journals=path.join(f.root,'data','local','journals');
  assert.deepEqual(fs.readdirSync(journals),[]);
  const first=writeCollection(result,f.root),before=fs.statSync(first);
  assert.equal(writeCollection(result,f.root),first);
  assert.equal(fs.statSync(first).mtimeMs,before.mtimeMs);
  assert.equal(fs.statSync(path.dirname(first)).mode&0o777,0o700);
  assert.equal(fs.statSync(first).mode&0o777,0o600);
  assert.equal(fs.statSync(path.join(path.dirname(first),'source.json')).mode&0o777,0o600);
  assert.equal(fs.readdirSync(journals).length,1);
});

test('symlink input, output roots, directory components and artifact files are refused',t=>{
  const f=fixture(t),result=collect(f);
  const inputAlias=path.join(f.root,'input-alias');fs.symlinkSync(f.journalFile,inputAlias);
  assert.throws(()=>scanJournal(inputAlias,WINDOW,()=>{}));
  const contextAlias=path.join(f.root,'context-alias');fs.symlinkSync(f.contextFile,contextAlias);
  assert.throws(()=>readContext(contextAlias,'setup'));
  const target=path.join(f.root,'target');fs.mkdirSync(target);
  const rootAlias=path.join(f.root,'root-alias');fs.symlinkSync(target,rootAlias);
  assert.throws(()=>writeCollection(result,rootAlias),{message:'output'});
  assert.deepEqual(fs.readdirSync(target),[]);
  const componentRoot=path.join(f.root,'component-root');fs.mkdirSync(componentRoot);fs.symlinkSync(target,path.join(componentRoot,'data'));
  assert.throws(()=>writeCollection(result,componentRoot),{message:'output'});
  assert.deepEqual(fs.readdirSync(target),[]);
  const output=writeCollection(result,f.root),source=path.join(path.dirname(output),'source.json');
  const other=path.join(f.root,'private-target');fs.writeFileSync(other,CANARY);
  fs.unlinkSync(source);fs.symlinkSync(other,source);
  assert.throws(()=>writeCollection(result,f.root),{message:'output'});assert.equal(fs.readFileSync(other,'utf8'),CANARY);
});

test('CLI and filesystem aliases print relative safe output or a content-free refusal',t=>{
  const f=fixture(t),app=path.join(f.root,'synthetic-app');fs.mkdirSync(app);
  for(const name of ['journal_source.mjs','setup_journal.mjs','ghost_journal.mjs','ghost_evidence.mjs','setup_evidence.mjs','experience.js','collect_setup_journal.mjs','collect_ghosts_journal.mjs']) {
    fs.copyFileSync(path.join(ROOT,name),path.join(app,name));
  }
  const main=path.join(app,'collect_setup_journal.mjs'),alias=path.join(app,'alias.mjs');fs.symlinkSync(main,alias);
  for(const script of [main,alias]) {
    const run=child([script],[f.journalFile,f.contextFile]);
    assert.equal(run.error,undefined);assert.equal(run.status,0);assert.equal(run.stderr,'');
    assert.match(run.stdout,/headline remains unqualified: data\/local\/journals\//);
    noPrivate(run.stdout);assert.ok(!run.stdout.includes(f.root));
  }
  const badContext=path.join(f.root,`${CANARY}-bad-context`);fs.writeFileSync(badContext,JSON.stringify({...f.raw,private:CANARY}));
  for(const script of [main,alias,path.join(app,'collect_ghosts_journal.mjs')]) {
    for(const args of [[f.journalFile,badContext],[path.join(f.root,`${CANARY}-missing`),f.contextFile]]) {
      const run=child([script],args);
      assert.equal(run.error,undefined);assert.equal(run.status,1);assert.equal(run.stdout,'');
      assert.equal(run.stderr,'Journal export refused: invalid, changed, oversized or unavailable local evidence.\n');
      noPrivate(run.stderr);
    }
  }
});

test('a generated stream above 10 MiB scans within five seconds under a 384 MiB heap',t=>{
  const root=directory(t),filename=path.join(root,'synthetic-throughput.journal');
  const row=short('2026-11-29T00:00:01.123456+0000',face,'lamp-eyes');
  const block=Buffer.from(row.repeat(4096)),fd=fs.openSync(filename,'wx');let bytes=0;
  try {while(bytes<12*1024*1024)bytes+=fs.writeSync(fd,block);}finally{fs.closeSync(fd);}
  const code=`import {scanJournal} from ${JSON.stringify(sourceURL)}; import {createGhostReducer} from ${JSON.stringify(ghostURL)};`+
    `const r=createGhostReducer(),start=performance.now();const scan=scanJournal(process.argv[1],${JSON.stringify(WINDOW)},row=>r.entry(row));`+
    `process.stdout.write(JSON.stringify({bytes:scan.bytes,ms:performance.now()-start,entries:scan.entries,heapCap:process.execArgv.includes('--max-old-space-size=384')}));`;
  const run=child(['--input-type=module','-e',code],[filename],{timeout:8000});
  assert.equal(run.error,undefined);assert.equal(run.status,0);assert.equal(run.stderr,'');
  const measured=JSON.parse(run.stdout);
  assert.equal(measured.bytes,bytes);assert.ok(measured.bytes>10*1024*1024);assert.equal(measured.heapCap,true);
  assert.equal(measured.entries,bytes/Buffer.byteLength(row));assert.ok(measured.ms<5000);
  t.diagnostic(`Streaming scan: ${measured.bytes} bytes, ${measured.ms.toFixed(1)} ms, 384 MiB heap cap.`);
});

test('JSON boot changes invalidate coverage without retaining boot identities',t=>{
  const bootA='1'.repeat(32),bootB='2'.repeat(32);
  const bytes=[bootA,bootB].map((boot,index)=>JSON.stringify({MESSAGE:'synthetic status',
    __REALTIME_TIMESTAMP:String(START_US+index*1_000_000),_SYSTEMD_UNIT:'lamp-eyes.service',_PID:'1',_BOOT_ID:boot})).join('\n')+'\n';
  const result=collect(fixture(t,{metric:'ghosts',bytes,extra:{windowEnd:'2026-11-29T09:00:00.000Z',evidence:ghostEvidence(bytes)}}));
  assert.equal(result.source.journal.bootMarkers,1);assert.equal(headline(result).value,null);
  assert.ok(!JSON.stringify(result).includes(bootA));assert.ok(!JSON.stringify(result).includes(bootB));
});
test('journal suppression notices invalidate a claimed complete zero',t=>{
  for(const json of [false,true]) {
    const message='Suppressed 1000 messages from /system.slice/lamp-eyes.service';
    const bytes=json?JSON.stringify({MESSAGE:message,__REALTIME_TIMESTAMP:String(START_US+1_000_000),
      _SYSTEMD_UNIT:'systemd-journald.service',SYSLOG_IDENTIFIER:'systemd-journald'})+'\n':
      short('2026-11-29T00:00:01.000000Z',message,'systemd-journald');
    const result=collect(fixture(t,{metric:'ghosts',bytes,extra:{windowEnd:'2026-11-29T09:00:00.000Z',evidence:ghostEvidence(bytes)}}));
    assert.equal(result.source.journal.messageLossNotices,1);assert.equal(headline(result).value,null);
    assert.ok(!JSON.stringify(result).includes('/system.slice'));
  }
});
