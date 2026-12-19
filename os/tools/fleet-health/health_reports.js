/* Closed saved-sidecar validation matching health_reports.py. No I/O or UI.
   Returns a fresh object or Error('invalid_health_report_samples'). Identity is
   supplied by the separately validated per-lamp wrapper, never inferred here.
   Chart observed_at only; completeness stays unknown even at EOF. */
(function () {
  'use strict';
  const SCHEMA='lamp-health-report-samples/1', ERROR='invalid_health_report_samples';
  const MAX_ROWS=8192, MAX_BYTES=32*1024*1024, MAX_NODES=4000000, MAX_DEPTH=16;
  const SAFE=Number.MAX_SAFE_INTEGER, U32_MAX=2**32-1;
  const PARTS=['board','voice','eyes','body','policy','name','controls','expression','actions','ears','memory','schedule','air','tasks','selftest','keeper','skills','cloud'];
  // A moved lamp reports pai-* units, one not yet moved to the new OS lamp-*;
  // the updater keeps lamp-update* on both.
  const UNITS=['actions','addons','air-clock','air','apps-folders','apps-manage@','apps-start','body','cloud','control','controls','ears','expression','eyes-camera-helper','eyes-camera@','eyes','health','keeper-restart@','memory','mood','name','npu','peek','play','policy','records','region','schedule','seen','selftest','services','setup-change@','setup-keys@','setup-recover','setup-reset','setup-wifi-restore','setup-wifi@','setup','skills-manage@','skills','tasks','update-apply','update-back','update','voice','waking'].flatMap(name=>name.startsWith('update')?[`lamp-${name}.service`]:[`pai-${name}.service`,`lamp-${name}.service`]);
  const SELFTEST_PARTS=['voice_mic','room_mic','speaker','servo_1','servo_2','servo_3','servo_4','servo_5','ring','camera','touch','button','air','board','name','body','base_yaw','shoulder','elbow','head_roll','head_pitch','head_move','storage','voice_route','touch_by_hand'];
  const REASONS=['invalid_window','invalid_scope','invalid_limits','input_error','invalid_stream','row_limit','byte_limit','line_limit','depth_limit','node_limit','blank_line','invalid_input_type','invalid_utf8','malformed_json','duplicate_json_key','nonfinite_json','unsupported_envelope','non_health_kind','crash_ignored','stopped_ignored','invalid_sequence','invalid_timestamp','out_of_window','device_mismatch','invalid_device_id','identity_unverified','clock_unknown','clock_unsynced','build_unknown','selftest_build_unknown','invalid_field','unknown_parts_omitted','unknown_units_omitted','unknown_selftest_parts_omitted','duplicate_part','conflicting_part','contradictory_parts','invalid_metric','package_identifiers_omitted','exact_duplicate','conflicting_projection','conflicted_key_ignored'];
  const STOPS=['eof','row_limit','byte_limit','line_limit','input_error','invalid_stream'];
  const COVERAGE_REASONS=['archive_completeness_unknown','report_cadence_not_coverage','sensor_observation_times_unreported','boot_identity_unreported','selftest_run_identity_unreported','counter_intervals_may_overlap','skill_days_may_repeat'];
  const ISSUES=['identity_unverified','clock_unknown','clock_unsynced','build_unknown','selftest_build_unknown','invalid_field','unknown_parts_omitted','unknown_units_omitted','unknown_selftest_parts_omitted','duplicate_part','conflicting_part','contradictory_parts','invalid_metric','package_identifiers_omitted'];
  const SKIPPED=['blank_line','invalid_input_type','invalid_utf8','malformed_json','duplicate_json_key','nonfinite_json','unsupported_envelope','non_health_kind','crash_ignored','stopped_ignored','invalid_sequence','invalid_timestamp','out_of_window','invalid_device_id','depth_limit','node_limit'];
  const FATAL=['invalid_window','invalid_scope','invalid_limits','device_mismatch'];
  // Reuse native predicates across the many small objects in a fleet archive.
  const own=Function.call.bind(Object.prototype.hasOwnProperty);
  const objectTag=Function.call.bind(Object.prototype.toString);
  const isArray=Array.isArray, keysOf=Reflect.ownKeys;
  const finite=Number.isFinite, safeInteger=Number.isSafeInteger;
  const shortText=value=>value.length<=256 || (value.length<=512 && [...value].length<=256);
  const objectLike=value=>value!==null && typeof value==='object' && !isArray(value) && objectTag(value)==='[object Object]';
  function need(condition) { if(!condition)throw new Error(ERROR); }
  function bounded(value) {
    // Keep the same traversal limits without allocating one array per node.
    const pending=[value,0];
    let nodes=0;
    while(pending.length) {
      const depth=pending.pop(), item=pending.pop();
      nodes++;
      need(nodes<=MAX_NODES && depth<=MAX_DEPTH);
      if(isArray(item)) {
        need(item.length<=MAX_ROWS);
        const keys=keysOf(item);
        need(keys.length===item.length+1 && keys.every(key=>key==='length' ||
          (typeof key==='string' && /^(0|[1-9][0-9]*)$/.test(key) && Number(key)<item.length)));
        for(let index=0;index<item.length;index++)pending.push(item[index],depth+1);
      } else if(objectLike(item)) {
        const keys=keysOf(item);
        need(keys.length<=256);
        nodes+=keys.length;
        for(const key of keys) {
          need(typeof key==='string' && shortText(key));
          pending.push(item[key],depth+1);
        }
      } else if(typeof item==='string')need(shortText(item));
      else if(typeof item==='number')need(finite(item) && Math.abs(item)<=SAFE);
      else need(item===null || typeof item==='boolean');
    }
  }
  // Count the same value and object-key slots while projecting a JSON tree.
  // Only text parsers use this budget, immediately after native JSON parsing.
  // Public validate(JSvalue) retains both original passes, including observable
  // getter/Proxy/iterator behavior; no mutable input is trusted across calls.
  function visit(budget,depth,keys=0) {
    if(budget) {
      budget.nodes+=1+keys;
      need(budget.nodes<=MAX_NODES && depth<=MAX_DEPTH);
    }
  }
  const fixed=expected=>(value,budget,depth)=>{visit(budget,depth);need(typeof value===typeof expected && value===expected);return expected;};
  const nullable=check=>(value,budget,depth)=>{
    if(value===null){visit(budget,depth);return null;}
    return check(value,budget,depth);
  };
  const oneOf=allowed=>(value,budget,depth)=>{visit(budget,depth);need(typeof value==='string' && allowed.includes(value));return value;};
  const number=(low=0,high=SAFE,whole=false)=>(value,budget,depth)=>{
    visit(budget,depth);
    need(typeof value==='number' && finite(value) && low<=value && value<=high && (!whole || safeInteger(value)));
    return value;
  };
  const boolean=(value,budget,depth)=>{visit(budget,depth);need(typeof value==='boolean');return value;};
  const object=fields=>{
    const entries=Object.entries(fields);
    return (value,budget,depth)=>{
      need(objectLike(value));
      const keys=keysOf(value);
      need(keys.length===entries.length && keys.every(key=>typeof key==='string' && own(fields,key)));
      if(budget) {
        need(keys.length<=256 && keys.every(shortText));
      }
      visit(budget,depth,keys.length);
      const result={};
      for(const [key,check] of entries)result[key]=check(value[key],budget,depth+1);
      return result;
    };
  };
  const list=(check,maximum)=>(value,budget,depth)=>{
    need(isArray(value) && value.length<=maximum);
    if(budget) {
      need(value.length<=MAX_ROWS);
      const keys=keysOf(value);
      need(keys.length===value.length+1 && keys.every(key=>key==='length' ||
        (typeof key==='string' && /^(0|[1-9][0-9]*)$/.test(key) && Number(key)<value.length)));
    }
    visit(budget,depth);
    if(!budget)return Array.from(value,item=>check(item,null,depth+1));
    // Fresh JSON arrays have no accessor elements or custom iterators. Indexing
    // avoids exposing this private tree through an inherited iterator callback.
    const result=[];
    for(let index=0;index<value.length;index++)result.push(check(value[index],budget,depth+1));
    return result;
  };
  const names=allowed=>{
    const check=list(oneOf(allowed),allowed.length);
    return (value,budget,depth)=>{
      const result=check(value,budget,depth);
      need(new Set(result).size===result.length);
      return result.sort();
    };
  };
  function stamp(value,budget,depth) {
    visit(budget,depth);
    need(typeof value==='string' && /^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$/.test(value));
    const ms=Date.parse(value);
    need(Number.isFinite(ms) && value.slice(0,4)>='1970' && new Date(ms).toISOString().replace('.000Z','Z')===value);
    return value;
  }
  function build(value,budget,depth) {
    visit(budget,depth);
    need(typeof value==='string' && value.length<=40 && /^[0-9]{1,20}\+[0-9a-f]{7,40}$/.test(value));
    return value;
  }
  function unique(rows,field) {
    need(new Set(rows.map(row=>row[field])).size===rows.length);
    return rows.sort((a,b)=>a[field]<b[field]?-1:a[field]>b[field]?1:0);
  }
  const I=number(0,SAFE,true), COUNT=number(0,MAX_ROWS,true), U32=nullable(number(0,U32_MAX,true));
  const OPTIONAL_I=nullable(I), LEVEL=nullable(oneOf(['ok','warn','error','stale']));
  const BUILD_VALUE=nullable(build), ATTRIBUTION=oneOf(['reported','unknown']);
  const BOARD=nullable(object({
    cpu_load:nullable(number(0,1000)),memory_used:nullable(number(0,1)),disk_free:nullable(number(0,1)),
    hottest_c:nullable(number(-40,200)),cpu_c:nullable(number(-40,200)),throttled:nullable(boolean),
    throttled_s:U32,wifi_dbm:nullable(number(-200,0,true))
  }));
  const SELFTEST=nullable(object({
    verdict:nullable(oneOf(['pass','not_fitted','not_checked','fail'])),failed:names(SELFTEST_PARTS),
    other_failed:U32,not_checked:U32,build:BUILD_VALUE,build_attribution:ATTRIBUTION,run_time_known:fixed(false)
  }));
  const PART=object({name:oneOf(PARTS),level:LEVEL,age_ms:OPTIONAL_I});
  const RESTART=object({unit:oneOf(UNITS),count:U32});
  const WAIT=object({unit:fixed('lamp-update.service'),reason:fixed('independent_recovery_not_ready')});
  const RECORD=object({
    seq:I,reported_at:stamp,observed_at:nullable(stamp),clock_synced:nullable(boolean),time_trusted:boolean,
    build:BUILD_VALUE,build_attribution:ATTRIBUTION,
    provenance:object({source:fixed('archived_public_health_report'),sample:fixed('reported_snapshot'),time_basis:fixed('report_generation'),identity_verified:boolean}),
    uptime_s:OPTIONAL_I,dropped:object({queue_full:U32,over_rate:U32,too_big:U32}),level:LEVEL,
    parts:list(PART,PARTS.length),missing:names(PARTS),other_parts:U32,board:BOARD,
    online:nullable(boolean),down_for_s:OPTIONAL_I,selftest:SELFTEST,restarts:list(RESTART,UNITS.length),
    failed_units:names(UNITS),waits:list(WAIT,1),issues:names(ISSUES)
  });
  function record(value,budget,depth) {
    const row=RECORD(value,budget,depth);
    row.parts=unique(row.parts,'name');row.restarts=unique(row.restarts,'unit');
    need(!row.parts.some(part=>row.missing.includes(part.name)) && !row.issues.includes('contradictory_parts'));
    need(row.time_trusted===(row.clock_synced===true));
    need(row.observed_at===(row.time_trusted?row.reported_at:null));
    need(row.build_attribution===(row.build!==null?'reported':'unknown'));
    const flags={clock_unknown:row.clock_synced===null,clock_unsynced:row.clock_synced===false,
      build_unknown:row.build===null,identity_unverified:!row.provenance.identity_verified,
      selftest_build_unknown:row.selftest!==null && row.selftest.build===null};
    for(const [flag,required] of Object.entries(flags))need(row.issues.includes(flag)===required);
    if(row.selftest!==null)need(row.selftest.build_attribution===(row.selftest.build!==null?'reported':'unknown'));
    if(row.issues.includes('conflicting_part'))need(row.parts.some(part=>part.level===null && part.age_ms===null));
    return row;
  }
  const CONFLICT=object({seq:I,reported_at:stamp,reason:fixed('conflicting_projection')});
  const WINDOW=object({from:stamp,to:stamp,basis:fixed('reported_at_half_open')});
  const COVERAGE=object({completeness:fixed('unknown'),expected_reports:fixed(null),reader_stop:oneOf(STOPS),
    first_trusted_report_at:nullable(stamp),last_trusted_report_at:nullable(stamp),trusted_samples:COUNT,
    untrusted_samples:COUNT,identity_verified_samples:COUNT,reasons:names(COVERAGE_REASONS)});
  const COUNTERS=object({input_rows:COUNT,input_bytes:number(0,MAX_BYTES,true),in_window_health_messages:COUNT,
    retained_samples:COUNT,conflicting_source_keys:COUNT,
    reasons:object(Object.fromEntries(REASONS.map(key=>[key,number(0,MAX_ROWS+1,true)])))});
  const EXCLUSIONS=object({metrics_samples:COUNT,skills_samples:COUNT});
  const ROOT=object({schema:fixed(SCHEMA),source_schema:fixed('lamp-report/1'),window:WINDOW,
    records:list(record,MAX_ROWS),conflicts:list(CONFLICT,MAX_ROWS),coverage:COVERAGE,counters:COUNTERS,exclusions:EXCLUSIONS});
  function consistent(result) {
    const {records:rows,conflicts,window:range,coverage,counters,exclusions:excluded}=result;
    const reasons=counters.reasons;
    const duration=Date.parse(range.to)-Date.parse(range.from);
    need(duration>0 && duration<=30*86400*1000 && rows.length+conflicts.length<=MAX_ROWS);
    const keys=new Set();
    for(const item of [...rows,...conflicts]) {
      need(range.from<=item.reported_at && item.reported_at<range.to);
      const key=`${item.seq}|${item.reported_at}`;
      need(!keys.has(key));keys.add(key);
    }
    const byTime=(a,b)=>a.reported_at<b.reported_at?-1:a.reported_at>b.reported_at?1:a.seq-b.seq;
    rows.sort(byTime);conflicts.sort(byTime);
    const trusted=rows.filter(row=>row.time_trusted);
    need(coverage.trusted_samples===trusted.length && coverage.untrusted_samples===rows.length-trusted.length);
    need(coverage.identity_verified_samples===rows.filter(row=>row.provenance.identity_verified).length);
    need(coverage.first_trusted_report_at===(trusted.length?trusted[0].observed_at:null));
    need(coverage.last_trusted_report_at===(trusted.length?trusted[trusted.length-1].observed_at:null));
    need(coverage.reasons.length===COVERAGE_REASONS.length && COVERAGE_REASONS.every(value=>coverage.reasons.includes(value)));
    coverage.reasons=[...COVERAGE_REASONS];
    need(counters.retained_samples===rows.length && counters.conflicting_source_keys===conflicts.length);
    need(reasons.conflicting_projection===conflicts.length);
    need(counters.in_window_health_messages===rows.length+2*conflicts.length+reasons.exact_duplicate+reasons.conflicted_key_ignored);
    const accounted=counters.in_window_health_messages+SKIPPED.reduce((total,key)=>total+reasons[key],0);
    need(accounted<=counters.input_rows && counters.input_rows<=accounted+(coverage.reader_stop!=='eof'?1:0));
    for(const reason of FATAL)need(reasons[reason]===0);
    for(const stop of STOPS.slice(1))need(reasons[stop]===(coverage.reader_stop===stop?1:0));
    for(const reason of REASONS)need(reasons[reason]<=counters.input_rows+1);
    for(const issue of ISSUES) {
      need(reasons[issue]>=rows.filter(row=>row.issues.includes(issue)).length);
      need(reasons[issue]<=counters.in_window_health_messages);
    }
    need(excluded.metrics_samples<=rows.length && excluded.skills_samples<=rows.length);
    need(excluded.metrics_samples>=rows.filter(row=>row.issues.includes('invalid_metric')).length);
    need(excluded.skills_samples>=rows.filter(row=>row.issues.includes('package_identifiers_omitted')).length);
    return result;
  }
  function validate(value) {
    try {bounded(value);return consistent(ROOT(value,null,0));}
    catch (_) {throw new Error(ERROR);}
  }
  function parse(text) {
    try {
      need(typeof text==='string' && text.length<=MAX_BYTES);
      return consistent(ROOT(JSON.parse(text),{nodes:0},0));
    } catch (_) {throw new Error(ERROR);}
  }
  // Text-only loader boundary. The returned root is intermediate: only its
  // attached health sidecars have been validated, not the dashboard as a whole.
  // No raw-object option, caller callback or intermediate reference can escape
  // before these fresh JSON sidecars have completed their closed projection.
  function parseDashboard(text) {
    try {
      need(typeof text==='string' && text.length<=24*1024*1024);
      const raw=JSON.parse(text);
      if(raw!==null && typeof raw==='object' && !isArray(raw) && isArray(raw.lamps)) {
        need(raw.lamps.length<=1000);
        for(let index=0;index<raw.lamps.length;index++) {
          const lamp=raw.lamps[index];
          if(lamp!==null && typeof lamp==='object' && !isArray(lamp) && lamp.healthReports!=null)
            lamp.healthReports=consistent(ROOT(lamp.healthReports,{nodes:0},0));
        }
      }
      return raw;
    } catch (_) {throw new Error(ERROR);}
  }
  window.HealthReports=Object.freeze({schema:SCHEMA,validate,parse,parseDashboard});
}());
