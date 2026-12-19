/* Dashboard validation, not the upstream privacy boundary. Lamp collectors and
 * numeric export producers must project private inputs before transport.
 * Operator-supplied device ID/label and build/version remain explicit local-review
 * metadata; the closed telemetry fields below are not an all-strings guarantee.
 * Nothing is sent from this page. */
(function () {
  'use strict';
  const SCHEMA = 'lamp-health-dashboard/1';
  const MAX_BYTES = 24 * 1024 * 1024;
  const MAX_ROWS = 200000;
  const STATUSES = new Set(['ok', 'warning', 'error', 'not_used', 'no_data', 'not_fitted']);
  const EVIDENCE = new Set(['measured', 'limited', 'not_instrumented']);
  // These vocabularies retain the reviewed local collector contracts.
  // New telemetry text needs an explicit contract change, not a broader regex.
  const METRIC_SOURCES = new Set(['not_recorded', 'voice_session_numeric_projection',
    'voice_endpoint_to_speaker_write', 'lamp_health_diagnostic', 'board_state_and_board_diagnostic',
    'board_state', 'body_readback_and_diagnostics', 'faces_tracked', 'controls_state',
    'retained_selftest', 'systemd_unit_state']);
  const METRIC_REASONS = new Set(['software_delivery_proxy_not_judged_answer_success',
    'software_timing_not_acoustic_onset', 'accepted_inputs_only_intended_calls_not_measured',
    'missed_followup_opportunities_not_instrumented', 'reported_component_status',
    'board_diagnostic_is_hardware_aware', 'measured_gauge_no_product_verdict',
    'one_minute_load_per_cpu_not_utilization', 'readback_not_completed_motion',
    'prediction_availability_not_accuracy', 'reader_status_not_human_press_success',
    'latest_retained_test_not_continuous_coverage', 'core_service_states_not_feature_success',
    'restart_counts_are_not_crash_counts']);
  const COVERAGE_SOURCES = new Set(['health_snapshot', 'voice_records', 'backend_health_reports',
    'nightly_checks', 'perception_accuracy', 'motion_completion', 'expression_completion', 'retained_selftests', 'health_report_archive']);
  const COVERAGE_REASONS = new Set(['single_snapshot_not_history', 'complete', 'active', 'budget',
    'time', 'unavailable', 'unknown_activity', 'not_imported', 'not_imported_or_not_instrumented',
    'newest_twenty_runs_not_nightly_history', 'sampled_reports_not_continuous_history']);
  const FACT_LABELS = new Set(['Admitted microphone turns', 'Observed held decisions',
    'Accepted follow-up subset', 'Diagnostic age', 'Clock synchronized', 'Configured heat stop',
    'Goal error now', 'Effort fraction', 'Faces reported', 'Yaw available', 'Pitch available',
    'Pitch unreadable', 'Looking toward', 'Looking away', 'Gaze unknown', 'Privacy muted',
    'Current unit restart sum']);
  const DISPLAY_UNITS = new Set(['', '%', 'ms', 's', '°C', 'dBm', 'count', 'bytes', 'MiB',
    'GiB', 'Hz', 'fps', 'rpm', 'V', 'mA', 'counts', 'load', 'rad']);
  const FEEDS = new Set(['lamp-voice', 'stable', 'unknown']);
  // A moved lamp reports pai-* units, one not yet moved to the new OS lamp-*; the
  // updater keeps lamp-update* on both.
  const UNIT_IDS = new Set(['actions', 'addons', 'air-clock', 'air', 'apps-folders', 'apps-manage@',
    'apps-start', 'body', 'cloud', 'control', 'controls', 'ears', 'expression', 'eyes-camera-helper',
    'eyes-camera@', 'eyes', 'health', 'keeper-restart@', 'memory', 'mood', 'name', 'npu', 'peek', 'play', 'policy',
    'records', 'region', 'schedule', 'seen', 'selftest', 'services', 'setup-change@', 'setup-keys@',
    'setup-recover', 'setup-reset', 'setup-wifi-restore', 'setup-wifi@', 'setup', 'skills-manage@',
    'skills', 'tasks', 'update-apply', 'update-back', 'update', 'voice', 'waking']
    .flatMap(name=>name.startsWith('update') ? [`lamp-${name}.service`] : [`pai-${name}.service`, `lamp-${name}.service`]));
  const ACTIVE_STATES = new Set(['active', 'reloading', 'inactive', 'failed', 'activating', 'deactivating', 'maintenance']);
  const SUB_STATES = new Set(['running', 'exited', 'dead', 'failed', 'start', 'start-pre', 'start-post',
    'auto-restart', 'stop', 'stop-sigterm', 'final-sigterm', 'listening', 'waiting']);
  const EVENT_KINDS = new Set(['journal_warning', 'journal_error', 'selftest_pass', 'selftest_fail',
    'selftest_not_checked', 'selftest_not_fitted']);
  const CONTROLLED_GROUPS = new Set(['rule_scenes', 'greeted_room_talk']);
  const BACKEND_STOPS = new Set(['complete', 'page_limit', 'request_limit', 'api_error', 'pagination_changed', 'projection_limit']);
  const LATENCY_EDGES_MS = [250, 500, 1000, 1500, 2000, 2500, 4000, 5000, 10000, 30000, 60000];
  const HISTOGRAM_LABELS = new Map(LATENCY_EDGES_MS.map((high,index)=>{
    const label = `${index ? LATENCY_EDGES_MS[index-1] : 0}–${high} ms`;
    return [label,label];
  }));
  const overflowLabel = `≥ ${LATENCY_EDGES_MS[LATENCY_EDGES_MS.length-1]} ms`;
  HISTOGRAM_LABELS.set(overflowLabel,overflowLabel);
  const own = (value, key) => Object.prototype.hasOwnProperty.call(value, key);
  const record = value => value !== null && typeof value === 'object' && !Array.isArray(value);
  const number = value => typeof value === 'number' && Number.isFinite(value) && Math.abs(value) <= Number.MAX_SAFE_INTEGER ? value : null;
  const count = value => Number.isSafeInteger(value) && value >= 0 ? value : null;
  const token = (value, fallback = null) => typeof value === 'string' && /^[a-zA-Z0-9][a-zA-Z0-9_./:+-]{0,159}$/.test(value) ? value : fallback;
  const text = (value, max = 100) => typeof value === 'string' && value.length <= max && !/[<>\u0000-\u001f\u007f]/.test(value) ? value : null;
  const member = (values, value, fallback = null) => values.has(value) ? value : fallback;
  const status = value => STATUSES.has(value) ? value : 'no_data';
  function civilDate(year, month, day) {
    const leap = year%4===0 && (year%100!==0 || year%400===0);
    const days = [31,leap?29:28,31,30,31,30,31,31,30,31,30,31];
    return year>=2000 && year<2100 && month>=1 && month<=12 && day>=1 && day<=days[month-1];
  }
  function date(value) {
    if (typeof value !== 'string') return null;
    const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2}):(\d{2})(?:\.(\d{1,6}))?(Z|([+-])(\d{2}):(\d{2}))$/.exec(value);
    if (!match) return null;
    const [,yearText,monthText,dayText,hourText,minuteText,secondText,fraction='',zone,sign,offsetHourText='0',offsetMinuteText='0'] = match;
    const [year,month,day,hours,minutes,seconds,offsetHours,offsetMinutes] = [yearText,monthText,dayText,hourText,minuteText,secondText,offsetHourText,offsetMinuteText].map(Number);
    if (!civilDate(year,month,day) || hours>23 || minutes>59 || seconds>59 || offsetHours>23 || offsetMinutes>59) return null;
    const offset = zone==='Z' ? 0 : (sign==='-'?-1:1)*(offsetHours*60+offsetMinutes);
    const secondsAt = Date.UTC(year,month-1,day,hours,minutes,seconds)-offset*60000;
    const utcYear = new Date(secondsAt).getUTCFullYear();
    if (utcYear<2000 || utcYear>=2100) return null;
    const micros = Number(fraction.padEnd(6,'0'));
    // Preserve sub-millisecond precision so a nonzero fraction cannot become an
    // exact bucket boundary through Date.parse's millisecond truncation.
    if (micros%1000) return `${new Date(secondsAt).toISOString().slice(0,19)}.${String(micros).padStart(6,'0')}Z`;
    return new Date(secondsAt+micros/1000).toISOString();
  }
  const hour = value => { const at = date(value); return at && /T\d{2}:00:00\.0+Z$/.test(at) ? at : null; };
  const day = value => {
    const match = typeof value==='string' && /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
    return match && civilDate(Number(match[1]),Number(match[2]),Number(match[3])) ? value : null;
  };
  const unit = value => member(DISPLAY_UNITS,value,'');
  function array(value, limit, name) {
    if (value === undefined || value === null) return [];
    if (!Array.isArray(value) || value.length > limit) throw new Error(`${name} is not a supported bounded list.`);
    return value;
  }
  function backendMetadata(value) {
    if (value === undefined || value === null) return null;
    const fail = () => { throw new Error('Backend report metadata is invalid.'); };
    const closed = (row, keys, optional = []) => {
      if (!record(row) || keys.some(key => !own(row,key)) || Object.keys(row).some(key => !keys.includes(key) && !optional.includes(key))) fail();
    };
    const utc = value => {
      const at = typeof value === 'string' && /(?:Z|\+00:00)$/.test(value) ? date(value) : null;
      if (!at) fail();
      return at;
    };
    const boundedCount = (value, maximum) => {
      if (count(value) === null || value > maximum) fail();
      return value;
    };
    closed(value,['source','listedAt','reportedBuild','lastReportAt','healthFetch'],['crashFetch']);
    if (value.source !== 'fleet_reports_api') fail();
    if (value.reportedBuild !== null && (typeof value.reportedBuild !== 'string' || value.reportedBuild.length > 40 || !/^[0-9]{1,20}\+[0-9a-f]{7,40}$/.test(value.reportedBuild))) fail();
    const fetchMetadata = fetch => {
      if (fetch === null) return null;
      closed(fetch,['fetchedAt','pages','received','available','pageScanComplete','stop'],['mode']);
      if (typeof fetch.pageScanComplete !== 'boolean' || !BACKEND_STOPS.has(fetch.stop)) fail();
      const mode = own(fetch,'mode') ? fetch.mode : 'pages';
      if (!['pages','cursor'].includes(mode)) fail();
      const result = { fetchedAt:utc(fetch.fetchedAt), pages:boundedCount(fetch.pages,410),
        received:boundedCount(fetch.received,8192), available:fetch.available === null ? null : boundedCount(fetch.available,1e9),
        pageScanComplete:fetch.pageScanComplete, stop:fetch.stop, mode };
      if (result.pageScanComplete !== (result.stop === 'complete') ||
          (mode === 'cursor' && result.available !== null) ||
          (result.pageScanComplete && (result.pages === 0 || (mode === 'pages' && result.available !== result.received)))) fail();
      return result;
    };
    return { source:'fleet_reports_api', listedAt:utc(value.listedAt), reportedBuild:value.reportedBuild,
      lastReportAt:value.lastReportAt === null ? null : utc(value.lastReportAt),
      healthFetch:fetchMetadata(value.healthFetch), crashFetch:own(value,'crashFetch')?fetchMetadata(value.crashFetch):null };
  }
  function operatorCheck(value, deviceId) {
    if (value === undefined || value === null) return null;
    const fail=()=>{throw new Error('invalid_operator_check');};
    const closed=(row,required,optional=[])=>{
      if(!record(row) || Object.prototype.toString.call(row)!=='[object Object]')fail();
      const descriptors=Object.getOwnPropertyDescriptors(row);
      const keys=Reflect.ownKeys(descriptors);
      if(required.some(key=>!own(descriptors,key)) || keys.some(key=>typeof key!=='string' ||
        (!required.includes(key) && !optional.includes(key)) || !own(descriptors[key],'value') || !descriptors[key].enumerable))fail();
      return Object.fromEntries(keys.map(key=>[key,descriptors[key].value]));
    };
    const numeric=(value,low,high,whole=false)=>{
      if(value===undefined || value===null)return null;
      if(typeof value!=='number' || !Number.isFinite(value) || value<low || value>high || (whole && !Number.isSafeInteger(value)))fail();
      return value;
    };
    const stamp=(value,nullable=false)=>{
      if(nullable && (value===undefined || value===null))return null;
      if(typeof value!=='string' || !/^20\d{2}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$/.test(value) || !date(value))fail();
      return value;
    };
    value=closed(value,['schema','device_id','source','reported_at','recorded_at','configuration'],
      ['base_build_sequence','test_marker','cut_in_told','hardware_speaker_step','observations']);
    if(typeof deviceId!=='string' || !/^[A-Za-z0-9][A-Za-z0-9_-]{0,79}$/.test(deviceId) ||
      value.schema!=='lamp-operator-check/1' || value.device_id!==deviceId || value.source!=='team_lead_relay' ||
      !['unknown','modified_test'].includes(value.configuration) ||
      ![undefined,null,'simple_call'].includes(value.test_marker) ||
      ![undefined,'on','off','unknown'].includes(value.cut_in_told))fail();
    const bounds={load1:[0,65536],load5:[0,65536],load15:[0,65536],core_count:[1,4096,true],
      cpu_idle_percent:[0,100],cpu_sample_seconds:[0.001,86400],memory_available_mib:[0,1048576],
      memory_total_mib:[0.001,1048576],disk_used_percent:[0,100],active_unit_count:[0,1000000,true],
      failed_unit_count:[0,1000000,true],voice_restart_count:[0,4294967295,true],
      journal_error_entries:[0,4294967295,true],journal_window_seconds:[1,2592000,true]};
    const observed=closed(value.observations===undefined?{}:value.observations,[],
      [...Object.keys(bounds),'swap_present','temperatures_c','voice_restart_since','boot_since']);
    const observations=Object.fromEntries(Object.entries(bounds).map(([key,limits])=>[key,numeric(observed[key],...limits)]));
    if(observed.swap_present!==undefined && observed.swap_present!==null && typeof observed.swap_present!=='boolean')fail();
    const names=['cpu','gpu','npu','ddr','skin'];
    const zones=closed(observed.temperatures_c===undefined?{}:observed.temperatures_c,[],names);
    Object.assign(observations,{swap_present:observed.swap_present??null,
      temperatures_c:Object.fromEntries(names.map(key=>[key,numeric(zones[key],-40,200)])),
      voice_restart_since:stamp(observed.voice_restart_since,true),boot_since:stamp(observed.boot_since,true)});
    if(observations.memory_available_mib!==null && observations.memory_total_mib!==null &&
      observations.memory_available_mib>observations.memory_total_mib)fail();
    return {schema:'lamp-operator-check/1',device_id:deviceId,source:'team_lead_relay',
      reported_at:stamp(value.reported_at),recorded_at:stamp(value.recorded_at),configuration:value.configuration,
      base_build_sequence:numeric(value.base_build_sequence,1,4294967295,true),test_marker:value.test_marker??null,
      cut_in_told:value.cut_in_told??'unknown',hardware_speaker_step:numeric(value.hardware_speaker_step,0,255,true),observations};
  }
  function parse(input) {
    if (typeof input !== 'string' || input.length > MAX_BYTES) throw new Error('The JSON file exceeds the 24 MiB local-review limit.');
    // Forbidden keys contain only ASCII. An escaped character in one must be
    // an ASCII Unicode escape; other JSON escapes cannot produce these keys.
    // Most projected files need no per-value reviver. Suspect text still takes
    // the original path, including harmless matches inside string values.
    try {
      if (!/__proto__|constructor|prototype|\\u00[0-7][0-9a-f]/i.test(input)) return JSON.parse(input);
      return JSON.parse(input, (key, value) => {
        if (key === '__proto__' || key === 'constructor' || key === 'prototype') throw new Error('The JSON contains a forbidden key.');
        return value;
      });
    } catch(error) {
      // Engine syntax diagnostics can include rejected input excerpts.
      if(error.name==='SyntaxError')throw new Error('The file is not valid JSON.');
      throw error;
    }
  }
  function validateRaw(raw,healthReport) {
    if (!record(raw) || raw.schema !== SCHEMA) throw new Error(`Expected schema ${SCHEMA}.`);
    const bucketSeconds=raw.bucketSeconds===undefined?3600:raw.bucketSeconds;
    if(![3600,86400].includes(bucketSeconds))throw new Error('Data buckets must be hourly (3600 seconds) or daily (86400 seconds).');
    let rowBudget = MAX_ROWS;
    const ids = new Set();
    const knownMetrics = window.HealthCatalog ? new Set(window.HealthCatalog.items.map(item => item.id)) : null;
    const lamps = array(raw.lamps, 1000, 'Lamps').map(lamp => {
      if (!record(lamp) || !token(lamp.id) || ids.has(lamp.id)) throw new Error('Every lamp must have a unique, safe ID.');
      ids.add(lamp.id);
      const lampBucketSeconds=lamp.bucketSeconds===undefined?bucketSeconds:lamp.bucketSeconds;
      if(![3600,86400].includes(lampBucketSeconds))throw new Error('Lamp buckets must be hourly (3600 seconds) or daily (86400 seconds).');
      const metrics = Object.create(null);
      if (lamp.metrics !== undefined && !record(lamp.metrics)) throw new Error('Lamp metrics must be an object.');
      for (const [key, rawMetric] of Object.entries(lamp.metrics || {})) {
        if (!token(key) || (knownMetrics && !knownMetrics.has(key))) continue;
        if (!record(rawMetric)) throw new Error(`The ${key} metric is not an object.`);
        const rows = array(rawMetric.hourly, 3000, 'Hourly rows');
        rowBudget -= rows.length;
        if (rowBudget < 0) throw new Error('The data exceeds the 200,000-row local-review limit.');
        const seen = new Set();
        const hourly = rows.map(row => {
          if (!record(row) || !hour(row.at)) throw new Error('Hourly rows need a timestamp at an exact hour.');
          const at = hour(row.at);
          if(Date.parse(at) % (lampBucketSeconds*1000) !== 0) throw new Error('History rows must align with the declared UTC bucket boundary.');
          if (seen.has(at)) throw new Error(`The ${key} history has duplicate hours.`);
          seen.add(at);
          const rowCounts=Object.create(null);
          if(record(row.counts)) for(const field of ['opportunities','successes','failures','interruptions','unknown']) if(own(row.counts,field))rowCounts[field]=count(row.counts[field]);
          return { at, value: number(row.value), status: status(row.status), sampleCount: count(row.sampleCount), numerator: count(row.numerator), denominator: count(row.denominator), counts:rowCounts, eligibleDenominator:count(row.eligibleDenominator) };
        }).sort((a, b) => a.at.localeCompare(b.at));
        const counts = Object.create(null);
        if (record(rawMetric.counts)) {
          for (const field of ['opportunities','successes','failures','interruptions','unknown']) if (own(rawMetric.counts, field)) counts[field] = count(rawMetric.counts[field]);
        }
        metrics[key] = {
          status: status(rawMetric.status), value: number(rawMetric.value), unit: unit(rawMetric.unit),
          median: number(rawMetric.median), sampleCount: count(rawMetric.sampleCount), eligibleDenominator: count(rawMetric.eligibleDenominator),
          observedAt: date(rawMetric.observedAt), coverageStart: date(rawMetric.coverageStart), coverageEnd: date(rawMetric.coverageEnd),
          reason: member(METRIC_REASONS,rawMetric.reason), source: member(METRIC_SOURCES,rawMetric.source), evidenceLevel: EVIDENCE.has(rawMetric.evidenceLevel) ? rawMetric.evidenceLevel : null,
          counts, hourly, valueScope:['current_snapshot','scanned_records','covered_buckets'].includes(rawMetric.valueScope)?rawMetric.valueScope:'current_snapshot',
          windowLabel:['Scanned records; time unavailable','Current snapshot','Covered buckets'].includes(rawMetric.windowLabel)?rawMetric.windowLabel:null,
          facts: array(rawMetric.facts, 60, 'Facts').map(fact => {
            if(!record(fact) || !FACT_LABELS.has(fact.label))throw new Error('Facts require a supported static label.');
            return {label:fact.label,value:typeof fact.value==='boolean'?fact.value:number(fact.value),unit:unit(fact.unit)};
          }),
          histogram: array(rawMetric.histogram, 100, 'Histogram').map(bin => {
            if (!record(bin) || !HISTOGRAM_LABELS.has(bin.label) || count(bin.count) === null) throw new Error('Histogram bins require a supported numeric latency range and a nonnegative count.');
            return { label: HISTOGRAM_LABELS.get(bin.label), count: bin.count };
          })
        };
      }
      let timezone = text(lamp.timezone, 80) || 'UTC';
      try { new Intl.DateTimeFormat('en', { timeZone: timezone }).format(0); } catch (_) { timezone = 'UTC'; }
      const build = record(lamp.build) ? lamp.build : {};
      const controlledEvaluations = array(lamp.controlledEvaluations, 100, 'Controlled evaluations').map(row => {
        if (!record(row) || !CONTROLLED_GROUPS.has(row.group) || count(row.passed) === null || count(row.scored) === null || row.passed > row.scored) throw new Error('Controlled evaluations require a supported group and valid passed / scored counts.');
        const reportedAt = date(row.reportedAt);
        if (!reportedAt || !token(row.build) || typeof row.source !== 'string' || !/^https:\/\/github\.com\/autonomous-ai\/lampOS\/issues\/[1-9]\d{0,11}#issuecomment-[1-9]\d{0,19}$/.test(row.source)) throw new Error('Controlled evaluations require a report time, build, and allowed source comment URL.');
        if (row.rubric !== 'expected_A_Q_S' || row.evidence !== 'reported_by_first') throw new Error('Controlled evaluation rubric or evidence is unsupported.');
        if (row.caseSetRevision != null && (typeof row.caseSetRevision!=='string' || !/^[a-f0-9]{40}$/.test(row.caseSetRevision))) throw new Error('Controlled case-set revision must be a public immutable 40-character lowercase hexadecimal reference.');
        if (row.formatVersion != null && !['voiceset/1','voiceset/2'].includes(row.formatVersion)) throw new Error('Controlled format version is unsupported.');
        if (row.scoringMode != null && !['default','hey_only'].includes(row.scoringMode)) throw new Error('Controlled scoring mode is unsupported.');
        const timings = {};
        for (const key of ['medianMs','p90Ms']) {
          const value = number(row[key]);
          if (row[key] !== undefined && row[key] !== null && (value === null || value < 0 || value > 3600000)) throw new Error('Controlled evaluation latency must be a supported nonnegative number or null.');
          timings[key] = value;
        }
        if (timings.medianMs!==null && timings.p90Ms!==null && timings.medianMs>timings.p90Ms) throw new Error('Controlled latency percentiles must be ordered.');
        const verified = row.verification === 'local_completed_results';
        const modern = row.formatVersion === 'voiceset/2';
        if (modern && !verified) throw new Error('The unheard format requires a verified completed result.');
        if (!modern && (Object.hasOwn(row,'unheard') || ['A','Q','S'].some(key=>record(row.expectations?.[key]) && (Object.hasOwn(row.expectations[key],'unheard') || Object.hasOwn(row.expectations[key],'played'))))) throw new Error('Unheard counts require the explicit voiceset/2 format.');
        const expectations = Object.create(null);
        if (verified) {
          if (!['rule_scenes','greeted_room_talk'].includes(row.run) || row.run !== row.group || row.timingBoundary !== 'endpoint_to_speaker_write' || !record(row.expectations)) throw new Error('Verified evaluations need a supported run and measurement boundary.');
          for (const key of ['A','Q','S']) {
            const part = row.expectations[key];
            if (!record(part) || count(part.passed) === null || count(part.scored) === null || part.passed > part.scored) throw new Error('Expected-outcome counts are invalid.');
            expectations[key] = { passed:part.passed, scored:part.scored };
            if (modern) {
              if (count(part.played) === null || count(part.unheard) === null || part.played !== part.scored + part.unheard || (key !== 'Q' && part.unheard !== 0)) throw new Error('Unheard expectation totals disagree.');
              Object.assign(expectations[key], {played:part.played,unheard:part.unheard});
            }
          }
          expectations.unscored = count(row.expectations.unscored);
          if (modern && (count(row.unheard) === null || row.unheard !== expectations.Q.unheard)) throw new Error('Unheard evaluation totals disagree.');
          if (expectations.unscored === null || count(row.played) === null || count(row.latencySamples) === null || count(row.emptyTranscriptScored) === null || row.latencySamples > row.played || row.emptyTranscriptScored > row.scored || ['A','Q','S'].reduce((s,k)=>s+expectations[k].scored,0) !== row.scored || ['A','Q','S'].reduce((s,k)=>s+expectations[k].passed,0) !== row.passed || row.scored + expectations.unscored + (modern?row.unheard:0) !== row.played) throw new Error('Verified evaluation totals disagree.');
        }
        return { group:row.group, passed:row.passed, scored:row.scored, reportedAt, build:row.build, source:row.source, ...timings, caseSetRevision:row.caseSetRevision??null, scoringMode:row.scoringMode??null, formatVersion:row.formatVersion??null, ...(modern?{unheard:row.unheard}:{}), rubric:'expected_A_Q_S', evidence:'reported_by_first', verification:verified?'local_completed_results':null, run:verified?row.run:null, timingBoundary:verified?'endpoint_to_speaker_write':null, latencySamples:verified?row.latencySamples:null, played:verified?row.played:null, emptyTranscriptScored:verified?row.emptyTranscriptScored:null, expectations };
      });
      const reportTimings = new Map();
      for (const evaluation of controlledEvaluations) {
        const key = JSON.stringify([evaluation.source, evaluation.build, evaluation.reportedAt, evaluation.run]);
        const prior = reportTimings.get(key) || { medianMs:null, p90Ms:null };
        for (const field of ['medianMs','p90Ms']) {
          if (evaluation[field] !== null && prior[field] !== null && evaluation[field] !== prior[field]) throw new Error('The same controlled report has conflicting overall latency values.');
          if (evaluation[field] !== null) prior[field] = evaluation[field];
        }
        reportTimings.set(key, prior);
      }
      const healthReports = lamp.healthReports == null ? null : healthReport(lamp.healthReports);
      const crashReports = lamp.crashReports == null ? null : window.CrashReports.validate(lamp.crashReports);
      rowBudget -= (healthReports?.records.length || 0) + (crashReports?.records.length || 0);
      if (rowBudget < 0) throw new Error('The data exceeds the 200,000-row local-review limit.');
      return {
        id: lamp.id, label: text(lamp.label, 80), pinned: lamp.pinned === true, sample: lamp.sample === true, timezone, bucketSeconds:lampBucketSeconds,
        snapshotAt: date(lamp.snapshotAt), lastReportAt: date(lamp.lastReportAt), uptimeSeconds: number(lamp.uptimeSeconds),
        online: typeof lamp.online === 'boolean' ? lamp.online : null,
        build: { version: token(build.version, 'unknown'), feed: member(FEEDS,build.feed,'unknown') }, metrics, controlledEvaluations, healthReports, crashReports,
        backend: backendMetadata(lamp.backend), operatorCheck:operatorCheck(lamp.operatorCheck,lamp.id),
        coverage: array(lamp.coverage, 100, 'Coverage').map(row => ({
          source: record(row) ? member(COVERAGE_SOURCES,row.source,'unknown') : 'unknown', from: record(row) ? date(row.from) : null, to: record(row) ? date(row.to) : null,
          state: record(row) && ['recorded','partial','not_recorded'].includes(row.state) ? row.state : 'not_recorded', reason: record(row) ? member(COVERAGE_REASONS,row.reason) : null
        })),
        units: array(lamp.units, 300, 'Units').map(row => {
          if (!record(row) || !UNIT_IDS.has(row.id)) throw new Error('A service unit needs a supported fixed ID.');
          return { id: row.id, activeState: member(ACTIVE_STATES,row.activeState,'unknown'), subState: member(SUB_STATES,row.subState,'unknown'), restarts: count(row.restarts) };
        }),
        events: array(lamp.events, 10000, 'Events').map(row => {
          if (!record(row) || !hour(row.hour) || !EVENT_KINDS.has(row.kind) || count(row.count) === null) throw new Error('Events must be supported hourly enum counts.');
          return { hour: hour(row.hour), kind: row.kind, count: row.count };
        }).sort((a,b) => b.hour.localeCompare(a.hour)),
        buildHistory: array(lamp.buildHistory, 1000, 'Build history').map(row => {
          if (!record(row) || !hour(row.hour) || !token(row.version)) throw new Error('Build history needs an hour and a safe version.');
          return { hour: hour(row.hour), version: row.version, feed: member(FEEDS,row.feed,'unknown') };
        }).sort((a,b) => b.hour.localeCompare(a.hour)),
        nightlyChecks: array(lamp.nightlyChecks, 365, 'Nightly checks').map(row => {
          const at = record(row) ? date(row.at || row.hour) : null;
          const calendarDay = record(row) && row.day!=null ? day(row.day) : at ? at.slice(0,10) : null;
          if (!calendarDay) throw new Error('Nightly checks need a valid calendar day.');
          return { day:calendarDay, at, status: status(row.status), count: count(row.count) };
        })
      };
    }).sort((a,b) => Number(b.pinned) - Number(a.pinned) || Number(a.sample) - Number(b.sample) || a.id.localeCompare(b.id));
    const summary = record(raw.summary) ? { answerMedianMs: number(raw.summary.answerMedianMs) } : {};
    const measurements=window.LampExperience?window.LampExperience.validate(raw.measurements,lamps.map(lamp=>lamp.id)):null;
    return { schema: SCHEMA, generatedAt: date(raw.generatedAt), bucketSeconds, lamps, summary, measurements };
  }
  // Arbitrary JS values retain the public sidecar validator's original reads.
  // An extra caller argument cannot select the private JSON-text path.
  function validate(raw) { return validateRaw(raw,value=>window.HealthReports.validate(value)); }
  function loadText(text) {
    if(typeof text!=='string' || text.length>MAX_BYTES)throw new Error('The JSON file exceeds the 24 MiB local-review limit.');
    // Suspect text retains the original rejecting reviver and JS-value path.
    // Standalone/older loader use without the optional sidecar parser does too.
    if(/__proto__|constructor|prototype|\\u00[0-7][0-9a-f]/i.test(text) || typeof window.HealthReports?.parseDashboard!=='function')return validate(parse(text));
    // This fresh root has never escaped: the text-only parser validated every
    // attached health sidecar. All remaining dashboard guards still run here.
    return validateRaw(window.HealthReports.parseDashboard(text),value=>value);
  }
  async function fromFile(file) {
    if (!file || file.size > MAX_BYTES) throw new Error('Choose a health JSON file of at most 24 MiB.');
    return loadText(await file.text());
  }
  async function fromHTTP() {
    const controller = new AbortController();
    const deadline = setTimeout(() => controller.abort(), 5000);
    try {
      const response = await fetch('data/local/dashboard.json', { cache: 'no-store', signal: controller.signal, credentials: 'same-origin' });
      if (response.status === 404) return { data: null, reason: 'no_local_file' };
      if (!response.ok) throw new Error(`The local JSON could not be read (HTTP ${response.status}).`);
      if (Number(response.headers.get('content-length')) > MAX_BYTES) throw new Error('The local JSON exceeds 24 MiB.');
      if (!response.body) return { data: loadText(await response.text()), reason: null };
      const reader = response.body.getReader();
      const decoder = new TextDecoder();
      let bytes = 0, content = '';
      for (;;) {
        const { value, done } = await reader.read();
        if (done) break;
        bytes += value.byteLength;
        if (bytes > MAX_BYTES) { await reader.cancel(); throw new Error('The local JSON exceeds 24 MiB.'); }
        content += decoder.decode(value, { stream: true });
      }
      content += decoder.decode();
      return { data: loadText(content), reason: null };
    } finally { clearTimeout(deadline); }
  }
  async function read() {
    const bootstrap = document.getElementById('health-bootstrap');
    if (bootstrap && bootstrap.textContent.trim() && bootstrap.textContent.trim() !== 'null') return { data: loadText(bootstrap.textContent), reason: null };
    if (location.protocol === 'file:') return { data: null, reason: 'file_picker' };
    return fromHTTP();
  }
  window.HealthData = Object.freeze({ schema: SCHEMA, validate, parse, fromFile, read });
}());
