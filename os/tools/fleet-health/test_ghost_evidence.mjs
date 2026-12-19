import assert from 'node:assert/strict';
import test from 'node:test';
import {createGhostReducer} from './ghost_journal.mjs';
import {validateGhostEvidence,createGhostEvidenceReducer} from './ghost_evidence.mjs';

// Synthetic data only. No journals, receipts, devices or network are opened.
const START=Date.parse('2026-11-29T00:00:00Z')*1000;
const HOUR=3_600_000_000, HASH='a'.repeat(64), RECEIPT='b'.repeat(64);
const CANARY='PRIVATE_GHOST_EVIDENCE_CANARY', PID=9876543210;
const window=(hours=9)=>({startUs:START,endUs:START+hours*HOUR});
const date=hours=>new Date((START+hours*HOUR)/1000).toISOString();
const face=(height='0.21')=>`lamp-eyes: someone at the lamp (face, ${height} of the picture tall)`;
const voice='lamp-eyes: someone at the lamp (voice)',nothing='lamp-eyes: someone at the lamp (nothing)';
const at=(seconds,message=face(),extra={})=>({atUs:START+seconds*1e6,unit:'lamp-eyes',message,...extra});
const covering=(start=0,end=9,extra={})=>({start:date(start),end:date(end),
  eyesActive:true,cameraActive:true,journalComplete:true,receiptSha256:RECEIPT,...extra});
const label=(start=0,end=9,extra={})=>({start:date(start),end:date(end),operatorConfirmedEmpty:true,
  lighting:'lit',emptyReceiptSha256:RECEIPT,lightingReceiptSha256:RECEIPT,coverage:[covering(start,end)],...extra});
const evidence=(windows=[label()])=>({schema:'lamp-scorecard-ghost-evidence/1',journalSha256:HASH,windows});
const stats=(inWindow=0,extra={})=>({sha256:HASH,unparsed:0,bootMarkers:0,clockReversals:0,
  unterminatedLines:0,messageLossNotices:0,unavailable:false,inWindow,...extra});
function reduce(raw=evidence(),entries=[],outer=window(),extra={}) {
  const reducer=createGhostEvidenceReducer(raw,outer);
  for(const entry of entries)reducer.entry(entry);
  return reducer.finish(stats(entries.length,extra));
}
function refused(raw,outer=window()) {
  assert.throws(()=>validateGhostEvidence(raw,outer),{message:'ghost_evidence_schema'});
}
function eligible(result,hours,events=0) {
  assert.equal(result.fields.method,'labelled_empty_room_episodes_v1');
  assert.equal(result.fields.durationSeconds,hours*3600);
  assert.equal(result.fields.events,events);
  assert.equal(result.fields.unknown,0);
  assert.equal(result.fields.complete,hours>0);
  assert.equal(result.diagnostics.evidence.hours.eligible,hours);
  const summed=result.fields.exposureWindows.reduce((sum,part)=>sum+(Date.parse(part.end)-Date.parse(part.start))/1000,0);
  assert.equal(summed,result.fields.durationSeconds);
}

test('optional evidence is absent only for null or undefined',()=>{
  assert.equal(validateGhostEvidence(null,window()),null);
  assert.equal(validateGhostEvidence(undefined,window()),null);
  for(const raw of [false,0,'',[],{}])refused(raw);
});

test('validation projects normalized dates and fresh closed objects',()=>{
  const raw=evidence();raw.windows[0].start='2026-11-29T00:00:00Z';
  const projected=validateGhostEvidence(raw,window());
  assert.deepEqual(projected,evidence());
  assert.notEqual(projected,raw);assert.notEqual(projected.windows,raw.windows);
  assert.notEqual(projected.windows[0].coverage[0],raw.windows[0].coverage[0]);
  raw.windows[0].coverage[0].cameraActive=false;
  assert.equal(projected.windows[0].coverage[0].cameraActive,true);
  eligible(reduce(projected),9);
});

test('every schema level rejects missing or unknown fields, symbols, inheritance and accessors',()=>{
  const targets=[raw=>raw,raw=>raw.windows[0],raw=>raw.windows[0].coverage[0]];
  for(const target of targets) {
    for(const edit of [value=>{value.private=CANARY;},value=>{value[Symbol(CANARY)]=true;},
      value=>{delete value[Object.keys(value)[0]];},
      value=>{Object.setPrototypeOf(value,{private:CANARY});},
      value=>{Object.defineProperty(value,Object.keys(value)[0],{enumerable:false});}]) {
      const raw=evidence();edit(target(raw));refused(raw);
    }
    let invoked=false;
    const raw=evidence(),object=target(raw);
    Object.defineProperty(object,Object.keys(object)[0],{enumerable:true,get(){invoked=true;throw new Error(CANARY);}});
    refused(raw);assert.equal(invoked,false);
  }
});

test('window and coverage arrays must be bounded dense plain arrays',()=>{
  for(const target of [raw=>raw.windows,raw=>raw.windows[0].coverage]) {
    for(const edit of [value=>{delete value[0];},value=>{value.private=CANARY;},
      value=>{Object.setPrototypeOf(value,{});},
      value=>{Object.defineProperty(value,'0',{get(){throw new Error(CANARY);}}); }]) {
      const raw=evidence();edit(target(raw));refused(raw);
    }
  }
  refused(evidence(Array.from({length:745},()=>label())));
  const raw=evidence();raw.windows[0].coverage=Array.from({length:1489},()=>covering());refused(raw);
  const many=(start,total)=>Array.from({length:total},(_,i)=>covering(start+i/3600,start+(i+1)/3600));
  refused(evidence([label(0,1,{coverage:many(0,744)}),label(1,2,{coverage:many(1,745)})]));
});

test('hashes, boolean attestations and lighting enum never accept free text or truthy values',()=>{
  const patches=[raw=>{raw.schema=CANARY;},raw=>{raw.journalSha256=CANARY;},
    raw=>{raw.windows[0].emptyReceiptSha256='A'.repeat(64);},
    raw=>{raw.windows[0].lightingReceiptSha256='b'.repeat(63);},
    raw=>{raw.windows[0].coverage[0].receiptSha256=`/private/${CANARY}`;},
    raw=>{raw.windows[0].operatorConfirmedEmpty='true';},raw=>{raw.windows[0].lighting='bright';},
    ...['eyesActive','cameraActive','journalComplete'].map(key=>raw=>{raw.windows[0].coverage[0][key]=1;})];
  for(const patch of patches){const raw=evidence();patch(raw);refused(raw);}
});

test('dates reject impossible calendars, offsets, rounding and inverted or out-of-scope intervals',()=>{
  const invalid=['2026-02-29T00:00:00Z','2026-11-31T00:00:00Z','2026-11-29T24:00:00Z',
    '2026-11-29T00:00:60Z','2026-11-29T00:00:00.000001Z','2026-11-29T07:00:00+07:00',
    '2026-11-29 00:00:00Z','1999-12-31T23:59:59Z','2100-01-01T00:00:00Z',CANARY];
  for(const start of invalid)refused(evidence([label(0,9,{start})]));
  refused(evidence([label(0,9,{end:date(0)})]));
  refused(evidence([label(-1,9)]));refused(evidence([label(0,10)]));
  for(const outer of [{startUs:START,endUs:START},{startUs:START+0.5,endUs:START+HOUR},
    {startUs:START,endUs:START+32*24*HOUR},{startUs:0,endUs:HOUR},
    {startUs:START,endUs:NaN},{startUs:START+1,endUs:START+HOUR}])refused(evidence(),outer);
});

test('labelled windows and coverage intervals are ordered and non-overlapping',()=>{
  for(const windows of [[label(0,5),label(4,9)],[label(5,9),label(0,5)],[label(),label()]])refused(evidence(windows));
  for(const coverage of [[covering(0,5),covering(4,9)],[covering(5,9),covering(0,5)],
    [covering(-1,9)],[covering(0,10)],[covering(0,0)]])refused(evidence([label(0,9,{coverage})]));
  eligible(reduce(evidence([label(0,4),label(4,9)])),9);
});

test('a positive nine-hour zero requires explicit empty, lit and full coverage attestations',()=>{
  const result=reduce();eligible(result,9);
  assert.deepEqual(result.fields.exposureWindows,[{start:date(0),end:date(9)}]);
  assert.equal(result.limits.independentVerification,false);
  assert.equal(result.limits.sourceReceiptsVerified,false);
  assert.equal(result.limits.journalSilenceProvesExposure,false);
  assert.deepEqual(result.diagnostics.evidence.hours,{labelled:9,eligible:9,unconfirmed:0,
    dark:0,unknownLight:0,coverageUnknown:0,healthUnknown:0});
});

test('separate confirmed lit windows accumulate nine hours without covering the gap',()=>{
  const result=reduce(evidence([label(0,4),label(8,13)]),[],window(13));eligible(result,9);
  assert.deepEqual(result.fields.exposureWindows,[{start:date(0),end:date(4)},{start:date(8),end:date(13)}]);
  assert.equal(result.diagnostics.evidence.unlabelledSeconds,4*3600);
});

test('hours begin at the labelled window start, even away from UTC hour boundaries',()=>{
  const result=reduce(evidence([label(0.5,9.5)]),[],window(10));eligible(result,9);
  assert.deepEqual(result.fields.exposureWindows,[{start:date(0.5),end:date(9.5)}]);
});

test('missing evidence preserves all journal-only diagnostics and never invents exposure',()=>{
  const entries=[at(0),at(60,voice),at(60,voice),at(70,'lamp-eyes: someone at the lamp (bad)'),
    at(80,'lamp-eyes: 100 frames, looked at 20, a face in 0')];
  const plain=createGhostReducer();entries.forEach(entry=>plain.entry(entry));
  for(const raw of [null,undefined]) {
    const reducer=createGhostEvidenceReducer(raw,window());entries.forEach(entry=>reducer.entry(entry));
    const result=reducer.finish();
    assert.deepEqual(result.diagnostics,plain.finish().diagnostics);
    assert.deepEqual(result.fields,plain.finish().fields);
    assert.equal(result.fields.durationSeconds,null);assert.equal(result.fields.complete,false);
  }
  assert.equal(reduce(null,[]).fields.durationSeconds,null);
});

test('dark and unknown-light hours stay excluded with their positive markers still visible',()=>{
  const raw=evidence([label(),label(9,10,{lighting:'dark'}),label(10,11,{lighting:'unknown'})]);
  const result=reduce(raw,[at(9*3600+1),at(10*3600+1,voice)],window(11));eligible(result,9);
  assert.equal(result.diagnostics.markers,2);assert.equal(result.diagnostics.clusters,2);
  assert.equal(result.diagnostics.evidence.hours.dark,1);assert.equal(result.diagnostics.evidence.hours.unknownLight,1);
  assert.deepEqual(result.diagnostics.evidence.markers,{confirmedEmpty:2,eligible:0,excluded:2,partial:0});
  for(const lighting of ['dark','unknown'])eligible(reduce(evidence([label(0,9,{lighting})])),0);
});

test('unconfirmed windows cannot supply exposure; absent windows do not imply empty rooms',()=>{
  const result=reduce(evidence([label(0,9,{operatorConfirmedEmpty:false})]),[at(0)]);eligible(result,0);
  assert.equal(result.diagnostics.evidence.hours.unconfirmed,9);
  assert.equal(result.diagnostics.evidence.markers.confirmedEmpty,0);
  const absent=reduce(evidence([]));eligible(absent,0);
  assert.equal(absent.diagnostics.evidence.unlabelledSeconds,9*3600);
});

test('a one-millisecond coverage gap excludes the whole affected hour',()=>{
  const first=covering(0,1),last=covering(1,9);last.start=new Date(START/1000+3600001).toISOString();
  const result=reduce(evidence([label(0,9,{coverage:[first,last]})]),[at(3601)]);eligible(result,8);
  assert.equal(result.diagnostics.evidence.coverage.gapHours,1);
  assert.equal(result.diagnostics.evidence.hours.coverageUnknown,1);
  assert.equal(result.diagnostics.markers,1);assert.equal(result.diagnostics.evidence.markers.excluded,1);
  assert.deepEqual(result.fields.exposureWindows,[{start:date(0),end:date(1)},{start:date(2),end:date(9)}]);
});

test('adjacent coverage receipts fully cover hours without implying a service restart',()=>{
  const result=reduce(evidence([label(0,9,{coverage:[covering(0,0.5),covering(0.5,5.5),covering(5.5,9)]})]));
  eligible(result,9);assert.equal(result.diagnostics.evidence.serviceTransitions,0);
});

test('inactive eyes, inactive camera and incomplete journal attestations each exclude the whole hour',()=>{
  for(const [flag,diagnostic] of [['eyesActive','eyesInactiveHours'],['cameraActive','cameraInactiveHours'],
    ['journalComplete','journalIncompleteHours']]) {
    const coverage=[covering(0,0.5),covering(0.5,1,{[flag]:false}),covering(1,9)];
    const result=reduce(evidence([label(0,9,{coverage})]));eligible(result,8);
    assert.equal(result.diagnostics.evidence.coverage[diagnostic],1);
    assert.equal(result.diagnostics.evidence.hours.coverageUnknown,1);
  }
  const result=reduce(evidence([label(0,9,{coverage:[]})]));eligible(result,0);
  assert.equal(result.diagnostics.evidence.coverage.gapHours,9);
});

test('trailing partial hours are explicit and cannot combine across labels',()=>{
  const result=reduce(evidence([label(0,4.5),label(5,9.5)]),[at(4.25*3600)],window(10));eligible(result,8);
  assert.equal(result.diagnostics.evidence.partialHourSeconds,3600);
  assert.equal(result.diagnostics.evidence.markers.partial,1);
  assert.equal(result.diagnostics.markers,1);
});

test('service stops invalidate all intervening hours, including the restart hour',()=>{
  const result=reduce(evidence(),[
    at(3601,'Stopping lamp-eyes.service - lampOS eyes (lamp-eyes)...',{unit:'systemd'}),
    at(7201),at(10801,'Started lamp-eyes.service - lampOS eyes (lamp-eyes).',{unit:'systemd'})
  ]);eligible(result,6);
  assert.equal(result.diagnostics.evidence.hours.healthUnknown,3);
  assert.equal(result.diagnostics.evidence.serviceTransitions,2);
  assert.equal(result.diagnostics.markers,1);
});

test('failed, exited, deactivated and restarting service messages cannot be ignored',()=>{
  const messages=["lamp-eyes.service: Failed with result 'exit-code'.",
    'lamp-eyes.service: Main process exited, code=killed, status=9/KILL',
    'lamp-eyes.service: Deactivated successfully.',
    'lamp-eyes.service: Scheduled restart job, restart counter is at 1.',
    'Starting lampOS eyes (lamp-eyes)...','Stopped lampOS eyes (lamp-eyes).',
    'Failed to start lamp-eyes.service - lampOS eyes (lamp-eyes).'];
  for(const message of messages) {
    const result=reduce(evidence(),[at(3601,message,{unit:'systemd'})]);eligible(result,1);
    assert.equal(result.diagnostics.evidence.hours.healthUnknown,8);
  }
});

test('camera failure persists until an explicit reopen, invalidating whole hours',()=>{
  const result=reduce(evidence(),[at(3601,`lamp-eyes: camera failed: ${CANARY}; closing it`),
    at(7201,'lamp-eyes: 100 frames, looked at 20, a face in 0'),
    at(14401,'lamp-eyes: camera open, 320 by 240, in 120 ms')]);eligible(result,5);
  assert.equal(result.diagnostics.evidence.hours.healthUnknown,4);
  assert.equal(result.diagnostics.evidence.cameraTransitions,2);
});

test('camera closes, failed opens, resets, ready and unknown camera transitions fail closed',()=>{
  const messages=['lamp-eyes: camera closed: not permitted',
    'lamp-eyes: camera closed for the voice\'s asked close; released: true',
    'lamp-eyes: camera 1234:abcd not opened: absent',
    'lamp-eyes: camera did not open: timeout',
    "lamp-eyes: camera's USB device port reset (1), as an unplug would; tried again in 2 s",
    'lamp-eyes: closing the camera to reopen it full size',
    'lamp-eyes: the frames reader let go: the camera is not permitted',
    'lamp-eyes: ready; the camera stays closed until it is permitted',
    'lamp-eyes: camera unexpected new transition'];
  for(const message of messages) {
    const result=reduce(evidence(),[at(3601,message)]);eligible(result,1);
    assert.equal(result.diagnostics.evidence.hours.healthUnknown,8);
  }
});

test('an observed start or camera open still excludes its own hour',()=>{
  for(const entry of [at(3600,'Started lamp-eyes.service - lampOS eyes (lamp-eyes).',{unit:'systemd'}),
    at(3600,'lamp-eyes: camera open, 320 by 240, in 120 ms')]) {
    const result=reduce(evidence(),[entry]);eligible(result,8);
    assert.equal(result.diagnostics.evidence.hours.healthUnknown,1);
  }
});

test('a numeric eyes PID change invalidates the uncertain restart interval without retaining PIDs',()=>{
  const result=reduce(evidence(),[at(3601,'ordinary',{pid:PID}),at(10801,'ordinary',{pid:PID-1})]);eligible(result,6);
  assert.equal(result.diagnostics.evidence.pidChanges,1);
  assert.equal(result.diagnostics.evidence.hours.healthUnknown,3);
  assert.ok(!JSON.stringify(result).includes(String(PID)));
});

test('ordinary face summaries and unrelated unit lifecycles do not alter coverage',()=>{
  eligible(reduce(evidence(),[at(0,'lamp-eyes: 100 frames, looked at 20, a face in 0'),
    at(1,'Stopped lamp-cloud.service - lamp cloud.',{unit:'systemd'}),
    at(2,'lamp-eyes.service: Consumed 1s CPU time.',{unit:'systemd'}),
    at(3,'lamp-eyes: camera failed: unrelated source',{unit:'lamp-cloud'})]),9);
});

test('a moved lamp names its eyes pai-eyes: markers, service, camera and PID changes count the same',()=>{
  const moved=entry=>({...entry,unit:entry.unit==='lamp-eyes'?'pai-eyes':entry.unit,
    message:entry.message.replaceAll('lamp-eyes','pai-eyes')});
  const runs=[
    [at(0),at(50,voice),at(100,nothing),at(160.000001)],
    [at(3601,'Stopping lamp-eyes.service - lampOS eyes (lamp-eyes)...',{unit:'systemd'}),
      at(7201),at(10801,'Started lamp-eyes.service - lampOS eyes (lamp-eyes).',{unit:'systemd'})],
    [at(3601,'lamp-eyes.service: Main process exited, code=killed, status=9/KILL',{unit:'systemd'})],
    [at(3601,'Starting lampOS eyes (lamp-eyes)...',{unit:'systemd'})],
    [at(3601,`lamp-eyes: camera failed: ${CANARY}; closing it`),at(14401,'lamp-eyes: camera open, 320 by 240, in 120 ms')],
    [at(3601,'lamp-eyes: ready; the camera stays closed until it is permitted')],
    [at(3601,'ordinary',{pid:PID}),at(10801,'ordinary',{pid:PID-1})]
  ];
  for(const entries of runs)assert.deepEqual(reduce(evidence(),entries.map(moved)),reduce(evidence(),entries));
  eligible(reduce(evidence(),runs[0].map(moved)),9,2);
  eligible(reduce(evidence(),runs[1].map(moved)),6);
  for(const index of [2,3,5])assert.equal(reduce(evidence(),runs[index].map(moved)).diagnostics.evidence.hours.healthUnknown,8);
  assert.equal(reduce(evidence(),runs[4].map(moved)).diagnostics.evidence.cameraTransitions,2);
  assert.equal(reduce(evidence(),runs[6].map(moved)).diagnostics.evidence.pidChanges,1);
});

test('rising markers merge transitively through sixty seconds, with a precise boundary',()=>{
  const result=reduce(evidence(),[at(0),at(50,voice),at(100,nothing),at(160.000001)]);eligible(result,9,2);
  assert.equal(result.diagnostics.evidence.markers.eligible,4);
  assert.equal(result.diagnostics.markers,4);
  assert.equal(reduce(evidence(),[at(0),at(60)]).fields.events,1);
});

test('episodes merge across contiguous labelled hours but never across an unobserved gap',()=>{
  for(const gap of [0,20/3600]) {
    const outer=window(9+gap),raw=evidence([label(0,4),label(4+gap,9+gap)]);
    const result=reduce(raw,[at(4*3600-10),at((4+gap)*3600+10)],outer);eligible(result,9,gap===0?1:2);
    assert.equal(result.fields.exposureWindows.length,gap===0?1:2);
  }
  const result=reduce(evidence(),[at(3590),at(3650)]);eligible(result,9,1);
  const gap=30/3600,raw=evidence([label(0,4),label(4+gap,9+gap)]);
  const edges=reduce(raw,[at(0,face(),{atUs:START+4*HOUR-10}),
    at(0,face(),{atUs:START+4*HOUR+30_000_010})],window(9+gap));
  eligible(edges,9,2);
});

test('same-time duplicate markers use kind and rounded height, never PID or other text',()=>{
  const entries=[at(0),at(0,face(),{pid:PID}),at(0,face('0.22')),at(0,voice),at(0,nothing),
    at(0,'unrelated'),at(0,voice),at(0,nothing),at(0,face('0.22'))];
  const result=reduce(evidence(),entries);eligible(result,9,1);
  assert.equal(result.diagnostics.duplicates,4);assert.equal(result.diagnostics.markers,4);
  assert.equal(result.diagnostics.evidence.markers.eligible,4);
});

test('every valid face height and both other causes have the journal reducer grammar',()=>{
  const entries=Array.from({length:101},(_,i)=>at(0,face((i/100).toFixed(2))));
  entries.push(at(0,voice),at(0,nothing),...entries.slice(0,10));
  const result=reduce(evidence(),entries);eligible(result,9,1);
  assert.equal(result.diagnostics.evidence.markers.eligible,103);
  assert.equal(result.diagnostics.markers,103);assert.equal(result.diagnostics.duplicates,10);
});

test('clock reversal in any unit blocks passing, including an old duplicate',()=>{
  for(const entries of [[at(2),at(1)],[at(2,'ordinary',{unit:'lamp-cloud'}),at(1,'ordinary',{unit:'lamp-cloud'})],
    [at(0),at(1),at(0),at(0)]]) {
    const result=reduce(evidence(),entries);
    assert.equal(result.fields.complete,false);assert.equal(result.fields.unknown,1);
    assert.equal(result.diagnostics.evidence.clockReversals,1);
  }
});

test('malformed marker logs cannot turn uncertain zero into passing zero',()=>{
  for(const message of [face('0.2'),face('1.01'),face('NaN'),voice+' extra',nothing+'\n',
    `lamp-eyes: someone at the lamp (${CANARY})`]) {
    const result=reduce(evidence(),[at(0,message)]);
    assert.equal(result.fields.complete,false);assert.equal(result.fields.unknown,1);
    assert.equal(result.diagnostics.malformedMarkers,1);
  }
});

test('incomplete parse, partial lines, clock, boot, unavailable and mismatched hash stats block passing',()=>{
  for(const patch of [{unparsed:1},{clockReversals:1},{bootMarkers:1},{unterminatedLines:1},{unavailable:true},{sha256:'c'.repeat(64)},
    {unterminatedLines:undefined},{unterminatedLines:2},
    {unparsed:undefined},{clockReversals:-1},{bootMarkers:NaN},{unavailable:'false'},{inWindow:1}]) {
    const result=reduce(evidence(),[],window(),patch);
    assert.equal(result.fields.complete,false);assert.equal(result.fields.unknown,1);
  }
  const reducer=createGhostEvidenceReducer(evidence(),window());
  assert.equal(reducer.finish().fields.complete,false);
  const bad=stats();Object.defineProperty(bad,'sha256',{get(){throw new Error(CANARY);}});
  assert.equal(reducer.finish(bad).fields.complete,false);
});

test('invalid timestamps, malformed entries and oversized messages fail closed',()=>{
  for(const entry of [null,{},at(0,null),at(0,face(),{atUs:NaN}),at(0,face(),{atUs:START+0.5}),
    at(0,'x'.repeat(256*1024+1)),at(-1),at(9*3600)]) {
    const result=reduce(evidence(),[entry]);
    assert.equal(result.fields.complete,false);assert.equal(result.fields.unknown,1);
  }
});

test('half-open evidence windows count their start and exclude their end',()=>{
  const raw=evidence([label(1,2)]),result=reduce(raw,[at(3600),at(7200)],window());eligible(result,1,1);
  assert.equal(result.diagnostics.markers,2);assert.equal(result.diagnostics.evidence.markers.excluded,1);
});

test('output never retains raw messages, paths, hostnames, PID values or private metadata',()=>{
  const reducer=createGhostEvidenceReducer(evidence(),window());
  const entry=at(0,face(),{host:CANARY,path:`/private/${CANARY}`,private:CANARY});
  Object.defineProperty(entry,'pid',{get(){throw new Error(CANARY);}});
  reducer.entry(entry);reducer.entry(at(1,`${CANARY} /private/${CANARY}`,{pid:PID}));
  const result=reducer.finish(stats(2,{hostname:CANARY,path:CANARY}));eligible(result,9,1);
  const encoded=JSON.stringify(result);
  for(const value of [CANARY,String(PID),'lamp-eyes:','/private/'])assert.ok(!encoded.includes(value));
  assert.deepEqual(Object.keys(result),['fields','diagnostics','limits']);
});

test('finish is a fresh snapshot and does not consume pending outage intervals',()=>{
  const raw=evidence(),reducer=createGhostEvidenceReducer(raw,window());
  raw.windows[0].operatorConfirmedEmpty=false;
  reducer.entry(at(3601,'lamp-eyes: camera failed: synthetic'));
  const before=reducer.finish(stats(1)),same=reducer.finish(stats(1));assert.deepEqual(before,same);
  before.fields.exposureWindows[0].end=CANARY;before.diagnostics.evidence.hours.eligible=999;
  assert.deepEqual(reducer.finish(stats(1)),same);
  reducer.entry(at(7201,'lamp-eyes: camera open, 320 by 240, in 120 ms'));
  const after=reducer.finish(stats(2));eligible(after,7);
  assert.equal(after.diagnostics.evidence.hours.healthUnknown,2);
});

test('31 days and 744 one-hour labels stay within the fixed bucket and output budget',()=>{
  const labels=Array.from({length:744},(_,i)=>label(i,i+1));
  const result=reduce(evidence(labels),[],window(744));eligible(result,744);
  assert.equal(result.fields.exposureWindows.length,1);
  assert.ok(JSON.stringify(result).length<2500);
});

test('long streams keep only bounded marker state and refuse further processing at the entry cap',()=>{
  const reducer=createGhostEvidenceReducer(evidence(),window()),entry=at(0);
  for(let i=0;i<2_000_000;i++)reducer.entry(entry);
  const result=reducer.finish(stats(2_000_000));eligible(result,9,1);
  assert.equal(result.diagnostics.markers,1);assert.equal(result.diagnostics.duplicates,1_999_999);
  assert.ok(JSON.stringify(result).length<2500);
  reducer.entry(entry);
  const capped=reducer.finish(stats(2_000_000));
  assert.equal(capped.diagnostics.evidence.entryLimitReached,true);
  assert.equal(capped.fields.complete,false);assert.equal(capped.fields.unknown,1);
  assert.equal(capped.diagnostics.markers,1);
});
