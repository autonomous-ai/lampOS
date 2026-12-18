// Optional, operator-attested exposure for row 7. No file or network access.
// This validates claims and binds their receipts; it does not verify receipts.
import {createGhostReducer,isEyes,eyesLine} from './ghost_journal.mjs';

const SCHEMA='lamp-scorecard-ghost-evidence/1';
const HOUR_US=3_600_000_000, MERGE_US=60_000_000;
const MAX_WINDOWS=744, MAX_COVERAGE=1488, MAX_ENTRIES=2_000_000;
const MAX_MESSAGE=256*1024, MAX_SPAN_US=31*24*HOUR_US;
const MIN_US=Date.UTC(2000,0,1)*1000, MAX_US=Date.UTC(2100,0,1)*1000;
const PREFIX='pai-eyes: someone at the lamp';
const FACE_PREFIX=`${PREFIX} (face, `, FACE_SUFFIX=' of the picture tall)';
const ISO=/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/;
const iso=us=>new Date(us/1000).toISOString();
const hash=value=>typeof value==='string'&&value.length===64&&/^[a-f0-9]{64}$/.test(value);
const count=value=>Number.isSafeInteger(value)&&value>=0&&value<=MAX_ENTRIES;
function requireThat(value) {if(!value)throw new Error('ghost_evidence_schema');}
function closed(value,keys) {
  requireThat(value!==null&&typeof value==='object'&&!Array.isArray(value));
  requireThat(Object.getPrototypeOf(value)===Object.prototype||Object.getPrototypeOf(value)===null);
  const own=Reflect.ownKeys(value);
  requireThat(own.length===keys.length);
  for(const key of own) {
    const descriptor=Object.getOwnPropertyDescriptor(value,key);
    requireThat(typeof key==='string'&&keys.includes(key)&&descriptor.enumerable&&'value'in descriptor);
  }
}
function array(value,limit) {
  requireThat(Array.isArray(value)&&value.length<=limit);
  requireThat(Object.getPrototypeOf(value)===Array.prototype);
  requireThat(Reflect.ownKeys(value).length===value.length+1);
  for(let index=0;index<value.length;index++) {
    const descriptor=Object.getOwnPropertyDescriptor(value,String(index));
    requireThat(descriptor&&descriptor.enumerable&&'value'in descriptor);
  }
}
function timestamp(value) {
  requireThat(typeof value==='string'&&value.length<=24&&ISO.test(value));
  const ms=Date.parse(value),us=ms*1000;
  requireThat(Number.isSafeInteger(us)&&us>=MIN_US&&us<MAX_US);
  requireThat(new Date(ms).toISOString().slice(0,19)===value.slice(0,19));
  return us;
}
function range(start,end,outer) {
  const startUs=timestamp(start),endUs=timestamp(end);
  requireThat(startUs<endUs&&startUs>=outer.startUs&&endUs<=outer.endUs);
  return {startUs,endUs};
}
function observationWindow(window) {
  // A scanner context may have other fields; only these numeric bounds enter
  // reducer state. Never copy that context into the evidence projection.
  const startUs=Object.getOwnPropertyDescriptor(window??{},'startUs')?.value;
  const endUs=Object.getOwnPropertyDescriptor(window??{},'endUs')?.value;
  requireThat(Number.isSafeInteger(startUs)&&Number.isSafeInteger(endUs));
  requireThat(startUs>=MIN_US&&endUs<MAX_US&&startUs<endUs&&endUs-startUs<=MAX_SPAN_US);
  requireThat(startUs%1000===0&&endUs%1000===0);
  return {startUs,endUs};
}

// Closed JSON schema (all properties required):
// {schema, journalSha256, windows:[{start, end, operatorConfirmedEmpty,
//   lighting: 'lit'|'dark'|'unknown', emptyReceiptSha256, lightingReceiptSha256,
//   coverage:[{start, end, eyesActive, cameraActive, journalComplete,
//     receiptSha256}]}]}
// Dates are UTC, millisecond-precision ISO instants. Arrays are ordered,
// disjoint half-open intervals; coverage stays inside its labelled window.
// Receipt hashes attest the entire interval, not just its endpoints. An
// omitted interval is a coverage gap, never evidence from journal silence.
export function validateGhostEvidence(raw,window) {
  const outer=observationWindow(window);
  if(raw===undefined||raw===null)return null;
  closed(raw,['schema','journalSha256','windows']);
  requireThat(raw.schema===SCHEMA&&hash(raw.journalSha256));
  array(raw.windows,MAX_WINDOWS);
  let previousEnd=outer.startUs,segments=0;
  const windows=raw.windows.map(value=>{
    closed(value,['start','end','operatorConfirmedEmpty','lighting','emptyReceiptSha256','lightingReceiptSha256','coverage']);
    const bounds=range(value.start,value.end,outer);
    requireThat(bounds.startUs>=previousEnd);previousEnd=bounds.endUs;
    requireThat(typeof value.operatorConfirmedEmpty==='boolean');
    requireThat(['lit','dark','unknown'].includes(value.lighting));
    requireThat(hash(value.emptyReceiptSha256)&&hash(value.lightingReceiptSha256));
    array(value.coverage,MAX_COVERAGE-segments);segments+=value.coverage.length;
    let coverageEnd=bounds.startUs;
    const coverage=value.coverage.map(part=>{
      closed(part,['start','end','eyesActive','cameraActive','journalComplete','receiptSha256']);
      const covered=range(part.start,part.end,bounds);
      requireThat(covered.startUs>=coverageEnd);coverageEnd=covered.endUs;
      for(const flag of ['eyesActive','cameraActive','journalComplete'])requireThat(typeof part[flag]==='boolean');
      requireThat(hash(part.receiptSha256));
      return {start:iso(covered.startUs),end:iso(covered.endUs),eyesActive:part.eyesActive,
        cameraActive:part.cameraActive,journalComplete:part.journalComplete,receiptSha256:part.receiptSha256};
    });
    return {start:iso(bounds.startUs),end:iso(bounds.endUs),operatorConfirmedEmpty:value.operatorConfirmedEmpty,
      lighting:value.lighting,emptyReceiptSha256:value.emptyReceiptSha256,
      lightingReceiptSha256:value.lightingReceiptSha256,coverage};
  });
  return {schema:SCHEMA,journalSha256:raw.journalSha256,windows};
}

// Keep this exact numeric grammar in step with ghost_journal.mjs. The latter
// remains the source of the unfiltered diagnostics, including malformed input.
function markerKey(message) {
  if(message===`${PREFIX} (voice)`)return 101;
  if(message===`${PREFIX} (nothing)`)return 102;
  if(message.length!==FACE_PREFIX.length+4+FACE_SUFFIX.length||
    !message.startsWith(FACE_PREFIX)||!message.endsWith(FACE_SUFFIX))return -1;
  const height=message.slice(FACE_PREFIX.length,FACE_PREFIX.length+4);
  return /^(?:0\.[0-9]{2}|1\.00)$/.test(height)?Math.round(Number(height)*100):-1;
}

// Only state transitions invalidate exposure. Ordinary frame/face summaries
// do not establish camera coverage. The strings below follow eyes/main.rs and
// systemd's unit lifecycle messages; broad camera-prefix fallbacks fail closed
// when an unrecognised camera transition is encountered. A lamp not yet moved to
// the new OS names the unit lamp-eyes: its lines read as pai-eyes' (eyesLine).
function transition(unit,message) {
  if(unit==='systemd'&&(/\b(?:pai|lamp)-eyes\.service\b/.test(message)||/lampOS eyes \((?:pai|lamp)-eyes\)/.test(message))) {
    if(/^Started /.test(message))return ['service',true];
    if(/^(?:Starting|Stopping|Stopped|Failed to start) /.test(message)||
      /: (?:Main process exited|Failed|Deactivated|Scheduled restart|Killing process|Watchdog|Start request)/.test(message))return ['service',false];
  }
  const said=eyesLine(unit,message);
  if(said===null)return null;
  if(said.startsWith('pai-eyes: ready;'))return ['ready',true];
  if(said.startsWith('pai-eyes: camera open,')||said.startsWith('pai-eyes: camera open again '))return ['camera',true];
  if(said.startsWith('pai-eyes: camera')||said.startsWith('pai-eyes: closing the camera')||
    said.startsWith('pai-eyes: the frames reader let go: the camera is not permitted')||
    said.startsWith('pai-eyes: a full look asked for with the camera shut')||
    said.startsWith('pai-eyes: the camera does not open')||
    said.startsWith('pai-eyes: the camera stopped giving pictures'))return ['camera',false];
  if(/^pai-eyes: (?:starting|stopping|stopped|exiting|fatal)\b/.test(said)||
    /^thread .* panicked at /.test(said))return ['service',false];
  return null;
}

function makeBuckets(evidence) {
  const buckets=[];
  for(const window of evidence?.windows??[]) {
    const startUs=timestamp(window.start),endUs=timestamp(window.end);
    const coverage=window.coverage.map(part=>({...part,startUs:timestamp(part.start),endUs:timestamp(part.end)}));
    let index=0;
    // Hour boundaries are explicit: one-hour buckets from each labelled
    // window's start. Never stitch two partial labelled hours into a full one.
    for(let at=startUs;at<endUs;at+=HOUR_US) {
      const end=Math.min(at+HOUR_US,endUs);
      while(index<coverage.length&&coverage[index].endUs<=at)index++;
      let cursor=at,gap=false,eyesInactive=false,cameraInactive=false,journalIncomplete=false;
      for(let next=index;next<coverage.length&&coverage[next].startUs<end;next++) {
        const part=coverage[next];
        if(part.startUs>cursor)gap=true;
        cursor=Math.max(cursor,part.endUs);
        eyesInactive||=!part.eyesActive;cameraInactive||=!part.cameraActive;journalIncomplete||=!part.journalComplete;
      }
      gap||=cursor<end;
      buckets.push({startUs:at,endUs:end,confirmed:window.operatorConfirmedEmpty,lighting:window.lighting,
        partial:end-at<HOUR_US,gap,eyesInactive,cameraInactive,journalIncomplete,
        markers:0,clusters:0,firstUs:null,lastUs:null});
    }
  }
  return buckets;
}

function journalQuality(stats,expectedHash,delivered) {
  const data=key=>stats&&typeof stats==='object'?Object.getOwnPropertyDescriptor(stats,key)?.value:undefined;
  const numbers=['unparsed','bootMarkers','clockReversals','inWindow','unterminatedLines','messageLossNotices'].map(data);
  const valid=numbers.every(count)&&numbers[4]<=1&&typeof data('unavailable')==='boolean'&&hash(data('sha256'));
  const sourceMatched=valid&&data('sha256')===expectedHash;
  const entriesMatched=valid&&data('inWindow')===delivered;
  return {valid,sourceMatched,entriesMatched,
    unparsed:count(numbers[0])?numbers[0]:null,bootMarkers:count(numbers[1])?numbers[1]:null,
    clockReversals:count(numbers[2])?numbers[2]:null,unterminatedLines:count(numbers[4])?numbers[4]:null,
    messageLossNotices:count(data('messageLossNotices'))?data('messageLossNotices'):null,
    unavailable:typeof data('unavailable')==='boolean'?data('unavailable'):null};
}

export function createGhostEvidenceReducer(raw,window) {
  const outer=observationWindow(window),evidence=validateGhostEvidence(raw,outer);
  const journal=createGhostReducer(),buckets=makeBuckets(evidence);
  // At most 744 full buckets plus 744 trailing partial buckets, independent
  // of journal length. Interval differences avoid scanning buckets per line.
  const disruptions=new Int32Array(buckets.length+1),keys=new Uint8Array(103);
  const down={service:null,camera:null};
  let delivered=0,invalidEntries=0,outOfWindowEntries=0,clockReversals=0,entryLimitReached=false;
  let previousAt=null,previousMarkerAt=null,previousPid=null,previousEyesAt=null;
  let serviceTransitions=0,cameraTransitions=0,pidChanges=0;
  function lowerBound(value,end) {
    let lo=0,hi=buckets.length;
    while(lo<hi) {
      const mid=(lo+hi)>>>1;
      if((end?buckets[mid].endUs:buckets[mid].startUs)<=value)lo=mid+1;
      else hi=mid;
    }
    return lo;
  }
  function disrupt(first,last) {
    const begin=lowerBound(Math.min(first,last),true),end=lowerBound(Math.max(first,last),false);
    if(begin<end){disruptions[begin]++;disruptions[end]--;}
  }
  function change(kind,active,atUs) {
    if(kind==='service')serviceTransitions++;else cameraTransitions++;
    if(active) {
      disrupt(down[kind]??atUs,atUs);down[kind]=null;
    } else {
      disrupt(atUs,atUs);down[kind]=down[kind]===null?atUs:Math.min(down[kind],atUs);
    }
  }
  function entry(value={}) {
    if(delivered>=MAX_ENTRIES){entryLimitReached=true;return;}
    delivered++;
    const {atUs,unit,message}=value??{};
    if(typeof message!=='string'||message.length>MAX_MESSAGE||typeof unit!=='string') {invalidEntries++;return;}
    if(!Number.isSafeInteger(atUs)||atUs<MIN_US||atUs>=MAX_US) {
      invalidEntries++;journal.entry({atUs,unit,message});return;
    }
    if(atUs<outer.startUs||atUs>=outer.endUs){outOfWindowEntries++;return;}
    journal.entry({atUs,unit,message});
    if(previousAt!==null&&atUs<previousAt)clockReversals++;
    previousAt=atUs;
    if(!evidence)return;
    // Only the previous numeric PID is needed to catch a restart whose unit
    // messages were omitted. It never leaves this closure, even in errors.
    // Accessors are ignored; private metadata is neither invoked nor copied.
    if(isEyes(unit)) {
      const pid=Object.getOwnPropertyDescriptor(value,'pid')?.value;
      if(Number.isSafeInteger(pid)&&pid>0&&pid<=9_999_999_999) {
        if(previousPid!==null&&pid!==previousPid) {pidChanges++;disrupt(previousEyesAt,atUs);}
        previousPid=pid;previousEyesAt=atUs;
      }
    }
    const event=transition(unit,message);
    if(event) {
      if(event[0]==='ready'){change('service',true,atUs);change('camera',false,atUs);}
      else change(event[0],event[1],atUs);
    }
    const said=eyesLine(unit,message);if(said===null)return;
    const key=markerKey(said);if(key<0)return;
    if(atUs===previousMarkerAt&&keys[key])return;
    if(atUs!==previousMarkerAt)keys.fill(0);
    keys[key]=1;previousMarkerAt=atUs;
    const index=lowerBound(atUs,true),bucket=buckets[index];
    if(!bucket||atUs<bucket.startUs)return;
    if(bucket.lastUs===null||atUs<bucket.lastUs||atUs-bucket.lastUs>MERGE_US)bucket.clusters++;
    if(bucket.firstUs===null)bucket.firstUs=atUs;
    bucket.lastUs=atUs;bucket.markers++;
  }
  function finish(journalStats) {
    const base=journal.finish();
    const limits={independentVerification:false,sourceReceiptsVerified:false,journalSilenceProvesExposure:false,
      hourBoundary:'labelled_window_start',partialHours:'excluded',maxWindows:MAX_WINDOWS,
      maxCoverageSegments:MAX_COVERAGE,maxEntries:MAX_ENTRIES,maxMessageCodeUnits:MAX_MESSAGE};
    if(!evidence)return {...base,limits};
    const quality=journalQuality(journalStats,evidence.journalSha256,delivered);
    const hours={labelled:0,eligible:0,unconfirmed:0,dark:0,unknownLight:0,coverageUnknown:0,healthUnknown:0};
    const coverage={gapHours:0,eyesInactiveHours:0,cameraInactiveHours:0,journalIncompleteHours:0};
    const markers={confirmedEmpty:0,eligible:0,excluded:0,partial:0};
    let labelledUs=0,partialUs=0,events=0,previousEligibleMarker=null,previousEligibleEnd=null,affected=0;
    const exposureWindows=[];
    for(let index=0;index<buckets.length;index++) {
      const bucket=buckets[index];affected+=disruptions[index];
      const {startUs,endUs}=bucket;labelledUs+=endUs-startUs;
      if(bucket.confirmed)markers.confirmedEmpty+=bucket.markers;
      if(bucket.partial){partialUs+=endUs-startUs;markers.partial+=bucket.markers;continue;}
      hours.labelled++;
      if(bucket.gap)coverage.gapHours++;
      if(bucket.eyesInactive)coverage.eyesInactiveHours++;
      if(bucket.cameraInactive)coverage.cameraInactiveHours++;
      if(bucket.journalIncomplete)coverage.journalIncompleteHours++;
      const pending=Object.values(down).some(at=>at!==null&&endUs>at);
      if(!bucket.confirmed){hours.unconfirmed++;continue;}
      if(bucket.lighting==='dark'){hours.dark++;continue;}
      if(bucket.lighting==='unknown'){hours.unknownLight++;continue;}
      if(bucket.gap||bucket.eyesInactive||bucket.cameraInactive||bucket.journalIncomplete){hours.coverageUnknown++;continue;}
      if(affected>0||pending){hours.healthUnknown++;continue;}
      hours.eligible++;markers.eligible+=bucket.markers;
      // Unknown time cannot bridge two observed episodes, even if the markers
      // are close. Adjacent eligible hours (including separate labels) can.
      if(previousEligibleEnd!==startUs)previousEligibleMarker=null;
      previousEligibleEnd=endUs;
      if(bucket.markers) {
        events+=bucket.clusters;
        if(previousEligibleMarker!==null&&bucket.firstUs>=previousEligibleMarker&&bucket.firstUs-previousEligibleMarker<=MERGE_US)events--;
        previousEligibleMarker=bucket.lastUs;
      }
      const start=iso(startUs),end=iso(endUs),last=exposureWindows.at(-1);
      if(last&&last.end===start)last.end=end;else exposureWindows.push({start,end});
    }
    markers.excluded=base.diagnostics.markers-markers.eligible;
    const complete=quality.valid&&quality.sourceMatched&&quality.entriesMatched&&
      quality.unparsed===0&&quality.bootMarkers===0&&quality.clockReversals===0&&quality.unterminatedLines===0&&quality.messageLossNotices===0&&quality.unavailable===false&&
      invalidEntries===0&&outOfWindowEntries===0&&clockReversals===0&&!entryLimitReached&&
      base.diagnostics.malformedMarkers===0&&base.diagnostics.invalidTimestamps===0&&base.diagnostics.counterState==='exact';
    return {fields:{method:'labelled_empty_room_episodes_v1',events,durationSeconds:hours.eligible*3600,
      exposureWindows,unknown:complete?0:1,complete:complete&&hours.eligible>0},
    diagnostics:{...base.diagnostics,evidence:{provided:true,labelledWindows:evidence.windows.length,
      labelledSeconds:labelledUs/1e6,unlabelledSeconds:(outer.endUs-outer.startUs-labelledUs)/1e6,
      partialHourSeconds:partialUs/1e6,hours,coverage,markers,serviceTransitions,cameraTransitions,pidChanges,
      invalidEntries,outOfWindowEntries,clockReversals,entryLimitReached,journalQuality:quality}},limits};
  }
  return {entry,finish};
}
