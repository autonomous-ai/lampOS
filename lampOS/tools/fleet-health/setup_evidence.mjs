// Consume Tests' attended-run receipt; do not re-evaluate steps or raw traces.
// Contract: #9028, lamp-setup-run-records/1, source #9013 0bc0d7355.
import {createHash} from 'node:crypto';
const SOURCE_HEAD='0bc0d7355a9f9e8d8b8a8ba457119c9d81c2430d';
const MAX_ATTEMPTS=1000, MAX_HASHES=32, FIVE_MINUTES_US=300_000_000;
const hash=value=>typeof value==='string'&&/^[a-f0-9]{64}$/.test(value);
const count=value=>Number.isSafeInteger(value)&&value>=0&&value<=MAX_ATTEMPTS;
const time=value=>Number.isSafeInteger(value)&&value>=Date.UTC(2000,0,1)*1000&&value<Date.UTC(2100,0,1)*1000;
const need=value=>{if(!value)throw new Error('setup_evidence_schema');};
function closed(value,keys) {
  need(value!==null&&typeof value==='object'&&!Array.isArray(value));
  need(Object.getPrototypeOf(value)===Object.prototype||Object.getPrototypeOf(value)===null);
  const own=Reflect.ownKeys(value);need(own.length===keys.length);
  for(const key of own) {
    const d=Object.getOwnPropertyDescriptor(value,key);
    need(typeof key==='string'&&keys.includes(key)&&d.enumerable&&'value'in d);
  }
}
function array(value,max) {
  need(Array.isArray(value)&&value.length<=max&&Reflect.ownKeys(value).length===value.length+1);
  for(let i=0;i<value.length;i++) {
    const d=Object.getOwnPropertyDescriptor(value,String(i));need(d&&d.enumerable&&'value'in d);
  }
}
function hashes(value) {
  array(value,MAX_HASHES);need(value.every(hash)&&new Set(value).size===value.length);
}

export function reduceSetupReceipt(raw,window) {
  closed(raw,['schema','source_head','method','window_start_us','window_end_us','clock_trusted',
    'census','attempts','counts','evaluation_sha256','qualification','manifest_sha256','ledger_sha256','producer_sha256']);
  need(raw.schema==='lamp-setup-run-records/1'&&raw.source_head===SOURCE_HEAD&&raw.method==='verified_setup_5m');
  need(raw.qualification==='attended_attempt_evidence_not_fleet_qualification'&&typeof raw.clock_trusted==='boolean');
  need(raw.window_start_us===window.startUs&&raw.window_end_us===window.endUs);
  for(const key of ['evaluation_sha256','manifest_sha256','ledger_sha256','producer_sha256'])need(hash(raw[key]));
  const c=raw.census;
  closed(c,['status','complete','gaps','unaccounted_cases','missing_start_times','not_started_cases','evidence_sha256']);
  need(['complete','gapped','unknown'].includes(c.status)&&typeof c.complete==='boolean');
  for(const key of ['unaccounted_cases','missing_start_times','not_started_cases'])need(count(c[key]));
  hashes(c.evidence_sha256);array(c.gaps,MAX_ATTEMPTS);
  for(const gap of c.gaps) {
    closed(gap,['start_us','end_us']);
    need(time(gap.start_us)&&time(gap.end_us)&&gap.start_us>=window.startUs&&gap.end_us<=window.endUs&&gap.start_us<gap.end_us);
  }
  array(raw.attempts,MAX_ATTEMPTS);closed(raw.counts,['opportunities','passed','failed','unknown']);
  for(const value of Object.values(raw.counts))need(count(value));
  const counts={opportunities:raw.attempts.length,passed:0,failed:0,unknown:0};
  const ids=new Set();let missingStarts=0,verified=0,silentFailures=0,overFiveMinutes=0;
  for(const attempt of raw.attempts) {
    closed(attempt,['attempt_id','start_us','end_us','elapsed_us','completion','silent_failure_check','result','reason','evidence_sha256']);
    need(typeof attempt.attempt_id==='string'&&/^[a-f0-9]{32}$/.test(attempt.attempt_id)&&!ids.has(attempt.attempt_id));
    ids.add(attempt.attempt_id);hashes(attempt.evidence_sha256);
    const {start_us:start,end_us:end,elapsed_us:elapsed,completion,silent_failure_check:silent}=attempt;
    need(start===null||(time(start)&&start>=window.startUs&&start<window.endUs));
    need(end===null||(time(end)&&end>=window.startUs&&end<=window.endUs&&(start===null||end>=start)));
    need(elapsed===null||(Number.isSafeInteger(elapsed)&&elapsed>=0&&elapsed<=31*86400*1e6));
    need(['verified','failed','unknown'].includes(completion)&&['pass','fail','unknown','not_tested'].includes(silent));
    if(start===null)missingStarts++;
    // Wall endpoints bind the attempt; elapsed_us belongs to the evaluator's
    // monotonic whole-closing observation. Never subtract different clocks.
    if(elapsed!==null)need(start!==null&&end!==null);
    if(completion==='verified')need(start!==null&&end!==null&&elapsed!==null&&attempt.evidence_sha256.length>0);
    if(attempt.evidence_sha256.length===0)need(silent==='unknown'&&completion!=='verified');
    let result='unknown',reason='incomplete_verification';
    if(completion==='failed'){result='fail';reason='setup_verification_failed';}
    else if(silent==='fail'){result='fail';reason='silent_failure_observed';}
    else if(elapsed!==null&&elapsed>FIVE_MINUTES_US){result='fail';reason='over_five_minutes';}
    else if(completion==='verified'&&silent==='pass'&&elapsed!==null){result='pass';reason='verified_within_five_minutes';}
    need(attempt.result===result&&attempt.reason===reason);
    counts[result==='pass'?'passed':result==='fail'?'failed':'unknown']++;
    if(completion==='verified')verified++;
    if(silent==='fail')silentFailures++;
    if(elapsed!==null&&elapsed>FIVE_MINUTES_US)overFiveMinutes++;
  }
  need(missingStarts===c.missing_start_times);
  for(const key of Object.keys(counts))need(raw.counts[key]===counts[key]);
  const complete=c.status==='complete'&&c.gaps.length===0&&c.evidence_sha256.length>0&&
    c.unaccounted_cases===0&&missingStarts===0;
  need(c.complete===complete);
  return {fields:{method:'verified_setup_5m',passed:counts.passed,opportunities:counts.opportunities,
    unknown:counts.unknown,complete,attemptHashes:[...ids].map(id=>createHash('sha256').update(id).digest('hex')).sort()},clockTrusted:raw.clock_trusted,
    diagnostics:{schema:raw.schema,sourceHead:raw.source_head,producerSha256:raw.producer_sha256,
      manifestSha256:raw.manifest_sha256,ledgerSha256:raw.ledger_sha256,evaluationSha256:raw.evaluation_sha256,
      counts,verifiedCompletions:verified,silentFailures,overFiveMinutes,
      census:{status:c.status,complete,gaps:c.gaps.length,unaccountedCases:c.unaccounted_cases,
        missingStartTimes:missingStarts,notStartedCases:c.not_started_cases,evidenceFiles:c.evidence_sha256.length}},
    limits:{independentVerification:false,completeOpportunityCensus:complete,attendedObserverEvidence:true,
      rawEvaluatorOutputRetained:false,elapsedClock:'evaluator_monotonic',wallTimesUsedOnlyForBinding:true}};
}
