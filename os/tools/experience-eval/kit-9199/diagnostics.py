#!/usr/bin/env python3
"""Separate no-call/repeat/reminder blocks. Default prints a plan and does no I/O."""
import argparse
import datetime
import json
from pathlib import Path
import re
import subprocess
import sys
import threading
import time

sys.path.insert(0, str(Path(__file__).resolve().parent))
import diagnostic_events
import run as runner
import scenes
import voice_continuity
import reminder_timing

HERE = Path(__file__).resolve().parent


def healthy(r):
    if r.FOLLOW_PROCESS is None or r.FOLLOW_PROCESS.poll() is not None:
        raise RuntimeError('journal_disconnected')
    thread = getattr(r, 'FOLLOW_THREAD', None)
    if thread is not None and not thread.is_alive():
        raise RuntimeError('journal_reader_stopped')


def wait(r, seconds):
    deadline = r.now() + max(0, seconds)
    while r.now() < deadline:
        healthy(r)
        r.time.sleep(min(.25, deadline - r.now()))
    healthy(r)


def record(plays, text, t0, t1):
    plays.append({'i': len(plays), 't0': t0, 't1': t1, 'word_count': len(text.split()),
                  'scored': False, 'expect': 'hold', 'role': 'diagnostic_room_talk'})


def room_talk(r, seconds):
    plays = []
    start = r.now()
    while r.now() - start < seconds:
        healthy(r)
        voice, text = scenes.DIALOGUE[len(plays) % len(scenes.DIALOGUE)]
        if re.search(r'\blamp\b', text, re.I):
            raise RuntimeError('no_call_fixture_contains_name')
        t0, t1 = r.say(text, voice)
        record(plays, text, t0, t1)
        wait(r, .8)
    return start, r.now(), plays


def no_call_block(r, offset, *, seconds=120, tail=5):
    wait(r, 25)  # The previous answer's 20 s follow-up window is outside this exposure.
    start, _, plays = room_talk(r, seconds)
    wait(r, tail)
    return {'kind': 'false_wakes', 't0': start, 't1': r.now(), 'plays': plays,
            'tail_s': tail, 'clock_offset_s': offset, 'complete': True}


def reminder_identity(raw):
    value = json.loads(raw)
    result = value.get('result')
    if not isinstance(result, dict) or result.get('status') != 'committed':
        raise RuntimeError('timer_identity_missing')
    fields = {key: result.get(key) for key in ('id', 'delivery', 'due_unix_ms')}
    if any(type(v) is not int or v <= 0 for v in fields.values()):
        raise RuntimeError('timer_identity_invalid')
    return fields


def reminder_block(r, offset):
    wait(r, 25)
    # The returned action body is inspected only in RAM; only these numeric fields survive.
    identity = reminder_identity(r.actions('set_timer', {'seconds': 8, 'text': 'The diagnostic timer is ready.'}))
    try:
        start, _, plays = room_talk(r, 20)
        pause = plays[-1]['t1']
        # Observe beyond the Policy hold cap plus the scorer's explicit 5 s margin.
        wait(r, max(15, identity['due_unix_ms']/1000-offset+
                    reminder_timing.HOLD_CAP_S+reminder_timing.HOLD_MARGIN_S+2-r.now()))
        return {'kind': 'reminder_association', 't0': start, 't1': r.now(), 'plays': plays,
                'pause_start_mac_s': pause, 'timer': identity, 'clock_offset_s': offset,
                'complete': True}
    finally:
        # Cancel exactly the timer this block created, never another user's pending item.
        reply = json.loads(r.actions('cancel_reminder', {'id': identity['id']}))
        result = reply.get('result')
        if (reply.get('error') or not isinstance(result, dict) or result.get('status') != 'committed'
                or result.get('cancelled') is not True or result.get('id') != identity['id']):
            raise RuntimeError('timer_cleanup_unverified')


def score_blocks(blocks, events, offset, uncertainty, complete, continuity=None):
    rows = []
    for block in blocks:
        start, end = block['t0'] + offset, block['t1'] + offset
        valid = complete and block['complete']
        if block['kind'] == 'false_wakes':
            row = diagnostic_events.false_wakes(events, start, end, uncertainty, complete=valid)
        elif block['kind'] == 'required_repeats':
            duration = end - start
            unknown = block['unknown_count'] + int(not valid)
            row = {'kind': block['kind'], 'count': block['repeat_count'],
                   'unknown_count': unknown, 'complete': not unknown,
                   'exhausted_calls': block['exhausted_calls'], 'exposure_s': duration,
                   'rate_per_hour': block['repeat_count'] * 3600 / duration if duration > 0 and not unknown else None}
        else:
            timer = block['timer']
            row = reminder_timing.score(events, block['plays'], offset, start=start, end=end,
                pause_start=block['pause_start_mac_s']+offset, uncertainty=uncertainty,
                complete=valid, expected=timer, continuity=continuity)
            row['consumer_completion'] = diagnostic_events.reminder_completions(events, timer['id'], timer['delivery'], start, end)
            row['action_due_lamp_s'] = timer['due_unix_ms']/1000
        rows.append(row)
    return rows


def service_pids():
    result = subprocess.run(runner.SSH + ['systemctl show lamp-name lamp-voice lamp-schedule -p MainPID --value'],
                            capture_output=True, text=True, timeout=30, check=True)
    values = result.stdout.split()
    if len(values) != 3 or any(not v.isdecimal() or int(v) <= 0 for v in values):
        raise RuntimeError('diagnostic_services_inactive')
    return [int(v) for v in values]


def execute(output):
    import repeat_trial
    base = str(output.with_suffix(''))
    runner.LOG = base + '.log'
    # Keep diagnostic play records out of the A-E checkpoint and answer judge.
    runner.PLAYS_PATH = None
    blocks, offset, uncertainty, failure = [], 0.0, .001, None
    continuity_before = continuity_after = None
    value = {'version': 'experience-diagnostics/1', 'blocks': blocks, 'status': 'in_progress',
             'playback_attempts': []}
    runner.write_json(str(output), value)
    original_say = runner.say
    def checked_say(text, voice=None):
        attempt = {'t0': runner.now(), 't1': None, 'word_count': len(text.split()), 'complete': False}
        value['playback_attempts'].append(attempt)
        runner.write_json(str(output), value)
        try:
            if runner.speaker_client.enabled():
                attempt['t0'], attempt['t1'] = original_say(text, voice)
            else:
                subprocess.run(['say'] + (['-v', voice] if voice else []) + [text],
                               check=True, timeout=30, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            attempt['complete'] = True
        finally:
            if attempt['t1'] is None:
                attempt['t1'] = runner.now()
            runner.write_json(str(output), value)
        return attempt['t0'], attempt['t1']
    runner.say = checked_say
    try:
        initial_pids = service_pids()
        # Refuse any pre-existing pending item; numeric identities are inspected only in RAM.
        pending = json.loads(runner.actions('list_reminders', {'after_id': 0}))
        listed = pending.get('result')
        if not isinstance(listed, dict) or listed.get('items') != []:
            raise RuntimeError('diagnostic_precheck_unverified')
        offset = runner.clock_offset()
        if runner.CLOCK_ERROR_S is None or runner.CLOCK_ERROR_S > .1:
            raise RuntimeError('clock_sync_unverified')
        uncertainty += runner.CLOCK_ERROR_S
        runner.FOLLOW_THREAD = threading.Thread(target=runner.follow, args=(base+'.journal',), daemon=True)
        runner.FOLLOW_THREAD.start()
        time.sleep(5)
        healthy(runner)
        continuity_before = voice_continuity.capture()
        for operation in (no_call_block, repeat_trial.run_block, reminder_block):
            healthy(runner)
            if operation is repeat_trial.run_block:
                block = operation(runner, offset, uncertainty=uncertainty)
            else:
                block = operation(runner, offset)
            blocks.append(block)
            runner.write_json(str(output), value)
        wait(runner, 3)  # Drain delayed journal delivery outside each scored exposure.
        final_offset = runner.clock_offset()
        uncertainty += abs(final_offset-offset) + (runner.CLOCK_ERROR_S or 0)
        if (runner.CLOCK_ERROR_S is None or runner.CLOCK_ERROR_S > .1 or
                abs(final_offset-offset) > .1 or service_pids() != initial_pids):
            raise RuntimeError('clock_or_service_changed')
        healthy(runner)
        continuity_after = voice_continuity.capture()
    except BaseException as error:
        # Exception messages may include remote data; retain only a closed status.
        safe_codes = {'journal_disconnected', 'journal_reader_stopped', 'no_call_fixture_contains_name',
                      'timer_identity_missing', 'timer_identity_invalid', 'timer_cleanup_unverified',
                      'diagnostic_services_inactive', 'diagnostic_precheck_unverified',
                      'clock_sync_unverified', 'clock_or_service_changed'}
        failure = ('interrupted' if isinstance(error, KeyboardInterrupt) else
                   str(error) if type(error) is RuntimeError and str(error) in safe_codes else 'diagnostic_run_failed')
    finally:
        runner.say = original_say
        runner.stop_follow()
    with runner.lock:
        events = list(runner.lines)
    for index, block in enumerate(blocks):
        if block['kind'] == 'required_repeats':
            blocks[index] = repeat_trial.reclassify(block, events, offset, uncertainty)
    reminder_complete = failure is None and not runner.FOLLOW_METADATA_INVALID
    continuity = voice_continuity.span(continuity_before, continuity_after, complete=reminder_complete)
    value.update(status='failed' if failure else 'complete', failure=failure,
                 clock_offset_s=offset, clock_uncertainty_s=uncertainty,
                 voice_continuity=continuity,
                 journal_metadata_invalid=runner.FOLLOW_METADATA_INVALID,
                 rows=score_blocks(blocks, events, offset, uncertainty, reminder_complete, continuity),
                 scope='separate_diagnostic_exposures_only')
    runner.write_json(str(output), value)
    output.with_suffix('.txt').write_text(report(value))
    return value


def report(value):
    lines = ['Separate diagnostic blocks; these exposures do not qualify the A-E full rate.']
    for row in value.get('rows', []):
        rate = row['rate_per_hour']
        lines.append(f"{row['kind']}: count={row.get('count', 'unknown')}; unknown={row['unknown_count']}; "
                     f"exposure_s={row['exposure_s']:.3f}; rate/h=" + ('unknown' if rate is None else f'{rate:.6f}'))
    return '\n'.join(lines) + '\n'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--execute', action='store_true')
    parser.add_argument('--empty-room', action='store_true')
    parser.add_argument('--output', type=Path)
    args = parser.parse_args(argv)
    if not args.execute:
        print(json.dumps({'mode': 'plan_only', 'false_wake_room_talk_s': 120,
                          'repeat_deadline_s': 8, 'calls': 5, 'max_repeats_per_call': 2,
                          'reminder_timer_s': 8, 'reminder_talk_s': 20,
                          'reminder_pause_observation_s': 15, 'reminder_missing_deadline_s':
                          reminder_timing.HOLD_CAP_S+reminder_timing.HOLD_MARGIN_S,
                          'microphone': False}))
        return 0
    if not args.empty_room or 7 <= datetime.datetime.now().hour < 22:
        parser.error('execution requires night and --empty-room')
    output = args.output or HERE/'results'/('diagnostics-'+datetime.datetime.now().strftime('%Y%m%d-%H%M%S')+'.json')
    if any(output.with_suffix(suffix).exists() for suffix in ('.json', '.journal', '.log', '.txt')):
        parser.error('diagnostic output already exists')
    if output.suffix != '.json' or not output.parent.is_dir():
        parser.error('output requires an existing parent directory and .json suffix')
    value = execute(output)
    print(report(value), end='')
    return 0 if value['status'] == 'complete' else 1


if __name__ == '__main__':
    raise SystemExit(main())
