#!/usr/bin/env python3
"""Offline architecture A/B report. Missing evidence and replication never pass."""
import argparse
import hashlib
import json
import math
from pathlib import Path

import bad_moments

VERSION = 'architecture-eval/1'
SCENES = ('A', 'B', 'C', 'E')
METRICS = ('bad_moments_per_hour', 'answered_right_pct', 'wrong_answers_pct',
           'missed_calls_pct', 'false_wakes_per_hour', 'first_answer_proxy_p50_ms',
           'first_answer_proxy_p90_ms', 'lamp_cpu_pct',
           'final_to_request_p50_ms', 'final_to_request_p90_ms',
           'ask_to_grant_p50_ms', 'ask_to_grant_p90_ms')
LABELS = ('Bad moments/hour (A–E)', 'Answered right / opportunities', 'Wrong answers / opportunities',
          'Missed calls / A+B opportunities', 'False wakes/hour (no-call block)',
          'First-answer proxy p50 ms (ACE)', 'First-answer proxy p90 ms (ACE)',
          'Lamp CPU busy % (all cores)', 'Final → request p50 ms', 'Final → request p90 ms',
          'Ask → grant p50 ms', 'Ask → grant p90 ms')


def number(v):
    return type(v) in (int, float) and math.isfinite(v) and v >= 0


def quantile(values, q):
    if not values:
        return None
    xs=sorted(values); position=(len(xs)-1)*q
    low=math.floor(position); high=math.ceil(position)
    return xs[low]+(xs[high]-xs[low])*(position-low)


def interval(reason):
    return {'level': .95, 'low': None, 'high': None, 'status': 'unavailable',
            'method': 'independent_session_cluster_inference', 'reason': reason}


def ci_gate(ci, limit, *, improvement=False, higher_is_better=False):
    """Assess a valid difference interval; a missing interval never passes."""
    low,high=ci.get('low'),ci.get('high')
    if (ci.get('status')!='estimated' or type(low) not in (int,float) or
            type(high) not in (int,float) or not math.isfinite(low) or
            not math.isfinite(high) or low>high):
        return 'INCONCLUSIVE'
    if higher_is_better:low,high=-high,-low
    if high < limit or (not improvement and high==limit):return 'PASS'
    if low > limit or (improvement and low==limit):return 'FAIL'
    return 'INCONCLUSIVE'


def snapshot(result):
    """Keep counts/times and synthetic scene indices, never content or voice names."""
    labels={r['utterance_id']:r['verdict'] for r in (result.get('answer_correctness') or {}).get('lines',[])}
    qualification=(result.get('answer_correctness') or {}).get('qualification')
    rows=[]
    for row in result.get('lines',[]):
        if row.get('scene') not in SCENES:
            continue
        if type(row.get('i')) is not int or row['i']<0:
            raise ValueError('invalid_synthetic_scene_index')
        role=row.get('role','line')
        rows.append({'scene':row['scene'], 'i':row['i'], 'role':role if role in ('line','question','legacy_b') else 'unknown',
                     'outcome':row['outcome'], 'latency_s':row.get('latency_s'),
                     'correctness':labels.get(row.get('utterance_id'),'unknown')})
        if 'acoustic' in row:
            from acoustic_host import normalize
            rows[-1]['acoustic'] = normalize(row['acoustic'])
    return {'version':VERSION, 'lines':rows,
            'acoustic_qualification':('acoustic, qualification held (delayed-echo false positive), not room-validated'
                                     if any('acoustic' in r for r in rows) else None), 'bad_moments':bad_moments.score(result),
            'correctness_qualification':qualification if qualification in ('qualified','first_night_required') else 'unknown',
            'timing_uncertainty_s':result.get('clock_uncertainty_s'),
            'latency_boundary':'Mac playback-process end to journal speaker handoff; proxy',
            'lamp_cpu':result.get('lamp_cpu'),
            'local_timing':result.get('architecture_timing'),
            'measurement_complete':result.get('measurement',{}).get('complete') is True,
            'journal_capture_complete':result.get('journal_capture_complete') is True}


def metric(value=None, *, n=0, unknown=0, numerator=None, exposure=None, bounds=None,
           reason=None, blocks=0, unit='count', excluded=0, denominator=None):
    return {'value':value, 'unit':unit, 'numerator':numerator, 'n_valid':n,
            'denominator':denominator,
            'n_unknown':unknown, 'n_excluded':excluded, 'n_blocks':blocks,
            'exposure_s':exposure, 'identification_bounds':bounds,
            'ci95':interval(reason or 'insufficient_independent_clusters'),
            'status':'not_measured' if value is None else 'descriptive', 'reason':reason}


def proportion(lines, category, complete, qualified):
    known=unknown=0
    for row in lines:
        outcome=row['outcome']; label=row['correctness']
        if not complete and outcome=='not heard':
            unknown+=1
            continue
        if category=='missed':
            if outcome=='unknown' or (not complete and outcome=='not heard'):
                unknown+=1
            else:
                known+=outcome in ('held','not heard')
        elif category=='right':
            if outcome=='unknown' or (outcome=='answered' and label not in ('correct','wrong')):
                unknown+=1
            else:
                known+=outcome=='answered' and label=='correct'
        else:
            if outcome=='unknown' or (outcome in ('answered','late') and label not in ('correct','wrong')):
                unknown+=1
            else:
                known+=label=='wrong' and outcome in ('answered','late')
    n=len(lines)
    bounds=[100*known/n,100*(known+unknown)/n] if n else None
    reason=('no_opportunities' if not n else 'unresolved_outcomes' if unknown else
            'correctness_unqualified' if category!='missed' and not qualified else None)
    return metric(100*known/n if n and not unknown else None, n=n-unknown, unknown=unknown,
                  numerator=known, denominator=n, bounds=bounds, unit='percent', reason=reason)


def aggregate(blocks):
    data=[b.get('evaluation') or {} for b in blocks]
    lines=[r for d in data for r in d.get('lines',[])]
    complete=bool(data) and all(d.get('measurement_complete') and d.get('journal_capture_complete') for d in data)
    qualified=bool(data) and all(d.get('correctness_qualification')=='qualified' for d in data)
    scores=[d['bad_moments'] for d in data if 'bad_moments' in d]
    exposure=sum(s['exposure_s'] for s in scores)
    burden=sum(s['known_total_lower_bound'] for s in scores)
    burden_known=complete and bool(scores) and len(scores)==len(blocks) and all(
        s['complete'] and s['exposure_known'] and s['exposure_s']>0 for s in scores)
    unresolved=sum(r['unknown_count'] for s in scores for r in s['rows'].values())
    values={
        'bad_moments_per_hour':metric(3600*burden/exposure if burden_known else None,
            n=sum(s['complete'] and s['exposure_known'] and s['exposure_s']>0 for s in scores),
            unknown=unresolved, numerator=burden,
            exposure=exposure if scores and all(s['exposure_known'] for s in scores) else None,
            reason=None if burden_known else 'missing_exposure_or_row_coverage', unit='burden_units/hour'),
        'answered_right_pct':proportion(lines,'right',complete,qualified),
        'wrong_answers_pct':proportion(lines,'wrong',complete,qualified),
        'missed_calls_pct':proportion([r for r in lines if r['scene'] in ('A','B')],'missed',complete,qualified)}
    false=[]
    for b in blocks:
        rows=[r for r in b.get('diagnostics',{}).get('rows',[]) if r.get('kind')=='false_wakes']
        if len(rows)==1:false.append(rows[0])
    false_count=sum(r['count'] for r in false)
    false_exp=sum(r['exposure_s'] for r in false)
    false_complete=bool(false) and len(false)==len(blocks) and all(r.get('complete') and r['exposure_s']>0 for r in false)
    values['false_wakes_per_hour']=metric(3600*false_count/false_exp if false_complete else None,
        n=sum(bool(r.get('complete')) for r in false), unknown=sum(r.get('unknown_count',0) for r in false)+len(blocks)-len(false),
        numerator=false_count, exposure=false_exp or None,
        reason=None if false_complete else 'no_complete_no_call_exposure',unit='wakes/hour')
    latency=[r['latency_s']*1000 for r in lines if r['scene'] in ('A','C','E')
             and r['outcome']=='answered' and number(r.get('latency_s'))]
    latency_missing=sum(r['scene'] in ('A','C','E') and r['outcome'] in ('answered','unknown')
                        and not number(r.get('latency_s')) for r in lines)
    latency_excluded=sum(r['scene'] in ('A','C','E') and r['outcome'] not in ('answered','unknown') for r in lines)
    for q in (50,90):
        values[f'first_answer_proxy_p{q}_ms']=metric(quantile(latency,q/100),n=len(latency),
            unknown=latency_missing,excluded=latency_excluded,unit='ms',
            reason='unmeasured_clock_error' if any(not number(d.get('timing_uncertainty_s')) for d in data) else None)
    cpu=[d['lamp_cpu'] for d in data if (d.get('lamp_cpu') or {}).get('status')=='measured']
    ticks=sum(c['total_ticks'] for c in cpu)
    cpu_mean=100*sum(c['total_ticks']-c['idle_iowait_ticks'] for c in cpu)/ticks if ticks else None
    values['lamp_cpu_pct']=metric(cpu_mean,n=len(cpu),unknown=len(blocks)-len(cpu),
        exposure=sum(c['duration_s'] for c in cpu) or None,unit='percent',
        reason=None if len(cpu)==len(blocks) and cpu else 'cpu_probe_missing')
    for segment in ('final_to_request','ask_to_grant'):
        samples=[]; missing=0; excluded=0
        for d in data:
            timing=d.get('local_timing') or {}
            missing+=sum(timing.get(k,0) for k in ('invalid_records','conflicting_records','arm_leaks','ownership_unknown','missing_attempts'))
            for row in timing.get('turns',[]):
                v=row.get(segment+'_ms')
                if number(v):samples.append(v)
                elif row.get(segment+'_status')=='not_applicable':excluded+=1
                else:missing+=1
            if not timing.get('turns'):missing+=len(d.get('lines',[])) or 1
        for q in (50,90):
            values[f'{segment}_p{q}_ms']=metric(quantile(samples,q/100),n=len(samples),unknown=missing,
                excluded=excluded,unit='ms',reason=None if samples and not missing else
                'structurally_not_applicable' if excluded and not missing else 'local_timing_not_measured_or_incomplete')
            if excluded and not (samples or missing):values[f'{segment}_p{q}_ms']['status']='not_applicable'
    for value in values.values():value['n_blocks']=len(blocks)
    scene_quality={scene:{kind:proportion([r for r in lines if r['scene']==scene],kind,complete,qualified)
                         for kind in ('right','wrong','missed')} for scene in SCENES}
    return {'metrics':values, 'quality_by_scene':scene_quality, 'n_blocks':len(blocks),
            'correctness_qualified':qualified, 'measurement_complete':complete,
            'clock_uncertainty_s':max((d['timing_uncertainty_s'] for d in data
                if number(d.get('timing_uncertainty_s'))),default=None)}


def turn_keys(block):
    return [(r['scene'],r['i'],r['role']) for r in block.get('evaluation',{}).get('lines',[])]


def paired_local_turns(base,new):
    """Pair synthetic cases/attempts, never device request IDs across arms."""
    maps=[]
    for block in (base,new):
        rows=(block.get('evaluation',{}).get('local_timing') or {}).get('turns',[])
        mapped={}
        for row in rows:
            key=(row['scene'],row['i'],row['role'],row.get('turn_index',0),row['attempt'])
            if key in mapped:raise ValueError('duplicate_local_turn_attempt')
            mapped[key]=row
        maps.append(mapped)
    rows=[]
    for key in sorted(maps[0].keys()|maps[1].keys()):
        row=dict(zip(('scene','i','role','turn_index','attempt'),key))
        reliable=all(m.get(key,{}).get('pairing_reliable',True) for m in maps)
        row['pairing_reliable']=reliable
        for segment in ('final_to_request','ask_to_grant'):
            values=[m.get(key,{}).get(segment+'_ms') for m in maps]
            row[segment]={'baseline_ms':values[0],'new_ms':values[1],
                          'delta_ms':values[1]-values[0] if reliable and all(number(v) for v in values) else None}
            if (reliable and segment=='ask_to_grant' and maps[0].get(key,{}).get('ask_to_grant_status')=='not_applicable'
                    and maps[0].get(key,{}).get('loop')=='off' and number(values[1])):
                row[segment].update(baseline_structural_na=True,delta_ms=values[1])
        rows.append(row)
    return rows


def compare(value):
    """Pilot estimates, with no independence inferred from number of utterances."""
    blocks=value.get('blocks',[])
    arms={arm:aggregate([b for b in blocks if b['arm']==arm]) for arm in ('baseline','new')}
    arm_labels={}
    for arm,wanted in (('baseline','off'),('new','on')):
        selected=[b for b in blocks if b['arm']==arm]
        proofs=[b.get('arm_verification') or {} for b in selected]
        arm_labels[arm]=('loop '+wanted if proofs and all(
            p.get('status')=='verified' and p.get('loop')==wanted for p in proofs) else 'unverified '+arm)
    paired=[]; matching=True
    ids=sorted({b['pair'] for b in blocks})
    for pair in ids:
        selected={arm:[b for b in blocks if b['arm']==arm and b['pair']==pair] for arm in arms}
        if any(len(v)!=1 for v in selected.values()):matching=False;continue
        base,new=selected['baseline'][0],selected['new'][0]
        bk,nk=turn_keys(base),turn_keys(new)
        matched=bool(bk) and bk==nk and len(set(bk))==len(bk)
        matching &= matched
        a,b=aggregate([base]),aggregate([new])
        deltas={name:(b['metrics'][name]['value']-a['metrics'][name]['value']
                      if all(number(v['metrics'][name]['value']) for v in (a,b)) else None) for name in METRICS}
        paired.append({'pair':pair,'matched_turns':len(bk) if matched else 0,
                       'opportunities_match':matched,'deltas_new_minus_baseline':deltas,
                       'unresolved_coverage_obligations':sum(
                           (b.get('evaluation',{}).get('local_timing') or {}).get(k,0)
                           for b in (base,new) for k in ('ownership_unknown','missing_attempts')),
                       'local_turn_pairs':paired_local_turns(base,new) if matched else []})
    deltas={name:{'value':arms['new']['metrics'][name]['value']-arms['baseline']['metrics'][name]['value']
                 if all(number(a['metrics'][name]['value']) for a in arms.values()) else None,
                 'ci95':interval('insufficient_independent_clusters'), 'n_pairs':len(paired)} for name in METRICS}
    for segment in ('final_to_request','ask_to_grant'):
        rows=[r[segment] for p in paired for r in p['local_turn_pairs']]
        valid=[r for r in rows if r['delta_ms'] is not None]
        for q in (50,90):
            entry=deltas[f'{segment}_p{q}_ms']
            entry['value']=(quantile([r['new_ms'] for r in valid],q/100)-
                            quantile([0 if r.get('baseline_structural_na') else r['baseline_ms'] for r in valid],q/100)) if valid else None
            entry['matched_turn_pairs']=len(valid)
            entry['unresolved_turn_pairs']=len(rows)-len(valid)
            entry['unresolved_coverage_obligations']=sum(p['unresolved_coverage_obligations'] for p in paired)
            entry['estimand']='difference_of_arm_quantiles_on_matched_turn_attempts'
            if segment=='ask_to_grant':
                entry['structural_na_baselines']=sum(bool(r.get('baseline_structural_na')) for r in valid)
                entry['estimand']='on_policy_wait_cost_relative_to_explicitly_absent_off_path'
    # Zero-width two-cluster bootstraps and per-turn pseudo-replication are
    # deliberately unsupported. This pilot supplies no population gate CI.
    reasons=['insufficient_independent_clusters']
    if any(v.startswith('unverified') for v in arm_labels.values()):reasons.append('arm_switch_evidence_missing')
    if value.get('status')!='complete':reasons.append('incomplete_session')
    if not matching or not paired:reasons.append('unmatched_opportunities')
    if any(not a['correctness_qualified'] for a in arms.values()):reasons.append('correctness_unqualified')
    if (any(a['metrics'][name]['value'] is None for a in arms.values()
           for name in ('bad_moments_per_hour','final_to_request_p50_ms')) or
            arms['new']['metrics']['ask_to_grant_p50_ms']['value'] is None):
        reasons.append('required_measurements_missing')
    observed=[]
    for scene in SCENES:
        for kind in ('right','wrong','missed'):
            vals=[arms[arm]['quality_by_scene'][scene][kind]['value'] for arm in ('baseline','new')]
            if all(number(v) for v in vals) and ((vals[1]<vals[0]) if kind=='right' else (vals[1]>vals[0])):
                observed.append(scene+'_'+kind+'_regressed')
    local_checks={f'{segment}_p{q}_ms':ci_gate(deltas[f'{segment}_p{q}_ms']['ci95'],limit)
                  for segment in ('final_to_request','ask_to_grant') for q,limit in ((50,10),(90,20))}
    gates={
        'local_latency':{'status':('FAIL' if 'FAIL' in local_checks.values() else
                                  'PASS' if all(x=='PASS' for x in local_checks.values()) else 'INCONCLUSIVE'),
                         'checks':local_checks},
        'single_person_quality':{'status':'INCONCLUSIVE','reason':'unqualified_or_insufficient_independent_clusters'},
        'bad_moments':{'status':ci_gate(deltas['bad_moments_per_hour']['ci95'],0,improvement=True)},
        'end_to_end_proxy_guardrail':{'status':'INCONCLUSIVE','reason':'no_valid_delta_ci_with_clock_uncertainty'}}
    return {'version':VERSION,'arms':arms,'arm_labels':arm_labels,'paired_blocks':paired,'deltas':deltas,
            'n_pairs':len(paired),'n_sessions':1,'n_nights':1,
            'design':'fixed baseline/new order; one-night descriptive pilot',
            'gates':gates,'overall':'INCONCLUSIVE','reasons':reasons,
            'observed_quality_regressions':observed,
            'limits':{'local_p50_delta_ms':10,'local_p90_delta_ms':20,'quality_loss_pp':0,
                      'bad_moments_delta_required':'strictly below zero'}}


def cell(row):
    value=('N/A (structural)' if row['status']=='not_applicable' else 'not measured') if row['value'] is None else f"{row['value']:.3f}"
    if row['numerator'] is not None:value+=f"; count_known={row['numerator']}"
    if row['denominator'] is not None:value+=f"/{row['denominator']}"
    value+=f"; n={row['n_valid']}; unresolved={row['n_unknown']}; excluded={row['n_excluded']}; blocks={row['n_blocks']}"
    if row['identification_bounds'] is not None:
        value+='; missingness range='+str([round(x,3) for x in row['identification_bounds']])
    if row['exposure_s'] is not None:value+=f"; exposure={row['exposure_s']:.3f}s"
    ci=row['ci95']
    value+='; 95% CI=unavailable ('+ci['reason']+')'
    return value


def render(report):
    lines=['Architecture evaluation — counts and times only',
           '| Metric | '+report['arm_labels']['baseline']+' | '+report['arm_labels']['new']+' | New − baseline |', '| --- | --- | --- | --- |']
    for name,label in zip(METRICS,LABELS):
        delta=report['deltas'][name]
        contrast='not measured' if delta['value'] is None else f"{delta['value']:.3f}"
        contrast+=f"; pairs={delta['n_pairs']}; 95% CI=unavailable"
        if 'matched_turn_pairs' in delta:
            contrast+=f"; matched turns={delta['matched_turn_pairs']}; unresolved={delta['unresolved_turn_pairs']}; unknown coverage obligations={delta['unresolved_coverage_obligations']}"
        lines.append('| '+label+' | '+' | '.join(cell(report['arms'][a]['metrics'][name]) for a in ('baseline','new'))+' | '+contrast+' |')
    lines+=['',f"Pairs={report['n_pairs']}; sessions={report['n_sessions']}; nights={report['n_nights']}.",
            '95% intervals are unavailable: paired blocks in one night are not independent turn trials.',
            'Bad moments is a weighted burden, not a Poisson event count. Separate diagnostic exposure stays separate.',
            'First-answer values are a proxy, conditional on direct ACE answers; missed/late answers are not latency samples.',
            'Local timing gates: upper delta CI <=10 ms at p50 and <=20 ms at p90, for each segment.',
            'Quality: zero tolerated loss; bad moments: strictly lower. CPU is descriptive; no CPU bar was supplied.']
    for pair in report['paired_blocks']:
        lines.append(f"Pair {pair['pair']}: matched turns={pair['matched_turns']}; new-minus-baseline="+
                     json.dumps(pair['deltas_new_minus_baseline'],sort_keys=True))
    if report['observed_quality_regressions']:
        lines.append('Observed benchmark regressions: '+', '.join(report['observed_quality_regressions']))
    for name,gate in report['gates'].items():
        lines.append(name+': '+gate['status'])
    lines.append('Architecture gate: '+report['overall']+' — '+', '.join(report['reasons']))
    lines.append('No PASS is inferred from absence of a significant regression.')
    return '\n'.join(lines)+'\n'


def historical(directory):
    import reporting
    import evaluation
    import turn_clock
    rows=[]
    for base in reporting.saved_bases(directory):
        result=reporting.rescore(base)
        source=base.with_suffix('.json')
        if not source.exists():source=Path(str(base)+'.plays.json')
        original=json.loads(source.read_text()) if source.exists() else {}
        # Copy only explicit measurements; never infer exposure from prompt span.
        for key in ('measurement','answer_correctness','lamp_cpu','clock_uncertainty_s','journal_capture_complete'):
            if key in original:result[key]=original[key]
        events=evaluation.parse(base.with_suffix('.journal').read_text().splitlines())
        result['architecture_timing']=turn_clock.score(events,result,
            (original.get('architecture_timing') or {}).get('expected_loop'),original.get('plays'))
        data=snapshot(result)
        rows.append({'run':base.name,'status':result['status'],
                     'journal_sha256':result['journal_sha256'],
                     'statistics':aggregate([{'evaluation':data}])})
    return {'version':VERSION,'mode':'historical_descriptive_only','runs':rows,
            'overall':'INCONCLUSIVE','reason':'unpaired_historical_runs_not_controls'}


def render_historical(report):
    lines=['Historical dry run — descriptive, not a paired loop on/off comparison.',
           'Today’s dbda turns cannot be relabeled loop off. No historical pairing is inferred.',
           '| Run | Metric | Estimate / n / 95% interval |','| --- | --- | --- |']
    for run in report['runs']:
        for name,label in zip(METRICS,LABELS):
            lines.append('| '+run['run']+' | '+label+' | '+cell(run['statistics']['metrics'][name])+' |')
    lines.append('Architecture gate: INCONCLUSIVE — unpaired historical runs, missing measurements and replication.')
    return '\n'.join(lines)+'\n'


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    source=parser.add_mutually_exclusive_group(required=True)
    source.add_argument('--interleaved',type=Path)
    source.add_argument('--recorded-results',type=Path)
    parser.add_argument('--out',type=Path,required=True,help='new output directory')
    args=parser.parse_args(argv)
    if args.out.exists():parser.error('output directory must be new; evidence is never overwritten')
    if args.interleaved:
        raw=args.interleaved.read_bytes(); value=json.loads(raw)
        if value.get('version')!='interleaved-eval/1':parser.error('unsupported interleaved input')
        report=compare(value);report['input_sha256']=hashlib.sha256(raw).hexdigest();text=render(report)
    else:
        report=historical(args.recorded_results);text=render_historical(report)
    args.out.mkdir(parents=True)
    (args.out/'report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n')
    (args.out/'table.txt').write_text(text)
    print(text,end='')
    return 0  # Report generation succeeded; overall is separate from command status.


if __name__=='__main__':raise SystemExit(main())
