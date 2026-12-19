#!/usr/bin/env python3
"""Offline, count-only pai-name wake scoring from operator block marks."""
import argparse
from datetime import datetime
from decimal import Decimal, InvalidOperation
import json
from pathlib import Path
import re
import sys

BARS = ('0.80', '0.85', '0.90')
# pai-name on a new-OS lamp; journal exports from before the rename name the same program lamp-name.
NAMES = ('pai-name', 'lamp-name')
WAKE = re.compile(r'(?:pai|lamp)-name: heard its name: score=(\d+(?:\.\d+)?)(?: began_ms_ago=\d+)?(?: rescued=(?:yes|no))?(?: after_speech_ms=\d+)?')
NEAR = re.compile(r'(?:pai|lamp)-name: near its name: score=(\d+(?:\.\d+)?) began_ms_ago=\d+')
TEXT = re.compile(r'(?P<time>\S+)\s+\S+\s+(?P<unit>[\w.-]+?)(?:\[\d+\])?:\s+(?P<message>.*)')


def number(value):
    if isinstance(value, bool) or not isinstance(value, (str, int, float, Decimal)):
        raise ValueError('expected a finite number')
    try:
        result = Decimal(str(value))
    except InvalidOperation:
        raise ValueError('expected a finite number') from None
    if not result.is_finite():
        raise ValueError('expected a finite number')
    return result


def timestamp(value):
    try:
        result = number(value)
    except ValueError:
        if not isinstance(value, str):
            raise
        try:
            dt = datetime.fromisoformat(value.replace('Z', '+00:00'))
            if dt.tzinfo is None:
                raise ValueError()
            result = Decimal(str(dt.timestamp()))
        except (ValueError, OverflowError):
            raise ValueError('time must be Unix seconds or ISO 8601 with timezone') from None
    if result < 0:
        raise ValueError('time must be nonnegative')
    return result


def blocks_from(data):
    if not isinstance(data, list) or not data:
        raise ValueError('blocks must be a nonempty JSON array')
    blocks = []
    names = set()
    required = {'name', 'model_sha256', 'kind', 'start', 'end', 'calls_said'}
    for index, item in enumerate(data):
        try:
            if not isinstance(item, dict) or not required <= item.keys() or item.keys() - required - {'logging_bar'}:
                raise ValueError('unexpected or missing fields')
            name = item['name']
            if not isinstance(name, str) or not re.fullmatch(r'[A-Za-z0-9][A-Za-z0-9_.-]{0,79}', name) or name in names:
                raise ValueError('name must be a unique opaque label')
            sha = item['model_sha256']
            if not isinstance(sha, str) or not re.fullmatch(r'[0-9a-fA-F]{64}', sha):
                raise ValueError('model_sha256 must be a full SHA-256')
            kind, said = item['kind'], item['calls_said']
            if kind not in ('calls', 'room_talk') or type(said) is not int or said < 0:
                raise ValueError('invalid kind or calls_said')
            if (kind == 'calls' and said == 0) or (kind == 'room_talk' and said != 0):
                raise ValueError('calls needs a positive count; room_talk needs zero')
            start, end = timestamp(item['start']), timestamp(item['end'])
            if end <= start:
                raise ValueError('end must follow start')
            floor = item.get('logging_bar')
            if floor is not None:
                floor = number(floor)
                if not 0 <= floor <= 1:
                    raise ValueError('logging_bar must be in [0, 1]')
            blocks.append(dict(name=name, model_sha256=sha.lower(), kind=kind, calls_said=said,
                               start=start, end=end, logging_bar=floor))
            names.add(name)
        except (ValueError, TypeError):
            raise ValueError(f'invalid block at index {index}; check schema and values') from None
    blocks.sort(key=lambda b: b['start'])
    if any(a['end'] > b['start'] for a, b in zip(blocks, blocks[1:])):
        raise ValueError('blocks overlap; one journal event must have at most one owner')
    return blocks


def wakes(lines, source='heard'):
    """Yield only timestamps and numeric scores from the selected stream."""
    if source not in ('heard', 'near'):
        raise ValueError('invalid event source')
    prefix = tuple(f"{name}: {'heard' if source == 'heard' else 'near'} its name:" for name in NAMES)
    pattern = WAKE if source == 'heard' else NEAR
    for lineno, raw in enumerate(lines, 1):
        try:
            if raw.lstrip().startswith('{'):
                item = json.loads(raw)
                if not isinstance(item, dict):
                    raise ValueError()
                if item.get('_SYSTEMD_UNIT') not in {name + '.service' for name in NAMES}:
                    continue
                msg = item.get('MESSAGE')
                if not isinstance(msg, str):
                    raise ValueError()
                if not msg.startswith(prefix):
                    continue
                stamp = item.get('__REALTIME_TIMESTAMP')
                if not isinstance(stamp, str) or not re.fullmatch(r'\d+', stamp):
                    raise ValueError()
                at = Decimal(stamp) / 1_000_000
            else:
                m = TEXT.fullmatch(raw.rstrip('\n'))
                if m is None:
                    if any(p in raw for p in prefix):
                        raise ValueError()
                    continue
                if m['unit'] not in NAMES:
                    continue
                msg = m['message']
                if not msg.startswith(prefix):
                    continue
                at = timestamp(m['time'])
            m = pattern.fullmatch(msg)
            if m is None:
                raise ValueError()
            score = number(m[1])
            if not 0 <= score <= 1:
                raise ValueError()
            yield at, score
        except (ValueError, TypeError, OverflowError, InvalidOperation):
            raise ValueError(f'invalid journal record at line {lineno}; no message content retained') from None


def score(lines, data, source='heard', near_bar=None):
    if source not in ('heard', 'near') or (source == 'heard' and near_bar is not None):
        raise ValueError('near_bar applies only to near source')
    if near_bar is not None:
        near_bar = number(near_bar)
        if not Decimal('0.05') <= near_bar < 1:
            raise ValueError('near_bar must be in [0.05, 1)')
    blocks = blocks_from(data)
    if source == 'near':
        if any(b['logging_bar'] is not None and near_bar is not None and near_bar >= b['logging_bar'] for b in blocks):
            raise ValueError('near_bar must be below each declared active logging_bar')
        for b in blocks:
            b['wake_logging_bar'] = b['logging_bar']
            b['logging_bar'] = near_bar
    rows = [dict(name=b['name'], model_sha256=b['model_sha256'], kind=b['kind'],
                 start=str(b['start']), end=str(b['end']), calls_said=b['calls_said'],
                 logging_bar=None if b['logging_bar'] is None else str(b['logging_bar']), wakes=[])
            for b in blocks]
    outside = 0
    for at, value in wakes(lines, source):
        owner = next((i for i, b in enumerate(blocks) if b['start'] <= at < b['end']), None)
        if owner is None:
            outside += 1
        else:
            rows[owner]['wakes'].append({'at':str(at), 'score':str(value)})
    for row in rows:
        row['wakes'].sort(key=lambda w: Decimal(w['at']))
        row['logged_wakes'] = len(row['wakes'])
        row['by_bar'] = {bar: sum(Decimal(w['score']) >= Decimal(bar) for w in row['wakes']) for bar in BARS}
    totals = []
    for sha in sorted({b['model_sha256'] for b in blocks}):
        indices = [i for i,b in enumerate(blocks) if b['model_sha256'] == sha]
        for bar in BARS:
            call_rows = [rows[i] for i in indices if blocks[i]['kind'] == 'calls']
            room_rows = [rows[i] for i in indices if blocks[i]['kind'] == 'room_talk']
            heard = sum(r['by_bar'][bar] for r in call_rows)
            said = sum(r['calls_said'] for r in call_rows)
            false = sum(r['by_bar'][bar] for r in room_rows)
            seconds = sum((blocks[i]['end']-blocks[i]['start'] for i in indices if blocks[i]['kind']=='room_talk'), Decimal(0))
            totals.append(dict(model_sha256=sha, bar=bar,
                call_wakes=heard if call_rows else None, calls_said=said if call_rows else None,
                wake_events_per_said_call=float(Decimal(heard)/said) if said else None,
                unique_calls_heard=None, false_wakes=false if room_rows else None,
                room_talk_seconds=str(seconds),
                logged_false_wakes_per_hour=float(Decimal(false)*3600/seconds) if seconds else None,
                below_logging_bar_blocks=[blocks[i]['name'] for i in indices if blocks[i]['logging_bar'] is not None and Decimal(bar)<blocks[i]['logging_bar']],
                unknown_logging_bar_blocks=[blocks[i]['name'] for i in indices if blocks[i]['logging_bar'] is None]))
    result = dict(schema='wake-block-score/2', source=source, blocks=rows, by_model_and_bar=totals,
        unassigned_wakes=outside, notes=[
        'Each matching pai-name (or older lamp-name) line is one wake; duplicate lines are not deduplicated. Use one nonoverlapping journal export.',
        'Ownership uses journal emission time in [start,end); began_ms_ago does not shift ownership. Marks and journal must use the same clock.',
        'Calls heard is a count of wake events in call blocks, not distinct successfully heard calls. Ratios may exceed 1. Individual recall needs per-call attribution.',
        'Bars filter logged scores only. Lower-bar misses, gating, cooldown effects and missing journal coverage cannot be recovered. No counterfactual recall is claimed.',
        'Scores are logged to three decimals; threshold comparisons use those displayed values, not unrounded inference scores.',
        'Model SHA and calls said are operator assertions, not verified against the device. No audio or utterance text is retained.'])
    if source == 'near':
        for row, b in zip(rows, blocks):
            row['near_hearings'] = row.pop('wakes')
            row['logged_near_hearings'] = row.pop('logged_wakes')
            row['wake_logging_bar'] = None if b['wake_logging_bar'] is None else str(b['wake_logging_bar'])
        for total in totals:
            for old, new in [('call_wakes', 'call_near_hearings'),
                             ('false_wakes', 'room_near_hearings'),
                             ('wake_events_per_said_call', 'near_hearings_per_said_call'),
                             ('logged_false_wakes_per_hour', 'room_near_hearings_per_hour')]:
                total[new] = total.pop(old)
        result['unassigned_near_hearings'] = result.pop('unassigned_wakes')
        result['notes'] = [
            'Near-only peak rescore: each pai-name (or older lamp-name) near line counts once. Heard lines are excluded, not added or guessed into pairs. Run source=heard separately for actual wake events.',
            'Ownership uses journal emission time in [start,end); began_ms_ago does not shift ownership. Marks and journal must use the same clock.',
            'Counts at each bar are observed near hearings whose logged peak reaches that bar. Room-talk crossings are false candidates, not proof of actual wakes.',
            'With near_bar=0.5, peaks such as 0.815 qualify at 0.80 and not 0.85/0.90. Missing capture and other runtime gates remain unknown.',
            'Near and heard use separate Hearings state: threshold-dependent segmentation, 800ms maximum hearing and 1s hold-off. Filtering near peaks is not an exact replay of changing --least.',
            'Unique calls heard remains unknown without per-call attribution. Ratios may exceed 1. Scores use three-decimal logged values.',
            'Model SHA, near bar and calls said are operator assertions. No audio or utterance text is retained.']
    return result


def table(result):
    near = result['source'] == 'near'
    call_key = 'call_near_hearings' if near else 'call_wakes'
    room_key = 'room_near_hearings' if near else 'false_wakes'
    rate_key = 'room_near_hearings_per_hour' if near else 'logged_false_wakes_per_hour'
    title = ('model_sha256 | bar | near peak crossings / calls said | room false candidates | candidates/h' if near else
             'model_sha256 | bar | call wake events / calls said | room false wakes | logged false/h')
    lines = [title,
             '--- | --- | --- | --- | ---']
    for r in result['by_model_and_bar']:
        calls = '?' if r['calls_said'] is None else f"{r[call_key]}/{r['calls_said']}"
        false = '?' if r[room_key] is None else str(r[room_key])
        rate = '?' if r[rate_key] is None else f"{r[rate_key]:.3f}"
        lines.append(f"{r['model_sha256']} | {r['bar']} | {calls} | {false} | {rate}")
    lines.append('\n'+'\n'.join(result['notes']))
    for r in result['by_model_and_bar']:
        if r['below_logging_bar_blocks'] or r['unknown_logging_bar_blocks']:
            lines.append(f"{r['model_sha256']} bar {r['bar']}: logging bar higher in {r['below_logging_bar_blocks']}; unknown in {r['unknown_logging_bar_blocks']}.")
    return '\n'.join(lines)+'\n'


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--journal', required=True, type=Path)
    parser.add_argument('--blocks', required=True, type=Path)
    parser.add_argument('--source', choices=('heard', 'near'), default='heard')
    parser.add_argument('--near-bar', help='operator-declared --near setting; applies only to --source near')
    parser.add_argument('--format', choices=('json','table'), default='table')
    args = parser.parse_args(argv)
    try:
        with args.journal.open() as journal:
            result = score(journal, json.loads(args.blocks.read_text()), args.source, args.near_bar)
        print(json.dumps(result, indent=2, allow_nan=False) if args.format == 'json' else table(result), end='\n')
    except (ValueError, OSError):
        print('wake-score: invalid or unreadable input; check block schema and journal format. No report emitted.', file=sys.stderr)
        return 2
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
