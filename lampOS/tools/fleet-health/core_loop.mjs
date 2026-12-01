// Pure, local report adapter. Never copy transcript, identity or device fields.
import {installedIdentity,installedReceiptsValid} from './core_loop_installed.mjs';
export const measures = [
  ['calls', 'Calls answered', 'More is better · scene A'],
  ['questions', 'Questions answered', 'More is better · B questions, C follow-ups and E'],
  ['side_lines', 'Side lines held', 'More is better · explicit holds in scene D'],
  ['over_answer', 'Lines spoken over the lamp’s answer', 'Fewer is better · person-over-lamp overlap'],
  ['delay_p50', 'Added delay · p50', 'Request sent − final transcript ready'],
  ['delay_p90', 'Added delay · p90', 'Request sent − final transcript ready'],
  ['grant_p50', 'Grant time · p50', 'Grant received − ask sent · R only'],
  ['grant_p90', 'Grant time · p90', 'Grant received − ask sent · R only'],
];
const finite = n => typeof n === 'number' && Number.isFinite(n) && n >= 0;
const count = n => Number.isSafeInteger(n) && n >= 0;
const hash = h => typeof h === 'string' && /^[a-f0-9]{64}$/.test(h);
const allowedOutcomes = new Set(['answered', 'late', 'held', 'not heard', 'unknown']);
export function quantile(values, q) {
  if (!values.length) return null;
  const sorted = [...values].sort((a,b) => a-b), p = (sorted.length-1)*q;
  return sorted[Math.floor(p)] + (sorted[Math.ceil(p)]-sorted[Math.floor(p)])*(p-Math.floor(p));
}
function rows(block) {
  const lines = block.evaluation?.lines || [];
  if (!Array.isArray(lines)) throw Error('Invalid evaluation lines');
  const seen = new Set();
  return lines.map(r => {
    if (!['A','B','C','D','E'].includes(r.scene) || !count(r.i) ||
        !['line','question','legacy_b','unknown'].includes(r.role) || !allowedOutcomes.has(r.outcome))
      throw Error('Unsupported scene or outcome');
    const key = `${r.scene}/${r.i}/${r.role}`;
    if (seen.has(key)) throw Error('Duplicate scene opportunity');
    seen.add(key);
    return {key, scene:r.scene, role:r.role, outcome:r.outcome};
  });
}
function direct(lines, predicate, wanted, complete) {
  const selected = lines.filter(predicate);
  return {yes:selected.filter(r => r.outcome === wanted).length, total:selected.length,
    unknown:selected.filter(r => r.outcome === 'unknown' || (!complete && r.outcome === 'not heard')).length,
    late:selected.filter(r=>r.outcome==='late').length,
    held:selected.filter(r=>r.outcome==='held').length,
    not_heard:selected.filter(r=>r.outcome==='not heard').length,
    missing:selected.length ? 0 : 1};
}
function timings(block, arm) {
  const timing = block.evaluation?.local_timing || {}, samples = [], seen = new Set();
  const counters = ['invalid_records','conflicting_records','arm_leaks','ownership_unknown','missing_attempts'];
  let missing = 0;
  for (const k of counters) {
    if (timing[k] !== undefined && !count(timing[k])) throw Error('Invalid timing coverage');
    missing += timing[k] || 0;
  }
  if (timing.capture_integrity === false && !missing) missing++;
  for (const r of timing.turns || []) {
    if (!['A','B','C','D','E'].includes(r.scene) || !count(r.i) || !count(r.attempt) ||
        !count(r.turn_index ?? 0) || !['line','question','legacy_b','unknown'].includes(r.role))
      throw Error('Invalid timing opportunity');
    const key = [r.scene,r.i,r.role,r.turn_index ?? 0,r.attempt].join('/');
    if (seen.has(key)) throw Error('Duplicate timing attempt');
    seen.add(key);
    const valid = r.status === 'measured' && r.loop === (arm === 'baseline' ? 'off' : 'on');
    samples.push({key, reliable:r.pairing_reliable !== false,
      delay:valid && finite(r.final_to_request_ms) ? r.final_to_request_ms : null,
      grant_na:valid && arm === 'baseline' && r.ask_to_grant_status === 'not_applicable' && r.ask_to_grant_ms === null,
      grant:valid && arm === 'new' && r.ask_to_grant_status === 'measured' && finite(r.ask_to_grant_ms) ? r.ask_to_grant_ms : null});
  }
  if (!samples.length) missing += rows(block).length || 1;
  return {samples, missing};
}
function identity(block) {
  const builds = block.builds;
  // A voice-only candidate is not a core-loop comparison.
  if (!builds?.installed || builds.candidate ||
      (Object.hasOwn(builds,'installed_pair') ? !installedIdentity(builds) : !builds.integration))
    throw Error('Not a core-loop report');
  // Caller hashes this object; it never reaches the browser as source text.
  return {builds,manifest_sha256:block.manifest_sha256};
}
function restoredInstalledProduct(receipt) {
  if (receipt.phase !== 'after_restore' || receipt.arm !== 'baseline' ||
      receipt.restoration !== 'installed_product') return false;
  // Session.restore uses verify_snapshot, not the integration-arm verifier.
  // Its successful receipt has binary proof but no manifest_sha256 field.
  return ['lamp-voice','lamp-policy','lamp-skills','lamp-world'].every(name=>{
    const running=receipt.running?.[name], staged=receipt.staged_sha256?.[name];
    if (!hash(staged) || staged!==receipt.integration?.sha256?.[name] || !running) return false;
    if (name==='lamp-world' && running.active===false && running.pid===0)
      return running.source==='none' && running.sha256===null && receipt.observed_running_sha256?.[name]===null;
    return running.active===true && count(running.pid) && running.pid>0 && running.source==='installed' &&
      hash(running.sha256) && receipt.observed_running_sha256?.[name]===running.sha256;
  });
}
export function normalizeReport(report, meta, identityHash) {
  if (report.version !== 'interleaved-eval/1' || !['complete','failed','in_progress'].includes(report.status) ||
      !Array.isArray(report.blocks) || !hash(meta.sha256) || !hash(identityHash) ||
      !/^\d{4}-\d{2}-\d{2}$/.test(meta.night) || !/^lamp-[a-z0-9-]{1,40}$/.test(meta.lamp))
    throw Error('Invalid interleave report or manifest metadata');
  const groups = new Map();
  for (const b of report.blocks) {
    identity(b);
    if (!count(b.pair) || !count(b.block) || !['baseline','new'].includes(b.arm)) throw Error('Invalid block');
    const group = groups.get(b.pair) || {};
    if (group[b.arm]) throw Error('Duplicate arm in pair');
    group[b.arm] = b; groups.set(b.pair,group);
  }
  const pairs = []; let excluded = 0;
  const manifests = new Set(report.blocks.map(b=>b.manifest_sha256));
  const checks = report.build_checks || [];
  const installedMode=Object.hasOwn(report.blocks[0]?.builds || {},'installed_pair');
  const restores=checks.filter(c=>c.phase==='after_restore');
  const receiptsValid = installedMode ? installedReceiptsValid(report) :
    manifests.size === 1 && [...manifests].every(hash) && checks.length > 0 &&
    restores.length===1 && checks.at(-1)===restores[0] && restoredInstalledProduct(restores[0]) &&
    checks.every(c=>c.status==='verified' &&
      (c.phase==='after_restore' ? (c.manifest_sha256===undefined || c.manifest_sha256===[...manifests][0]) :
        c.manifest_sha256 === [...manifests][0]) &&
      stableStringify(c.installed)===stableStringify(report.blocks[0]?.builds.installed) &&
      stableStringify(c.integration)===stableStringify(report.blocks[0]?.builds.integration)) &&
    ['baseline','new'].every(arm=>['before_playback','after_block'].every(phase=>
      checks.filter(c=>c.arm===arm && c.phase===phase).length >= report.blocks.filter(b=>b.arm===arm).length));
  for (const group of groups.values()) {
    const a = group.baseline, b = group.new;
    if (!a || !b || !receiptsValid || report.status !== 'complete') { excluded++; continue; }
    const verified = (v,loop) => v.arm_verification?.status === 'verified' && v.arm_verification.loop === loop;
    const ar = rows(a), br = rows(b);
    if (!verified(a,'off') || !verified(b,'on') || b.block !== a.block+1 || a.block !== 2*a.pair ||
        !ar.length || ar.map(r=>r.key).join('|') !== br.map(r=>r.key).join('|')) { excluded++; continue; }
    const arms = {};
    for (const [arm,block,lines] of [['baseline',a,ar],['new',b,br]]) {
      const complete = block.evaluation.measurement_complete === true && block.evaluation.journal_capture_complete === true;
      arms[arm] = {
        calls:direct(lines,r=>r.scene==='A','answered',complete),
        questions:direct(lines,r=>r.scene==='C'||r.scene==='E'||(r.scene==='B'&&r.role==='question'),'answered',complete),
        side_lines:{yes:0,total:0,unknown:0,missing:1},
        // Current interleave/1 does not record this direction of overlap.
        over_answer:{yes:0,total:0,unknown:0,missing:1},
        timing:timings(block,arm),
      };
    }
    pairs.push(arms);
  }
  const regressions = report.architecture?.observed_quality_regressions || [];
  return {sha256:meta.sha256, night:meta.night, lamp:meta.lamp, cohort:identityHash,
    build_mode:installedMode ? 'installed' : 'integration',
    capture_gaps:report.blocks.filter(b=>b.evaluation?.measurement_complete!==true || b.evaluation?.journal_capture_complete!==true).length,
    regressions:regressions.filter(r=>/^[ABCE]_(right|wrong|missed)_regressed$/.test(r)),
    status:report.status, pairs, excluded};
}
export function reportIdentity(report) {
  const identities = report.blocks.map(identity).map(stableStringify);
  if (new Set(identities).size !== 1) throw Error('Build identity changed within report');
  if (Object.hasOwn(report.blocks[0].builds,'installed_pair')) {
    // The producer preserves this endpoint flag and the initial name binary
    // across both arms; different values must not pool as the same experiment.
    const initial=report.build_checks?.[0];
    return stableStringify({builds:identities[0],
      name_sha256:initial?.installed_sha256?.['lamp-name'] ?? null,
      endpoint:initial?.running?.['lamp-voice']?.flags?.LAMP_ENDPOINT_CALLED_QUESTION ?? null,
      controller_sha256:initial?.controller_sha256 ?? null,
      show_sha256:initial?.arm_verification?.show_script_sha256 ?? null});
  }
  return identities[0];
}
export function stableStringify(value) {
  if (Array.isArray(value)) return '['+value.map(stableStringify).join(',')+']';
  if (value && typeof value === 'object') return '{'+Object.keys(value).sort().map(k=>JSON.stringify(k)+':'+stableStringify(value[k])).join(',')+'}';
  return JSON.stringify(value);
}
export function normalizeReviews(reviews = []) {
  return reviews.map(r => {
    if (r.by !== 'Tests' || !Array.isArray(r.reports) || !r.reports.length || !r.reports.every(hash) ||
        new Set(r.reports).size !== r.reports.length ||
        !/^https:\/\/github\.com\/autonomous-ai\/lampOS\/(issues|pull)\/\d+#issuecomment-\d+$/.test(r.source))
      throw Error('A Tests verdict needs pinned reports and a source comment');
    const verdicts = {};
    for (const [key] of measures) if (r.verdicts?.[key] !== undefined) {
      if (!['better','same','worse','not yet sure'].includes(r.verdicts[key])) throw Error('Invalid Tests verdict');
      verdicts[key] = r.verdicts[key];
    }
    return {by:'Tests',reports:[...r.reports].sort(),source:r.source,verdicts};
  });
}
export function summarize(reports, reviews = []) {
  const unique = new Map(reports.map(r=>[r.sha256,r]));
  const selected = [...unique.values()];
  if (new Set(selected.map(r=>r.lamp+'/'+r.cohort+'/'+(r.build_mode || 'integration'))).size > 1)
    throw Error('Select one lamp and build cohort');
  const pairs = selected.flatMap(r=>r.pairs), keys = [...unique.keys()].sort();
  const matchingReviews = reviews.filter(r=>JSON.stringify(r.reports)===JSON.stringify(keys));
  const metrics = {};
  for (const [key] of measures) {
    metrics[key] = {verdict:'not yet sure',sources:[],review_sources:[],baseline:null,new:null};
  }
  for (const arm of ['baseline','new']) {
    for (const key of ['calls','questions','side_lines','over_answer']) {
      const sum = {yes:0,total:0,unknown:0,missing:0,late:0,held:0,not_heard:0};
      for (const p of pairs) for (const k of Object.keys(sum)) sum[k] += p[arm][key][k] || 0;
      metrics[key][arm] = {...sum,kind:'count'};
    }
  }
  const delay = {baseline:[],new:[]}, grant = [], missing = {delay:0,grant:0,baselineGrant:0};
  let baselineGrantNA=0;
  for (const p of pairs) {
    const maps = ['baseline','new'].map(a=>new Map(p[a].timing.samples.map(r=>[r.key,r])));
    missing.delay += p.baseline.timing.missing+p.new.timing.missing;
    missing.grant += p.new.timing.missing;
    missing.baselineGrant += p.baseline.timing.missing;
    for (const r of p.baseline.timing.samples) {
      if (r.reliable && r.grant_na===true) baselineGrantNA++; else missing.baselineGrant++;
    }
    for (const key of new Set([...maps[0].keys(),...maps[1].keys()])) {
      const [a,b] = maps.map(m=>m.get(key));
      if (a?.reliable && b?.reliable && finite(a.delay) && finite(b.delay)) {
        delay.baseline.push(a.delay); delay.new.push(b.delay);
      } else missing.delay++;
    }
    for (const r of p.new.timing.samples) {
      if (r.reliable && finite(r.grant)) grant.push(r.grant); else missing.grant++;
    }
  }
  for (const q of [50,90]) {
    for (const arm of ['baseline','new']) metrics['delay_p'+q][arm] = {
      kind:'ms',value:quantile(delay[arm],q/100),n:delay[arm].length,unknown:missing.delay};
    metrics['grant_p'+q].baseline = baselineGrantNA>0 && !missing.baselineGrant ?
      {kind:'na',n:baselineGrantNA} : {kind:'ms',value:null,n:0,unknown:missing.baselineGrant,structural_na:baselineGrantNA};
    metrics['grant_p'+q].new = {kind:'ms',value:quantile(grant,q/100),n:grant.length,unknown:missing.grant};
  }
  for (const [key] of measures) {
    const metric=metrics[key], candidates=matchingReviews.filter(r=>r.verdicts[key]);
    const supported = value=>value.kind==='na' ? value.n>0 : value.kind==='ms' ?
      value.n>0 && finite(value.value) : value.total>value.unknown;
    const available=pairs.length>0 && supported(metric.baseline) && supported(metric.new);
    const consistent=new Set(candidates.map(r=>r.verdicts[key])).size===1;
    metric.review_sources=[...new Set(candidates.map(r=>r.source))];
    metric.review_reason=!candidates.length ? 'no_review' : !available ? 'unavailable' : !consistent ? 'conflict' : 'applied';
    if (available && consistent) {
      metric.verdict=candidates[0].verdicts[key];metric.sources=metric.review_sources;
    }
  }
  return {metrics,pairs:pairs.length,excluded:selected.reduce((n,r)=>n+r.excluded,0),
    incomplete:selected.filter(r=>r.status!=='complete').length,reports:keys.length};
}

export function validateScoreboard(data) {
  if (data.version !== 'core-loop-scoreboard/1' || !Array.isArray(data.reports) ||
      data.reports.length > 1000 || !Array.isArray(data.reviews) || !Number.isFinite(Date.parse(data.imported_at)))
    throw Error('Unsupported scoreboard file');
  const seen = new Set();
  for (const r of data.reports) {
    if (!hash(r.sha256) || seen.has(r.sha256) || !hash(r.cohort) || !/^lamp-[a-z0-9-]{1,40}$/.test(r.lamp) ||
        !/^\d{4}-\d{2}-\d{2}$/.test(r.night) || !['complete','failed','in_progress'].includes(r.status) ||
        (r.build_mode !== undefined && !['installed','integration'].includes(r.build_mode)) ||
        !count(r.excluded) || !count(r.capture_gaps) || !Array.isArray(r.pairs) ||
        !Array.isArray(r.regressions) || !r.regressions.every(s=>/^[ABCE]_(right|wrong|missed)_regressed$/.test(s)))
      throw Error('Invalid scoreboard report');
    seen.add(r.sha256);
    for (const p of r.pairs) for (const arm of ['baseline','new']) {
      for (const key of ['calls','questions','side_lines','over_answer']) {
        const m=p[arm]?.[key];
        if (!m || !['yes','total','unknown','missing'].every(k=>count(m[k])) || m.yes>m.total || m.unknown>m.total ||
            ['late','held','not_heard'].some(k=>m[k]!==undefined && !count(m[k]))) throw Error('Invalid scoreboard counts');
      }
      const timing=p[arm].timing;
      if (!timing || !count(timing.missing) || !Array.isArray(timing.samples) || timing.samples.some(s=>
        typeof s.key !== 'string' || !/^[ABCDE]\/\d+\/(line|question|legacy_b|unknown)\/\d+\/\d+$/.test(s.key) || typeof s.reliable !== 'boolean' ||
        (s.grant_na!==undefined && typeof s.grant_na!=='boolean') ||
        (s.delay !== null && !finite(s.delay)) || (s.grant !== null && !finite(s.grant)))) throw Error('Invalid scoreboard timing');
    }
  }
  const reviews=normalizeReviews(data.reviews);
  if (reviews.some(r=>r.reports.some(h=>!seen.has(h)))) throw Error('Review names an absent report');
  return {...data,reviews};
}
