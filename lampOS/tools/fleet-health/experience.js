/* Closed aggregate measurements for the owner's eight experience rows.
 * Local validation is not independent verification of a producer's claims. */
(function (root) {
  'use strict';
  const SCHEMA = 'lamp-scorecard-measurements/1';
  const DAY = 86400000;
  const MAX_RECORDS = 8000;
  const definitions = Object.freeze([
    {id:'hey_lamp',title:'“Hey Lamp” works',unit:'percent',direction:'higher',method:'through_lamp_calls_300',cadence:'Every detector change and weekly',definition:'Detector-caught calls out of 300 labelled calls played through a lamp. Recorded microphone replay is labelled separately; this does not prove the full wake-and-answer path.',target:95},
    {id:'quiet',title:'Quiet when not called',unit:'per_hour',direction:'lower',method:'through_lamp_room_talk_1h',cadence:'Every detector change and weekly',definition:'False wakes per observed hour of non-addressed talk played through a lamp.',target:1},
    {id:'answers_right',title:'Answers right',unit:'percent',direction:'higher',method:'release_suite_behavior',cadence:'Every release',definition:'Release-test lines whose observed behavior matches the reference expectation. This does not grade semantic answer correctness.',target:95},
    {id:'answers_fast',title:'Answers fast',unit:'milliseconds',direction:'lower',method:'speech_end_to_first_sound',cadence:'Every release',definition:'Median time from the person’s speech ending to the first observed lamp sound in the release test.',target:1500},
    {id:'knows_you',title:'Knows you',unit:'percent',direction:'higher',method:'expected_known_desk_v1',cadence:'Nightly',definition:'Recognition under the provisional desk rule: working-hours face-check episodes with YuNet at least 0.85 are expected-known, except labelled strangers. This is not independent identity ground truth.',target:null,targetLabel:'≥ 90% day 1 · ≥ 85% day 7'},
    {id:'setup',title:'Setup works',unit:'percent',direction:'higher',method:'verified_setup_5m',cadence:'Nightly scripted run and every real setup',definition:'Setups verified complete within five minutes, with no silent failure, out of all started setups.',target:100},
    {id:'ghosts',title:'Never sees ghosts',unit:'per_12h',direction:'lower',method:'labelled_empty_room_episodes_v1',cadence:'Nightly',definition:'Rising presence markers during confirmed empty, lit windows, merging consecutive markers at most 60 seconds apart. Rate per twelve covered hours; eligible windows may add up.',target:0},
    {id:'ships',title:'Ships',unit:'promotions',direction:'higher',method:'stable_promotion',cadence:'Every working day',definition:'A successful stable-release promotion today. This is fleet release evidence, not proof of installation on a lamp.',target:1,targetLabel:'Every working day'}
  ].map(Object.freeze));
  const byId = Object.freeze(Object.fromEntries(definitions.map(row=>[row.id,row])));
  // The source owner explicitly supplied these two recorded-lamp protocols on
  // #8793. Keep their boundaries visible and distinct in comparison signatures.
  const replayMethods=Object.freeze({hey_lamp:'offline_replay_10w_bar0.9_v1',quiet:'simple_call_detector_lines_bar0.9_v1'});
  const methods = new Set(definitions.map(row=>row.method).concat([
    'endpoint_decision_to_speaker_write','played_clip_end_to_speaker_write',
    'offline_detector','offline_person_gate','recognition_prediction_only',
    'journal_setup_diagnostics_v1','journal_presence_markers_v1'
  ],Object.values(replayMethods)));
  const reasons = Object.freeze({
    no_data:'No measurement has been imported.',
    clock:'The source clock or measurement time is not verified.',
    future:'The measurement is dated in the future.',
    incomplete:'The latest run is incomplete or includes unknown outcomes.',
    method:'This evidence measures a different boundary from this row.',
    calls:'This row requires a complete 300-call test through a lamp.',
    talk:'This row requires one complete observed hour of non-addressed talk.',
    night:'Confirmed empty, lit windows need at least nine covered hours in total; the rate is normalized to twelve covered hours.',
    empty:'The measurement has no eligible opportunities.',
    exposure:'The observed duration is unknown; an event count alone cannot establish a rate.',
    day:'No promotion check has been recorded for today in the source timezone.',
    incomparable:'The lamps do not have matching known observation periods, methods, test cohorts or source conditions.',
    ambiguous:'Different current measurements have the same latest timestamp; the producer must disambiguate them.',
    medians:'Per-lamp medians cannot be averaged. A pooled sample or histogram is needed.'
  });
  const isObject = value => value!==null && typeof value==='object' && !Array.isArray(value);
  const finite = value => typeof value==='number' && Number.isFinite(value) && Math.abs(value)<=Number.MAX_SAFE_INTEGER;
  // Summing the complete record budget remains below Number.MAX_SAFE_INTEGER.
  const count = value => Number.isSafeInteger(value) && value>=0 && value<=1000000000;
  const token = value => typeof value==='string' && /^[A-Za-z0-9][A-Za-z0-9_.:+-]{0,159}$/.test(value);
  function fail(message) { throw new Error(`Scorecard measurements: ${message}`); }
  function keys(value, allowed) {
    if(!isObject(value))fail('expected an object.');
    for(const key of Reflect.ownKeys(value)) {
      const descriptor=Object.getOwnPropertyDescriptor(value,key);
      if(typeof key!=='string' || !allowed.includes(key) || !descriptor.enumerable || !('value'in descriptor))fail('unsupported field.');
    }
    for(const key of allowed)if(key in value && !Object.hasOwn(value,key))fail('inherited field.');
  }
  function time(value) {
    if(value===null)return null;
    if(typeof value!=='string' || !/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?Z$/.test(value))fail('timestamps must be UTC ISO dates or null.');
    const parsed=Date.parse(value);
    if(!Number.isFinite(parsed) || parsed<Date.UTC(2000,0,1) || parsed>=Date.UTC(2100,0,1) || new Date(parsed).toISOString().slice(0,19)!==value.slice(0,19))fail('invalid calendar time.');
    return value;
  }
  function source(value) {
    keys(value,['kind','sha256','reference']);
    if(!['wake_test','release_gate','nightly_export','setup_export','promotion_workflow','offline_eval'].includes(value.kind))fail('unknown source kind.');
    if(typeof value.sha256!=='string' || !/^[a-f0-9]{64}$/.test(value.sha256))fail('source SHA-256 required.');
    if(value.reference!==null && (typeof value.reference!=='string' || !/^https:\/\/github\.com\/autonomous-ai\/lampOS\/(?:issues\/\d+(?:#issuecomment-\d+)?|pull\/\d+(?:#issuecomment-\d+)?|actions\/runs\/\d+|commit\/[a-f0-9]{40})$/.test(value.reference)))fail('source reference must be a supported repository URL or null.');
    return {kind:value.kind,sha256:value.sha256,reference:value.reference};
  }
  function exposureWindows(value, start, end, seconds) {
    if(!start || !end || seconds===null || !Array.isArray(value) || value.length>744 ||
      Reflect.ownKeys(value).length!==value.length+1)fail('invalid exposure windows.');
    const result=[];let previous=Date.parse(start),durationMs=0;
    for(let index=0;index<value.length;index++) {
      const descriptor=Object.getOwnPropertyDescriptor(value,String(index));
      if(!descriptor || !descriptor.enumerable || !('value'in descriptor))fail('invalid exposure windows.');
      const window=descriptor.value;keys(window,['start','end']);
      const a=time(window.start),b=time(window.end),from=Date.parse(a),to=Date.parse(b);
      if(!a || !b || from<previous || from>=to || to>Date.parse(end))fail('invalid exposure windows.');
      durationMs+=to-from;previous=to;
      // Canonicalize adjacent segments so equivalent covered instants compare
      // equally across producers, without hiding any gap between them.
      const last=result[result.length-1];
      if(last && Date.parse(last.end)===from)last.end=new Date(to).toISOString();
      else result.push({start:new Date(from).toISOString(),end:new Date(to).toISOString()});
    }
    if(durationMs!==seconds*1000)fail('exposure windows do not match duration.');
    return Object.freeze(result.map(Object.freeze));
  }
  function calendarDay(at, timezone) {
    const parts=new Intl.DateTimeFormat('en-US',{timeZone:timezone,year:'numeric',month:'2-digit',day:'2-digit'}).formatToParts(new Date(at));
    const part=kind=>parts.find(x=>x.type===kind).value;
    return `${part('year')}-${part('month')}-${part('day')}`;
  }
  function validate(raw, lampIds) {
    if(raw==null)return {schema:SCHEMA,records:[]};
    keys(raw,['schema','records']);
    if(raw.schema!==SCHEMA || !Array.isArray(raw.records) || raw.records.length>MAX_RECORDS)fail('invalid schema or record budget.');
    if(Reflect.ownKeys(raw.records).length!==raw.records.length+1)fail('records must be a dense array without extra fields.');
    for(let index=0;index<raw.records.length;index++) {
      const descriptor=Object.getOwnPropertyDescriptor(raw.records,String(index));
      if(!descriptor || !descriptor.enumerable || !('value'in descriptor))fail('records must contain plain entries.');
    }
    const known=lampIds?new Set(lampIds):null, seen=new Map(), setupSources=new Set(), setupAttempts=new Set(), records=[];
    for(let index=0;index<raw.records.length;index++) {
      const value=raw.records[index];
      keys(value,['id','metric','lampId','sample','channel','measuredAt','windowStart','windowEnd','clockTrusted','complete','build','cohort','method','source','passed','opportunities','unknown','events','durationSeconds','exposureWindows','medianMs','sampleCount','day','timezone','ageBand','workingDay','attemptHashes']);
      if(!token(value.id) || typeof value.metric!=='string' || !Object.hasOwn(byId,value.metric) || !token(value.build) || !token(value.cohort) || !methods.has(value.method))fail('invalid identity, build, cohort or method.');
      if(typeof value.sample!=='boolean' || typeof value.complete!=='boolean' || typeof value.clockTrusted!=='boolean')fail('explicit sample, completion and clock flags required.');
      if(!['current','candidate'].includes(value.channel))fail('current or candidate channel required.');
      if(value.metric==='ships') { if(value.lampId!==null)fail('promotion evidence is fleet-wide.'); }
      else if(!token(value.lampId) || (known && !known.has(value.lampId)))fail('measurement lamp is absent from the imported inventory.');
      const measuredAt=time(value.measuredAt), windowStart=time(value.windowStart), windowEnd=time(value.windowEnd);
      if((windowStart===null)!==(windowEnd===null) || (windowStart && Date.parse(windowStart)>Date.parse(windowEnd)))fail('invalid observation window.');
      if(measuredAt && windowEnd && Date.parse(measuredAt)<Date.parse(windowEnd))fail('measurement precedes its observation window.');
      if(value.clockTrusted && !measuredAt)fail('a trusted measurement needs a measurement time.');
      const row={id:value.id,metric:value.metric,lampId:value.lampId,sample:value.sample,channel:value.channel,measuredAt,windowStart,windowEnd,clockTrusted:value.clockTrusted,complete:value.complete,build:value.build,cohort:value.cohort,method:value.method,source:source(value.source)};
      if(['hey_lamp','answers_right','knows_you','setup'].includes(row.metric)) {
        for(const key of ['passed','opportunities','unknown'])if(!count(value[key]))fail('ratio counts must be nonnegative safe integers.');
        if(value.passed+value.unknown>value.opportunities)fail('ratio counts do not conserve opportunities.');
        Object.assign(row,{passed:value.passed,opportunities:value.opportunities,unknown:value.unknown});
        if(row.metric==='setup' && Object.hasOwn(value,'attemptHashes')) {
          const hashes=value.attemptHashes;
          if(row.method!=='verified_setup_5m'||row.source.kind!=='setup_export'||!Array.isArray(hashes)||
            hashes.length!==value.opportunities||hashes.length>1000||Reflect.ownKeys(hashes).length!==hashes.length+1)fail('invalid setup attempt identities.');
          for(let index=0;index<hashes.length;index++) {
            const d=Object.getOwnPropertyDescriptor(hashes,String(index));
            if(!d||!d.enumerable||!('value'in d)||typeof d.value!=='string'||!/^[a-f0-9]{64}$/.test(d.value))fail('invalid setup attempt identities.');
          }
          if(new Set(hashes).size!==hashes.length)fail('duplicate setup attempt.');
          row.attemptHashes=Object.freeze([...hashes].sort());
        }

        if(row.metric==='knows_you') {
          if(!['day1','day7','other','unknown'].includes(value.ageBand))fail('recognition profile age band required.');
          row.ageBand=value.ageBand;
        }
      } else if(['quiet','ghosts'].includes(row.metric)) {
        if(!count(value.events) || (value.durationSeconds!==null && (!finite(value.durationSeconds) || value.durationSeconds<0 || value.durationSeconds>31*86400)) || !count(value.unknown))fail('invalid event/exposure counts.');
        Object.assign(row,{events:value.events,durationSeconds:value.durationSeconds,unknown:value.unknown});
        if(windowStart && value.durationSeconds!==null && value.durationSeconds>(Date.parse(windowEnd)-Date.parse(windowStart))/1000)fail('observed exposure exceeds its window.');
        if(row.metric==='ghosts' && Object.hasOwn(value,'exposureWindows'))row.exposureWindows=exposureWindows(value.exposureWindows,windowStart,windowEnd,value.durationSeconds);
      } else if(row.metric==='answers_fast') {
        if(!finite(value.medianMs) || value.medianMs<0 || value.medianMs>3600000 || !count(value.sampleCount) || !count(value.unknown))fail('invalid latency aggregate.');
        Object.assign(row,{medianMs:value.medianMs,sampleCount:value.sampleCount,unknown:value.unknown});
      } else {
        if(!count(value.events) || typeof value.day!=='string' || !/^\d{4}-\d{2}-\d{2}$/.test(value.day) || typeof value.timezone!=='string' || value.timezone.length>80)fail('invalid promotion day.');
        time(`${value.day}T00:00:00Z`);
        try { if(measuredAt && calendarDay(Date.parse(measuredAt),value.timezone)!==value.day)fail('promotion day does not match its source timezone.');
          calendarDay(0,value.timezone); } catch(_) { fail('invalid promotion timezone or day.'); }
        Object.assign(row,{events:value.events,day:value.day,timezone:value.timezone});
        if(value.workingDay!==null && typeof value.workingDay!=='boolean')fail('working-day status must be explicit or unknown.');
        row.workingDay=value.workingDay;
      }
      const applicable=new Set(Object.keys(row));
      for(const key of Object.keys(value))if(!applicable.has(key))fail('field is not applicable to this metric.');
      const identity=`${row.metric}|${row.lampId}|${row.id}`, encoded=JSON.stringify(row);
      if(seen.has(identity)) { if(seen.get(identity)!==encoded)fail('conflicting repeated measurement.'); continue; }
      if(row.metric==='setup') {
        // Source identity applies to legacy aggregates too; dropping optional
        // attempt hashes must not make a duplicate receipt count for a lamp.
        if(setupSources.has(row.source.sha256))fail('repeated setup source or attempt.');
        setupSources.add(row.source.sha256);
      }
      if(row.attemptHashes) {
        if(row.attemptHashes.some(hash=>setupAttempts.has(hash)))fail('repeated setup source or attempt.');
        if(setupAttempts.size+row.attemptHashes.length>100000)fail('setup attempt budget exceeded.');
        for(const hash of row.attemptHashes)setupAttempts.add(hash);
      }
      seen.set(identity,encoded);records.push(Object.freeze(row));
    }
    return {schema:SCHEMA,records:Object.freeze(records)};
  }
  function eligibility(record, definition, now) {
    if(!record.clockTrusted || !record.measuredAt)return 'clock';
    if(Date.parse(record.measuredAt)>now)return 'future';
    if(record.method!==definition.method && record.method!==replayMethods[record.metric])return 'method';
    const expectedSource={hey_lamp:'wake_test',quiet:'wake_test',answers_right:'release_gate',answers_fast:'release_gate',knows_you:'nightly_export',setup:'setup_export',ghosts:'nightly_export',ships:'promotion_workflow'};
    if(record.source.kind!==expectedSource[record.metric])return 'method';
    if(['quiet','ghosts'].includes(record.metric) && record.durationSeconds===null)return 'exposure';
    if(!record.complete || record.unknown>0)return 'incomplete';
    if(record.metric==='hey_lamp' && record.opportunities!==300)return 'calls';
    if(record.metric==='quiet' && record.durationSeconds<3600)return 'talk';
    if(record.metric==='ghosts' && (!record.windowStart || record.durationSeconds<9*3600 ||
      (!record.exposureWindows && record.durationSeconds!==(Date.parse(record.windowEnd)-Date.parse(record.windowStart))/1000)))return 'night';
    if('opportunities'in record && record.opportunities===0)return 'empty';
    if(record.metric==='answers_fast' && record.sampleCount===0)return 'empty';
    if(record.metric==='ships' && calendarDay(now,record.timezone)!==record.day)return 'day';
    return null;
  }
  function signature(row) { return `${row.method}|${row.cohort}|${row.sample}|${row.source.kind}|${row.ageBand||''}`; }
  function exposureSignature(row) {
    if(row.metric!=='ghosts')return '';
    const windows=row.exposureWindows||[{start:row.windowStart,end:row.windowEnd}];
    return JSON.stringify(windows.map(window=>[Date.parse(window.start),Date.parse(window.end)]));
  }
  function comparable(rows) {
    // Missing endpoints cannot establish a shared period. Known endpoints use
    // instants so supported UTC spellings with zero fractions compare equally.
    return rows.every(row=>row.windowStart!==null && row.windowEnd!==null) &&
      new Set(rows.map(signature)).size===1 &&
      new Set(rows.map(row=>`${Date.parse(row.windowStart)}|${Date.parse(row.windowEnd)}|${exposureSignature(row)}`)).size===1;
  }
  function combined(rows, definition, now) {
    if(!rows.length)return {value:null,reason:'no_data'};
    for(const row of rows) { const reason=eligibility(row,definition,now);if(reason)return {value:null,reason}; }
    if(rows.length>1 && !comparable(rows))return {value:null,reason:'incomparable'};
    if(definition.id==='answers_fast')return rows.length===1?{value:rows[0].medianMs,reason:null}:{value:null,reason:'medians'};
    if(definition.id==='ships')return {value:rows[0].events,reason:null};
    if(definition.unit==='percent')return {value:100*rows.reduce((s,r)=>s+r.passed,0)/rows.reduce((s,r)=>s+r.opportunities,0),reason:null};
    const seconds=definition.unit==='per_hour'?3600:43200;
    return {value:seconds*rows.reduce((s,r)=>s+r.events,0)/rows.reduce((s,r)=>s+r.durationSeconds,0),reason:null};
  }
  function evaluate(data, options={}) {
    const now=finite(options.now)?options.now:Date.now(),ids=new Set(options.lampIds||[]);
    const records=(data?.records||[]).filter(row=>(options.includeSamples || !row.sample) && (row.lampId===null || ids.has(row.lampId)));
    return definitions.map(definition=>{
      const stamp=row=>row.measuredAt===null?-Infinity:Date.parse(row.measuredAt);
      const history=records.filter(row=>row.metric===definition.id).sort((a,b)=>(stamp(b)-stamp(a)) || a.id.localeCompare(b.id));
      const candidates=history.filter(row=>row.channel==='current');
      const groups=new Map();
      for(const record of candidates) { const key=record.lampId||'fleet';if(!groups.has(key))groups.set(key,[]);groups.get(key).push(record); }
      const facts=record=>JSON.stringify({...record,id:null});
      const conflict=list=>list.length>1 && list.slice(1).some(record=>facts(record)!==facts(list[0]));
      const selected=[...groups.values()].map(list=>{
        let next=1;
        while(next<list.length && stamp(list[next])===stamp(list[0]))next++;
        const current=list.slice(0,next);
        let end=next+1;
        while(end<list.length && stamp(list[end])===stamp(list[next]))end++;
        const prior=list.slice(next,end);
        return {current,prior};
      });
      const latest=selected.map(group=>group.current[0]);
      const previous=selected.map(group=>group.prior[0]).filter(Boolean);
      const ambiguous=selected.some(group=>conflict(group.current));
      const priorAmbiguous=selected.some(group=>conflict(group.prior));
      const result=ambiguous?{value:null,reason:'ambiguous'}:combined(latest,definition,now);
      // Do not skip a conflicting nearest prior time to cherry-pick an older
      // comparison. Identical duplicates are one observation, never a trend.
      const prior=priorAmbiguous?{value:null,reason:'ambiguous'}:combined(previous,definition,definition.id==='ships' && previous[0]?.measuredAt?Date.parse(previous[0].measuredAt):now);
      const knownDates=latest.filter(row=>row.clockTrusted && row.measuredAt && Date.parse(row.measuredAt)<=now).map(row=>Date.parse(row.measuredAt));
      const measuredAt=knownDates.length===latest.length && latest.length?new Date(Math.min(...knownDates)).toISOString():null;
      const stale=measuredAt!==null && now-Date.parse(measuredAt)>7*DAY;
      const matched=previous.length===latest.length && latest.every((record,i)=>previous[i] && record.lampId===previous[i].lampId && signature(record)===signature(previous[i]) && Date.parse(record.measuredAt)>Date.parse(previous[i].measuredAt));
      const delta=matched && result.value!==null && prior.value!==null?result.value-prior.value:null;
      const trend=delta===null?'unavailable':delta===0?'unchanged':(delta>0)===(definition.direction==='higher')?'improved':'worsened';
      const bands=new Set(latest.map(row=>row.ageBand));
      const target=definition.id==='knows_you' && bands.size===1?({day1:90,day7:85}[latest[0]?.ageBand]??null):definition.target;
      const notDue=definition.id==='ships' && latest[0]?.workingDay===false;
      const calendarUnknown=definition.id==='ships' && latest[0]?.workingDay===null;
      const reportingLamps=latest.filter(row=>row.lampId!==null).length;
      const partial=definition.id!=='ships' && reportingLamps<ids.size;
      const meets=result.value!==null && target!==null && (definition.direction==='higher'?result.value>=target:result.value<=target);
      const status=result.value===null?'no_data':stale?'stale':notDue && !meets?'not_due':calendarUnknown && !meets?'measured':target===null?'measured':!meets?'below_target':partial?'partial':'met';
      const replay=latest.some(record=>record.method===replayMethods[record.metric]);
      return {...definition,target,...result,status,stale,partial,replay,measuredAt,latest,history,previous,trend,delta,
        reasonText:result.reason?reasons[result.reason]:null,reportingLamps,
        lampsInScope:ids.size,fleetWide:definition.id==='ships',targetState:target===null?'cohort_specific':'defined',sample:latest.some(row=>row.sample)};
    });
  }
  function owner(kr) {
    const id=kr.id;
    if(['conversation.call','conversation.wake_first','conversation.admission','perception.name','perception.speech','perception.recognition'].includes(id) || /(?:lamp-name|lamp-ears)\.service/.test(id))return 'hey_lamp';
    if(['conversation.quiet','conversation.group','conversation.reference_quiet','perception.speaker'].includes(id) || kr.objective==='proactivity')return 'quiet';
    if(['conversation.person_wait','conversation.software_wait','conversation.audio_continuity'].includes(id))return 'answers_fast';
    if(['perception.person','perception.activity','perception.false_positive'].includes(id))return 'ghosts';
    if(kr.objective==='perception' && !['perception.touch'].includes(id))return 'knows_you';
    if(kr.objective==='connections')return 'setup';
    if(['reliability','evaluation','control'].includes(kr.objective))return 'ships';
    return 'answers_right';
  }
  const api=Object.freeze({schema:SCHEMA,definitions,byId,validate,evaluate,owner,calendarDay});
  root.LampExperience=api;
  if(typeof module==='object' && module.exports)module.exports=api;
}(typeof window==='object'?window:globalThis));
