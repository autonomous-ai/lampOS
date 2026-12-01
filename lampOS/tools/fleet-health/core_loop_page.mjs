import {measures,summarize,validateScoreboard} from './core_loop.mjs';
const $ = id => document.getElementById(id);
let data = {reports:[],reviews:[]}, generation = 0;
function text(tag,value,css) {
  const node = document.createElement(tag); node.textContent = value;
  if (css) node.className=css;
  return node;
}
function cell(value) {
  const td = document.createElement('td');
  if (value.kind === 'na') {td.append(text('span','Not applicable'),text('small',`${value.n} explicit off-path records`)); return td;}
  if (value.kind === 'count') {
    td.append(text('span',value.total ? `${value.yes} / ${value.total}` : 'Not measured'));
    td.append(text('small',value.total ? `${value.unknown} unknown${value.missing ? ` · ${value.missing} blocks missing` : ''}` : 'No supported observations'));
    if (value.total) td.append(text('small',`${value.late} late · ${value.held} held · ${value.not_heard} not heard`));
  } else {
    td.append(text('span',value.value === null ? 'Not measured' : `${value.value.toFixed(1)} ms`));
    td.append(text('small',`${value.n} samples · ${value.unknown} unresolved`));
    if (value.structural_na) td.append(text('small',`${value.structural_na} other records explicitly not applicable`));
  }
  return td;
}
function selectedReports() {
  return data.reports.filter(r=>r.lamp+'/'+r.cohort === $('cohort').value &&
    ($('night').value === 'all' || r.night === $('night').value));
}
function render() {
  const reports=selectedReports(), summary=summarize(reports,data.reviews);
  $('build-description').textContent=!reports.length ?
    'Select a build cohort. Both arms use the same verified build; integration builds and attested installed releases stay separate.' :
    reports[0].build_mode === 'installed' ?
      'Both arms use the same attested installed release, with R0/R test settings. Only pairs with verified restoration of the initial installed configuration are counted.' :
      'Both arms use the same instrumented integration build, not installed stable. Only pairs with verified restoration of the installed product are counted.';
  $('period').textContent=$('night').value === 'all' ? 'All nights together' : $('night').value;
  $('coverage').textContent=`${summary.pairs} pairs so far · ${summary.reports} reports · ${summary.excluded} unmatched or unverified pairs excluded`;
  if (summary.incomplete) $('coverage').textContent+=` · ${summary.incomplete} incomplete sessions`;
  const warnings=reports.flatMap(r=>r.regressions.map(flag=>`${r.night}: observed ${flag.replaceAll('_',' ')} (descriptive)`));
  const gaps=reports.reduce((n,r)=>n+r.capture_gaps,0);
  if(gaps) warnings.push(`${gaps} blocks have incomplete measurement or journal capture.`);
  $('warnings').hidden=!warnings.length;$('warnings').textContent=warnings.join(' · ');
  $('rows').replaceChildren(...measures.map(([key,label,note])=>{
    const tr=document.createElement('tr'), th=text('th',label); th.scope='row'; th.append(text('small',note));
    const metric=summary.metrics[key], verdict=document.createElement('td');
    verdict.append(text('span',metric.verdict,'verdict '+metric.verdict.replaceAll(' ','-')));
    for (const source of metric.review_sources) {
      const link=text('a',metric.sources.length ? 'Tests review' : 'Recorded review (not applied)');link.href=source;link.rel='noreferrer';
      const line=document.createElement('small');line.append(link);verdict.append(line);
    }
    if (!metric.sources.length) verdict.append(text('small',{
      no_review:'No matching Tests review',unavailable:'Supported measurement unavailable',conflict:'Conflicting Tests reviews',
    }[metric.review_reason]));
    tr.append(th,cell(metric.baseline),cell(metric.new),verdict); return tr;
  }));
  $('sources').replaceChildren(...reports.flatMap(r=>[
    text('p',`${r.night} · ${r.lamp} · ${r.status} · SHA-256 ${r.sha256}`),
    ...r.regressions.map(flag=>text('p','Observed benchmark regression (descriptive): '+flag)),
  ]));
}
function nights() {
  const previous=$('night').value, dates=[...new Set(data.reports.filter(r=>r.lamp+'/'+r.cohort===$('cohort').value).map(r=>r.night))].sort().reverse();
  const option=(value,label)=>{const o=text('option',label);o.value=value;return o;};
  $('night').replaceChildren(option('all','All nights together'),...dates.map(d=>option(d,d)));
  $('night').value=dates.includes(previous) ? previous : 'all';render();
}
async function load() {
  const token=++generation;
  $('notice').textContent='Reading local reports…';
  try {
    const response=await fetch('data/local/core-loop-scoreboard.json',{cache:'no-store',signal:AbortSignal.timeout(5000)});
    if (!response.ok) throw Error(response.status===404 ? 'No reports imported yet. Tonight’s measurements will appear after local import.' : 'Local report load failed.');
    const next=validateScoreboard(await response.json());
    // Validate the complete render before replacing last-good data.
    for (const key of new Set(next.reports.map(r=>r.lamp+'/'+r.cohort))) summarize(next.reports.filter(r=>r.lamp+'/'+r.cohort===key),next.reviews);
    if (token!==generation) return;
    const previous=$('cohort').value;data=next;
    const groups=[...new Set(data.reports.map(r=>r.lamp+'/'+r.cohort))];
    $('cohort').replaceChildren(...groups.map(key=>{
      const report=data.reports.find(r=>r.lamp+'/'+r.cohort===key);
      const label=report.build_mode === 'installed' ? 'installed release' : 'integration build';
      const o=text('option',key.split('/')[0]+' · '+label+' '+key.split('/')[1].slice(0,12));o.value=key;return o;
    }));
    if (groups.includes(previous)) $('cohort').value=previous;
    $('notice').textContent=groups.length ? 'Counts and times from saved interleave reports. No lamp connection.' : 'No reports imported yet.';
    $('updated').textContent='Imported '+data.imported_at+' · local files only';nights();
  } catch (error) {
    if (token!==generation) return;
    $('notice').textContent=error.message+(data.reports.length ? ' Keeping the previous data.' : '');
    render();
  }
}
$('cohort').addEventListener('change',nights);
$('night').addEventListener('change',render);
$('reload').addEventListener('click',load);
render();load();
