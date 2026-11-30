/* Closed aggregate measurements for eight experience rows and diagnostics.
 * Local validation is not independent verification of a producer's claims. */
(function (root) {
  'use strict';
  const SCHEMA = 'lamp-scorecard-measurements/1';
  const DAY = 86400000;
  const limits = Object.freeze({records:8000,count:1000000000,durationSeconds:2678400,
    medianMs:3600000,exposureWindows:744,setupAttemptsPerRecord:1000,setupAttempts:100000,
    timezoneLength:80,firstYear:2000,lastYear:2099,staleDays:7,numericMagnitude:Number.MAX_SAFE_INTEGER});
  const patterns = Object.freeze({token:'^[A-Za-z0-9][A-Za-z0-9_.:+-]{0,159}$',
    timestamp:'^\\d{4}-\\d{2}-\\d{2}T\\d{2}:\\d{2}:\\d{2}(?:\\.\\d{1,3})?Z$',sha256:'^[a-f0-9]{64}$',
    reference:'^https://github\\.com/autonomous-ai/lampOS/(?:issues/\\d+(?:#issuecomment-\\d+)?|pull/\\d+(?:#issuecomment-\\d+)?|actions/runs/\\d+|commit/[a-f0-9]{40})$'});
  const expressions=Object.fromEntries(Object.entries(patterns).map(([key,value])=>[key,new RegExp(value)]));
  const matches = (kind,value) => typeof value==='string' && expressions[kind].test(value);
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
  // These rows have no target, direction or qualification boundary. Keep them
  // outside definitions so no diagnostic can enter the eight headline paths.
  const diagnosticDefinitions = Object.freeze([
    {id:'cut_ins',title:'Cut-ins',boundary:'Distinct journal records of explicit second/provider cut-in notes; not acoustic overlap or unique interruptions.'},
    {id:'stops',title:'Stops',boundary:'Distinct second-route journal records classifying a spoken stop over the answer; physical stops and just-after or quiet stops stay unknown.'},
    {id:'repeats',title:'Repeats',boundary:'No qualified repeat associations in this journal version; recognized call/window admissions contribute unknowns.'},
    {id:'pull_aways',title:'Pull-aways',boundary:'No qualified pull-away associations in this journal version; control and volume records contribute unknowns, not confirmed decreases after speech.'},
    {id:'false_starts',title:'False starts',boundary:'Distinct name-wake/no-answer re-sleep decisions after the 15-second guard; held words can cause the same decision, so this does not prove silence.'},
    {id:'engagement',title:'Engagement',boundary:'Distinct simple-call Play decisions begun within 20 seconds; policy admissions, not delivered audio or engagement quality.'}
  ].map(row=>Object.freeze({...row,method:`journal_${row.id}_v1`})));
  // The source owner explicitly supplied these two recorded-lamp protocols on
  // #8793. Keep their boundaries visible and distinct in comparison signatures.
  const replayMethods=Object.freeze({hey_lamp:'offline_replay_10w_bar0.9_v1',quiet:'simple_call_detector_lines_bar0.9_v1'});
  const sourceKinds=['wake_test','release_gate','nightly_export','setup_export','promotion_workflow','offline_eval'];
  const expectedSource={hey_lamp:'wake_test',quiet:'wake_test',answers_right:'release_gate',answers_fast:'release_gate',knows_you:'nightly_export',setup:'setup_export',ghosts:'nightly_export',ships:'promotion_workflow'};
  const sharedFields=['id','metric','lampId','sample','channel','measuredAt','windowStart','windowEnd','clockTrusted','complete','build','cohort','method','source'];
  const ratioFields=['passed','opportunities','unknown'];
  const metricFields={
    hey_lamp:{required:ratioFields,optional:[]},quiet:{required:['events','durationSeconds','unknown'],optional:[]},
    answers_right:{required:ratioFields,optional:[]},answers_fast:{required:['medianMs','sampleCount','unknown'],optional:[]},
    knows_you:{required:[...ratioFields,'ageBand'],optional:[]},setup:{required:ratioFields,optional:['attemptHashes']},
    ghosts:{required:['events','durationSeconds','unknown'],optional:['exposureWindows']},
    ships:{required:['events','day','timezone','workingDay'],optional:[]}
  };
  for(const row of diagnosticDefinitions)metricFields[row.id]={required:['events','unknown','durationSeconds'],optional:[]};
  const diagnostics={
    journal_turn_activity_v1:{metric:'quiet',title:'Wakes and turn activity',
      boundary:'Journal wake triggers and software answered or held-back turns; not false-wake accuracy or answer correctness.',
      counts:['wakes','answeredTurns','heldBackTurns','unknown'],rateFields:['wakes','answeredTurns','heldBackTurns']},
    journal_listening_without_answer_v1:{metric:'answers_right',title:'Listening shown without an answer',
      boundary:'Listening display episodes with no software answer before closure; not answer correctness or audible output.',
      counts:['listeningShown','listeningWithoutAnswer','unknown'],rateFields:['listeningWithoutAnswer']},
    journal_face_sightings_v1:{metric:'knows_you',title:'Known and unknown face sightings',
      boundary:'Face sighting classifications, not unique people or recognition accuracy.',
      counts:['knownSightings','unknownSightings'],rateFields:[]}
  };
  for(const row of diagnosticDefinitions)diagnostics[row.method]={metric:row.id,title:row.title,boundary:row.boundary,
    counts:['events','unknown'],rateFields:['events'],durationBasis:'hours_of_use'};
  const methodLabels={through_lamp_calls_300:'300 calls played through a lamp',through_lamp_room_talk_1h:'Room talk played through a lamp',
    release_suite_behavior:'Release-test behavior',speech_end_to_first_sound:'Speech end to first observed sound',
    expected_known_desk_v1:'Expected-known desk episodes',verified_setup_5m:'Verified setup within five minutes',
    labelled_empty_room_episodes_v1:'Confirmed empty-room presence episodes',stable_promotion:'Stable-release promotions',
    'offline_replay_10w_bar0.9_v1':'Recorded audio replay of 300 calls','simple_call_detector_lines_bar0.9_v1':'Recorded room-talk replay',
    endpoint_decision_to_speaker_write:'Endpoint decision to speaker write',played_clip_end_to_speaker_write:'Played clip end to speaker write',
    offline_detector:'Offline detector evaluation',offline_person_gate:'Offline decision to answer',recognition_prediction_only:'Recognition predictions',
    journal_setup_diagnostics_v1:'Setup journal events',journal_presence_markers_v1:'Presence journal markers'};
  const methods = Object.fromEntries(definitions.map(row=>row.method).concat([
    'endpoint_decision_to_speaker_write','played_clip_end_to_speaker_write',
    'offline_detector','offline_person_gate','recognition_prediction_only',
    'journal_setup_diagnostics_v1','journal_presence_markers_v1'
  ],Object.values(replayMethods)).map(method=>{
    const definition=definitions.find(row=>row.method===method || replayMethods[row.id]===method);
    // Legacy imports accepted other metric/source pairs as unqualified evidence.
    // Describe that compatibility explicitly instead of silently tightening it.
    return [method,{label:methodLabels[method],metrics:Object.keys(byId),sourceKinds,fields:'metricFields',
      qualification:definition?{metric:definition.id,sourceKind:expectedSource[definition.id]}:null}];
  }));
  for(const [method,diagnostic] of Object.entries(diagnostics))methods[method]={
    label:diagnostic.title,metrics:[diagnostic.metric],sourceKinds:['nightly_export'],qualification:null,
    fields:{required:[...diagnostic.counts,...(diagnostic.rateFields.length?
      diagnostic.durationBasis==='hours_of_use'?['durationSeconds']:['durationSeconds','exposureVerified']:[])],optional:[]}
  };
  const channels=['current','candidate'],ageBands=['day1','day7','other','unknown'];
  const qualificationLimits={heyLampCalls:300,quietSeconds:3600,ghostSeconds:32400,ghostRateSeconds:43200};
  function freeze(value) {
    if(value && typeof value==='object' && !Object.isFrozen(value)) {Object.values(value).forEach(freeze);Object.freeze(value);}
    return value;
  }
  // This vocabulary drives validation and is pinned verbatim by contract.json.
  // It describes local records, not Backend's separate upload transport limits.
  const contract=freeze({schema:'lamp-scorecard-contract/1',measurementSchema:SCHEMA,
    envelopeFields:['schema','records'],sharedFields,metricFields,methods,diagnostics,
    source:{fields:['kind','sha256','reference'],kinds:sourceKinds},channels,ageBands,limits,patterns,
    qualificationLimits,qualificationRules:{shared:['current','trusted_nonfuture_time','complete','no_unknown_outcomes'],
      hey_lamp:['exact_call_count'],quiet:['minimum_observed_duration'],
      answers_right:['positive_opportunities'],answers_fast:['positive_sample_count'],
      knows_you:['positive_opportunities'],setup:['positive_opportunities'],
      ghosts:['known_window','minimum_covered_duration','exact_covered_windows_or_full_outer_window'],
      ships:['today_in_source_timezone']},
    diagnosticRateRules:['verified_exposure','positive_duration','known_window','trusted_nonfuture_time','complete','no_unknown_outcomes','finite_bounded_rate'],
    usageDiagnosticRateRules:['positive_measured_hours_of_use','trusted_nonfuture_time','complete','no_unknown_outcomes','finite_bounded_rate'],
    invariants:{ratio:'passed + unknown <= opportunities',listening:'listeningWithoutAnswer + unknown <= listeningShown',
      window:'both endpoints null or start <= end; measuredAt >= end when both are known',
      duration:'durationSeconds <= windowEnd - windowStart when the window is known',
      exposure:'sorted nonoverlapping windows inside the outer window; total equals durationSeconds; adjacent windows canonicalize',
      diagnosticExposure:'exposureVerified requires a known window and nonnull durationSeconds',
      diagnosticUsage:'durationSeconds is measured hours of use in seconds or null; never infer exposure from a wall day or journal span',
      setupAttempts:'verified_setup_5m with setup_export only; count equals opportunities; hashes and source unique across setup records',
      duplicates:'same metric/lampId/id with identical normalized facts deduplicates; conflicting facts reject the envelope'},
    selection:{headline:'newest_eligible_current_per_lamp',diagnostic:'newest_ineligible_current_per_lamp',
      ties:'conflicting_facts_block_selected_timestamp',trend:'nearest_distinct_eligible_prior_timestamp_same_population_and_signature'},
    fieldTypes:{id:'token',metric:'metric_enum',lampId:'inventory_token_or_null_for_ships',sample:'boolean',channel:'channel_enum',
      measuredAt:'timestamp_or_null',windowStart:'timestamp_or_null',windowEnd:'timestamp_or_null',clockTrusted:'boolean',complete:'boolean',
      build:'token',cohort:'token',method:'method_enum',source:'closed_source',passed:'count',opportunities:'count',unknown:'count',events:'count',
      durationSeconds:'bounded_seconds_or_null',exposureWindows:'ordered_closed_windows',medianMs:'bounded_milliseconds',sampleCount:'count',
      day:'calendar_date',timezone:'iana_timezone',ageBand:'age_band_enum',workingDay:'boolean_or_null',attemptHashes:'unique_sha256_array',
      wakes:'count',answeredTurns:'count',heldBackTurns:'count',exposureVerified:'boolean',listeningShown:'count',listeningWithoutAnswer:'count',
      knownSightings:'count',unknownSightings:'count'}});
  const reasons = Object.freeze({
    no_data:'No measurement has been imported.',
    clock:'The source clock or measurement time is not verified.',
    future:'The measurement is dated in the future.',
    incomplete:'This run is incomplete or includes unknown outcomes.',
    method:'This evidence measures a different boundary from this row.',
    calls:'This row requires a complete 300-call test through a lamp.',
    talk:'This row requires one complete observed hour of non-addressed talk.',
    night:'Confirmed empty, lit windows need at least nine covered hours in total; the rate is normalized to twelve covered hours.',
    empty:'The measurement has no eligible opportunities.',
    exposure:'Positive observed duration is unknown or unverified; an event count alone cannot establish a rate.',
    rate:'The observed duration cannot establish a finite rate within the numeric limits.',
    usage:'Positive measured hours of use are unknown; a wall day or journal span cannot establish exposure.',
    day:'No promotion check has been recorded for today in the source timezone.',
    incomparable:'The lamps do not have matching known observation periods, methods, test cohorts or source conditions.',
    ambiguous:'Different current measurements have the same selected timestamp; the producer must disambiguate them.',
    medians:'Per-lamp medians cannot be averaged. A pooled sample or histogram is needed.'
  });
  const isObject = value => value!==null && typeof value==='object' && !Array.isArray(value);
  const finite = value => typeof value==='number' && Number.isFinite(value) && Math.abs(value)<=limits.numericMagnitude;
  // Summing the complete record budget remains below Number.MAX_SAFE_INTEGER.
  const count = value => Number.isSafeInteger(value) && value>=0 && value<=limits.count;
  const token = value => matches('token',value);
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
    if(!matches('timestamp',value))fail('timestamps must be UTC ISO dates or null.');
    const parsed=Date.parse(value);
    if(!Number.isFinite(parsed) || parsed<Date.UTC(limits.firstYear,0,1) || parsed>=Date.UTC(limits.lastYear+1,0,1) || new Date(parsed).toISOString().slice(0,19)!==value.slice(0,19))fail('invalid calendar time.');
    return value;
  }
  function source(value) {
    keys(value,contract.source.fields);
    if(!sourceKinds.includes(value.kind))fail('unknown source kind.');
    if(!matches('sha256',value.sha256))fail('source SHA-256 required.');
    if(value.reference!==null && !matches('reference',value.reference))fail('source reference must be a supported repository URL or null.');
    return {kind:value.kind,sha256:value.sha256,reference:value.reference};
  }
  function exposureWindows(value, start, end, seconds) {
    if(!start || !end || seconds===null || !Array.isArray(value) || value.length>limits.exposureWindows ||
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
    keys(raw,contract.envelopeFields);
    if(raw.schema!==SCHEMA || !Array.isArray(raw.records) || raw.records.length>limits.records)fail('invalid schema or record budget.');
    if(Reflect.ownKeys(raw.records).length!==raw.records.length+1)fail('records must be a dense array without extra fields.');
    for(let index=0;index<raw.records.length;index++) {
      const descriptor=Object.getOwnPropertyDescriptor(raw.records,String(index));
      if(!descriptor || !descriptor.enumerable || !('value'in descriptor))fail('records must contain plain entries.');
    }
    const known=lampIds?new Set(lampIds):null, seen=new Map(), setupSources=new Set(), setupAttempts=new Set(), records=[];
    for(let index=0;index<raw.records.length;index++) {
      const value=raw.records[index];
      keys(value,Object.keys(contract.fieldTypes));
      if(!token(value.id) || typeof value.metric!=='string' || !Object.hasOwn(metricFields,value.metric) || !token(value.build) || !token(value.cohort) || typeof value.method!=='string' || !Object.hasOwn(methods,value.method))fail('invalid identity, build, cohort or method.');
      const method=methods[value.method],diagnostic=Object.hasOwn(diagnostics,value.method)?diagnostics[value.method]:null;
      const fields=method.fields==='metricFields'?metricFields[value.metric]:method.fields;
      const allowed=[...sharedFields,...fields.required,...fields.optional];
      if(Object.keys(value).some(key=>!allowed.includes(key)))fail('field is not applicable to this metric or method.');
      if([...sharedFields,...fields.required].some(key=>!Object.hasOwn(value,key)))fail('required field missing.');
      if(!method.metrics.includes(value.metric))fail('method does not support this metric.');
      if(typeof value.sample!=='boolean' || typeof value.complete!=='boolean' || typeof value.clockTrusted!=='boolean')fail('explicit sample, completion and clock flags required.');
      if(!channels.includes(value.channel))fail('current or candidate channel required.');
      if(value.metric==='ships') { if(value.lampId!==null)fail('promotion evidence is fleet-wide.'); }
      else if(!token(value.lampId) || (known && !known.has(value.lampId)))fail('measurement lamp is absent from the imported inventory.');
      const measuredAt=time(value.measuredAt), windowStart=time(value.windowStart), windowEnd=time(value.windowEnd);
      if((windowStart===null)!==(windowEnd===null) || (windowStart && Date.parse(windowStart)>Date.parse(windowEnd)))fail('invalid observation window.');
      if(measuredAt && windowEnd && Date.parse(measuredAt)<Date.parse(windowEnd))fail('measurement precedes its observation window.');
      if(value.clockTrusted && !measuredAt)fail('a trusted measurement needs a measurement time.');
      const row={id:value.id,metric:value.metric,lampId:value.lampId,sample:value.sample,channel:value.channel,measuredAt,windowStart,windowEnd,clockTrusted:value.clockTrusted,complete:value.complete,build:value.build,cohort:value.cohort,method:value.method,source:source(value.source)};
      if(!method.sourceKinds.includes(row.source.kind))fail('method does not support this source kind.');
      if(diagnostic) {
        for(const field of diagnostic.counts) {
          if(!count(value[field]))fail('diagnostic counts must be nonnegative safe integers.');
          row[field]=value[field];
        }
        if(diagnostic.rateFields.length) {
          row.durationSeconds=duration(value.durationSeconds,windowStart,windowEnd);
          if(diagnostic.durationBasis!=='hours_of_use') {
            if(typeof value.exposureVerified!=='boolean')fail('explicit exposure verification required.');
            row.exposureVerified=value.exposureVerified;
            if(row.exposureVerified && (!windowStart || row.durationSeconds===null))fail('verified exposure needs a known window and duration.');
          }
        }
        if(row.method==='journal_listening_without_answer_v1' && row.listeningWithoutAnswer+row.unknown>row.listeningShown)fail('listening counts do not conserve episodes.');
      } else if(['hey_lamp','answers_right','knows_you','setup'].includes(row.metric)) {
        for(const key of ['passed','opportunities','unknown'])if(!count(value[key]))fail('ratio counts must be nonnegative safe integers.');
        if(value.passed+value.unknown>value.opportunities)fail('ratio counts do not conserve opportunities.');
        Object.assign(row,{passed:value.passed,opportunities:value.opportunities,unknown:value.unknown});
        if(row.metric==='setup' && Object.hasOwn(value,'attemptHashes')) {
          const hashes=value.attemptHashes;
          if(row.method!=='verified_setup_5m'||row.source.kind!=='setup_export'||!Array.isArray(hashes)||
            hashes.length!==value.opportunities||hashes.length>limits.setupAttemptsPerRecord||Reflect.ownKeys(hashes).length!==hashes.length+1)fail('invalid setup attempt identities.');
          for(let index=0;index<hashes.length;index++) {
            const d=Object.getOwnPropertyDescriptor(hashes,String(index));
            if(!d||!d.enumerable||!('value'in d)||!matches('sha256',d.value))fail('invalid setup attempt identities.');
          }
          if(new Set(hashes).size!==hashes.length)fail('duplicate setup attempt.');
          row.attemptHashes=Object.freeze([...hashes].sort());
        }

        if(row.metric==='knows_you') {
          if(!ageBands.includes(value.ageBand))fail('recognition profile age band required.');
          row.ageBand=value.ageBand;
        }
      } else if(['quiet','ghosts'].includes(row.metric)) {
        if(!count(value.events) || !count(value.unknown))fail('invalid event/exposure counts.');
        Object.assign(row,{events:value.events,durationSeconds:duration(value.durationSeconds,windowStart,windowEnd),unknown:value.unknown});
        if(row.metric==='ghosts' && Object.hasOwn(value,'exposureWindows'))row.exposureWindows=exposureWindows(value.exposureWindows,windowStart,windowEnd,value.durationSeconds);
      } else if(row.metric==='answers_fast') {
        if(!finite(value.medianMs) || value.medianMs<0 || value.medianMs>limits.medianMs || !count(value.sampleCount) || !count(value.unknown))fail('invalid latency aggregate.');
        Object.assign(row,{medianMs:value.medianMs,sampleCount:value.sampleCount,unknown:value.unknown});
      } else {
        if(!count(value.events) || typeof value.day!=='string' || !/^\d{4}-\d{2}-\d{2}$/.test(value.day) || typeof value.timezone!=='string' || value.timezone.length>limits.timezoneLength)fail('invalid promotion day.');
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
        if(setupAttempts.size+row.attemptHashes.length>limits.setupAttempts)fail('setup attempt budget exceeded.');
        for(const hash of row.attemptHashes)setupAttempts.add(hash);
      }
      seen.set(identity,encoded);records.push(Object.freeze(row));
    }
    return {schema:SCHEMA,records:Object.freeze(records)};
  }
  function duration(value,start,end) {
    if(value!==null && (!finite(value) || value<0 || value>limits.durationSeconds))fail('invalid observed duration.');
    if(start && value!==null && value>(Date.parse(end)-Date.parse(start))/1000)fail('observed exposure exceeds its window.');
    return value;
  }
  function eligibility(record, definition, now) {
    if(!record.clockTrusted || !record.measuredAt)return 'clock';
    if(Date.parse(record.measuredAt)>now)return 'future';
    const qualification=methods[record.method]?.qualification;
    if(!qualification || qualification.metric!==definition?.id || record.source.kind!==qualification.sourceKind)return 'method';
    if(['quiet','ghosts'].includes(record.metric) && record.durationSeconds===null)return 'exposure';
    if(!record.complete || record.unknown>0)return 'incomplete';
    if(record.metric==='hey_lamp' && record.opportunities!==qualificationLimits.heyLampCalls)return 'calls';
    if(record.metric==='quiet' && record.durationSeconds<qualificationLimits.quietSeconds)return 'talk';
    if(record.metric==='ghosts' && (!record.windowStart || record.durationSeconds<qualificationLimits.ghostSeconds ||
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
    const seconds=definition.unit==='per_hour'?3600:qualificationLimits.ghostRateSeconds;
    return {value:seconds*rows.reduce((s,r)=>s+r.events,0)/rows.reduce((s,r)=>s+r.durationSeconds,0),reason:null};
  }
  function diagnosticInfo(record, now=Date.now()) {
    const spec=Object.hasOwn(diagnostics,record.method)?diagnostics[record.method]:null;
    const reason=eligibility(record,byId[record.metric],now);
    let rateReason=null,rates=null;
    if(spec?.rateFields.length) {
      if(spec.durationBasis==='hours_of_use' ? !(record.durationSeconds>0) :
        !record.exposureVerified || !record.windowStart || !record.windowEnd || !(record.durationSeconds>0))rateReason=spec.durationBasis==='hours_of_use'?'usage':'exposure';
      else if(!record.clockTrusted || !record.measuredAt)rateReason='clock';
      else if(Date.parse(record.measuredAt)>now)rateReason='future';
      else if(!record.complete || record.unknown>0)rateReason='incomplete';
      else {
        rates=Object.fromEntries(spec.rateFields.map(field=>[field,record[field]*3600/record.durationSeconds]));
        if(!Object.values(rates).every(finite)){rates=null;rateReason='rate';}
      }
    }
    return {title:methods[record.method].label,boundary:spec?.boundary||methods[record.method].label,
      reason,reasonText:spec?.durationBasis==='hours_of_use' && reason==='method'?
        'These journal counts cannot qualify an experience headline.':reasons[reason]||null,
      rates,rateReason,rateReasonText:reasons[rateReason]||null};
  }
  function evaluateDiagnostics(data, options={}) {
    const ids=new Set(options.lampIds||[]);
    const records=(data?.records||[]).filter(row=>(options.includeSamples || !row.sample) && ids.has(row.lampId));
    const stamp=row=>row.measuredAt===null?-Infinity:Date.parse(row.measuredAt);
    const facts=record=>JSON.stringify({...record,id:null});
    return diagnosticDefinitions.map(definition=>{
      const history=records.filter(row=>row.metric===definition.id).sort((a,b)=>(stamp(b)-stamp(a)) || a.id.localeCompare(b.id));
      const groups=new Map();
      for(const record of history) {
        if(record.channel!=='current')continue;
        if(!groups.has(record.lampId))groups.set(record.lampId,[]);
        const group=groups.get(record.lampId);
        if(!group.length || stamp(group[0])===stamp(record))group.push(record);
      }
      const diagnostics=[...groups.values()].map(group=>{
        const seen=new Set(),records=group.filter(record=>{
          const key=facts(record);if(seen.has(key))return false;seen.add(key);return true;
        });
        return {records,ambiguous:records.length>1};
      });
      return {...definition,history,diagnostics};
    });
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
        const times=[];
        for(const record of list) {
          let group=times[times.length-1];
          if(!group || stamp(group.records[0])!==stamp(record)) {group={records:[],qualified:[],diagnostics:[]};times.push(group);}
          group.records.push(record);
          (eligibility(record,definition,now)?group.diagnostics:group.qualified).push(record);
        }
        const index=times.findIndex(group=>group.qualified.length);
        const current=index<0?[]:times[index].qualified;
        let prior=[];
        if(index>=0)for(const group of times.slice(index+1)) {
          // A previous promotion is assessed on its own source day, as before.
          prior=definition.id==='ships'?group.records.filter(record=>!eligibility(record,definition,stamp(record))):group.qualified;
          if(prior.length)break;
        }
        const diagnostic=times.find(group=>group.diagnostics.length)?.diagnostics||[];
        return {current,prior,diagnostic};
      });
      const latest=selected.map(group=>group.current[0]).filter(Boolean);
      const previous=selected.map(group=>group.prior[0]).filter(Boolean);
      const diagnosticGroups=selected.filter(group=>group.diagnostic.length).map(group=>{
        const seen=new Set(),records=group.diagnostic.filter(record=>{
          const key=facts(record);if(seen.has(key))return false;seen.add(key);return true;
        });
        return {records,ambiguous:conflict(records)};
      }).sort((a,b)=>stamp(b.records[0])-stamp(a.records[0]));
      const ambiguous=selected.some(group=>conflict(group.current));
      const priorAmbiguous=selected.some(group=>conflict(group.prior));
      const fallback=diagnosticGroups[0];
      const result=ambiguous?{value:null,reason:'ambiguous'}:latest.length?combined(latest,definition,now):
        {value:null,reason:fallback?(fallback.ambiguous?'ambiguous':eligibility(fallback.records[0],definition,now)):'no_data'};
      // Do not skip a conflicting nearest prior time to cherry-pick an older
      // comparison. Identical duplicates are one observation, never a trend.
      const prior=priorAmbiguous?{value:null,reason:'ambiguous'}:combined(previous,definition,definition.id==='ships' && previous[0]?.measuredAt?Date.parse(previous[0].measuredAt):now);
      const knownDates=latest.filter(row=>row.clockTrusted && row.measuredAt && Date.parse(row.measuredAt)<=now).map(row=>Date.parse(row.measuredAt));
      const measuredAt=knownDates.length===latest.length && latest.length?new Date(Math.min(...knownDates)).toISOString():null;
      const stale=measuredAt!==null && now-Date.parse(measuredAt)>limits.staleDays*DAY;
      const matched=previous.length===latest.length && latest.every((record,i)=>previous[i] && record.lampId===previous[i].lampId && signature(record)===signature(previous[i]) && Date.parse(record.measuredAt)>Date.parse(previous[i].measuredAt));
      const delta=matched && result.value!==null && prior.value!==null?result.value-prior.value:null;
      const trend=delta===null?'unavailable':delta===0?'unchanged':(delta>0)===(definition.direction==='higher')?'improved':'worsened';
      const bands=new Set(latest.map(row=>row.ageBand));
      const target=definition.id==='knows_you' && bands.size===1?({day1:90,day7:85}[latest[0]?.ageBand]??null):definition.target;
      const notDue=definition.id==='ships' && latest[0]?.workingDay===false;
      const calendarUnknown=definition.id==='ships' && latest[0]?.workingDay===null;
      const reportingLamps=selected.filter(group=>group.current.length && group.current[0].lampId!==null && !conflict(group.current)).length;
      const partial=definition.id!=='ships' && reportingLamps<ids.size;
      const meets=result.value!==null && target!==null && (definition.direction==='higher'?result.value>=target:result.value<=target);
      const status=result.value===null?'no_data':stale?'stale':notDue && !meets?'not_due':calendarUnknown && !meets?'measured':target===null?'measured':!meets?'below_target':partial?'partial':'met';
      const replay=latest.some(record=>record.method===replayMethods[record.metric]);
      return {...definition,target,...result,status,stale,partial,replay,measuredAt,latest,history,previous,trend,delta,diagnostics:diagnosticGroups,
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
  const api=Object.freeze({schema:SCHEMA,contract,definitions,diagnosticDefinitions,byId,validate,evaluate,evaluateDiagnostics,diagnosticInfo,owner,calendarDay});
  root.LampExperience=api;
  if(typeof module==='object' && module.exports)module.exports=api;
}(typeof window==='object'?window:globalThis));
