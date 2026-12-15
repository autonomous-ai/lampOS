#!/usr/bin/env python3
"""Prepare or execute paired baseline/new blocks; default is a local plan only."""
import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess
import signal
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parent))
import run as runner
import build_guard

HERE=Path(__file__).resolve().parent
CORE=HERE.parent/'core-loop-ab-1201/lamp-core-loop.sh'


def refusal_line(evidence):
    if 'installed_pair' in evidence:
        installed=evidence.get('installed') or {}
        attested=(evidence.get('installed_pair') or {}).get('build',{})
        return (f"REFUSE mixed or unverified build: {evidence['reason']}; "
                f"installed={installed.get('sequence','unknown')}; "
                f"attested_installed={attested.get('sequence','unknown')}")
    if 'candidate' not in evidence:
        return build_guard.refusal_line(evidence)
    installed=evidence.get('installed') or {}
    candidate=evidence.get('candidate') or {}
    return (f"REFUSE mixed or unverified build: {evidence['reason']}; "
            f"installed={installed.get('sequence','unknown')}; "
            f"candidate_base={candidate.get('base',{}).get('sequence','unknown')}")


class ChildCleanupUnverified(RuntimeError):
    pass


class ClockArmLeak(RuntimeError):
    pass


def run_child(command,*,timeout):
    """Let the runner unwind its own cleanup before any forced termination."""
    process=subprocess.Popen(command,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    try:
        code=process.wait(timeout=timeout)
    except (subprocess.TimeoutExpired,KeyboardInterrupt):
        try:
            os.killpg(process.pid,signal.SIGINT)
        except ProcessLookupError:
            pass
        try:
            # run.py has two bounded 120 s SSH cleanup calls; allow both to finish.
            process.wait(timeout=300)
        except subprocess.TimeoutExpired:
            for sig in (signal.SIGTERM,signal.SIGKILL):
                try:
                    os.killpg(process.pid,sig)
                except ProcessLookupError:
                    pass
                try:
                    process.wait(timeout=5)
                    break
                except subprocess.TimeoutExpired:
                    continue
            raise ChildCleanupUnverified('child_cleanup_unverified') from None
        raise
    if code:
        raise subprocess.CalledProcessError(code,command)


def plan(pairs):
    if type(pairs) is not int or not 1 <= pairs <= 4:
        raise ValueError('pairs must be 1..4')
    return [{'block':2*p+j,'pair':p,'arm':arm} for p in range(pairs) for j,arm in enumerate(('baseline','new'))]


def transition(arm):
    script=HERE/'lamp/baseline-core-loop.sh' if arm=='baseline' else CORE
    args=[] if arm=='baseline' else ['arm','R']
    for path,extra in ((script,args),(HERE/'lamp/verify-core-loop.sh',[arm])):
        subprocess.run(runner.SSH+['bash -s -- '+' '.join(extra)],input=path.read_text(),text=True,
                       stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=120,check=True)


def run_blocks(blocks,device,session,output,diagnostic_blocks=False,*,arm_session=None,acoustic_python=None):
    import bad_moments
    identity_key=getattr(arm_session,'identity_key',None)
    installed_pair=identity_key=='installed_pair'
    core_pair=identity_key in ('integration','installed_pair')
    results=[]
    failure=None
    transition_attempted=False
    build_checks=[]
    integration=None
    def change_arm(arm):
        if arm_session is None:
            transition(arm)
        else:
            try:
                arm_session.transition(arm)
            except build_guard.Refusal as error:
                build_checks.append(error.evidence)
                print(refusal_line(error.evidence),flush=True)
                runner.write_json(str(output),{'version':'interleaved-eval/1','status':'failed',
                                              'blocks':results,'build_checks':build_checks})
                raise
    def check_build(arm,phase):
        nonlocal integration
        try:
            checked=(build_guard.verify(arm,phase,integration) if arm_session is None
                     else arm_session.verify(arm,phase))
        except build_guard.Refusal as error:
            build_checks.append(error.evidence)
            print(refusal_line(error.evidence),flush=True)
            runner.write_json(str(output),{'version':'interleaved-eval/1','status':'failed',
                                          'blocks':results,'build_checks':build_checks})
            raise
        if arm_session is None:
            integration=checked['integration']
        build_checks.append(checked)
        runner.write_json(str(output),{'version':'interleaved-eval/1','status':'in_progress',
                                      'blocks':results,'build_checks':build_checks})
        return checked
    try:
        for block in blocks:
            if 7 <= datetime.datetime.now().hour < 22:
                raise RuntimeError('night_ended')
            check_build(block['arm'],'before_transition')
            transition_attempted=True
            change_arm(block['arm'])
            identity=check_build(block['arm'],'before_playback')
            label=f"ab-{session}-{block['block']}-{block['arm']}"
            before=set((HERE/'results').glob('*.json'))
            started=time.monotonic()
            switches=block['arm']
            if core_pair:
                switches='verified core-loop '+('R0' if block['arm']=='baseline' else 'R')
            elif arm_session is not None:
                switches=('as installed' if block['arm']=='baseline' else
                          ','.join(f'{k}={v}' for k,v in sorted(arm_session.candidate['switches'].items())))
            acoustic_args=['--acoustic-python',str(acoustic_python)] if acoustic_python else []
            clock_args=['--expected-loop','off' if block['arm']=='baseline' else 'on'] if core_pair else []
            run_child([str(HERE/'run.sh'),'--label',label,'--switches',switches,
                            '--no-day-zone','--judge-answers','--measure-cpu','--empty-room','--mic-device',str(device),*clock_args,*acoustic_args],
                      timeout=6000)
            files=[p for p in set((HERE/'results').glob('*.json'))-before
                   if f'-{label}-' in p.name and not p.name.endswith('.plays.json')]
            if len(files)!=1:
                raise RuntimeError('result_file_ambiguous')
            result=json.loads(files[0].read_text())
            result['block_id']=block['pair']
            import architecture_report
            candidate_key=('installed_pair' if installed_pair else
                           'integration' if arm_session is None or core_pair else 'candidate')
            results.append({**block,'elapsed_s':round(time.monotonic()-started,3),'score':bad_moments.score(result),
                            'implicit':result.get('implicit'),
                            'evaluation':architecture_report.snapshot(result),
                            'arm_verification':identity.get('arm_verification'),
                            'manifest_sha256':identity.get('manifest_sha256'),
                            'builds':{'installed':identity['installed'],candidate_key:identity[candidate_key]}})
            if core_pair and (result.get('architecture_timing') or {}).get('arm_leaks',0):
                raise ClockArmLeak('timing_contract_arm_leak')
            if diagnostic_blocks:
                check_build(block['arm'],'before_diagnostics')
                diagnostic_output=HERE/'results'/f'diagnostics-{label}.json'
                run_child([sys.executable,'-B',str(HERE/'diagnostics.py'),'--execute','--empty-room',
                           '--output',str(diagnostic_output)],timeout=1200)
                results[-1]['diagnostics']=json.loads(diagnostic_output.read_text())
            check_build(block['arm'],'after_block')
    except BaseException as error:
        failure=('mixed_build' if isinstance(error,build_guard.Refusal) else
                 'timing_contract_arm_leak' if isinstance(error,ClockArmLeak) else
                 'child_cleanup_unverified' if isinstance(error,ChildCleanupUnverified) else
                 'interrupted' if isinstance(error,KeyboardInterrupt) else 'block_failed')
        # run.py owns its preparation and timer cleanup. A preflight refusal
        # may precede its session marker, so never reuse its old watermark here.
    finally:
        measurement_failure=failure
        restoration_failure=None
        # Return to installed programs without deleting the integration build or evidence.
        if transition_attempted:
            try:
                try:
                    if core_pair:
                        try:
                            build_checks.append(arm_session.restore())
                        except build_guard.Refusal as error:
                            build_checks.append(error.evidence)
                            print(refusal_line(error.evidence),flush=True)
                            raise
                    else:
                        change_arm('baseline')
                finally:
                    # A transition may restore successfully and then refuse on
                    # receipt drift. Keep a separate observation either way.
                    if arm_session is not None and not core_pair:
                        check_build('baseline','after_restore')
            except BaseException as error:
                if not installed_pair and not isinstance(error,Exception):
                    raise
                failure='baseline_restore_failed'
                restoration_failure=failure
        if installed_pair:
            # Even a rejected initial observation can own the updater lock.
            try:
                arm_session.close()
            except BaseException:
                failure='baseline_restore_failed'
                restoration_failure='installed_loop_controller_cleanup_unverified'
    comparison=bad_moments.compare([r['score'] for r in results if r['arm']=='baseline'],
                                  [r['score'] for r in results if r['arm']=='new'])
    if failure:
        comparison.update(status='undefined',reason=failure,ratio=None,hundredfold=None,keep=None)
    value={'version':'interleaved-eval/1','status':'failed' if failure else 'complete',
           'blocks':results,'build_checks':build_checks,'comparison':comparison}
    if installed_pair:
        value.update(measurement_failure=measurement_failure,restoration_failure=restoration_failure)
    import architecture_report
    value['architecture']=architecture_report.compare(value)
    value['legacy_comparison']=dict(comparison)
    if not failure and value['architecture']['overall']!='PASS':
        # Old consumers must not turn a permissive point-estimate keep into
        # architecture acceptance when the strict evaluation is inconclusive.
        value['comparison']={**comparison,'status':'undefined','reason':'architecture_inconclusive',
                             'ratio':None,'hundredfold':None,'keep':None}
    runner.write_json(str(output),value)
    output.with_suffix('.txt').write_text(report(value))
    return value


REPORT_ONLY=('cut_ins','yields','began_over_answer','name_passed_over_while_speaking','wakes','turns','stray_turns',
             'not_turned')


def report(value):
    import bad_moments
    comparison=value.get('legacy_comparison',value['comparison'])
    lines=['Interleaved experience score — counts and times only',
           'Row | baseline observed / deduplicated / unknown | new observed / deduplicated / unknown']
    for name in bad_moments.ROWS:
        arms=[]
        for arm in ('baseline','new'):
            rows=[b['score']['rows'][name] for b in value['blocks'] if b['arm']==arm]
            arms.append(' / '.join(str(sum(r[k] for r in rows)) for k in ('observed_count','known_count','unknown_count')))
        lines.append(name+' | '+' | '.join(arms))
    # #9784: report-only counts per arm, outside the bad-moment total (a stray turn is lamp-body's turn at a name with
    # no request heard with words; score.implicit). A block with no implicit counts says unknown.
    lines.append('Report-only | baseline | new')
    for name in REPORT_ONLY:
        arms=[]
        for arm in ('baseline','new'):
            found=[(b.get('implicit') or {}).get(name) for b in value['blocks'] if b['arm']==arm]
            arms.append('unknown' if not found or None in found else str(sum(r['count'] for r in found)))
        lines.append(name+' | '+' | '.join(arms))
    for arm in ('baseline','new'):
        aggregate=comparison[arm]
        rate=aggregate['total_per_hour']
        lines.append(f"{arm}: exposure {aggregate['exposure_s']:.3f} s; full bad moments/h "+
                     ('unknown' if rate is None else f'{rate:.6f}'))
    ratio=comparison['ratio']
    lines.append('Baseline / new ratio: '+('unknown' if ratio is None else f'{ratio:.6f}'))
    if comparison['status']!='defined':
        verdict='not established ('+comparison['reason']+')'
    elif comparison['reason']=='regression':
        verdict='do not keep: a one-person row regressed'
    elif comparison['hundredfold']:
        verdict='100x point estimate reached; one-person guards passed'
    elif comparison['keep']:
        verdict='improved, below the 100x target'
    else:
        verdict='not improved'
    lines.append('Legacy diagnostic only; not the architecture gate. Verdict: '+verdict)
    for checked in value.get('build_checks',[]):
        if checked['status']=='refused':
            lines.append(refusal_line(checked))
    for block in value['blocks']:
        if 'builds' in block:
            installed=block['builds']['installed']
            if 'installed_pair' in block['builds']:
                lines.append(f"Pair {block['pair']} {block['arm']}: same installed build {installed['sequence']} "
                             f"({installed['commit'][:12]}), four attested binary hashes; "
                             'verified R0/R switches and updater exclusion')
                continue
            key='candidate' if 'candidate' in block['builds'] else 'integration'
            candidate=block['builds'][key]
            lines.append(f"Pair {block['pair']} {block['arm']}: installed {installed['sequence']} "
                         f"({installed['commit'][:12]}), {key} {candidate['commit'][:12]} "
                         f"on base {candidate['base']['sequence']}")
            if key=='candidate':
                lines.append('Candidate switches: '+json.dumps(candidate['switches'],sort_keys=True))
    for block in value['blocks']:
        if 'diagnostics' in block:
            import diagnostics
            lines.append(f"Pair {block['pair']} {block['arm']}:")
            lines.append(diagnostics.report(block['diagnostics']).rstrip())
    if 'architecture' in value:
        import architecture_report
        lines.append(architecture_report.render(value['architecture']).rstrip())
    if any(b.get('evaluation',{}).get('acoustic_qualification') for b in value['blocks']):
        import acoustic_report, io
        acoustic_text = io.StringIO()
        acoustic_report.report(value, acoustic_text)
        lines.append('Diagnostic: acoustic, qualification held (delayed-echo false positive), not room-validated. KR3 headline stays proxy. No population CI.')
        lines.append(acoustic_text.getvalue().rstrip())
    return '\n'.join(lines)+'\n'


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--pairs',type=int,default=2)
    parser.add_argument('--execute',action='store_true',help='opens mic and changes device arms; default only prints plan')
    parser.add_argument('--empty-room',action='store_true',help='operator maintains an empty room throughout the session')
    parser.add_argument('--mic-device',type=int)
    parser.add_argument('--diagnostic-blocks',action='store_true',help='append separate no-call, repeat and reminder exposures after each arm')
    parser.add_argument('--new-arm-receipt',type=Path,help='optional PR voice artifact receipt; omitted keeps core-loop arm R')
    parser.add_argument('--acoustic-python',type=Path,help='opt-in post-capture diagnostic Python; no headline change')
    parser.add_argument('--core-loop-pair',action='store_true',help='compare integration R0/R on the same verified manifest')
    parser.add_argument('--installed-pair',action='store_true',help='compare installed R0/R on one attested build')
    parser.add_argument('--installed-pair-receipt',type=Path,help='local installed-loop capability/build receipt')
    args=parser.parse_args(argv)
    try: blocks=plan(args.pairs)
    except ValueError as e: parser.error(str(e))
    arm_session=None
    if sum((args.core_loop_pair,args.installed_pair,args.new_arm_receipt is not None))>1:
        parser.error('--core-loop-pair, --installed-pair and --new-arm-receipt are separate experiments')
    if args.installed_pair_receipt is not None and not args.installed_pair:
        parser.error('--installed-pair-receipt requires --installed-pair')
    if args.core_loop_pair:
        import core_loop_pair
        arm_session=core_loop_pair.Session()
    if args.installed_pair:
        import installed_pair
        arm_session=installed_pair.Session(args.installed_pair_receipt or installed_pair.MANIFEST)
    if args.new_arm_receipt is not None:
        import voice_arm
        try:
            arm_session=voice_arm.Session(args.new_arm_receipt)
        except build_guard.Refusal as error:
            parser.error('new arm refused: '+error.reason)
    if not args.execute:
        value={'mode':'plan_only','blocks':blocks,'baseline':'installed_no_runtime_overrides',
               'new':'core_loop_arm_R','restoration':'baseline_preserve_integration_build',
               'build_guard':'same_base_and_four_binary_sha256_required',
               'diagnostic_blocks':args.diagnostic_blocks,
               'acoustic_diagnostic':bool(args.acoustic_python)}
        if args.installed_pair:
            value.update(baseline='installed_R0_verified_loop_off',new='installed_R_verified_loop_on',
                         restoration='initial_installed_configuration_and_world_state',
                         build_guard='attested_same_build_five_hashes_pinned_show_and_updater_lock',
                         receipt=str(arm_session.path),receipt_required_at_execution=True)
        elif args.core_loop_pair:
            value.update(baseline='integration_R0_verified_loop_off',new='integration_R_verified_loop_on',
                         restoration='installed_product',build_guard='same_manifest_and_verified_show_required')
        elif arm_session is not None:
            value.update(new='pr_voice_artifact',candidate=arm_session.candidate,
                         restoration='installed_product_and_initial_world_state',
                         build_guard='same_base_pinned_voice_and_installed_companions')
        print(json.dumps(value,indent=2))
        return 0
    if not args.empty_room or args.mic_device is None or args.mic_device<0:
        parser.error('execution requires --empty-room and an explicit --mic-device')
    if 7 <= datetime.datetime.now().hour < 22:
        parser.error('execution requires night')
    session=datetime.datetime.now().strftime('%Y%m%d-%H%M%S')
    output=HERE/'results'/f'interleaved-{session}.json'
    if output.exists() or output.with_suffix('.txt').exists(): parser.error('session output already exists')
    kwargs={'arm_session':arm_session} if arm_session is not None else {}
    if args.acoustic_python:
        import acoustic_host
        try:acoustic_host.preflight(args.acoustic_python)
        except Exception:parser.error('acoustic dependencies unavailable; no lamp contacted')
        kwargs['acoustic_python']=args.acoustic_python
    value=run_blocks(blocks,args.mic_device,session,output,args.diagnostic_blocks,**kwargs)
    print(report(value),end='')
    return 0 if value['status']=='complete' else 1


if __name__=='__main__': raise SystemExit(main())
