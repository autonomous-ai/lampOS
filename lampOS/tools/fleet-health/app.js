(function () {
  'use strict';
  const C = window.HealthCatalog;
  const HOUR = 3600000;
  const STATUS = {
    ok: { label: 'OK', icon: '✓', rank: 1 }, warning: { label: 'Warning', icon: '!', rank: 2 },
    error: { label: 'Error', icon: '×', rank: 3 }, no_data: { label: 'No data', icon: '○', rank: 0 },
    not_used: { label: 'Not used', icon: '—', rank: 0 }, not_fitted: { label: 'Not fitted', icon: '∕', rank: 0 }
  };
  const state = { data: null, view: 'okr', reportKind: 'health', reportPage: 0, lampId: null, okrLampId: null, okrMode: 'everyday', auditIds: null, okrExpanded: {}, okrSearch: '', okrFilter: 'all', metricId: 'answering', range: '24h', bucket: 'auto', samples: false, search: '', status: 'all', detailTable: false };
  const chartRows = new Map();
  const numberFormats = new Map();
  let lastOKRView = null;
  let lastExperience = null;
  const app = document.getElementById('app');
  const dialog = document.getElementById('metric-dialog');
  const notice = document.getElementById('notice');
  const tip = document.getElementById('chart-tooltip');
  const rates = new Set(['voice_attention','voice_admission','answering','answer_completion','wake_first_try','follow_up','group_talk','tasks','expression','motion','reminders']);
  const journeyIds = ['voice_attention','wake_first_try','voice_admission','answering','answer_completion','follow_up','group_talk'];
  const perceptionIds = ['person_detection','head_detection','face_detection','eye_detection','head_direction','gaze_direction'];
  const outcomeNames = { opportunities:'Opportunities', successes:'Successes', failures:'Failures', interruptions:'Interrupted', unknown:'Unknown' };
  const e = value => String(value ?? '').replace(/[&<>"']/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
  const human = value => String(value || '').replace(/[_-]/g, ' ').replace(/^./, char => char.toUpperCase());
  const n = value => typeof value === 'number' && Number.isFinite(value);
  const fmt = (value, digits = 1) => {
    if (!n(value)) return '—';
    if (!numberFormats.has(digits)) numberFormats.set(digits,new Intl.NumberFormat('en',{maximumFractionDigits:digits}));
    return numberFormats.get(digits).format(value);
  };
  const lamps = () => (state.data?.lamps || []).filter(lamp => state.samples || !lamp.sample);
  const selectedLamp = () => (state.data?.lamps || []).find(lamp => lamp.id === state.lampId) || lamps()[0] || null;
  const metric = (lamp, id) => lamp?.metrics[id] || { status:'no_data', value:null, hourly:[], histogram:[], counts:{} };
  const tz = lamp => lamp?.timezone || 'UTC';
  const now = () => Date.parse(state.data?.generatedAt || '') || Date.now();
  const dateTime = (value, lamp, compact = false) => value && Number.isFinite(Date.parse(value)) ? new Intl.DateTimeFormat('en-GB', { timeZone:tz(lamp), day:'2-digit', month:'short', ...(compact ? {} : { year:'numeric' }), hour:'2-digit', minute:'2-digit', hour12:false }).format(new Date(value)) : 'Not recorded';
  const shortDate = (value, lamp) => new Intl.DateTimeFormat('en-GB', { timeZone:tz(lamp), day:'numeric', month:'short' }).format(new Date(value));
  const hourLabel = (value, lamp) => new Intl.DateTimeFormat('en-GB', { timeZone:tz(lamp), hour:'2-digit', minute:'2-digit', hour12:false }).format(new Date(value));
  function age(value) {
    if (!value) return 'Not recorded';
    const seconds = Math.max(0, Math.round((Date.now() - Date.parse(value)) / 1000));
    if (seconds < 60) return 'Just now';
    if (seconds < 3600) return `${Math.floor(seconds / 60)} min ago`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)} h ago`;
    return `${Math.floor(seconds / 86400)} d ago`;
  }
  function duration(seconds) {
    if (!n(seconds)) return 'Not recorded';
    return seconds >= 86400 ? `${fmt(Math.floor(seconds / 86400),0)} d ${Math.floor(seconds % 86400 / 3600)} h` : seconds >= 3600 ? `${Math.floor(seconds / 3600)} h ${Math.floor(seconds % 3600 / 60)} min` : `${Math.floor(seconds / 60)} min`;
  }
  function badge(key, label) {
    const s = STATUS[key] || STATUS.no_data;
    return `<span class="status ${e(key || 'no_data')}"><span aria-hidden="true">${s.icon}</span>${e(label || s.label)}</span>`;
  }
  function evidence(item, value) {
    const level = value.evidenceLevel || (value.status === 'no_data' && item.availability === 'NEW' ? 'not_instrumented' : item.availability === 'Existing' && value.status !== 'no_data' ? 'measured' : 'limited');
    const label = { measured:'Measured', limited:'Limited evidence', not_instrumented:'Not instrumented' }[level];
    return `<span class="evidence ${level}">${label}</span>`;
  }
  function valueText(value, item, withUnit = true) {
    if (!n(value.value)) return ['ok','warning','error'].includes(value.status) ? `Reported ${STATUS[value.status].label.toLowerCase()}` : value.status === 'not_fitted' ? 'Not fitted' : value.status === 'not_used' ? 'No opportunities' : 'Not recorded';
    const unit = value.unit || item?.unit || '';
    return `${fmt(value.value, Math.abs(value.value) < 10 ? 2 : 1)}${withUnit && unit ? ` ${unit}` : ''}`;
  }
  function overall(lamp, level = null) {
    const items = C.items.filter(item => !level || item.level === level);
    const values = items.map(item => metric(lamp,item.id));
    const failures = values.filter(value => value.status === 'error').length;
    const warnings = values.filter(value => value.status === 'warning').length;
    const measured = values.filter(value => ['ok','warning','error'].includes(value.status)).length;
    const missing = values.filter(value => value.status === 'no_data').length;
    const used = values.filter(value => value.status !== 'not_fitted').length;
    const status = failures ? 'error' : warnings ? 'warning' : missing ? 'no_data' : measured ? 'ok' : values.some(value => value.status === 'not_used') ? 'not_used' : 'not_fitted';
    return { status, measured, total:used, missing, failures, warnings, label: status === 'no_data' && measured ? 'Partial data' : STATUS[status].label };
  }
  function sampleTag(lamp) { return lamp.sample ? '<span class="tag sample">SAMPLE</span>' : ''; }
  function lampBucketSeconds(lamp) { return lamp?.bucketSeconds ?? state.data?.bucketSeconds ?? 3600; }
  function rangeScope() {
    if (state.view === 'lamp') return selectedLamp() ? [selectedLamp()] : [];
    if (state.view === 'okr' || state.view === 'audit') return scoreScope();
    return lamps();
  }
  function rangeMode() { return state.view === 'reports' ? 'controlled' : ['okr','audit'].includes(state.view) ? state.okrMode : 'everyday'; }
  function rangeConfig(range = state.range, bucket = state.bucket, mode = rangeMode(), scope = rangeScope()) {
    const hours = { '24h':24, '7d':168, '30d':720 }[range];
    // Comparisons use one shared window. Daily rows are never split or extended into hours.
    const rawHours = mode === 'controlled' ? 1 : (scope.length ? Math.max(...scope.map(lampBucketSeconds)) : lampBucketSeconds(null)) / 3600;
    const stepHours = Math.max(rawHours,bucket === 'hour' ? 1 : bucket === 'day' ? 24 : { '24h':1, '7d':6, '30d':24 }[range]);
    const end = (rawHours===24?Math.floor:Math.ceil)(now() / (rawHours*HOUR)) * rawHours*HOUR;
    return { hours, rawHours, stepHours, count:Math.ceil(hours / stepHours), start:end-hours*HOUR, end, step:stepHours*HOUR };
  }
  function worst(rows) {
    if (!rows.length) return 'no_data';
    if (rows.some(row => row.status === 'error')) return 'error';
    if (rows.some(row => row.status === 'warning')) return 'warning';
    if (rows.some(row => row.status === 'no_data')) return 'no_data';
    if (rows.some(row => row.status === 'ok')) return 'ok';
    return rows.every(row => row.status === 'not_fitted') ? 'not_fitted' : 'not_used';
  }
  function aggregateRows(rows, id) {
    const samples = rows.filter(row => n(row.value));
    const denominated = rows.filter(row => n(row.numerator) && n(row.denominator));
    const denominator = denominated.reduce((sum,row) => sum+row.denominator,0);
    let value = null;
    if (rates.has(id)) {
      if (denominated.length === rows.length && denominator > 0) value = denominated.reduce((sum,row) => sum+row.numerator,0) / denominator * 100;
      else if (samples.length === 1 && rows.length === 1) value = samples[0].value;
    } else if (samples.length) {
      const item = C.byId[id];
      if (item?.unit === 'count') value = samples.reduce((sum,row) => sum+row.value,0);
      else if (id === 'answer_latency' || item?.unit === '°C') value = Math.max(...samples.map(row => row.value));
      else {
        const weighted = samples.every(row => n(row.sampleCount) && row.sampleCount > 0);
        value = weighted ? samples.reduce((sum,row) => sum+row.value*row.sampleCount,0) / samples.reduce((sum,row) => sum+row.sampleCount,0) : samples.reduce((sum,row) => sum+row.value,0) / samples.length;
      }
    }
    return { value, status:worst(rows), sampleCount:rows.length && rows.every(row => n(row.sampleCount)) ? rows.reduce((sum,row) => sum+row.sampleCount,0) : null, numerator:denominated.length === rows.length && rows.length ? denominated.reduce((sum,row) => sum+row.numerator,0) : null, denominator:denominated.length === rows.length && rows.length ? denominator : null, recordedHours:rows.length };
  }
  function buckets(lamp, id, config = rangeConfig(state.range,state.bucket,'everyday')) {
    const byBucket = Array.from({ length:config.count }, () => []);
    for (const row of metric(lamp,id).hourly || []) {
      const at = Date.parse(row.at);
      if (at >= config.start && at < config.end) byBucket[Math.floor((at-config.start)/config.step)].push(row);
    }
    return byBucket.map((rows,index) => ({ at:new Date(config.start+index*config.step).toISOString(), end:new Date(Math.min(config.end,config.start+(index+1)*config.step)).toISOString(), ...aggregateRows(rows,id) }));
  }
  function scopeLabel(value) {
    if(value.valueScope==='scanned_records')return 'Scanned records; time unavailable';
    if(value.valueScope==='covered_buckets')return 'Selected recorded buckets';
    return value.windowLabel || 'Current snapshot';
  }
  function displayedMetric(lamp,id,config=rangeConfig(state.range,state.bucket,'everyday')) {
    const value=metric(lamp,id);
    if(value.valueScope!=='covered_buckets')return value;
    const rows=(value.hourly||[]).filter(row=>Date.parse(row.at)>=config.start&&Date.parse(row.at)<config.end);
    const total=aggregateRows(rows,id),counts={};
    for(const key of Object.keys(outcomeNames))if(rows.length&&rows.every(row=>n(row.counts?.[key])))counts[key]=rows.reduce((sum,row)=>sum+row.counts[key],0);
    const eligibleDenominator=rows.length&&rows.every(row=>n(row.eligibleDenominator))?rows.reduce((sum,row)=>sum+row.eligibleDenominator,0):total.denominator;
    return {...value,value:total.value,status:rows.length?total.status:'no_data',counts,eligibleDenominator,sampleCount:total.sampleCount};
  }
  function compare(lamp, id) {
    const config = rangeConfig(state.range,state.bucket,'everyday');
    const rows = metric(lamp,id).hourly || [];
    const current = aggregateRows(rows.filter(row => Date.parse(row.at)>=config.start && Date.parse(row.at)<config.end),id);
    const previous = aggregateRows(rows.filter(row => Date.parse(row.at)>=config.start-config.hours*HOUR && Date.parse(row.at)<config.start),id);
    if (!n(current.value) || !n(previous.value)) return '<span class="muted">Previous period not recorded</span>';
    const delta = current.value-previous.value;
    return `<span class="comparison">${delta>0?'+':''}${fmt(delta)} ${e(metric(lamp,id).unit || C.byId[id]?.unit || '')} vs previous recorded period</span>`;
  }
  function strip(lamp, id, config = rangeConfig(state.range,state.bucket,'everyday'), fleet = false) {
    let rows;
    if (fleet) {
      rows = Array.from({ length:config.count },(_,i) => {
        const at=config.start+i*config.step;
        const all=C.items.flatMap(item=>(metric(lamp,item.id).hourly||[]).filter(row=>Date.parse(row.at)>=at && Date.parse(row.at)<at+config.step));
        return { at:new Date(at).toISOString(), end:new Date(at+config.step).toISOString(), status:worst(all), value:null, recordedHours:all.length };
      });
    } else rows = buckets(lamp,id,config);
    const key = `${lamp.id}:${id}:${config.hours}:${config.stepHours}`;
    chartRows.set(key,{ rows,lamp,id });
    const paths = Object.fromEntries(Object.keys(STATUS).map(status=>[status,[]]));
    rows.forEach((row,index)=>paths[row.status].push(`M${index*9+1},2h6v16h-6Z`));
    return `<div class="strip-wrap${config.count>72?' wide-strip':''}" style="--strip-width:${config.count*9}px"><svg class="history-strip" viewBox="0 0 ${config.count*9} 20" preserveAspectRatio="none" role="img" aria-label="${e(fleet?'Recorded fleet health':C.byId[id]?.title)} history: ${config.count} ${config.stepHours===1?'hourly':config.stepHours===24?'daily':`${config.stepHours}-hour`} cells. Missing cells are not recorded." data-strip-key="${e(key)}">${Object.entries(paths).filter(([,parts])=>parts.length).map(([status,parts])=>`<path class="cell-${status}" d="${parts.join('')}"/>`).join('')}</svg></div>`;
  }
  function toolbar(okr = false) {
    const daily=rangeConfig(state.range,state.bucket,okr?state.okrMode:'everyday').rawHours===24;
    const ranges=daily?[['24h','1 completed day'],['7d','7 completed days'],['30d','30 completed days']]:[['24h','24 hours'],['7d','7 days'],['30d','30 days']];
    const note=daily?'Completed UTC days only; the current partial day and hourly detail are excluded.':okr?'Only evidence with a recorded time in this range can contribute.':'Changes the view, not collection or scheduling.';
    return `<div class="view-toolbar"><div class="range-switch" role="group" aria-label="History range">${ranges.map(([key,label])=>`<button type="button" data-range="${key}" aria-pressed="${state.range===key}">${label}</button>`).join('')}</div>${okr?'':`<label class="select-label">Display buckets<select id="bucket-select" aria-label="Display bucket size">${[['auto','Auto'],['hour','Hour'],['day','Day']].map(([key,label])=>`<option value="${key}"${state.bucket===key?' selected':''}${key==='hour'&&daily?' disabled':''}>${label}${key==='hour'&&daily?' (unavailable)':''}</option>`).join('')}</select></label>`}<span class="toolbar-note">${note}</span>${(state.data?.lamps||[]).some(l=>l.sample)?`<label class="check-label"><input id="sample-toggle" type="checkbox"${state.samples?' checked':''}>Include samples</label>`:''}</div>`;
  }
  function heading(title, description, eyebrow='LAMP SELF-EVALUATION') {
    return `<div class="page-heading"><div><p class="eyebrow">${e(eyebrow)}</p><h1>${e(title)}</h1><p class="lead">${e(description)}</p></div></div>`;
  }
  function stat(label, value, note, tone='') { return `<div class="stat-card ${tone}"><p>${e(label)}</p><strong>${e(value)}</strong><span>${e(note)}</span></div>`; }
  function blank(title, copy, action=true) {
    return `<section class="empty-state"><span class="empty-icon" aria-hidden="true">▥</span><h2>${e(title)}</h2><p>${e(copy)}</p>${action?'<button class="button primary" type="button" data-open-file>Open health JSON</button>':''}</section>`;
  }
  function evaluateOKR(selected, mode = state.okrMode) {
    if (!window.LampOKR?.evaluate) return null;
    const config = rangeConfig(state.range,state.bucket,mode,selected);
    const scoped = selected.map(lamp=>({...lamp,bucketSeconds:lampBucketSeconds(lamp)}));
    return window.LampOKR.evaluate(scoped, { start:config.start, end:config.end, mode });
  }
  function scoreScope() {
    const available=lamps();
    return state.okrLampId ? available.filter(lamp=>lamp.id===state.okrLampId) : available;
  }
  function scorecardView() {
    const scope=scoreScope();
    const options={lampIds:scope.map(lamp=>lamp.id),includeSamples:state.samples,now:Date.now()};
    const rows=window.LampExperience.evaluate(state.data?.measurements,options);
    const diagnosticRows=window.LampExperience.evaluateDiagnostics(state.data?.measurements,options);
    lastExperience={rows,diagnosticRows,scope};
    const chosen=scope.length===1 && state.okrLampId?scope[0]:null;
    const header=`<div class="experience-heading"><div><p class="eyebrow">Experience · Quality · Delivery</p><h1>${chosen?`${e(chosen.id)} scorecard`:'Fleet scorecard'}</h1><p class="muted">The same eight outcomes, across the fleet and on each lamp.</p></div><label class="score-scope" for="okr-scope"><span class="sr-only">Lamp scope</span><select id="okr-scope"><option value=""${!state.okrLampId?' selected':''}>All imported lamps</option>${lamps().map(lamp=>`<option value="${e(lamp.id)}"${state.okrLampId===lamp.id?' selected':''}>${e(lamp.id)}${lamp.pinned?' · pinned':''}${lamp.sample?' · SAMPLE':''}</option>`).join('')}</select></label></div>`;
    const scopeNote=`<div class="experience-scope"><span>${scope.length} imported lamp${scope.length===1?'':'s'}${scope.some(lamp=>lamp.sample)?' · INCLUDES SAMPLE':''}</span><span>Older than 7 days is stale</span></div>`;
    const table=`<table class="experience-table"><caption class="sr-only">Eight experience outcomes: latest qualified result, diagnostic context, target, measurement date and comparable trend</caption><thead><tr><th scope="col">Outcome</th><th scope="col">Latest</th><th scope="col">Target</th><th scope="col">Measured</th><th scope="col">Trend</th></tr></thead><tbody>${rows.map(row=>`<tr data-experience-row="${e(row.id)}"><th scope="row"><button class="experience-name" type="button" data-experience-detail="${e(row.id)}">${e(row.title)}</button>${row.fleetWide?'<small>Fleet release</small>':row.replay?'<small>Recorded audio replay</small>':''}</th><td data-label="Latest"><strong>${e(experienceValue(row.value,row.unit))}</strong>${experienceStatus(row)}${experienceDiagnostics(row,chosen)}</td><td data-label="Target">${e(experienceTarget(row))}</td><td data-label="Measured">${row.measuredAt?`<time datetime="${e(row.measuredAt)}" title="${e(dateTime(row.measuredAt,chosen))} ${e(tz(chosen))}">${e(shortDate(row.measuredAt,chosen))}</time><small>${e(age(row.measuredAt))}</small>`:'<span class="muted">Not recorded</span>'}</td><td data-label="Trend">${experienceTrend(row)}</td></tr>`).join('')}</tbody></table>`;
    return header+scopeNote+(!scope.length?'<div class="score-empty"><p>No lamp data loaded.</p><button class="button" type="button" data-open-file>Open health JSON</button></div>':'')+table+`<div class="experience-footer"><p>Open an outcome for its evidence and feature evaluations. Candidate results stay in the detail.</p><button class="text-link" type="button" data-all-evaluations>All feature evaluations</button></div>`+diagnosticRowsView(diagnosticRows,chosen);
  }
  function diagnosticRowsView(rows,lamp) {
    return `<section class="usage-diagnostics" aria-labelledby="usage-diagnostics-title"><h2 id="usage-diagnostics-title">Journal interaction diagnostics</h2><p class="muted">Diagnostic only. Counts have no target or pass/fail score. Rates use measured hours of use; a wall day or journal span cannot supply missing exposure. Select a row for history and sources.</p><table class="experience-table usage-diagnostic-table"><caption class="sr-only">Six diagnostic rows, separate from the eight experience outcomes</caption><thead><tr><th scope="col">Diagnostic</th><th scope="col">Latest observation per lamp</th></tr></thead><tbody>${rows.map(row=>`<tr data-diagnostic-row="${e(row.id)}"><th scope="row"><button class="experience-name" type="button" data-diagnostic-detail="${e(row.id)}">${e(row.title)}</button><small>Diagnostic only</small></th><td data-label="Latest observation">${experienceDiagnostics(row,lamp)||'<span class="muted">No current diagnostic imported</span>'}</td></tr>`).join('')}</tbody></table></section>`;
  }
  function experienceValue(value,unit) {
    if(!n(value))return 'Not measured';
    if(unit==='percent')return `${fmt(value)}%`;
    if(unit==='milliseconds')return `${fmt(value/1000,2)} s`;
    if(unit==='promotions')return `${fmt(value,0)} promotion${value===1?'':'s'}`;
    return `${fmt(value,2)} / ${unit==='per_hour'?'h':'12 h'}`;
  }
  function experienceTarget(row) {
    if(row.targetLabel)return row.targetLabel;
    return `${row.direction==='higher'?'≥':'≤'} ${experienceValue(row.target,row.unit)}`;
  }
  function experienceStatus(row) {
    if(row.status==='no_data' && !row.history.length)return '';
    const status={met:['✓','At target'],below_target:['!','Below target'],stale:['◷','Stale'],partial:['◐','Partial fleet'],not_due:['—','Not a working day'],measured:['○','Measured'],no_data:['○',row.history.length?'Unverified':'Not recorded']}[row.status];
    const coverage=!row.fleetWide&&row.lampsInScope>1?` · ${row.reportingLamps}/${row.lampsInScope} lamps`:'';
    return `<small class="experience-status ${e(row.status)}"${row.reasonText?` title="${e(row.reasonText)}"`:''}><span aria-hidden="true">${status[0]}</span> ${status[1]}${coverage}${row.sample?' · SAMPLE':''}</small>`;
  }
  function experienceTrend(row) {
    if(row.delta===null)return `<span class="muted">${row.previous.length?'Not comparable':'No earlier data'}</span>`;
    const unit=row.unit==='percent'?' pp':row.unit==='milliseconds'?' s':row.unit==='promotions'?'':row.unit==='per_hour'?' / h':' / 12 h';
    const delta=row.unit==='milliseconds'?row.delta/1000:row.delta;
    const label={improved:'Improved',worsened:'Worsened',unchanged:'Unchanged'}[row.trend];
    return `<span class="experience-trend ${e(row.trend)}">${delta>0?'+':''}${fmt(delta,2)}${unit}<small>${label}</small></span>`;
  }
  function measurementValue(record) {
    if(Object.hasOwn(window.LampExperience.contract.diagnostics,record.method)) {
      const info=window.LampExperience.diagnosticInfo(record);
      const usage=window.LampExperience.contract.diagnostics[record.method].durationBasis==='hours_of_use';
      const labels={wakes:'wakes',answeredTurns:'answered turns',heldBackTurns:'held-back turns',
        listeningShown:'Listening shown',listeningWithoutAnswer:'Listening without an answer',
        knownSightings:'known sightings',unknownSightings:'unknown sightings',...(usage?{events:'events total',unknown:'unknown'}:{})};
      const counts=Object.entries(labels).filter(([key])=>key in record).map(([key,label])=>`${fmt(record[key],0)} ${label}`);
      if('durationSeconds'in record) {
        counts.push(usage?(record.durationSeconds===null?'hours of use unknown':`${fmt(record.durationSeconds/3600,2)} measured h of use`):
          record.durationSeconds===null?'observed duration unknown':`${fmt(record.durationSeconds/3600,2)} observed h`);
        counts.push(info.rates?(usage?'Diagnostic rate: ':'')+Object.entries(info.rates).map(([key,value])=>`${fmt(value,2)} ${key==='events'?'events':labels[key]} / ${usage?'h of use':'h'}`).join(' · '):'Rate unavailable');
      }
      return counts.join(' · ');
    }
    if('passed'in record)return record.opportunities?`${fmt(record.passed,0)} / ${fmt(record.opportunities,0)} (${fmt(100*record.passed/record.opportunities)}%)`:'No opportunities';
    if('medianMs'in record)return `${fmt(record.medianMs/1000,2)} s · ${fmt(record.sampleCount,0)} answers`;
    if('durationSeconds'in record)return `${fmt(record.events,0)} events · ${record.durationSeconds===null?'observed duration unknown':`${fmt(record.durationSeconds/3600,2)} observed h`}`;
    return `${fmt(record.events,0)} promotions`;
  }
  function experienceDiagnostics(row,lamp,limit=3) {
    const groups=row.diagnostics;
    if(!groups.length)return '';
    return groups.slice(0,limit).map(group=>{
      const record=group.records[0],info=window.LampExperience.diagnosticInfo(record);
      const time=record.measuredAt?`<time datetime="${e(record.measuredAt)}">${e(dateTime(record.measuredAt,lamp))}</time>`:'Time not recorded';
      const boundaries=[...new Set(group.records.map(value=>window.LampExperience.diagnosticInfo(value).boundary))].join(' · ');
      const untrusted=group.records.some(value=>!value.clockTrusted);
      return `<div class="experience-diagnostic" data-experience-diagnostic="${e(row.id)}"><small><b>Latest diagnostic · ${e(record.lampId||'Fleet release')}${record.sample?' · SAMPLE':''}</b></small>
        <small>${group.ambiguous?'Conflicting diagnostics at this time':e(info.title)}</small>
        ${group.ambiguous?'':`<small>${e(measurementValue(record))}</small>`}
        <small>${time} · ${e(tz(lamp))}${untrusted?' · Unverified time':''}</small>
        <small>Diagnostic only · ${e(boundaries)}</small>
        <small>Observed window: ${group.ambiguous?'Conflicting records; inspect measurement history.':record.windowStart?`${e(dateTime(record.windowStart,lamp))} to ${e(dateTime(record.windowEnd,lamp))}`:'Not recorded'}</small>
        ${!group.ambiguous&&info.reasonText?`<small>${e(info.reasonText)}</small>`:''}${!group.ambiguous&&info.rateReasonText?`<small>Rate unavailable: ${e(info.rateReasonText)}</small>`:''}</div>`;
    }).join('')+(groups.length>limit?`<small>${groups.length-limit} more lamps have diagnostics. Select a lamp to see its latest diagnostic.</small>`:'');
  }
  function exposureDetail(record,lamp) {
    if(!record.exposureWindows)return '';
    const windows=record.exposureWindows;
    return `<p>Covered periods: ${windows.length}</p><ul>${windows.slice(0,8).map(period=>
      `<li>${e(dateTime(period.start,lamp))} to ${e(dateTime(period.end,lamp))}</li>`).join('')}</ul>${windows.length>8?`<p>${windows.length-8} further periods in the source bundle.</p>`:''}`;
  }
  function openDiagnosticDetail(id) {
    const row=lastExperience?.diagnosticRows.find(item=>item.id===id);
    if(!row)return;
    const scope=lastExperience.scope,lamp=scope.length===1?scope[0]:null;
    const history=row.history.slice(0,100);
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">Diagnostic only · ${lamp?e(lamp.id):'Imported lamps'}</p><h2 id="metric-title">${e(row.title)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close diagnostic detail">×</button></header><div class="detail-body experience-detail"><p>${e(row.boundary)} These observations cannot qualify an experience headline and have no target or pass/fail score.</p>${experienceDiagnostics(row,lamp,100)||'<p>No current diagnostic imported.</p>'}<section><h3>Measurement history</h3><p class="muted">${history.length} of ${row.history.length} records. Candidates stay in history; counts and rates are per lamp.</p>${history.length?`<div class="table-scroll" tabindex="0" role="region" aria-label="Diagnostic measurement history"><table class="supporting-table experience-history"><thead><tr><th scope="col">Measured / lamp</th><th scope="col">Diagnostic totals and rate</th><th scope="col">Method / source</th></tr></thead><tbody>${history.map(record=>{
      const info=window.LampExperience.diagnosticInfo(record);
      return `<tr><td>${e(dateTime(record.measuredAt,lamp))}<small>${e(record.lampId)}${record.sample?' · SAMPLE':''}</small><small>${record.channel==='candidate'?'Candidate · not current':'Current'}</small></td><td>${e(measurementValue(record))}<small>${record.complete?'Complete':'Incomplete'} · ${record.clockTrusted?'Verified source clock':'Unverified time'}</small>${info.rateReasonText?`<small>Rate unavailable: ${e(info.rateReasonText)}</small>`:''}</td><td><span class="mono">${e(record.method)}</span><details><summary>Provenance</summary><p>Build: ${e(record.build)}</p><p>Cohort: ${e(record.cohort)}</p><p class="mono">SHA-256: ${e(record.source.sha256)}</p><p>Observed window: ${e(dateTime(record.windowStart,lamp))} to ${e(dateTime(record.windowEnd,lamp))} · ${e(tz(lamp))}</p>${record.source.reference?`<a href="${e(record.source.reference)}" target="_blank" rel="noopener noreferrer">Source report</a>`:'No public source link'}</details></td></tr>`;
    }).join('')}</tbody></table></div>`:'<p>No measurements imported for this diagnostic.</p>'}</section><p>Aggregate counts and measured duration only. No words, audio, images, request IDs, face IDs or account IDs.</p></div>`;
    dialog.showModal();
  }
  function openExperienceDetail(id) {
    const row=lastExperience?.rows.find(item=>item.id===id);
    if(!row)return;
    const scope=lastExperience.scope,selected=scope.length===1?scope[0]:null;
    const support=window.LampOKR.krs.filter(kr=>window.LampExperience.owner(kr)===id);
    const domains=window.LampOKR.objectives.map(objective=>({...objective,count:support.filter(kr=>kr.objective===objective.id).length})).filter(objective=>objective.count);
    const history=row.history.slice(0,100);
    const sourceLink=source=>source.reference?`<a href="${e(source.reference)}" target="_blank" rel="noopener noreferrer">Source report</a>`:'No public source link';
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">${row.fleetWide?'Fleet release':selected?e(selected.id):'Fleet outcome'}</p><h2 id="metric-title">${e(row.title)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close outcome detail">×</button></header><div class="detail-body experience-detail"><p>${e(row.definition)}</p><div class="experience-reading"><strong>${e(experienceValue(row.value,row.unit))}</strong>${experienceStatus(row)}<span>Target ${e(experienceTarget(row))}</span></div>${row.measuredAt?`<p>Headline measured: <time datetime="${e(row.measuredAt)}">${e(dateTime(row.measuredAt,selected))}</time> · ${e(tz(selected))}</p>`:''}${experienceDiagnostics(row,selected,100)}${row.reasonText?`<p>${e(row.reasonText)}</p>`:''}${row.stale?'<p>This result is older than seven days and needs a new measurement.</p>':''}${row.id==='knows_you'?'<p class="experience-caveat">The desk rule is provisional. A recognition prediction alone cannot establish that the identity was correct.</p>':''}${row.id==='ghosts'?'<p class="experience-caveat">Confirmed empty, lit windows must total at least nine covered hours. Dark, unknown-light and interrupted hours do not count. The 12-hour figure is a rate; actual covered periods appear in provenance.</p>':''}<dl class="score-provenance"><dt>Cadence</dt><dd>${e(row.cadence)}</dd><dt>Coverage</dt><dd>${row.fleetWide?'One fleet promotion record; installation is measured separately':`${row.reportingLamps} of ${row.lampsInScope} lamps have qualified current evidence`}</dd><dt>Trend</dt><dd>${experienceTrend(row)} · same method, cohort and lamp population required</dd><dt>Privacy</dt><dd>Aggregate counts, durations and fixed outcomes. No words, audio, images or person identities.</dd></dl><section><h3>Measurement history</h3>${history.length?`<p class="muted">${history.length<row.history.length?`Latest ${history.length} of ${row.history.length}`:`${history.length}`} records. Unqualified and candidate measurements are retained below.</p><div class="table-scroll" tabindex="0" role="region" aria-label="Outcome measurement history"><table class="supporting-table experience-history"><thead><tr><th scope="col">Measured / lamp</th><th scope="col">Observed result</th><th scope="col">Method / build</th><th scope="col">Evidence</th></tr></thead><tbody>${history.map(record=>`<tr><td>${e(dateTime(record.measuredAt,selected))}<small>${e(record.lampId||'Fleet release')}</small></td><td>${e(measurementValue(record))}<small>${window.LampExperience.diagnosticInfo(record).reason?'Diagnostic · not headline · ':''}${record.complete?'Complete':'Incomplete'}${record.unknown?` · ${fmt(record.unknown,0)} unknown`:''}${record.ageBand?` · ${e(human(record.ageBand))}`:''}</small></td><td><span class="mono">${e(record.method)}</span><small>${e(record.build)}</small><small>${e(record.channel==='candidate'?'Candidate · not current':'Current')}</small></td><td>${sourceLink(record.source)}<small>${record.clockTrusted?'Verified source clock':'Unverified time'}${record.sample?' · SAMPLE':''}</small><details><summary>Provenance</summary><p class="mono">SHA-256: ${e(record.source.sha256)}</p><p>Cohort: ${e(record.cohort)}</p><p>${e(dateTime(record.windowStart,selected))} to ${e(dateTime(record.windowEnd,selected))} · ${e(tz(selected))}</p>${exposureDetail(record,selected)}</details></td></tr>`).join('')}</tbody></table></div>`:'<p class="muted">No measurements imported for this outcome.</p>'}</section><section><h3>Feature evaluations</h3><p class="muted">${support.length} supporting evaluations. Each keeps its own target and evidence; the headline does not certify them.</p><ul class="experience-domains">${domains.map(domain=>`<li>${e(domain.title)} <span>${domain.count}</span></li>`).join('')}</ul><button class="button" type="button" data-experience-audit="${e(id)}">Explore these evaluations</button></section></div>`;
    dialog.showModal();
  }
  function backendDataSummary() {
    const listed=(state.data?.lamps||[]).filter(lamp=>lamp.backend);
    if(!listed.length)return '';
    const times=listed.map(lamp=>lamp.backend.listedAt).sort((a,b)=>Date.parse(a)-Date.parse(b));
    const refresh=times[0]===times.at(-1)?dateTime(times[0],null):`${dateTime(times[0],null)} to ${dateTime(times.at(-1),null)}`;
    const fetched=listed.filter(lamp=>lamp.backend.healthFetch);
    return `<section class="data-section"><div><h2>Backend fleet reports</h2><p>${listed.length} listed lamp${listed.length===1?'':'s'} · ${listed.filter(lamp=>lamp.backend.lastReportAt).length} with a last report · ${fetched.length} health-report fetch${fetched.length===1?'':'es'}</p><p class="data-context">Fleet list refreshed ${e(refresh)} UTC. Backend metadata describes uploaded reports; snapshot health and evaluation gaps stay separate.</p></div><button class="text-link" type="button" data-nav="reports">Review report imports</button></section>`;
  }
  const backendStops=Object.freeze({complete:'Complete',page_limit:'Page limit',request_limit:'Request limit',api_error:'API error',pagination_changed:'Pagination changed',projection_limit:'Projection limit'});
  function reportHistory(lamp,kind) { return kind==='crash'?lamp.crashReports:lamp.healthReports; }
  function backendFetchView(lamp,kind='health') {
    const backend=lamp.backend;
    if(!backend)return '';
    const fetch=kind==='crash'?backend.crashFetch:backend.healthFetch;
    const label=kind==='crash'?'Crash':'Health';
    const cursor=fetch?.mode==='cursor';
    const status=cursor?`Cursor window read: ${fetch.pageScanComplete?'End of window read reached':'Incomplete'}`:`Page scan: ${fetch?.pageScanComplete?'Complete':'Incomplete'}`;
    const boundary=cursor?'Reaching the end of the requested window does not establish continuous history or healthy operation.':'A complete page scan does not establish continuous history or healthy operation.';
    return `<section class="data-section"><div><h2>Backend import</h2><p>Fleet list refreshed <span class="mono">${e(backend.listedAt)}</span> · Last backend report <span class="mono">${e(backend.lastReportAt||'Not reported')}</span></p>${fetch?`<p><strong>${status}</strong> · Stop: ${e(backendStops[fetch.stop])}</p><p>Fetched <span class="mono">${e(fetch.fetchedAt)}</span> · ${fetch.pages} pages · ${fetch.received} reports received${cursor?'':` · API-reported available: ${fetch.available===null?'Unknown':fetch.available}`}</p>`:`<p>${label} reports have not been fetched in this import.</p>`}${fetch&&reportHistory(lamp,kind)&&['api_error','pagination_changed'].includes(fetch.stop)?'<p>Existing sampled history is retained separately from this failed fetch.</p>':''}<p class="data-context">${boundary} Limits and fetch errors describe this import; gaps remain unknown.</p></div></section>`;
  }
  function backendLampView(lamp) {
    const backend=lamp.backend;
    if(!backend)return '';
    return `<section class="data-section"><div><h2>Backend report</h2><p>Last reported build <span class="mono">${e(backend.reportedBuild||'Not reported')}</span> · Last report <span class="mono">${e(backend.lastReportAt||'Not reported')}</span></p><p class="data-context">Fleet list refreshed ${e(dateTime(backend.listedAt,null))} UTC. These are reported values, separate from the snapshot below.</p></div><button class="text-link" type="button" data-open-reports="${e(lamp.id)}">View health reports</button></section>`;
  }
  function dataView() {
    const total=(state.data?.lamps||[]).length;
    return `<div class="score-page-heading"><h1>Data</h1><p>Sources, evidence views and the complete evaluation record.</p></div><section class="data-section"><div><h2>Current import</h2><p>${total?`${total} lamp${total===1?'':'s'} imported`:'No lamp data loaded'} · ${state.data?.generatedAt?e(dateTime(state.data.generatedAt,null))+' UTC':'Time not recorded'}</p></div><button class="button" type="button" id="load-data" data-open-file>Open health JSON</button></section>${backendDataSummary()}<section class="data-section data-evidence"><div><h2>Evidence view</h2><p>Choose the evidence used by supporting feature evaluations. The eight headline outcomes keep their own measurement sources.</p></div><div class="range-switch" role="group" aria-label="OKR evidence mode">${[['everyday','Recorded interactions'],['controlled','Controlled evaluation']].map(([mode,label])=>`<button type="button" data-okr-mode="${mode}" aria-pressed="${state.okrMode===mode}">${label}</button>`).join('')}</div><p class="data-context">Recorded interactions may include office tests when their origin was not recorded. Controlled evaluations retain their own reference cases and build cohorts.</p><button class="text-link" type="button" data-all-evaluations>View feature evaluations</button></section>${(state.data?.lamps||[]).some(lamp=>lamp.sample)?`<section class="data-section"><div><h2>Sample data</h2><p>Samples remain labelled and are excluded by default.</p></div><label class="check-label"><input id="sample-toggle" type="checkbox"${state.samples?' checked':''}>Include samples</label></section>`:''}<section class="data-links"><button class="data-link-row" type="button" data-nav="reports" data-report-kind="health"><span><strong>Health reports</strong><small>Recorded parts, temperatures and builds from authorized imports</small></span></button><button class="data-link-row" type="button" data-nav="reports" data-report-kind="crash"><span><strong>Crash reports</strong><small>Reported service failures, with time and coverage limits</small></span></button><button class="data-link-row" type="button" data-all-evaluations><span><strong>All evaluations</strong><small>Every feature, measurement gap, denominator and source</small></span></button><button class="data-link-row" type="button" data-nav="about"><span><strong>Sources and coverage</strong><small>Collection boundaries, privacy and the on-lamp design</small></span></button><button class="data-link-row" type="button" data-nav="fleetaudit"><span><strong>Fleet diagnostic detail</strong><small>Health history, build distribution and recorded problems</small></span></button></section><p class="data-local-note">Files stay local. This dashboard sends no telemetry.</p>`;
  }
  function reportBadge(level) {
    return badge(level==='warn'?'warning':level==='stale'?'no_data':level||'no_data',
      level==='stale'?'Stale':level?`Reported ${level==='warn'?'warning':level==='ok'?'OK':level}`:'Not reported');
  }
  function reportCoverage(history,kind) {
    const issues=Object.entries(history.counters.reasons).filter(([,count])=>count>0);
    const exclusions=kind==='health'?`<dt>Overlapping counter blocks omitted</dt><dd>${history.exclusions.metrics_samples}</dd><dt>Repeating skill-day blocks omitted</dt><dd>${history.exclusions.skills_samples}</dd>`:'';
    const note=kind==='crash'?'Producer rate limits, exit-note retention and bounded queues can omit failures. Report counts are not total incidents.':'An input ending normally does not prove a complete backend archive.';
    return `<details class="report-coverage"><summary>Import coverage and limits</summary><dl class="score-provenance"><dt>Requested window</dt><dd>${e(history.window.from)} to ${e(history.window.to)} · end excluded</dd><dt>Archive completeness</dt><dd>Unknown</dd><dt>Read stopped at</dt><dd>${e(human(history.coverage.reader_stop))}</dd><dt>Trusted-clock reports</dt><dd>${history.coverage.trusted_samples}</dd><dt>Reports with matching device identity</dt><dd>${history.coverage.identity_verified_samples} / ${history.records.length}</dd><dt>Conflicting source keys excluded</dt><dd>${history.counters.conflicting_source_keys}</dd>${exclusions}</dl>${issues.length?`<table><thead><tr><th>Import observation</th><th>Messages</th></tr></thead><tbody>${issues.map(([reason,count])=>`<tr><td>${e(human(reason))}</td><td>${count}</td></tr>`).join('')}</tbody></table>`:''}<p class="small-note">${note} Identity matching checks the supplied scope; it does not independently authenticate an export.</p></details>`;
  }
  function reportRow(row,index,lamp,kind) {
    const clockLabel=kind==='crash'?(row.clock_synced===null?'Clock unknown':'Clock not synchronized'):'Clock not trusted';
    const reported=`<td class="mono">${e(row.reported_at)}${row.time_trusted?'':`<small class="report-clock-warning">${clockLabel}</small>`}</td>`;
    const details=`<td><button class="text-link" type="button" data-report-sample="${index}" data-report-lamp="${e(lamp.id)}" data-report-kind="${kind}" aria-label="Open ${kind} report ${e(row.reported_at)}">Details</button></td>`;
    if(kind==='crash')return `<tr>${reported}<td><span class="mono">${e(row.unit)}</span><small>Result: ${e(human(row.result))}</small></td><td class="mono">${e(row.build||'Not reported')}</td><td><span>${e(row.signal||'Signal not reported')} · Code: ${n(row.exit_code)?fmt(row.exit_code,0):'Not reported'}</span><small>Ran: ${n(row.ran_s)?`${fmt(row.ran_s,0)} s`:'Not reported'}</small><small>Restarts since boot: ${n(row.restarts_since_boot)?fmt(row.restarts_since_boot,0):'Not reported'}</small></td>${details}</tr>`;
    return `<tr>${reported}<td class="mono">${e(row.build||'Not reported')}</td><td>${reportBadge(row.level)}</td><td>${n(row.board?.hottest_c)?`${fmt(row.board.hottest_c)} °C`:'Not reported'}</td>${details}</tr>`;
  }
  function crashReportGroups(scope=lamps()) {
    const grouped=new Map();
    for(const lamp of scope)for(const row of lamp.crashReports?.records||[]) {
      const key=JSON.stringify([lamp.sample,row.unit,row.result,row.build]);
      if(!grouped.has(key))grouped.set(key,{sample:lamp.sample,unit:row.unit,result:row.result,build:row.build,reports:0,unknownClock:0,lamps:new Map()});
      const group=grouped.get(key);
      if(!group.lamps.has(lamp.id))group.lamps.set(lamp.id,{lamp,reports:0,unknownClock:0});
      const contribution=group.lamps.get(lamp.id);
      group.reports+=1;contribution.reports+=1;
      if(!row.time_trusted){group.unknownClock+=1;contribution.unknownClock+=1;}
    }
    return [...grouped.values()].sort((a,b)=>Number(a.sample)-Number(b.sample)||a.unit.localeCompare(b.unit)||a.result.localeCompare(b.result)||(a.build||'').localeCompare(b.build||''));
  }
  function crashLampCoverage(lamp,contribution=null) {
    const history=lamp.crashReports;
    const count=contribution?`${contribution.reports} matching reports`:`${history?.records.length??0} retained reports`;
    return `<details class="report-coverage"><summary>${e(lamp.id)} ${sampleTag(lamp)} · ${history?count:'No archive imported'}</summary>${contribution?`<p class="small-note">This group: ${contribution.reports} reports; ${contribution.unknownClock} with an unknown or untrusted clock.</p>`:''}${history?`<dl class="score-provenance"><dt>Retained window</dt><dd>${e(history.window.from)} to ${e(history.window.to)} · end excluded</dd><dt>Retained archive</dt><dd>${history.records.length} projected reports; ${history.records.filter(row=>!row.time_trusted).length} with an unknown or untrusted clock</dd><dt>Archive completeness</dt><dd>Unknown</dd><dt>Read stopped at</dt><dd>${e(human(history.coverage.reader_stop))}</dd></dl>`:'<p class="small-note">No crash archive is imported. This is not evidence of zero failures.</p>'}${backendFetchView(lamp,'crash')||'<p class="small-note">No recorded crash fetch. Any retained archive was supplied separately.</p>'}<p class="small-note"><button class="text-link" type="button" data-open-reports="${e(lamp.id)}" data-report-kind="crash">View lamp reports</button> · The lamp view has its own time-range controls and full import details.</p></details>`;
  }
  function openCrashGroup(index) {
    if(!Number.isSafeInteger(index)||index<0)return;
    const group=crashReportGroups()[index];
    if(!group)return;
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">CRASH REPORT GROUP${group.sample?' · SAMPLE':''}</p><h2 id="metric-title">${e(group.unit)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close crash report group">×</button></header><div class="detail-body score-detail-body"><dl class="score-provenance"><dt>Result</dt><dd>${e(human(group.result))}</dd><dt>Reported build</dt><dd class="mono">${e(group.build||'Not reported')}</dd><dt>Reports</dt><dd>${group.reports} across ${group.lamps.size} lamp${group.lamps.size===1?'':'s'}</dd><dt>Unknown / untrusted clock</dt><dd>${group.unknownClock}</dd><dt>Scope</dt><dd>Across imported report windows</dd></dl><p class="small-note">Reports are grouped by the build reported at exit-note collection. This does not identify the failure build or establish a causal link. A report count is not an incident count or a shared-period rate.</p>${[...group.lamps.values()].map(({lamp,...counts})=>crashLampCoverage(lamp,counts)).join('')}</div>`;
    if(!dialog.open)dialog.showModal();
  }
  function openCrashCoverage() {
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">CRASH REPORT IMPORTS</p><h2 id="metric-title">Coverage by lamp</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close crash import coverage">×</button></header><div class="detail-body score-detail-body"><p>Across imported report windows. Empty or absent evidence does not establish zero failures; archive completeness remains unknown.</p>${lamps().map(lamp=>crashLampCoverage(lamp)).join('')||'<p>No lamps imported.</p>'}</div>`;
    if(!dialog.open)dialog.showModal();
  }
  function fleetCrashView(scope) {
    const groups=crashReportGroups(scope);
    const pages=Math.max(1,Math.ceil(groups.length/50));
    state.reportPage=Math.max(0,Math.min(state.reportPage||0,pages-1));
    const visible=groups.map((group,index)=>({group,index})).slice(state.reportPage*50,(state.reportPage+1)*50);
    const sections=[false,true].filter(sample=>scope.some(lamp=>lamp.sample===sample)).map(sample=>{
      const cohort=scope.filter(lamp=>lamp.sample===sample), rows=visible.filter(({group})=>group.sample===sample);
      const reports=cohort.reduce((sum,lamp)=>sum+(lamp.crashReports?.records.length||0),0);
      const evidence=cohort.filter(lamp=>lamp.crashReports?.records.length).length;
      const empty=cohort.filter(lamp=>lamp.crashReports && !lamp.crashReports.records.length).length;
      const absent=cohort.filter(lamp=>!lamp.crashReports);
      const notFetched=absent.filter(lamp=>!lamp.backend?.crashFetch).length;
      return `<section class="section-block"><h2>${sample?'SAMPLE lamps':'Imported lamps'}</h2><p class="report-context">Reports: ${reports}. Lamps with report evidence: ${evidence} / ${cohort.length}. Empty archives: ${empty}. No archive: ${absent.length}; among these, no recorded crash fetch: ${notFetched}.${sample?' SAMPLE counts are separate from real imports.':''}</p><div class="table-scroll" tabindex="0" role="region" aria-label="${sample?'SAMPLE crash report groups':'Crash report groups'}"><table class="report-table crash-report-table"><thead><tr><th>Service / result</th><th>Reported build</th><th>Reports</th><th>Lamps</th><th>Unknown / untrusted clock</th><th><span class="sr-only">Evidence</span></th></tr></thead><tbody>${rows.map(({group,index})=>`<tr><td><span class="mono">${e(group.unit)}</span><small>Result: ${e(human(group.result))}</small></td><td class="mono">${e(group.build||'Not reported')}</td><td>${group.reports}</td><td>${group.lamps.size}</td><td>${group.unknownClock}</td><td><button class="text-link" type="button" data-crash-group="${index}" aria-label="Details for ${e(group.unit)}, ${e(human(group.result))}, reported build ${e(group.build||'not reported')}${sample?', SAMPLE':''}">Details</button></td></tr>`).join('')||`<tr><td colspan="6" class="empty-table">${reports?'These groups are on another page.':'No retained report evidence. The number of failures is unknown.'}</td></tr>`}</tbody></table></div></section>`;
    }).join('');
    return `<p class="report-context"><strong>Across imported report windows</strong>. Each lamp may cover a different window; these counts are not a shared 24-hour, 7-day or 30-day rate.</p>${sections||'<p class="report-context">No lamps imported. Report evidence is unavailable.</p>'}<div class="report-pagination"><button class="button quiet" type="button" data-report-page="${state.reportPage-1}"${state.reportPage===0?' disabled':''}>Previous</button><span>Page ${state.reportPage+1} of ${pages}</span><button class="button quiet" type="button" data-report-page="${state.reportPage+1}"${state.reportPage+1===pages?' disabled':''}>Next</button></div><p class="score-footnote">Counts are unique projected reports, not total incidents. Unknown or unsynchronized clocks are counted together. The reported build may be from exit-note collection; no causal build attribution or reliability score is inferred. Empty or absent evidence does not establish zero failures.</p><button class="text-link" type="button" data-crash-coverage>Import coverage by lamp</button>`;
  }
  function reportsView() {
    const kind=state.reportKind==='crash'?'crash':'health', label=kind==='crash'?'Crash':'Health';
    const all=lamps().filter(lamp=>kind==='crash' || lamp.healthReports || lamp.crashReports || lamp.backend || lamp.id===state.reportLampId);
    const fleet=kind==='crash' && state.reportLampId==='';
    const lamp=all.find(row=>row.id===state.reportLampId) || all[0];
    const heading=`<div class="score-page-heading"><h1>${label} reports</h1><p>${kind==='crash'?'Reported service failures; occurrence time and total incidents are not known.':'Recorded parts and board readings, with the build reported by each lamp.'}</p></div>`;
    const kinds=`<label>Report kind <select id="report-kind"><option value="health"${kind==='health'?' selected':''}>Health</option><option value="crash"${kind==='crash'?' selected':''}>Crash</option></select></label>`;
    const scope=`<label>Lamp <select id="report-scope">${kind==='crash'?`<option value=""${fleet?' selected':''}>All imported lamps</option>`:''}${all.map(row=>`<option value="${e(row.id)}"${!fleet && row.id===lamp?.id?' selected':''}>${e(row.id)}${row.pinned?' · Pinned':''}${row.sample?' · SAMPLE':''}</option>`).join('')}</select></label>`;
    const toolbar=`<div class="report-toolbar">${kinds}${scope}${fleet||!lamp?'':`<div class="range-switch" role="group" aria-label="${label} report range">${[['24h','24 hours'],['7d','7 days'],['30d','30 days']].map(([id,title])=>`<button type="button" data-range="${id}" aria-pressed="${state.range===id}">${title}</button>`).join('')}</div><button class="text-link" type="button" data-okr-scope="${e(lamp.id)}">View lamp OKRs</button>`}</div>`;
    if(fleet)return heading+toolbar+fleetCrashView(all);
    if(!lamp)return heading+toolbar+blank('No report archive imported',kind==='crash'?'Crash reports have not been imported. This does not establish that no failures occurred.':'Current lamp snapshots and interaction records remain available. An authorized health-report export can add sampled history.',false);
    const history=reportHistory(lamp,kind);
    if(!history)return heading+toolbar+backendFetchView(lamp,kind)+blank(`No projected ${kind} reports`,kind==='crash'?'This import has no sampled crash reports for this lamp. The incident count remains unknown.':'This import has no sampled health history for this lamp. This does not establish current health or continuous history.',false);
    // Both report kinds retain their exact reported timestamps. Interaction
    // bucket resolution does not round them or create an incident timeline.
    const config=rangeConfig(state.range,'auto','controlled');
    const selected=history.records.map((row,index)=>({row,index})).filter(({row})=>Date.parse(row.reported_at)>=config.start && Date.parse(row.reported_at)<config.end).reverse();
    const pages=Math.max(1,Math.ceil(selected.length/50));
    state.reportPage=Math.max(0,Math.min(state.reportPage||0,pages-1));
    const visible=selected.slice(state.reportPage*50,(state.reportPage+1)*50);
    const context=kind==='crash'?`Reports: ${selected.length} in this view. These are unique projected reports, not a total incident count. Times are report generation, not crash occurrence; the reported build may be the build at exit-note collection.`:`${selected.length} reports in this view. Times below are report-generation times, not sensor-observation times.`;
    const columns=kind==='crash'?'<th>Reported time (UTC)</th><th>Service / result</th><th>Reported build</th><th>Exit / run</th>':'<th>Reported at (UTC)</th><th>Build</th><th>Diagnostic</th><th>Board temperature</th>';
    const empty=kind==='crash'?'No projected reports have a source timestamp in this range. This does not establish zero failures.':'No reports have a source timestamp in this range. This does not establish that the lamp was offline.';
    const footnote=kind==='crash'?'Rate and queue limits can omit failures. Restarts are since boot, not crash counts, and are not summed. Even a trusted report time does not establish incident time.':'Reports are samples. Gaps are unknown; no uptime, success rate or nightly-test count is inferred.';
    return heading+toolbar+backendFetchView(lamp,kind)+
      `<p class="report-context">${context} ${history.coverage.untrusted_samples} reports in the archive have an untrusted or unknown clock.</p>`+
      `<section class="lamp-list-panel"><div class="table-scroll"${kind==='crash'?' tabindex="0" role="region" aria-label="Crash report table"':''}><table class="report-table${kind==='crash'?' crash-report-table':''}"><thead><tr>${columns}<th><span class="sr-only">Evidence</span></th></tr></thead><tbody>${visible.map(({row,index})=>reportRow(row,index,lamp,kind)).join('')||`<tr><td colspan="5" class="empty-table">${empty}</td></tr>`}</tbody></table></div><div class="report-pagination"><button class="button quiet" type="button" data-report-page="${state.reportPage-1}"${state.reportPage===0?' disabled':''}>Previous</button><span>Page ${state.reportPage+1} of ${pages}</span><button class="button quiet" type="button" data-report-page="${state.reportPage+1}"${state.reportPage+1===pages?' disabled':''}>Next</button></div></section>`+
      `<p class="score-footnote">${footnote} Untrusted clocks remain listed by their claimed time and are excluded from trusted history bounds.</p>`+reportCoverage(history,kind);
  }
  function openReportSample(lampId,index) {
    const lamp=lamps().find(row=>row.id===lampId), row=lamp?.healthReports?.records[index];
    if(!row || !Number.isSafeInteger(index) || index<0)return;
    const board=row.board||{};
    const readings=[['Hottest zone',board.hottest_c,'°C'],['CPU temperature',board.cpu_c,'°C'],['CPU load',board.cpu_load,'load'],['Memory used',n(board.memory_used)?board.memory_used*100:null,'%'],['Disk free',n(board.disk_free)?board.disk_free*100:null,'%'],['Wi-Fi signal',board.wifi_dbm,'dBm'],['Throttled',board.throttled,''],['Throttled time',board.throttled_s,'s'],['Online',row.online,''],['Reported uptime',row.uptime_s,'s'],['Reported offline time',row.down_for_s,'s']];
    const valueText=value=>typeof value==='boolean'?(value?'Yes':'No'):n(value)?fmt(value):'Not reported';
    const test=row.selftest;
    const dropped=[['queue_full','Queue full'],['over_rate','Rate limit'],['too_big','Report too large']];
    const delivery=`<section class="score-detail-section"><h3>Report delivery</h3><table><thead><tr><th>Dropped-report reason</th><th>Count in this report</th></tr></thead><tbody>${dropped.map(([key,label])=>`<tr><td>${label}</td><td>${valueText(row.dropped?.[key])}</td></tr>`).join('')}</tbody></table><p class="small-note">These are the reported counter values. They are not added across reports; missing values remain unknown.</p><h4>Reported waits</h4>${row.waits?.length?`<table><thead><tr><th>Service</th><th>Wait reason</th></tr></thead><tbody>${row.waits.map(wait=>`<tr><td class="mono">${e(wait.unit)}</td><td>${wait.reason==='independent_recovery_not_ready'?'Independent recovery not ready':'Not reported'}</td></tr>`).join('')}</tbody></table>`:'<p>No wait reason listed. This does not establish that no waiting occurred.</p>'}</section>`;
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">ARCHIVED HEALTH REPORT</p><h2 id="metric-title">${e(lamp.id)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close health report">×</button></header><div class="detail-body score-detail-body"><dl class="score-provenance"><dt>Reported at</dt><dd class="mono">${e(row.reported_at)}</dd><dt>Clock</dt><dd>${row.time_trusted?'Lamp reports a synchronized clock':'Untrusted or unknown; no trusted time anchor'}</dd><dt>Build</dt><dd class="mono">${e(row.build||'Not reported')}</dd><dt>Diagnostic</dt><dd>${reportBadge(row.level)}</dd><dt>Device identity</dt><dd>${row.provenance.identity_verified?'Matched the requested device scope':'Not supplied in this report; operator scope only'}</dd></dl><section class="score-detail-section"><h3>Parts</h3><div class="table-scroll"><table><thead><tr><th>Part</th><th>Reported status</th><th>Age at report</th></tr></thead><tbody>${row.parts.map(part=>`<tr><td>${e(human(part.name))}</td><td>${reportBadge(part.level)}</td><td>${n(part.age_ms)?`${fmt(part.age_ms,0)} ms`:'Not reported'}</td></tr>`).join('')||'<tr><td colspan="3">Part statuses not reported.</td></tr>'}</tbody></table></div><p class="small-note">Parts reported missing: ${row.missing.length?row.missing.map(human).map(e).join(', '):'none listed'}. Other parts: ${valueText(row.other_parts)}. Empty lists do not establish that all parts worked.</p></section><section class="score-detail-section"><h3>Board and connection</h3><table><tbody>${readings.map(([label,value,unit])=>`<tr><th>${e(label)}</th><td>${valueText(value)}${n(value)?` ${e(unit)}`:''}</td></tr>`).join('')}</tbody></table><p class="small-note">CPU load is load per CPU, not percent utilization. Sensor observation age and boot identity are absent from this report.</p></section><section class="score-detail-section"><h3>Service restarts</h3><table><thead><tr><th>Service</th><th>Reported count since boot</th></tr></thead><tbody>${row.restarts.map(part=>`<tr><td class="mono">${e(part.unit)}</td><td>${valueText(part.count)}</td></tr>`).join('')||'<tr><td colspan="2">Restart counts not reported.</td></tr>'}</tbody></table><p class="small-note">Failed units listed: ${row.failed_units.length?row.failed_units.map(e).join(', '):'none listed'}. Restart counts are not added across reports.</p></section>${delivery}<section class="score-detail-section"><h3>Retained self-test summary</h3>${test?`<dl class="score-provenance"><dt>Verdict</dt><dd>${e(human(test.verdict||'unknown'))}</dd><dt>Self-test build</dt><dd class="mono">${e(test.build||'Not reported')}</dd><dt>Failed parts</dt><dd>${test.failed.length?test.failed.map(human).map(e).join(', '):'None listed'}</dd><dt>Other failed parts</dt><dd>${valueText(test.other_failed)}</dd><dt>Not checked</dt><dd>${valueText(test.not_checked)}</dd></dl>`:'<p>Not reported.</p>'}<p class="small-note">The summary has no run time, mode or run ID. Repeated summaries do not count as new tests or nightly checks.</p></section>${row.issues.length?`<p class="small-note">Projection observations: ${row.issues.map(human).map(e).join('; ')}.</p>`:''}</div>`;
    if(!dialog.open)dialog.showModal();
  }
  function crashEvidenceView(lamp) {
    const history=lamp.crashReports;
    return `<section class="data-section"><div><h2>Crash reports</h2><p>${history?`${history.records.length} unique projected reports in the archive; not a total incident count.`:'Not imported; the incident count is unknown.'}</p></div><button class="text-link" type="button" data-open-reports="${e(lamp.id)}" data-report-kind="crash">Review crash reports</button></section>`;
  }
  function openCrashReport(lampId,index) {
    const lamp=lamps().find(row=>row.id===lampId), history=lamp?.crashReports, row=history?.records[index];
    if(!row || !Number.isSafeInteger(index) || index<0)return;
    const valueText=value=>n(value)?fmt(value,0):'Not reported';
    const fields=[['Service',row.unit],['Result',human(row.result)],['Signal',row.signal||'Not reported'],['Exit code',valueText(row.exit_code)],['Run duration',n(row.ran_s)?`${fmt(row.ran_s,0)} s`:'Not reported'],['Restarts since boot',valueText(row.restarts_since_boot)]];
    const dropped=[['queue_full','Queue full'],['over_rate','Rate limit'],['too_big','Report too large']];
    document.getElementById('metric-detail').innerHTML=`<header class="detail-header score-detail-header"><div><p class="eyebrow">ARCHIVED CRASH REPORT</p><h2 id="metric-title">${e(lamp.id)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close crash report">×</button></header><div class="detail-body score-detail-body"><dl class="score-provenance"><dt>Reported time</dt><dd class="mono">${e(row.reported_at)}</dd><dt>Clock</dt><dd>${row.time_trusted?'Lamp reports a synchronized clock; this is still report-generation time':'Untrusted or unknown; no trusted time anchor'}</dd><dt>Reported build</dt><dd class="mono">${e(row.build||'Not reported')}</dd><dt>Incident time / build</dt><dd>Not established by this report; the build may be from exit-note collection.</dd><dt>Device identity</dt><dd>${row.provenance.identity_verified?'Matched the requested device scope':'Not supplied in this report; operator scope only'}</dd></dl><section class="score-detail-section"><h3>Reported failure</h3><table><tbody>${fields.map(([label,value])=>`<tr><th scope="row">${label}</th><td>${e(value)}</td></tr>`).join('')}<tr><th scope="row">Diagnostic before the report</th><td>${reportBadge(row.level_before)}</td></tr></tbody></table><p class="small-note">One row is one unique projected report, not necessarily one unique incident. Restarts are since boot, not crash counts; they are not summed across reports. This evidence does not update snapshot health or an OKR score.</p></section><section class="score-detail-section"><h3>Report delivery</h3><table><thead><tr><th>Dropped-report reason</th><th>Count in this report</th></tr></thead><tbody>${dropped.map(([key,label])=>`<tr><td>${label}</td><td>${valueText(row.dropped[key])}</td></tr>`).join('')}</tbody></table><p class="small-note">Drop counters may repeat and are not summed; missing values stay unknown. Producer rate limits, exit-note retention and queue limits can omit failures.</p></section>${reportCoverage(history,'crash')}<section class="score-detail-section"><h3>Privacy</h3><p>Only fixed service, result and signal enums, bounded numbers and approved report metadata are retained. Panic text, file paths, words and unknown fields are excluded.</p></section>${row.issues.length?`<p class="small-note">Projection observations: ${row.issues.map(human).map(e).join('; ')}.</p>`:''}</div>`;
    if(!dialog.open)dialog.showModal();
  }
  function fleetHealthEvidence(lamp) {
    // Validation sorts by the exact reported timestamp, then sequence. The
    // latest claimed timestamp is not necessarily a trusted or current one.
    const report=lamp.healthReports?.records.at(-1);
    if(report)return `${reportBadge(report.level)}<small>Reported · <time class="mono" datetime="${e(report.reported_at)}">${e(report.reported_at)}</time></small><small>Report build: <span class="mono">${e(report.build||'Not reported')}</span></small>${report.time_trusted?'':'<small class="report-clock-warning">Clock untrusted or unknown</small>'}`;
    const health=overall(lamp);
    if(!lamp.snapshotAt && !health.measured && health.status==='no_data')return `${badge('no_data','Not recorded')}<small>No health evidence</small>`;
    return `${badge(health.status,health.label)}<small>Snapshot · <span class="mono">${e(lamp.snapshotAt||'Time not recorded')}</span></small>`;
  }
  function fleetView() {
    const all=lamps();
    const filtered=all.filter(lamp=>!state.search || `${lamp.id} ${lamp.label||''} ${lamp.build.version} ${lamp.backend?.reportedBuild||''}`.toLowerCase().includes(state.search.toLowerCase()));
    const buildCell=lamp=>lamp.backend?`<span class="mono">${e(lamp.backend.reportedBuild||'Not reported')}</span><small>Backend report</small><small>Snapshot build: <span class="mono">${e(lamp.build.version==='unknown'?'Not recorded':lamp.build.version)}</span>${lamp.build.feed!=='unknown'?` · ${e(lamp.build.feed)}`:''}</small>`:`<span class="mono">${e(lamp.build.version)}</span><small>${e(lamp.build.feed)}</small>`;
    const reportCell=lamp=>lamp.backend?`${e(dateTime(lamp.backend.lastReportAt,lamp,true))}<small>Backend report</small>`:e(dateTime(lamp.lastReportAt,lamp,true));
    return `<div class="score-page-heading"><h1>Lamps</h1><p>${all.length} imported lamp${all.length===1?'':'s'}. Open the same OKR scorecard for any lamp.</p></div>${all.length?`<div class="lamp-list-toolbar"><label class="search-field"><span aria-hidden="true">⌕</span><input id="fleet-search" type="search" value="${e(state.search)}" placeholder="Find a lamp or build" aria-label="Find a lamp or build"></label></div><section class="lamp-list-panel"><div class="table-scroll"><table class="lamp-list"><thead><tr><th scope="col">Lamp</th><th scope="col">Build</th><th scope="col">Last report</th><th scope="col">Health evidence</th><th scope="col"><span class="sr-only">Details</span></th></tr></thead><tbody>${filtered.map(lamp=>{return `<tr data-lamp-row="${e(lamp.id)}"><td><button class="score-result-link" type="button" data-okr-scope="${e(lamp.id)}">${e(lamp.id)}</button>${sampleTag(lamp)}${lamp.pinned?'<small>Pinned first</small>':''}</td><td>${buildCell(lamp)}</td><td>${reportCell(lamp)}</td><td data-health-evidence>${fleetHealthEvidence(lamp)}</td><td><button class="text-link" type="button" data-lamp="${e(lamp.id)}">Health detail</button></td></tr>`;}).join('')||'<tr><td colspan="5" class="empty-table">No lamp matches this search.</td></tr>'}</tbody></table></div></section>`:blank('No lamp data loaded','Open a local health export to review the lamps.')}<p class="score-footnote">Health evidence uses the latest reported timestamp, including any labelled untrusted clock, or the local snapshot when no report exists. These are dated observations, not current health or uptime. Open OKRs to review the person’s experience.${all.some(lamp=>lamp.backend)?' Backend build and time remain separate from each sampled report.':''}</p>`;
  }
  function okrPercent(value) { return n(value) ? `${fmt(value)}%` : 'Not measured'; }
  function okrCoverage(result) {
    return `<span class="okr-coverage-text"><strong>${n(result.coverage)?`${fmt(result.coverage)}%`:'Not measured'}</strong> coverage</span><span class="okr-coverage-bar" aria-hidden="true"><i style="width:${n(result.coverage)?Math.min(100,Math.max(0,result.coverage)):0}%"></i></span>`;
  }
  function okrSummary(selected, scopeId = '') {
    return `<div class="detail-return"><button class="text-link" type="button" data-okr-scope="${e(scopeId)}"><span aria-hidden="true">←</span> View ${scopeId?'lamp':'fleet'} OKRs</button></div>`;
  }
  function krStatus(status) {
    const styles = { measured:['◉','Measured'], partial:['◐','Partial evidence'], no_data:['○','No data'], not_used:['—','Not used'], not_fitted:['∕','Not fitted'] };
    const item = styles[status] || styles.no_data;
    return `<span class="okr-evidence ${styles[status]?e(status):'no_data'}"><span aria-hidden="true">${item[0]}</span>${item[1]}</span>`;
  }
  function krRow(row, scope) {
    const recorded = row.status !== 'no_data' || row.opportunities > 0 || row.eligible > 0;
    const count = value => recorded ? fmt(value,0) : '—';
    const targetState = ['proposed','approved','unset'].includes(row.targetState) ? row.targetState : 'unset';
    const source = row.sourceMetric && C.byId[row.sourceMetric];
    const sourceButton = source ? scope.length===1 ? `<button class="text-link" type="button" data-metric="${e(row.sourceMetric)}" data-for-lamp="${e(scope[0].id)}">Inspect ${e(source.title)}</button>` : `<button class="text-link" type="button" data-across="${e(row.sourceMetric)}">Inspect ${e(source.title)}</button>` : '';
    const unknownBounds = n(row.value) && n(row.rateBounds?.low) && n(row.rateBounds?.high) && row.unknown>0 ? `<span class="okr-interval"><strong>${fmt(row.rateBounds.low)}–${fmt(row.rateBounds.high)}%</strong><span>Unknowns as failures / successes</span></span>` : '';
    const confidence = n(row.value) && n(row.confidence?.low) && n(row.confidence?.high) ? `<span class="okr-interval"><strong>${fmt(row.confidence.low)}–${fmt(row.confidence.high)}%</strong><span>95% sampling interval</span></span>` : '';
    return `<tr data-okr-kr="${e(row.id)}"><td class="okr-kr-definition"><span class="okr-feature">${e(human(row.feature))}</span>${row.critical?'<span class="okr-critical-label">Critical guardrail</span>':''}<strong>${e(row.title)}</strong><p>${e(row.definition)}</p>${row.reason?`<small>${e(human(row.reason))}</small>`:''}</td><td class="okr-result"><strong>${okrPercent(row.value)}</strong>${krStatus(row.status)}<span class="okr-denominator">${count(row.passed)} / ${count(row.eligible)} eligible</span>${unknownBounds}${confidence}</td><td class="okr-target"><strong>${n(row.target)?`${fmt(row.target)}%`:'Not set'}</strong><span class="target-state ${targetState}">${human(targetState)}</span></td><td><dl class="okr-counts">${[['Passed','passed'],['Failed','failed'],['Interrupted','interrupted'],['Unknown','unknown'],['Eligible','eligible'],['Opportunities','opportunities']].concat(row.unheard>0?[['Unheard','unheard']]:[]).map(([label,key])=>`<div><dt>${label}</dt><dd>${count(row[key])}</dd></div>`).join('')}</dl>${n(row.value) && n(row.outcomeCoverage)?`<span class="okr-outcome-coverage"><strong>${fmt(row.outcomeCoverage)}%</strong> outcome coverage<small>${row.unheard>0?'Scored / (scored + unknown + unheard)':'Scored / (scored + unknown)'}</small></span>`:''}${!recorded?'<small>No outcome counts recorded</small>':''}</td><td class="okr-kr-coverage"><strong>${fmt(row.reportingLamps,0)} / ${fmt(row.expectedLamps,0)} lamps</strong><small>Reporting / in scope</small><span class="okr-builds">${row.builds?.length?row.builds.map(build=>`<span class="mono">${e(build)}</span>`).join(''):'Builds not recorded'}</span></td><td class="okr-source"><p>${e(human(row.evidence))||'No evidence recorded'}</p>${row.source?`<span class="okr-source-path mono">${e(row.source)}</span>`:''}${sourceButton}</td></tr>`;
  }
  function matchingKRs(objective) {
    const query = state.okrSearch.trim().toLowerCase();
    return objective.krs.filter(row=>{
      const textMatches = !query || `${objective.title} ${row.id} ${row.title} ${row.feature} ${row.definition}`.toLowerCase().includes(query);
      const statusMatches = state.okrFilter==='all' || (state.okrFilter==='measured' ? n(row.value) : ['no_data','partial'].includes(row.status));
      return textMatches && statusMatches && (!state.auditIds || state.auditIds.includes(row.id));
    });
  }
  function objectiveTable(objective, scope) {
    const rows = matchingKRs(objective);
    return `<div class="table-scroll" tabindex="0" role="region" aria-label="${e(objective.title)} key results"><table class="okr-table"><caption class="sr-only">${e(objective.title)} key results</caption><thead><tr><th scope="col">Key result</th><th scope="col">Measured result</th><th scope="col">Target</th><th scope="col">Outcome counts</th><th scope="col">Lamp coverage / builds</th><th scope="col">Evidence</th></tr></thead><tbody>${rows.map(row=>krRow(row,scope)).join('')||'<tr><td colspan="6" class="empty-table">No key result matches these filters. Clear the filters to see every measurement gap.</td></tr>'}</tbody></table></div>`;
  }
  function objectiveView(objective,index,scope) {
    const open = state.okrExpanded[objective.id]===true || (state.okrExpanded[objective.id]===undefined && index===0);
    const matches = matchingKRs(objective).length;
    return `<details class="panel okr-objective" data-okr-objective="${e(objective.id)}"${open?' open':''}><summary><span class="okr-objective-name"><span class="eyebrow">OBJECTIVE ${index+1}</span><span class="okr-objective-title">${e(objective.title)}</span><span class="okr-objective-meaning">${e(objective.meaning)}</span>${state.okrSearch || state.okrFilter!=='all'?`<span class="okr-filter-count">${matches} / ${objective.krs.length} key results match filters</span>`:''}</span><span class="okr-objective-score"><strong>${okrPercent(objective.score)}</strong><small>Observed KR index</small></span><span class="okr-objective-coverage">${okrCoverage(objective)}<small>${fmt(objective.measuredKrs,0)} / ${fmt(objective.totalKrs,0)} KRs measured</small></span><span class="okr-chevron" aria-hidden="true">⌄</span></summary><div id="okr-body-${e(objective.id)}">${open?objectiveTable(objective,scope):''}</div></details>`;
  }
  function auditView() {
    const available = lamps();
    const chosen = state.okrLampId ? available.find(lamp=>lamp.id===state.okrLampId) : null;
    const scope = state.okrLampId ? chosen?[chosen]:[] : available;
    const result = evaluateOKR(scope);
    lastOKRView = result ? { result,scope } : null;
    const modeLabel = state.okrMode==='controlled' ? 'Controlled evaluation' : 'Recorded interactions';
    const config = rangeConfig(state.range,state.bucket,state.okrMode,scope);
    const complete = result && result.totalKrs>0 && result.measuredKrs===result.totalKrs && result.coverage===100 && result.applicabilityVerified===true;
    const controls = `<section class="okr-controls" aria-label="OKR scope and evidence"><label class="okr-scope-label" for="okr-scope">Scope<select id="okr-scope"><option value=""${!state.okrLampId?' selected':''}>All imported lamps${state.samples?' (includes samples)':''}</option>${available.map(lamp=>`<option value="${e(lamp.id)}"${state.okrLampId===lamp.id?' selected':''}>${e(lamp.id)}${lamp.pinned?' · pinned first':''}${lamp.sample?' · SAMPLE':''}</option>`).join('')}</select></label><div class="okr-mode"><span>Evidence</span><div class="range-switch" role="group" aria-label="OKR evidence mode">${[['everyday','Recorded interactions'],['controlled','Controlled evaluation']].map(([mode,label])=>`<button type="button" data-okr-mode="${mode}" aria-pressed="${state.okrMode===mode}">${label}</button>`).join('')}</div></div>${chosen?`<button class="text-link okr-health-link" type="button" data-lamp="${e(chosen.id)}">Open lamp evidence</button>`:''}</section>`;
    const header = `<button class="text-link back-link" type="button" data-nav="data">← Data</button>` + heading('All evaluations','The complete catalog, including unmeasured features and source evidence.','EVALUATION DETAIL') + `${state.auditIds?'<p class="audit-filter-notice">Showing evaluations supporting one key result. <button class="text-link" type="button" data-all-evaluations>Show all evaluations</button></p>':''}` + controls + toolbar(true);
    if (!result) return header + blank('OKR definitions unavailable','The evaluation module has not loaded. No objective is scored without it.',false);
    return header + `${!scope.length?blank('No lamp data loaded','Open a local health export to measure these objectives. The complete tree stays visible with its gaps.'):''}<section class="panel okr-overview"><div class="okr-overview-heading"><div><p class="eyebrow">${e(modeLabel.toUpperCase())}${chosen?` · ${e(chosen.id)}`:' · ALL IMPORTED LAMPS'}</p><h2>${chosen?'This lamp’s experience':'Fleet experience'}</h2><p>${e(dateTime(new Date(config.start).toISOString(),chosen))} to ${e(dateTime(new Date(config.end).toISOString(),chosen))} · ${e(tz(chosen))}</p></div><span class="okr-measurement-tag">${complete?'Complete measurement':'Partial measurement'}</span>${scope.some(lamp=>lamp.sample)?'<span class="tag sample">INCLUDES SAMPLE</span>':''}</div><div class="okr-overview-stats"><div><span>Observed KR index</span><strong class="okr-main-score">${okrPercent(result.score)}</strong><p>Provisional equal-objective mean of available KR rates.</p></div><div><span>Catalog evidence coverage</span><strong>${n(result.coverage)?`${fmt(result.coverage)}%`:'Not measured'}</strong><p>${fmt(result.measuredKrs,0)} / ${fmt(result.totalKrs,0)} KRs measured</p>${okrCoverage(result)}</div><div><span>Lamps in scope</span><strong>${fmt(result.lampCount,0)}</strong><p>${state.okrLampId?'One lamp, the same objective tree.':'Imported lamps only; no unseen fleet is implied.'}</p></div></div><p class="okr-boundary">${state.okrMode==='controlled'?'Controlled test outcomes are a separate evidence set. They do not establish everyday reliability or answer correctness.':'Bounded retained records may include office tests; their user/test origin is not recorded. These are software outcomes. Separately imported controlled scores never fill gaps in these records.'} Unknown results are never counted as good; interruptions remain separate from failures. Catalog coverage is measured lamp × KR cells divided by all catalog cells for imported lamps. Installed capabilities and disabled features are not yet reconciled, so this is not eligible-use coverage. Current health snapshots do not establish daily success rates.</p><div class="okr-guardrails"><strong>Critical guardrails need separate evidence</strong><p>Review privacy, unsafe motion, data loss and false completion independently. An average cannot clear an unmeasured safeguard.</p></div></section><div class="okr-tree-heading"><div><h2>Objectives and key results</h2><p>Expand an objective to inspect every KR, its denominator, target and evidence.</p></div><div class="okr-filters"><label class="search-field"><span aria-hidden="true">⌕</span><input id="okr-search" type="search" value="${e(state.okrSearch)}" placeholder="Find a prompt, action or skill" aria-label="Search objectives and key results"></label><select id="okr-filter" aria-label="Filter key results">${[['all','All key results'],['gaps','Measurement gaps'],['measured','With measured results']].map(([key,label])=>`<option value="${key}"${state.okrFilter===key?' selected':''}>${label}</option>`).join('')}</select></div></div><p class="okr-filter-note">Filters change the visible rows, never the scores or their denominators.</p><div class="okr-tree">${result.objectives.map((objective,index)=>objectiveView(objective,index,scope)).join('')}</div><p class="okr-footer-note">A proposed target is not an approved product promise. Missing data and unused capabilities remain visible; neither becomes a successful result. Scores summarize only like-for-like eligible evidence.</p>`;
  }
  function fleetAuditView() {
    const all = lamps();
    const complete = all.filter(lamp=>overall(lamp).status==='ok').length;
    const attention = all.filter(lamp=>['warning','error'].includes(overall(lamp).status)).length;
    const reports = all.filter(lamp=>lamp.lastReportAt).length;
    const outcomeMetrics=all.map(lamp=>displayedMetric(lamp,'answering'));
    const rateAvailable=outcomeMetrics.length && outcomeMetrics.every(value=>value.valueScope==='covered_buckets' && n(value.counts?.successes) && n(value.eligibleDenominator));
    const denominator=rateAvailable?outcomeMetrics.reduce((sum,value)=>sum+value.eligibleDenominator,0):0;
    const answerRate=denominator?outcomeMetrics.reduce((sum,value)=>sum+value.counts.successes,0)/denominator*100:null;
    const median=n(state.data?.summary?.answerMedianMs)?state.data.summary.answerMedianMs:all.length===1?metric(all[0],'answer_latency').median:null;
    const checks=all.flatMap(lamp=>lamp.nightlyChecks).filter(check=>['ok','warning','error'].includes(check.status));
    const filtered=all.filter(lamp=>(!state.search || `${lamp.id} ${lamp.label||''} ${lamp.build.version}`.toLowerCase().includes(state.search.toLowerCase())) && (state.status==='all' || overall(lamp).status===state.status));
    const builds = new Map(); all.forEach(lamp=>builds.set(lamp.build.version,(builds.get(lamp.build.version)||0)+1));
    const problems = C.items.map(item=>({ item,lamps:all.filter(lamp=>['error','warning'].includes(metric(lamp,item.id).status)) })).filter(row=>row.lamps.length).sort((a,b)=>b.lamps.length-a.lamps.length);
    return heading('Fleet self-evaluation','Start with voice interaction. Follow an observed problem down to the parts and services it depends on.','FLEET') + toolbar() + okrSummary(all) +
      `<div class="stats-grid">${stat('Lamps with reports',`${reports} / ${all.length}`,'Imported lamps only')}${stat('Complete and OK',fmt(complete,0),'Incomplete evidence is excluded')}${stat('Need attention',fmt(attention,0),'At least one recorded warning or error',attention?'attention':'')}${stat('Nightly check pass rate',checks.length?`${fmt(checks.filter(check=>check.status==='ok').length/checks.length*100)}%`:'Not recorded',checks.length?`${checks.length} recorded checks`:'No nightly schedule is implied')}${stat('Answer rate',n(answerRate)?`${fmt(answerRate)}%`:'Not recorded',n(answerRate)?`${fmt(denominator,0)} eligible turns in covered buckets`:'Needs eligible, timed buckets')}${stat('Median answer time',n(median)?`${fmt(median)} ms`:'Not recorded',n(state.data?.summary?.answerMedianMs)?'Pooled statistic as provided':all.length===1?scopeLabel(metric(all[0],'answer_latency')):'Endpoint decision to speaker write')}</div>` +
      `<section class="panel"><div class="section-top"><div><h2>Lamps</h2><p>${all.length} imported · no unobserved lamp is counted as healthy</p></div><div class="table-filters"><label class="search-field"><span aria-hidden="true">⌕</span><input id="fleet-search" type="search" placeholder="Find a lamp or build" value="${e(state.search)}" aria-label="Find a lamp or build"></label><select id="status-filter" aria-label="Filter lamps by status"><option value="all">All statuses</option>${['error','warning','ok','no_data','not_used'].map(key=>`<option value="${key}"${state.status===key?' selected':''}>${STATUS[key].label}</option>`).join('')}</select></div></div>${all.length?`<div class="table-scroll"><table class="fleet-table"><thead><tr><th>Lamp</th><th>Build / feed</th><th>Last report</th><th>Overall</th><th>Levels</th><th>Last 30 days</th></tr></thead><tbody>${filtered.map(lamp=>{ const health=overall(lamp); return `<tr><td><button class="text-link lamp-link" type="button" data-lamp="${e(lamp.id)}">${e(lamp.id)}</button>${sampleTag(lamp)}<small>${lamp.pinned?'Pinned first · ':''}${e(lamp.label||'Imported lamp')}</small></td><td><span class="mono">${e(lamp.build.version)}</span><small>${e(lamp.build.feed)}</small></td><td>${e(age(lamp.lastReportAt))}<small>${e(dateTime(lamp.lastReportAt,lamp,true))}</small></td><td>${badge(health.status,health.label)}<small>${health.measured} / ${health.total} items measured</small></td><td><div class="level-chips">${C.levels.map(level=>{const h=overall(lamp,level.id);return `<span title="${e(level.title+': '+h.label)}" class="level-chip ${h.status}"><span aria-hidden="true">${STATUS[h.status].icon}</span>${e(level.title)}</span>`;}).join('')}</div></td><td class="fleet-strip">${strip(lamp,'fleet',rangeConfig('30d','day','everyday',all),true)}</td></tr>`; }).join('') || '<tr><td colspan="6" class="empty-table">No lamp matches this filter.</td></tr>'}</tbody></table></div>`:blank('No lamp data loaded','Open a local health export. The dashboard will not create sample evidence for missing lamps.')}</section>` +
      `<div class="two-column"><section class="panel"><div class="section-top"><div><h2>Problems across lamps</h2><p>Grouped by item, with the affected builds.</p></div></div>${problems.length?`<ul class="problem-list">${problems.map(row=>`<li><button class="text-link" data-across="${row.item.id}" type="button">${e(row.item.title)}</button><span>${row.lamps.length} lamp${row.lamps.length===1?'':'s'}</span><small>${e([...new Set(row.lamps.map(lamp=>lamp.build.version))].join(', '))}</small></li>`).join('')}</ul>`:'<div class="panel-message">No recorded warnings or errors in this import. Missing evidence remains unjudged.</div>'}</section><section class="panel"><div class="section-top"><div><h2>Builds in this import</h2><p>The current build, not a reconstructed rollout history.</p></div></div>${builds.size?`<div class="build-list">${[...builds.entries()].map(([version,count])=>`<div><span class="mono">${e(version)}</span><span>${count} lamp${count===1?'':'s'}</span></div>`).join('')}</div>`:'<div class="panel-message">Builds not recorded.</div>'}</section></div>`;
  }
  function outcomeCard(lamp,id) {
    const item=C.byId[id], value=displayedMetric(lamp,id);
    return `<button class="capability-card ${value.status}" type="button" data-metric="${id}" data-for-lamp="${e(lamp.id)}"><div class="card-top"><span>${e(item.title)}</span>${badge(value.status)}</div>${evidence(item,value)}<strong>${e(valueText(value,item))}</strong><p>${e(item.meaning)}</p><div class="outcome-counts">${Object.entries(outcomeNames).map(([key,label])=>`<span><b>${fmt(value.counts?.[key],0)}</b><small>${label}</small></span>`).join('')}</div><span class="card-scope">${e(scopeLabel(value))}</span><span class="card-foot">${n(value.eligibleDenominator)?`Eligible denominator: ${fmt(value.eligibleDenominator,0)}`:'Eligible denominator not recorded'}</span></button>`;
  }
  function controlledEvaluationsView(lamp) {
    const evaluations=lamp.controlledEvaluations||[];
    if(!evaluations.length)return '';
    const reports=new Map();
    for(const evaluation of evaluations) {
      const key=JSON.stringify([evaluation.source,evaluation.build,evaluation.reportedAt,evaluation.run]);
      if(!reports.has(key))reports.set(key,{ source:evaluation.source,build:evaluation.build,reportedAt:evaluation.reportedAt,medianMs:null,p90Ms:null,run:evaluation.run,timingBoundary:evaluation.timingBoundary,latencySamples:evaluation.latencySamples });
      const report=reports.get(key);
      if(n(evaluation.medianMs))report.medianMs=evaluation.medianMs;
      if(n(evaluation.p90Ms))report.p90Ms=evaluation.p90Ms;
    }
    const timedReports=[...reports.values()].filter(report=>n(report.medianMs)||n(report.p90Ms));
    const verified=evaluations.filter(row=>row.verification==='local_completed_results');
    const expectedNames={A:'Answer',Q:'Stay quiet',S:'Stop speaking'};
    return `<section class="panel controlled-evaluations"><div class="section-top"><div><p class="eyebrow">CONTROLLED EVALUATION · EXPECTED OUTCOMES</p><h2>Did the response match the expected outcome?</h2><p>A = answer, Q = stay quiet, S = stop speaking. Unscored lines are excluded; empty speech recognition still counts. These controlled scores remain separate from everyday-use measurements.</p></div><span class="tag">${verified.length===evaluations.length?'COUNTS VERIFIED':'REPORTED EVIDENCE'}</span></div><div class="table-scroll"><table><thead><tr><th>Case group</th><th>Matched / scored</th><th>Mismatches</th><th>Match rate</th><th>Reported build</th><th>Report time</th><th>Source</th></tr></thead><tbody>${evaluations.map(row=>`<tr><td><strong>${e(human(row.group))}</strong><small>${row.verification==='local_completed_results'?'Completed result counts verified':'Reported by First'}</small></td><td><strong>${fmt(row.passed,0)}</strong> / ${fmt(row.scored,0)}</td><td>${fmt(row.scored-row.passed,0)}</td><td>${row.scored?`${fmt(row.passed/row.scored*100)}%`:'Not scored'}</td><td class="mono">${e(row.build)}</td><td>${e(dateTime(row.reportedAt,lamp,true))}</td><td><a href="${e(row.source)}" target="_blank" rel="noopener noreferrer">View report<span class="sr-only"> for ${e(row.group)} (opens a new tab)</span></a></td></tr>`).join('')}</tbody></table></div>${timedReports.map(report=>`<div class="controlled-timing"><div><h3>${report.run?`${e(human(report.run))} · timing`:'Overall reported latency'}</h3><p>${report.run?`${fmt(report.latencySamples,0)} timed outputs in this completed run.`:'For this evaluation report, not per case group.'}</p><p>${report.timingBoundary==='endpoint_to_speaker_write'?'End-of-speech decision to first speaker write.':'Measurement boundary not independently verified.'}</p>${report.timingBoundary==='endpoint_to_speaker_write'?'<p><strong>Person’s full wait: not measured.</strong> Silence detection comes before this timer; the audio path comes afterward.</p>':''}<small>Build ${e(report.build)} · ${e(dateTime(report.reportedAt,lamp,true))}</small></div><div class="controlled-timing-value"><span>Median · p50</span><strong>${n(report.medianMs)?`${fmt(report.medianMs)} ms`:'Not recorded'}</strong></div><div class="controlled-timing-value"><span>p90</span><strong>${n(report.p90Ms)?`${fmt(report.p90Ms)} ms`:'Not recorded'}</strong></div></div>`).join('')}${verified.map(row=>`<details class="controlled-breakdown"><summary>${e(human(row.group))} · expected-outcome breakdown</summary><div class="table-scroll"><table><thead><tr><th>Expected behavior</th><th>Matched</th><th>Scored</th><th>Mismatches</th>${row.formatVersion==='voiceset/2'?'<th>Played</th><th>Unheard</th>':''}</tr></thead><tbody>${['A','Q','S'].map(key=>`<tr><td>${expectedNames[key]}</td><td>${fmt(row.expectations[key].passed,0)}</td><td>${fmt(row.expectations[key].scored,0)}</td><td>${fmt(row.expectations[key].scored-row.expectations[key].passed,0)}</td>${row.formatVersion==='voiceset/2'?`<td>${fmt(row.expectations[key].played,0)}</td><td>${fmt(row.expectations[key].unheard,0)}</td>`:''}</tr>`).join('')}</tbody></table></div><p>${fmt(row.expectations.unscored,0)} unscored setup lines${row.formatVersion==='voiceset/2'?` · ${fmt(row.unheard,0)} unheard Q lines outside scored totals`:''} · ${fmt(row.emptyTranscriptScored,0)} empty-transcript scored lines remain in the denominator.</p></details>`).join('')}<div class="coverage-note">This dashboard did not rerun the tests. Verified runs measure end-of-speech decision to first speaker write. The person’s full wait, including silence detection and the audio path, is not measured. Answer classification requires output text associated with a speaker-write event; it does not judge whether the answer was correct. Controlled results remain separate from everyday-use measurements.</div></section>`;
  }
  function perceptionCard(lamp,id) {
    const item=C.byId[id], value=displayedMetric(lamp,id);
    return `<button class="perception-card" type="button" data-metric="${id}" data-for-lamp="${e(lamp.id)}"><div><span>${e(item.title)}</span>${badge(value.status)}</div><strong>${e(valueText(value,item))}</strong>${evidence(item,value)}</button>`;
  }
  function operatorCheckView(lamp) {
    const check=lamp.operatorCheck;
    if(!check)return '';
    const o=check.observations;
    const value=(number,unit='')=>number===null?'Not recorded':`${fmt(number,2)}${unit}`;
    const time=at=>at===null?'Not recorded':`${at} (reported)`;
    const configuration=check.configuration==='modified_test'?'Modified test configuration':'Configuration unknown';
    const rows=[
      ['Host recorded time',check.recorded_at],
      ['Configuration',configuration],
      ['Reported base build sequence',check.base_build_sequence===null?'Not recorded':`${check.base_build_sequence} (running commit unverified)`],
      ['Test marker',check.test_marker==='simple_call'?'simple_call':'Not recorded'],
      ['Cut-in-told setting',check.cut_in_told==='unknown'?'Not recorded':check.cut_in_told],
      ['Speaker hardware step',value(check.hardware_speaker_step)],
      ['Load · 1 / 5 / 15 minutes',[o.load1,o.load5,o.load15].map(number=>value(number)).join(' / ')],
      ['Core count',value(o.core_count)],
      ['CPU idle',`${value(o.cpu_idle_percent,' %')} · sample ${value(o.cpu_sample_seconds,' s')}`],
      ['Memory available / total',`${value(o.memory_available_mib,' MiB')} / ${value(o.memory_total_mib,' MiB')}`],
      ['Swap present',o.swap_present===null?'Not recorded':o.swap_present?'Yes':'No'],
      ['Disk used',value(o.disk_used_percent,' %')],
      ...['cpu','gpu','npu','ddr','skin'].map(zone=>[`${zone.toUpperCase()} temperature`,value(o.temperatures_c[zone],' °C')]),
      ['Active / failed units',`${value(o.active_unit_count)} / ${value(o.failed_unit_count)}`],
      ['Voice restarts',`${value(o.voice_restart_count)} · since ${time(o.voice_restart_since)}`],
      ['Journal error entries',`${value(o.journal_error_entries)} · reported window ${value(o.journal_window_seconds,' s')}`],
      ['Boot since',time(o.boot_since)]
    ];
    return `<details class="panel score-explanation" data-operator-check><summary>Operator-reported check · Team lead relay · ${e(check.reported_at)}${check.configuration==='modified_test'?' · Modified test configuration':''}</summary><p>Relayed numeric observations; not a direct collector read. Reported times do not establish device-clock trust. This check does not change current health, verified build, history coverage or OKR results. Journal entries are not incident counts.</p><div class="table-scroll"><table><caption class="sr-only">Operator-reported observations</caption><thead><tr><th>Observation</th><th>Reported value</th></tr></thead><tbody>${rows.map(([label,reading])=>`<tr><th scope="row">${e(label)}</th><td>${e(reading)}</td></tr>`).join('')}</tbody></table></div></details>`;
  }
  function lampView() {
    const lamp=selectedLamp();
    if (!lamp) return heading('Lamp self-evaluation','Voice interaction first, then perception and the health evidence underneath.') + blank('Open a lamp health record','No real lamp data has been imported. Missing data is never shown as a successful interaction.');
    const health=overall(lamp);
    const problems=C.items.filter(item=>['warning','error'].includes(metric(lamp,item.id).status)).sort((a,b)=>STATUS[metric(lamp,b.id).status].rank-STATUS[metric(lamp,a.id).status].rank);
    const config=rangeConfig(state.range,state.bucket,'everyday',[lamp]);
    const lastNight=lamp.nightlyChecks.slice().sort((a,b)=>b.day.localeCompare(a.day))[0];
    return `<div class="page-heading"><div><p class="eyebrow">LAMP SELF-EVALUATION ${lamp.pinned?'· PINNED FIRST':''}</p><h1>${e(lamp.id)} ${sampleTag(lamp)}</h1><p class="lead">${e(lamp.label||'Voice, perception and the evidence behind each capability.')}</p></div><div class="heading-status">${badge(health.status,health.label)}<span>${health.measured} / ${health.total} items measured</span></div></div>` +
      backendLampView(lamp) +
      operatorCheckView(lamp) +
      `<div class="lamp-facts">${[['Snapshot build',lamp.build.version],['Snapshot feed',lamp.build.feed],['Uptime',duration(lamp.uptimeSeconds)],['Snapshot report time',dateTime(lamp.lastReportAt,lamp,true)],['Online at snapshot',lamp.online===null?'Not recorded':lamp.online?'Online':'Offline'],['Snapshot time',`${dateTime(lamp.snapshotAt,lamp,true)} · ${lamp.timezone}`],['Last nightly check',lastNight?`${lastNight.day} · ${STATUS[lastNight.status].label}`:'Not recorded']].map(([label,value])=>`<div><span>${e(label)}</span><strong${label==='Snapshot build'?' class="mono"':''}>${e(value)}</strong></div>`).join('')}</div>` + toolbar() + okrSummary([lamp],lamp.id) +
      controlledEvaluationsView(lamp) +
      crashEvidenceView(lamp) +
      (lamp.healthReports?`<section class="data-section"><div><h2>Archived health reports</h2><p>${lamp.healthReports.records.length} sampled reports; archive completeness is unknown.</p></div><button class="text-link" type="button" data-open-reports="${e(lamp.id)}">View reports</button></section>`:'') +
      `<section class="section-block"><div class="section-top plain"><div><p class="eyebrow">VOICE INTERACTION</p><h2>Does the conversation work?</h2><p>Read each step independently. A user interruption is not a system failure.</p></div><span class="scope-label">Each result keeps its stated time window</span></div><div class="capability-grid">${journeyIds.map(id=>outcomeCard(lamp,id)).join('')}</div><div class="subtle-note">Outcomes use their recorded eligibility rules. “Unknown” and a missing denominator never become successful turns.</div></section>` +
      `<section class="section-block"><div class="section-top plain"><div><p class="eyebrow">PERCEPTION</p><h2>Does the lamp see the person?</h2><p>Detection and direction estimates are evidence; their accuracy needs known opportunities.</p></div></div><div class="perception-grid">${perceptionIds.map(id=>perceptionCard(lamp,id)).join('')}</div></section>` +
      `<section class="panel current-problems"><div class="section-top"><div><h2>What needs attention</h2><p>Each result keeps its source time window. Untimed totals do not establish a current fault.</p></div></div>${problems.length?`<div class="issue-grid">${problems.map(item=>{const value=metric(lamp,item.id);return `<button class="issue-row" type="button" data-metric="${item.id}" data-for-lamp="${e(lamp.id)}">${badge(value.status)}<span><strong>${e(item.title)}</strong><small>${e(value.reason?human(value.reason):item.meaning)} · ${e(scopeLabel(value))}</small></span><span class="issue-value">${e(valueText(value,item))}<small>${value.observedAt?e(dateTime(value.observedAt,lamp,true)):'Since when not recorded'}</small></span></button>`;}).join('')}</div>`:'<div class="panel-message">No warning or error is recorded. This does not establish that the unmeasured capabilities worked.</div>'}<div class="coverage-note"><span aria-hidden="true">○</span>${health.missing} items have no recorded result. They are excluded from “OK.”</div></section>` +
      `<section class="section-block"><div class="section-top plain"><div><p class="eyebrow">DIAGNOSE THE DEPENDENCIES</p><h2>The health ladder</h2><p>${config.count} ${config.stepHours===1?'hourly':config.stepHours===24?'daily':`${config.stepHours}-hour`} cells · ${e(dateTime(new Date(config.start).toISOString(),lamp,true))} to ${e(dateTime(new Date(config.end).toISOString(),lamp,true))}</p></div><span class="scope-label">Hollow cells = not recorded</span></div>${C.levels.map(level=>`<section class="ladder-section panel"><div class="ladder-heading"><div><h3>${e(level.title)}</h3><p>${e(level.subtitle)}</p></div>${badge(overall(lamp,level.id).status,overall(lamp,level.id).label)}</div><div class="ladder-scroll"><div class="ladder" style="--timeline-width:${config.count>72?`${config.count*9}px`:'minmax(200px, 1fr)'}"><div class="ladder-column-head"><span>Item</span><span>Reported status</span><span>Reported value</span><span>Recorded history <small>${config.count>72?'Scroll for all hours':''}</small></span></div>${C.items.filter(item=>item.level===level.id).map(item=>{const value=displayedMetric(lamp,item.id);return `<button class="ladder-row" type="button" data-metric="${item.id}" data-for-lamp="${e(lamp.id)}"><span class="item-name"><strong>${e(item.title)}</strong><small>${e(item.meaning)}</small></span><span>${badge(value.status)}${evidence(item,value)}</span><span class="item-number"><strong>${e(valueText(value,item))}</strong><small>${e(scopeLabel(value))}</small><small>${compare(lamp,item.id)}</small></span><span>${strip(lamp,item.id,config)}</span></button>`;}).join('')}</div></div></section>`).join('')}</section>` +
      `<div class="two-column"><section class="panel"><div class="section-top"><div><h2>Nightly checks</h2><p>Last 30 nights · passive checks only in the proposed design</p></div></div>${nightCalendar(lamp)}<div class="panel-message">${lamp.nightlyChecks.length?'Only recorded nightly-check verdicts appear here.':'No nightly-check history was imported. The proposed daily schedule is not installed by this dashboard; existing passive self-tests are a different source.'}</div></section><section class="panel"><div class="section-top"><div><h2>Build history</h2><p>Observed build changes, at the exported time resolution.</p></div></div>${lamp.buildHistory.length?`<div class="table-scroll"><table><thead><tr><th>Observed hour</th><th>Build</th><th>Feed</th></tr></thead><tbody>${lamp.buildHistory.slice(0,30).map(row=>`<tr><td>${e(dateTime(row.hour,lamp,true))}</td><td class="mono">${e(row.version)}</td><td>${e(row.feed)}</td></tr>`).join('')}</tbody></table></div>`:'<div class="panel-message">Build history not recorded. The snapshot build is not extended backward in time.</div>'}</section></div>` +
      `<div class="two-column"><section class="panel"><div class="section-top"><div><h2>Events</h2><p>Recorded counts, without conversation content.</p></div></div>${lamp.events.length?`<div class="table-scroll"><table><thead><tr><th>Bucket starts</th><th>Event</th><th>Count</th></tr></thead><tbody>${lamp.events.filter(row=>Date.parse(row.hour)>=config.start && Date.parse(row.hour)<config.end).slice(0,40).map(row=>`<tr><td>${e(dateTime(row.hour,lamp,true))}</td><td>${e(human(row.kind))}</td><td>${fmt(row.count,0)}</td></tr>`).join('')||'<tr><td colspan="3">No recorded events in the selected range.</td></tr>'}</tbody></table></div>`:'<div class="panel-message">Event history not recorded in this import.</div>'}</section><section class="panel"><div class="section-top"><div><h2>Services at the snapshot</h2><p>Service state is not a feature-success verdict.</p></div></div>${lamp.units.length?`<div class="table-scroll unit-table"><table><thead><tr><th>Unit</th><th>State</th><th>Restarts</th></tr></thead><tbody>${lamp.units.map(row=>`<tr><td class="mono">${e(row.id)}</td><td><span>${e(row.activeState)}</span><small>${e(row.subState)}</small></td><td>${fmt(row.restarts,0)}</td></tr>`).join('')}</tbody></table></div>`:'<div class="panel-message">Service states not recorded.</div>'}</section></div>`;
  }
  function nightCalendar(lamp) {
    const parts=new Intl.DateTimeFormat('en-CA',{timeZone:tz(lamp),year:'numeric',month:'2-digit',day:'2-digit'}).formatToParts(new Date(now()));
    const part=type=>parts.find(row=>row.type===type).value;
    const end=new Date(`${part('year')}-${part('month')}-${part('day')}T00:00:00Z`);
    return `<div class="night-calendar">${Array.from({length:30},(_,index)=>{const at=new Date(end.getTime()-(29-index)*86400000);const day=at.toISOString().slice(0,10);const check=lamp.nightlyChecks.find(row=>row.day===day);const key=check?.status||'no_data';return `<span tabindex="0" class="night-cell ${key}" title="${day}: ${check?STATUS[key].label:'Not recorded'}"><small>${at.getUTCDate()}</small><span aria-hidden="true">${STATUS[key].icon}</span><span class="sr-only">${day}: ${check?STATUS[key].label:'Not recorded'}</span></span>`;}).join('')}</div>`;
  }
  function acrossView() {
    const all=lamps(), item=C.byId[state.metricId] || C.byId.answering;
    const builds=new Map();
    all.forEach(lamp=>{const key=lamp.build.version;if(!builds.has(key))builds.set(key,[]);builds.get(key).push(lamp);});
    return heading('One capability, across the fleet','Compare recorded evidence by lamp and build. Unknown opportunities remain unknown.','ACROSS THE FLEET') + toolbar() +
      `<section class="panel"><div class="section-top"><label class="item-selector">Capability or health item<select id="metric-select">${C.levels.map(level=>`<optgroup label="${e(level.title)}">${C.items.filter(row=>row.level===level.id).map(row=>`<option value="${row.id}"${item.id===row.id?' selected':''}>${e(row.title)}</option>`).join('')}</optgroup>`).join('')}</select></label><div class="metric-intro"><h2>${e(item.title)}</h2><p>${e(item.meaning)}</p></div></div>${all.length?`<div class="table-scroll"><table><thead><tr><th>Lamp / build</th><th>Status</th><th>Evidence</th><th>Reported value / scope</th><th>Eligible denominator</th><th>History</th></tr></thead><tbody>${all.map(lamp=>{const value=displayedMetric(lamp,item.id);return `<tr><td><button class="text-link" type="button" data-lamp="${e(lamp.id)}" data-open-item="${item.id}">${e(lamp.id)}</button>${sampleTag(lamp)}<small class="mono">${e(lamp.build.version)}</small></td><td>${badge(value.status)}</td><td>${evidence(item,value)}</td><td>${e(valueText(value,item))}<small>${e(scopeLabel(value))}</small></td><td>${fmt(value.eligibleDenominator,0)}</td><td class="across-strip">${strip(lamp,item.id)}</td></tr>`;}).join('')}</tbody></table></div>`:blank('No lamps to compare','Open a local health export to compare the same capability across imported lamps.',false)}</section>` +
      `<div class="two-column"><section class="panel"><div class="section-top"><div><h2>By build</h2><p>Recorded verdict counts; no causal claim about a release.</p></div></div>${builds.size?`<div class="table-scroll"><table><thead><tr><th>Build</th><th>Measured lamps</th><th>Warnings / errors</th><th>No data</th></tr></thead><tbody>${[...builds.entries()].map(([build,group])=>`<tr><td class="mono">${e(build)}</td><td>${group.filter(lamp=>['ok','warning','error'].includes(metric(lamp,item.id).status)).length} / ${group.length}</td><td>${group.filter(lamp=>['warning','error'].includes(metric(lamp,item.id).status)).length}</td><td>${group.filter(lamp=>metric(lamp,item.id).status==='no_data').length}</td></tr>`).join('')}</tbody></table></div>`:'<div class="panel-message">Build comparisons not recorded.</div>'}</section><section class="panel"><div class="section-top"><div><h2>How to read this item</h2></div></div><div class="prose-panel"><p>${e(item.threshold)}</p><dl><dt>Signal</dt><dd>${e(item.signal)}</dd><dt>Availability</dt><dd>${e(item.availability)}</dd><dt>Never sent</dt><dd>${e(item.privacy.replace('Never sent: ',''))}</dd></dl></div></section></div>`;
  }
  function aboutView() {
    const all=state.data?.lamps||[];
    return heading('About this data','What is measured, what is inferred, and what has not been recorded.','DATA CONTRACT & COVERAGE') +
      `<div class="about-intro panel"><div><span class="eyebrow">LOCAL REVIEW</span><h2>Results leave the lamp.<br>Personal content stays there.</h2><p>The dashboard reads one documented JSON format. It does not connect to a lamp, change a setting, run a test, or upload data.</p></div><div class="privacy-list"><p><span aria-hidden="true">✓</span>Numeric measurements and allowed outcome enums</p><p><span aria-hidden="true">✓</span>Hourly or daily aggregates, with coverage boundaries</p><p><span aria-hidden="true">○</span>No audio, images, words, names or identities</p><p><span aria-hidden="true">○</span>No Wi-Fi names, locations or per-event conversation traces</p></div></div>` +
      `<section class="panel"><div class="section-top"><div><h2>Sources and coverage</h2><p>Real data is kept in a git-ignored local folder. Samples are labelled and excluded from totals by default.</p></div></div>${all.length?`<div class="table-scroll"><table><thead><tr><th>Lamp</th><th>Source</th><th>Coverage</th><th>From</th><th>Through</th></tr></thead><tbody>${all.flatMap(lamp=>lamp.coverage.length?lamp.coverage.map(row=>`<tr><td>${e(lamp.id)} ${sampleTag(lamp)}</td><td>${e(human(row.source))}<small>${e(row.reason?human(row.reason):'')}</small></td><td>${e(human(row.state))}</td><td>${e(dateTime(row.from,lamp,true))}</td><td>${e(dateTime(row.to,lamp,true))}</td></tr>`):[`<tr><td>${e(lamp.id)} ${sampleTag(lamp)}</td><td colspan="4">Coverage metadata not recorded.</td></tr>`]).join('')}</tbody></table></div>`:'<div class="panel-message">No real or sample data has been loaded.</div>'}</section>` +
      `<div class="two-column"><section class="panel"><div class="section-top"><div><h2>Every status has a meaning</h2></div></div><div class="status-definitions">${[['ok','The recorded check passed its stated rule.'],['warning','A recorded condition needs attention.'],['error','A recorded check failed or reached an error limit.'],['not_used','A recorded interval had no eligible opportunity. Never counted as OK.'],['no_data','The signal or required denominator was not recorded.'],['not_fitted','The lamp does not have this part. Excluded from health totals.']].map(([key,copy])=>`<div>${badge(key)}<p>${e(copy)}</p></div>`).join('')}</div></section><section class="panel"><div class="section-top"><div><h2>Measurements have boundaries</h2></div></div><div class="prose-panel"><p><strong>Voice timing:</strong> end-of-speech decision to first speaker write. The person also waits through the quiet before that decision and the audio path afterward. Their full wait is not measured here.</p><p><strong>Controlled evaluation:</strong> expected A/Q/S verdicts belong to a separate test report. Observational software counters do not supply those expected labels. The inspected played-test scripts also measure endpoint decision to speaker write, using p50 / p90. They do not independently measure acoustic onset. Their test population and percentile definition remain separate from retained ordinary-use records.</p><p><strong>Outcomes:</strong> user interruption is shown separately from failure. Rates require an explicit eligible denominator.</p><p><strong>Perception:</strong> a camera open state or detection count is not an accuracy measurement. A missing topic differs from a successful look with no face.</p><p><strong>History:</strong> current snapshots never fill older cells. A 30-day view does not imply 30 days of recording.</p><p><strong>Aggregation:</strong> percentages use recorded numerators and denominators. Multi-hour temperature and p95 timing cells show the highest recorded hourly value, not a recomputed period percentile.</p></div></section></div>` +
      `<section class="panel"><div class="section-top"><div><span class="tag">DESIGN FOR REVIEW · NOT INSTALLED</span><h2>The proposed on-lamp recorder</h2><p>This dashboard does not change collection frequency or the lamp’s schedule.</p></div></div><div class="design-grid"><article><h3>Cheap outcome counters</h3><p>Services publish bounded numeric and enum outcomes without adding blocking work to the voice path. Hourly buckets support testing; daily reporting can reduce production detail.</p></article><article><h3>A quiet nightly check</h3><p>A proposed local 02:00–05:00 window, only after the voice rests and nobody is present. Silent, passive checks stop when a person speaks or appears.</p></article><article><h3>Bounded local history</h3><p>A proposed 30-day recorder folds outcomes into small hourly rows, writes in bounded batches, and preserves coverage across reboot or a lost upload.</p></article><article><h3>The existing report gates</h3><p>Future day reports use the existing reporting choice and delivery gates. Analytics consent wording and internal hosting are separate decisions for review.</p></article></div></section>` +
      `<section class="panel"><div class="section-top"><div><h2>Open review decisions</h2></div></div><div class="decision-list"><div><strong>Analytics and consent</strong><span>The owner permits product-improvement analytics. Backend terms and the visible consent wording still need the matching update.</span></div><div><strong>Nightly window</strong><span>Confirm 02:00–05:00 local versus the wider existing quiet hours.</span></div><div><strong>Passive versus active checks</strong><span>Silent checks are proposed at night. Sound, light or motion would need a separate approved moment.</span></div><div><strong>Production detail</strong><span>Choose hourly interaction aggregates or daily-only reports for customer lamps.</span></div><div><strong>Hosting and access</strong><span>This is local-only. Internal hosting and who can view it are undecided.</span></div></div></section>`;
  }
  function render() {
    performance.clearMarks('lamp-self-evaluation-render-start');
    performance.clearMarks('lamp-self-evaluation-render-end');
    performance.clearMeasures('lamp-self-evaluation-render');
    performance.mark('lamp-self-evaluation-render-start');
    if (state.bucket==='hour' && rangeConfig().rawHours>1) state.bucket='auto';
    chartRows.clear();
    tip.hidden=true;
    const topView=['okr','fleet','data'].includes(state.view)?state.view:state.view==='lamp'?'fleet':'data';
    document.querySelectorAll('[data-nav]').forEach(button=>{const active=button.dataset.nav===topView;button.classList.toggle('active',active);button.setAttribute('aria-current',active?'page':'false');});
    document.documentElement.dataset.view=state.view;
    const back=['lamp','item','about','fleetaudit','reports'].includes(state.view)?`<button class="text-link back-link" type="button" data-nav="${state.view==='lamp'?'fleet':'data'}">Back to ${state.view==='lamp'?'Lamps':'Data'}</button>`:'';
    app.innerHTML=back+(state.view==='okr'?scorecardView():state.view==='audit'?auditView():state.view==='data'?dataView():state.view==='reports'?reportsView():state.view==='fleet'?fleetView():state.view==='fleetaudit'?fleetAuditView():state.view==='item'?acrossView():state.view==='about'?aboutView():lampView());
    document.getElementById('data-stamp').textContent=state.data?.generatedAt?`Imported ${dateTime(state.data.generatedAt,selectedLamp())} · ${tz(selectedLamp())}`:'No data loaded';
    document.getElementById('data-stamp').hidden=state.view==='okr';
    performance.mark('lamp-self-evaluation-render-end');
    performance.measure('lamp-self-evaluation-render','lamp-self-evaluation-render-start','lamp-self-evaluation-render-end');
    const measure=performance.getEntriesByName('lamp-self-evaluation-render').at(-1);
    const previous=window.LampHealthPerformance||{};
    window.LampHealthPerformance={ ...previous,firstRenderMs:previous.firstRenderMs??measure?.duration,lastRenderMs:measure?.duration,maxRenderMs:Math.max(previous.maxRenderMs||0,measure?.duration||0),recentRenderMs:[...(previous.recentRenderMs||[]),measure?.duration].slice(-50),targetMs:100,renders:(previous.renders||0)+1 };
  }
  function setNotice(message, error=false) {
    notice.textContent=message;notice.hidden=!message;notice.classList.toggle('error-notice',error);
  }
  function setData(data) {
    state.data=data;state.lampId=data.lamps.find(lamp=>lamp.pinned&&!lamp.sample)?.id || data.lamps.find(lamp=>!lamp.sample)?.id || null;
    state.okrLampId=null;state.view='okr';render();
  }
  function navigate(view) {
    if(dialog.open)dialog.close();
    state.view=view;
    if (view==='lamp' && !state.lampId) state.lampId=lamps()[0]?.id || null;
    render();
    document.getElementById('main-content').focus({preventScroll:true});
  }
  function chart(lamp,id,rows) {
    const item=C.byId[id],value=metric(lamp,id),valid=rows.filter(row=>n(row.value));
    if (!valid.length) return '<div class="chart-empty">No numeric history is recorded in this range.</div>';
    const width=640,height=206,left=50,right=18,top=18,bottom=38;
    let low=Math.min(...valid.map(row=>row.value)),high=Math.max(...valid.map(row=>row.value));
    if (low===high) {const padding=Math.max(1,Math.abs(low)*0.1);low-=padding;high+=padding;}
    const x=index=>left+(rows.length===1?0.5:index/(rows.length-1))*(width-left-right);
    const y=number=>top+(high-number)/(high-low)*(height-top-bottom);
    const segments=[];let current=[];
    rows.forEach((row,index)=>{if(n(row.value)){current.push(`${current.length?'L':'M'}${x(index).toFixed(2)},${y(row.value).toFixed(2)}`);}else if(current.length){segments.push(current.join(' '));current=[];}});if(current.length)segments.push(current.join(' '));
    const key=`detail:${lamp.id}:${id}`;chartRows.set(key,{rows,lamp,id});
    return `<div class="chart-container"><svg class="line-chart" viewBox="0 0 ${width} ${height}" role="img" aria-label="${e(item.title)} recorded history in ${e(value.unit||item.unit)}">${Array.from({length:4},(_,index)=>{const val=low+(high-low)*index/3;return `<line class="gridline" x1="${left}" x2="${width-right}" y1="${y(val)}" y2="${y(val)}"/><text class="axis-label" x="${left-9}" y="${y(val)+4}" text-anchor="end">${e(fmt(val,Math.abs(high)<10?1:0))}</text>`;}).join('')}${segments.map(path=>`<path class="series-line" d="${path}"/>`).join('')}${rows.map((row,index)=>n(row.value)?`<circle class="series-point" cx="${x(index)}" cy="${y(row.value)}" r="2.5"/><circle class="chart-hit" tabindex="0" cx="${x(index)}" cy="${y(row.value)}" r="7" data-chart-key="${e(key)}" data-chart-index="${index}" aria-label="${e(`${dateTime(row.at,lamp,true)}: ${fmt(row.value)} ${value.unit||item.unit}`)}"><title>${e(`${dateTime(row.at,lamp,true)}: ${fmt(row.value)} ${value.unit||item.unit}`)}</title></circle>`:'').join('')}${[0,Math.floor((rows.length-1)/2),rows.length-1].filter((index,pos,list)=>list.indexOf(index)===pos).map(index=>`<text class="axis-label" x="${x(index)}" y="${height-12}" text-anchor="${index===0?'start':index===rows.length-1?'end':'middle'}">${e(state.range==='24h'?hourLabel(rows[index].at,lamp):shortDate(rows[index].at,lamp))}</text>`).join('')}</svg></div>`;
  }
  function lowestDependency(lamp,id,seen=new Set()) {
    if(seen.has(id))return[];seen.add(id);
    const deps=(C.byId[id]?.dependencies||[]).flatMap(dep=>[dep,...lowestDependency(lamp,dep,seen)]);
    return [...new Set(deps)].filter(dep=>['warning','error'].includes(metric(lamp,dep).status)).sort((a,b)=>C.levels.findIndex(level=>level.id===C.byId[a].level)-C.levels.findIndex(level=>level.id===C.byId[b].level));
  }
  function openDetail(id,lampId) {
    const lamp=(state.data?.lamps||[]).find(row=>row.id===lampId)||selectedLamp();
    const item=C.byId[id];if(!lamp||!item)return;
    state.metricId=id;state.detailLampId=lamp.id;
    const config=rangeConfig(state.range,state.bucket,'everyday',[lamp]);
    const value=displayedMetric(lamp,id,config),rows=buckets(lamp,id,config),deps=lowestDependency(lamp,id);
    const historyLabel=config.rawHours===24?`${config.hours/24} completed UTC day${config.hours===24?'':'s'}`:{'24h':'Last 24 hours','7d':'Last 7 days','30d':'Last 30 days'}[state.range];
    const histogram=value.histogram||[],max=histogram.length?Math.max(1,...histogram.map(bin=>bin.count)):1;
    const detail=document.getElementById('metric-detail');
    detail.innerHTML=`<header class="detail-header"><div><p class="eyebrow">${e(lamp.id)} · ${e(C.levels.find(level=>level.id===item.level).title)}</p><h2 id="metric-title">${e(item.title)}</h2></div><button class="icon-button" type="button" data-close-dialog aria-label="Close item detail">×</button></header><div class="detail-body"><p class="detail-meaning">${e(item.meaning)}</p><div class="detail-status">${badge(value.status)}${evidence(item,value)}<strong>${e(valueText(value,item))}</strong></div><div class="detail-meta"><span>${e(scopeLabel(value))}</span><span>Observed: ${e(dateTime(value.observedAt,lamp,true))}</span><span>Samples: ${fmt(value.sampleCount,0)}</span></div>${value.reason?`<p class="subtle-note">${e(human(value.reason))}</p>`:''}<section class="detail-section"><div class="section-top plain"><div><h3>Recorded history</h3><p>${e(historyLabel)} · displayed in ${e(tz(lamp))}</p></div><button class="button quiet" type="button" data-detail-table aria-pressed="${state.detailTable}">${state.detailTable?'Show chart':'Show table'}</button></div><div id="detail-chart"${state.detailTable?' hidden':''}>${chart(lamp,id,rows)}</div><div id="detail-table" class="table-scroll"${state.detailTable?'':' hidden'}><table><caption class="sr-only">Recorded history for ${e(item.title)}</caption><thead><tr><th>Bucket starts</th><th>Value</th><th>Status</th><th>Samples</th><th>Numerator / denominator</th></tr></thead><tbody>${rows.map(row=>`<tr><td>${e(dateTime(row.at,lamp,true))}</td><td>${n(row.value)?`${fmt(row.value)} ${e(value.unit||item.unit)}`:'Not recorded'}</td><td>${badge(row.status)}</td><td>${fmt(row.sampleCount,0)}</td><td>${n(row.numerator)&&n(row.denominator)?`${fmt(row.numerator,0)} / ${fmt(row.denominator,0)}`:'Not recorded'}</td></tr>`).join('')}</tbody></table></div><p class="small-note">Missing intervals stay empty. ${id==='answer_latency'?'Multi-hour buckets show the highest recorded hourly timing value; a period p95 cannot be reconstructed from hourly p95s.':rates.has(id)?'Combined rates require recorded numerators and denominators.':'Temperature buckets show the highest recorded hourly value; other gauges show the mean of reported samples.'}</p></section>${value.facts?.length?`<section class="detail-section"><h3>Reported fields</h3><div class="table-scroll"><table><thead><tr><th>Observation</th><th>Value</th></tr></thead><tbody>${value.facts.map(fact=>`<tr><td>${e(fact.label)}</td><td>${typeof fact.value==='boolean'?(fact.value?'Yes':'No'):n(fact.value)?`${fmt(fact.value)} ${e(fact.unit)}`:'Not recorded'}</td></tr>`).join('')}</tbody></table></div><p class="small-note">Prediction availability and state fields are evidence, not measured accuracy or success counts.</p></section>`:''}<section class="detail-section"><h3>Outcome evidence</h3><div class="outcome-counts detail-counts">${Object.entries(outcomeNames).map(([key,label])=>`<span><b>${fmt(value.counts?.[key],0)}</b><small>${label}</small></span>`).join('')}</div><p class="small-note">Eligible denominator: ${n(value.eligibleDenominator)?fmt(value.eligibleDenominator,0):'not recorded'}. Interruptions are not counted as failures by the dashboard.</p></section><section class="detail-section"><h3>Distribution</h3>${histogram.length?`<div class="histogram"${state.detailTable?' hidden':''}>${histogram.map(bin=>`<div class="histogram-row" tabindex="0" title="${e(bin.label)}: ${bin.count} samples"><span>${e(bin.label)}</span><div class="histogram-track"><i style="width:${bin.count/max*100}%"></i></div><b>${fmt(bin.count,0)}</b></div>`).join('')}</div><div class="table-scroll"${state.detailTable?'':' hidden'}><table><caption class="sr-only">Recorded latency distribution</caption><thead><tr><th>Bin</th><th>Count</th></tr></thead><tbody>${histogram.map(bin=>`<tr><td>${e(bin.label)}</td><td>${fmt(bin.count,0)}</td></tr>`).join('')}</tbody></table></div><p class="small-note">Provided histogram for its recorded coverage, not recomputed from the selected range.</p>`:'<p class="muted">A distribution was not recorded.</p>'}</section><section class="detail-section"><h3>Lowest failing dependency</h3>${deps.length?`<p>Start by inspecting ${deps.slice(0,3).map(dep=>`<button class="text-link" type="button" data-metric="${dep}" data-for-lamp="${e(lamp.id)}">${e(C.byId[dep].title)}</button>`).join(', ')}. This is a diagnostic lead, not proof of cause.</p>`:'<p class="muted">No failing dependency is recorded. Unknown dependencies cannot rule out a cause.</p>'}<div class="dependency-list">${item.dependencies.map(dep=>`<button class="dependency" type="button" data-metric="${dep}" data-for-lamp="${e(lamp.id)}"><span>${e(C.byId[dep].title)}</span>${badge(metric(lamp,dep).status)}</button>`).join('')||'<span class="muted">This is a lowest-level check.</span>'}</div></section><section class="detail-section provenance"><h3>Definition and provenance</h3><dl><dt>Rule or threshold</dt><dd>${e(item.threshold)}</dd><dt>Signal availability</dt><dd>${e(item.availability)}</dd><dt>Source</dt><dd>${e(value.source?human(value.source):item.signal)}</dd><dt>Coverage starts</dt><dd>${e(dateTime(value.coverageStart,lamp))}</dd><dt>Coverage ends</dt><dd>${e(dateTime(value.coverageEnd,lamp))}</dd><dt>Privacy</dt><dd>${e(item.privacy)}</dd></dl></section><button class="button" type="button" data-across="${id}">Compare this item across lamps</button></div>`;
    if(!dialog.open)dialog.showModal();
  }
  function showTooltip(event) {
    const hit=event.target.closest?.('[data-chart-key],[data-strip-key]');if(!hit){tip.hidden=true;return;}
    const key=hit.dataset.chartKey||hit.dataset.stripKey,entry=chartRows.get(key);if(!entry)return;
    const rect=hit.getBoundingClientRect();
    const index=hit.dataset.chartIndex!==undefined?Number(hit.dataset.chartIndex):Math.min(entry.rows.length-1,Math.max(0,Math.floor((event.clientX-rect.left)/rect.width*entry.rows.length)));
    const row=entry.rows[index];if(!row)return;
    const item=C.byId[entry.id],unit=metric(entry.lamp,entry.id).unit||item?.unit||'';
    tip.textContent=`${dateTime(row.at,entry.lamp,true)} · ${STATUS[row.status].label}${n(row.value)?` · ${fmt(row.value)} ${unit}`:''}${row.recordedHours?` · ${row.recordedHours} recorded source bucket${row.recordedHours===1?'':'s'}`:' · Not recorded'}`;
    tip.hidden=false;
    const x=event.clientX||rect.left+rect.width/2,y=event.clientY||rect.top;
    tip.style.left=`${Math.max(8,Math.min(window.innerWidth-tip.offsetWidth-8,x+12))}px`;
    tip.style.top=`${Math.max(8,Math.min(window.innerHeight-tip.offsetHeight-8,y+14))}px`;
  }
  function applyTheme(dark) {
    document.documentElement.dataset.theme=dark?'dark':'light';
    const button=document.getElementById('theme-toggle');button.setAttribute('aria-label',dark?'Switch to light mode':'Switch to dark mode');button.title=button.getAttribute('aria-label');button.textContent=dark?'☀':'◐';
    try{localStorage.setItem('lamp-self-evaluation-theme',dark?'dark':'light');}catch(_){/* File URLs and private mode may disable storage. */}
  }
  document.addEventListener('click',event=>{
    const button=event.target.closest('button');
    if(button?.dataset.experienceDetail){openExperienceDetail(button.dataset.experienceDetail);return;}
    if(button?.dataset.diagnosticDetail){openDiagnosticDetail(button.dataset.diagnosticDetail);return;}
    if(button?.dataset.experienceAudit){state.auditIds=window.LampOKR.krs.filter(kr=>window.LampExperience.owner(kr)===button.dataset.experienceAudit).map(kr=>kr.id);state.okrSearch='';state.okrFilter='all';state.okrExpanded={};dialog.close();navigate('audit');return;}
    if(button?.hasAttribute('data-crash-group')){openCrashGroup(Number(button.dataset.crashGroup));return;}
    if(button?.hasAttribute('data-crash-coverage')){openCrashCoverage();return;}
    if(button?.hasAttribute('data-report-sample')){const open=button.dataset.reportKind==='crash'?openCrashReport:openReportSample;open(button.dataset.reportLamp,Number(button.dataset.reportSample));return;}
    if(button?.hasAttribute('data-report-page')){const page=Number(button.dataset.reportPage);if(Number.isSafeInteger(page)&&page>=0){state.reportPage=page;render();}return;}
    if(button?.dataset.openReports){state.reportLampId=button.dataset.openReports;state.reportKind=button.dataset.reportKind==='crash'?'crash':'health';state.reportPage=0;navigate('reports');return;}
    if(button?.hasAttribute('data-all-evaluations')){state.auditIds=null;state.okrSearch='';state.okrFilter='all';navigate('audit');return;}
    if(button?.dataset.showEvaluation){const id=button.dataset.showEvaluation;state.auditIds=[id];state.okrSearch='';state.okrFilter='all';for(const objective of window.LampOKR.objectives)state.okrExpanded[objective.id]=window.LampOKR.byId[id]?.objective===objective.id;navigate('audit');return;}
    if(button?.hasAttribute('data-okr-scope')){const id=button.getAttribute('data-okr-scope');state.okrLampId=lamps().some(lamp=>lamp.id===id)?id:null;navigate('okr');return;}
    if(button?.dataset.okrMode && ['everyday','controlled'].includes(button.dataset.okrMode)){state.okrMode=button.dataset.okrMode;render();return;}
    if(button?.dataset.nav){if(button.dataset.nav==='reports' && ['health','crash'].includes(button.dataset.reportKind)){state.reportKind=button.dataset.reportKind;state.reportPage=0;}navigate(button.dataset.nav);return;}
    if(button?.dataset.range){state.range=button.dataset.range;state.reportPage=0;render();return;}
    if(button?.dataset.lamp){state.lampId=button.dataset.lamp;state.view='lamp';render();if(button.dataset.openItem)openDetail(button.dataset.openItem,state.lampId);return;}
    if(button?.dataset.metric){openDetail(button.dataset.metric,button.dataset.forLamp);return;}
    if(button?.dataset.across){state.metricId=button.dataset.across;dialog.close();navigate('item');return;}
    if(button?.hasAttribute('data-close-dialog')){dialog.close();return;}
    if(button?.hasAttribute('data-detail-table')){state.detailTable=!state.detailTable;document.getElementById('detail-chart').hidden=state.detailTable;document.getElementById('detail-table').hidden=!state.detailTable;button.textContent=state.detailTable?'Show chart':'Show table';button.setAttribute('aria-pressed',String(state.detailTable));return;}
    if(button?.id==='load-data'||button?.hasAttribute('data-open-file')){document.getElementById('data-file').click();return;}
    if(button?.id==='theme-toggle')applyTheme(document.documentElement.dataset.theme!=='dark');
  });
  document.querySelector('.brand').addEventListener('click',event=>{event.preventDefault();navigate('okr');});
  document.addEventListener('change',event=>{
    if(event.target.id==='score-mode' && ['everyday','controlled'].includes(event.target.value)){state.okrMode=event.target.value;render();}
    if(event.target.id==='report-kind' && ['health','crash'].includes(event.target.value)){state.reportKind=event.target.value;state.reportPage=0;render();}
    if(event.target.id==='report-scope'){state.reportLampId=event.target.value;state.reportPage=0;render();}
    if(event.target.id==='okr-scope'){state.okrLampId=lamps().some(lamp=>lamp.id===event.target.value)?event.target.value:null;render();}
    if(event.target.id==='okr-filter' && ['all','gaps','measured'].includes(event.target.value)){state.okrFilter=event.target.value;render();}
    if(event.target.id==='bucket-select'){state.bucket=event.target.value;render();}
    if(event.target.id==='sample-toggle'){state.samples=event.target.checked;if(state.okrLampId && !lamps().some(lamp=>lamp.id===state.okrLampId))state.okrLampId=null;render();}
    if(event.target.id==='status-filter'){state.status=event.target.value;render();}
    if(event.target.id==='metric-select'){state.metricId=event.target.value;render();}
  });
  document.addEventListener('toggle',event=>{
    const id=event.target.dataset?.okrObjective;
    if(!id || state.view!=='audit' || !lastOKRView)return;
    state.okrExpanded[id]=event.target.open;
    const objective=lastOKRView.result.objectives.find(row=>row.id===id);
    const body=document.getElementById(`okr-body-${id}`);
    if(!objective || !body)return;
    const started=performance.now();
    body.innerHTML=event.target.open?objectiveTable(objective,lastOKRView.scope):'';
    const duration=performance.now()-started;
    const previous=window.LampHealthPerformance||{};
    window.LampHealthPerformance={...previous,lastExpandMs:duration,maxExpandMs:Math.max(previous.maxExpandMs||0,duration)};
  },true);
  let searchTimer;
  document.addEventListener('input',event=>{if(event.target.id==='fleet-search'){clearTimeout(searchTimer);const start=event.target.selectionStart;state.search=event.target.value;searchTimer=setTimeout(()=>{render();const input=document.getElementById('fleet-search');input?.focus();input?.setSelectionRange(start,start);},150);}});
  let okrSearchTimer;
  document.addEventListener('input',event=>{if(event.target.id==='okr-search'){clearTimeout(okrSearchTimer);const start=event.target.selectionStart;state.okrSearch=event.target.value;okrSearchTimer=setTimeout(()=>{render();const input=document.getElementById('okr-search');input?.focus();input?.setSelectionRange(start,start);},150);}});
  // Startup and file reads share one ordering; stale successes, failures and
  // cleanup must never replace a more recently requested selection.
  let dataLoadGeneration=0;
  document.getElementById('data-file').addEventListener('change',async event=>{
    const file=event.target.files[0];if(!file)return;
    const generation=++dataLoadGeneration;
    try {
      const data=await window.HealthData.fromFile(file);
      if(generation!==dataLoadGeneration)return;
      setData(data);setNotice('Local health data opened. No file was uploaded.');
    } catch(error) {
      if(generation===dataLoadGeneration)setNotice(`Could not open this data: ${error.message}`,true);
    } finally {
      if(generation===dataLoadGeneration)event.target.value='';
    }
  });
  document.addEventListener('pointermove',showTooltip);
  document.addEventListener('focusin',showTooltip);
  document.addEventListener('pointerleave',()=>{tip.hidden=true;});
  window.addEventListener('scroll',()=>{tip.hidden=true;},true);
  dialog.addEventListener('close',()=>{tip.hidden=true;});
  dialog.addEventListener('click',event=>{if(event.target===dialog){const rect=dialog.getBoundingClientRect();if(event.clientX<rect.left||event.clientX>rect.right||event.clientY<rect.top||event.clientY>rect.bottom)dialog.close();}});
  async function start() {
    let saved=null;try{saved=localStorage.getItem('lamp-self-evaluation-theme');}catch(_){/* Optional preference only. */}
    applyTheme(saved?saved==='dark':window.matchMedia('(prefers-color-scheme: dark)').matches);
    const generation=++dataLoadGeneration;
    try {
      const result=await window.HealthData.read();
      if(generation!==dataLoadGeneration)return;
      if(result.data)setData(result.data);
      else{state.view='okr';render();if(result.reason==='file_picker')setNotice('Offline file view: open a health JSON file, or use the generated local-review.html.');}
    } catch(error) {
      if(generation!==dataLoadGeneration)return;
      state.view='okr';render();setNotice(`Local data could not be loaded: ${error.message}`,true);
    }
  }
  window.LampHealthUI=Object.freeze({ getState:()=>({...state,data:state.data?{schema:state.data.schema,lamps:state.data.lamps.length}:null}), setData:data=>setData(window.HealthData.validate(data)), rangeConfig, aggregateRows });
  start();
}());
