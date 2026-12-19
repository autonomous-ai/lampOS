/* Closed saved-sidecar validation matching crash_reports.py. No I/O or UI.
   A record is a unique projected report, not a unique incident. Even trusted
   observed_at is report generation, never a crash-occurrence timestamp. */
(function () {
  'use strict';
  const SCHEMA='lamp-crash-report-samples/1', ERROR='invalid_crash_report_samples';
  const MAX_ROWS=8192, MAX_BYTES=32*1024*1024, MAX_NODES=4000000, MAX_DEPTH=16;
  const SAFE=Number.MAX_SAFE_INTEGER, U32_MAX=2**32-1;
  // A moved lamp reports pai-* units, one not yet moved to the new OS lamp-*;
  // the updater keeps lamp-update* on both.
  const UNITS=['actions','addons','air-clock','air','apps-folders','apps-manage@','apps-start','body','cloud','control','controls','ears','expression','eyes-camera-helper','eyes-camera@','eyes','health','keeper-restart@','memory','mood','name','npu','peek','play','policy','records','region','schedule','seen','selftest','services','setup-change@','setup-keys@','setup-recover','setup-reset','setup-wifi-restore','setup-wifi@','setup','skills-manage@','skills','tasks','update-apply','update-back','update','voice','waking'].flatMap(name=>name.startsWith('update')?[`lamp-${name}.service`]:[`pai-${name}.service`,`lamp-${name}.service`]);
  const RESULTS=['exit-code','signal','core-dump','watchdog','timeout','oom-kill','start-limit-hit','other'];
  const SIGNALS=['SIGHUP','SIGINT','SIGQUIT','SIGILL','SIGTRAP','SIGABRT','SIGBUS','SIGFPE','SIGKILL','SIGUSR1','SIGSEGV','SIGUSR2','SIGPIPE','SIGALRM','SIGTERM','SIGSYS'];
  const ISSUES=['identity_unverified','clock_unknown','clock_unsynced','build_unknown','invalid_field','panic_omitted'];
  const SKIPPED=['blank_line','invalid_input_type','invalid_utf8','malformed_json','duplicate_json_key','nonfinite_json','unsupported_envelope','non_crash_kind','health_ignored','stopped_ignored','invalid_sequence','invalid_timestamp','out_of_window','invalid_device_id','invalid_crash_body','depth_limit','node_limit'];
  const FATAL=['invalid_window','invalid_scope','invalid_limits','device_mismatch'];
  const STOPS=['eof','row_limit','byte_limit','line_limit','input_error','invalid_stream'];
  const REASONS=[...FATAL,...STOPS.slice(1),...SKIPPED,...ISSUES,'exact_duplicate','conflicting_projection','conflicted_key_ignored'];
  const COVERAGE_REASONS=['archive_completeness_unknown','crashes_rate_limited','crash_occurrence_time_unreported','boot_identity_unreported','restarts_are_not_crash_counts','drop_counts_may_overlap'];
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
  const fixed=expected=>value=>{need(typeof value===typeof expected && value===expected);return expected;};
  const nullable=check=>value=>value===null?null:check(value);
  const oneOf=allowed=>value=>{need(typeof value==='string' && allowed.includes(value));return value;};
  const number=(low=0,high=SAFE,whole=false)=>value=>{
    need(typeof value==='number' && finite(value) && low<=value && value<=high && (!whole || safeInteger(value)));
    return value;
  };
  const boolean=value=>{need(typeof value==='boolean');return value;};
  const object=fields=>{
    const entries=Object.entries(fields);
    return value=>{
      need(objectLike(value));
      const keys=keysOf(value);
      need(keys.length===entries.length && keys.every(key=>typeof key==='string' && own(fields,key)));
      const result={};
      for(const [key,check] of entries)result[key]=check(value[key]);
      return result;
    };
  };
  const list=(check,maximum)=>value=>{
    need(isArray(value) && value.length<=maximum);
    return Array.from(value,item=>check(item));
  };
  const names=allowed=>value=>{
    const result=list(oneOf(allowed),allowed.length)(value);
    need(new Set(result).size===result.length);
    return result.sort();
  };
  function stamp(value) {
    need(typeof value==='string' && /^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$/.test(value));
    const ms=Date.parse(value);
    need(Number.isFinite(ms) && value.slice(0,4)>='1970' && new Date(ms).toISOString().replace('.000Z','Z')===value);
    return value;
  }
  function build(value) {
    need(typeof value==='string' && value.length<=40 && /^[0-9]{1,20}\+[0-9a-f]{7,40}$/.test(value));
    return value;
  }
  const I=number(0,SAFE,true), COUNT=number(0,MAX_ROWS,true), U32=nullable(number(0,U32_MAX,true));
  const RECORD=object({
    seq:I,reported_at:stamp,observed_at:nullable(stamp),clock_synced:nullable(boolean),time_trusted:boolean,
    build:nullable(build),build_attribution:oneOf(['reported','unknown']),
    provenance:object({source:fixed('archived_public_crash_report'),sample:fixed('reported_failure'),time_basis:fixed('report_generation'),identity_verified:boolean}),
    dropped:object({queue_full:U32,over_rate:U32,too_big:U32}),
    unit:oneOf(UNITS),result:oneOf(RESULTS),exit_code:nullable(number(-(2**31),2**31-1,true)),
    signal:nullable(oneOf(SIGNALS)),ran_s:U32,restarts_since_boot:U32,
    level_before:nullable(oneOf(['ok','warn','error','stale'])),issues:names(ISSUES)
  });
  const CONFLICT=object({seq:I,reported_at:stamp,reason:fixed('conflicting_projection')});
  const WINDOW=object({from:stamp,to:stamp,basis:fixed('reported_at_half_open')});
  const COVERAGE=object({completeness:fixed('unknown'),expected_reports:fixed(null),reader_stop:oneOf(STOPS),
    first_trusted_report_at:nullable(stamp),last_trusted_report_at:nullable(stamp),trusted_samples:COUNT,
    untrusted_samples:COUNT,identity_verified_samples:COUNT,reasons:names(COVERAGE_REASONS)});
  const COUNTERS=object({input_rows:COUNT,input_bytes:number(0,MAX_BYTES,true),in_window_crash_messages:COUNT,
    retained_samples:COUNT,conflicting_source_keys:COUNT,
    reasons:object(Object.fromEntries(REASONS.map(key=>[key,number(0,MAX_ROWS+1,true)])))});
  const ROOT=object({schema:fixed(SCHEMA),source_schema:fixed('lamp-report/1'),window:WINDOW,
    records:list(RECORD,MAX_ROWS),conflicts:list(CONFLICT,MAX_ROWS),coverage:COVERAGE,counters:COUNTERS});
  function consistent(result) {
    const {records:rows,conflicts,window:range,coverage,counters}=result;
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
    for(const row of rows) {
      need(row.time_trusted===(row.clock_synced===true));
      need(row.observed_at===(row.time_trusted?row.reported_at:null));
      need(row.build_attribution===(row.build!==null?'reported':'unknown'));
      const flags={clock_unknown:row.clock_synced===null,clock_unsynced:row.clock_synced===false,
        build_unknown:row.build===null,identity_unverified:!row.provenance.identity_verified};
      for(const [flag,required] of Object.entries(flags))need(row.issues.includes(flag)===required);
    }
    const trusted=rows.filter(row=>row.time_trusted);
    need(coverage.trusted_samples===trusted.length && coverage.untrusted_samples===rows.length-trusted.length);
    need(coverage.identity_verified_samples===rows.filter(row=>row.provenance.identity_verified).length);
    need(coverage.first_trusted_report_at===(trusted.length?trusted[0].observed_at:null));
    need(coverage.last_trusted_report_at===(trusted.length?trusted[trusted.length-1].observed_at:null));
    need(coverage.reasons.length===COVERAGE_REASONS.length && COVERAGE_REASONS.every(value=>coverage.reasons.includes(value)));
    coverage.reasons=[...COVERAGE_REASONS];
    need(counters.retained_samples===rows.length && counters.conflicting_source_keys===conflicts.length);
    need(reasons.conflicting_projection===conflicts.length);
    need(counters.in_window_crash_messages===rows.length+2*conflicts.length+reasons.exact_duplicate+reasons.conflicted_key_ignored);
    const accounted=counters.in_window_crash_messages+SKIPPED.reduce((total,key)=>total+reasons[key],0);
    need(accounted<=counters.input_rows && counters.input_rows<=accounted+(coverage.reader_stop!=='eof'?1:0));
    for(const reason of FATAL)need(reasons[reason]===0);
    for(const stop of STOPS.slice(1))need(reasons[stop]===(coverage.reader_stop===stop?1:0));
    for(const reason of REASONS)need(reasons[reason]<=counters.input_rows+1);
    for(const issue of ISSUES) {
      need(reasons[issue]>=rows.filter(row=>row.issues.includes(issue)).length);
      need(reasons[issue]<=counters.in_window_crash_messages);
    }
    return result;
  }
  function validate(value) {
    try {bounded(value);return consistent(ROOT(value));}
    catch (_) {throw new Error(ERROR);}
  }
  window.CrashReports=Object.freeze({schema:SCHEMA,validate});
}());
