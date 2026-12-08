"""Closed count/time grammar for newly retained played-run journals."""
import evaluation as ev
import diagnostic_events
import json
import re
import turn_clock

INVALID_METADATA = 'lamp-eval: journal metadata unavailable\n'


def sanitize(raw):
    if raw == INVALID_METADATA:
        return raw
    if raw.lstrip().startswith('{'):
        try:
            item=json.loads(raw)
            service=item.get('_SYSTEMD_UNIT','')
            if service not in {f'lamp-{part}.service' for part in ('voice','name','policy','actions','controls','schedule')}:
                return None
            boot=item.get('_BOOT_ID'); pid=item.get('_PID'); stamp=item.get('__REALTIME_TIMESTAMP')
            if not (isinstance(stamp,str) and re.fullmatch('[0-9]+',stamp) and 10**14 <= int(stamp) < 10**17):
                return INVALID_METADATA
            boot=boot if isinstance(boot,str) and re.fullmatch('[0-9a-f]{32}',boot) else None
            pid=pid if isinstance(pid,str) and re.fullmatch('[1-9][0-9]*',pid) else None
            message=item.get('MESSAGE')
            if not isinstance(message,str):
                return INVALID_METADATA
            parsed=[(int(stamp)/1_000_000,ev.Unit(service[:-8],pid,boot),message)]
        except (ValueError,TypeError,AttributeError,OverflowError):
            return INVALID_METADATA
    else:
        parsed=ev.parse([raw])
        if not parsed and len(raw.splitlines()) > 1:
            parsed=ev.parse([raw.splitlines()[0]])
            if parsed:
                ts,unit,message=parsed[0]
                parsed=[(ts,unit,message+'\n')]
    if not parsed:
        return None
    ts,unit,message=parsed[0]
    host='boot-'+unit.boot if unit.boot is not None else 'lamp'
    timing=turn_clock.canonical(unit,message)
    if timing is not None:
        pid=f'[{unit.pid}]' if unit.pid is not None else ''
        return f'{ts:.6f} {host} {unit}{pid}: {timing}\n'
    diagnostic=diagnostic_events.canonical(unit,message)
    if diagnostic is not None:
        pid=f'[{unit.pid}]' if unit.pid is not None else ''
        return f'{ts:.6f} {host} {unit}{pid}: {diagnostic}\n'
    if unit!='lamp-voice':
        return None
    fixed=None
    for kind,pattern in ev.GRAMMAR.items():
        match=pattern.fullmatch(message)
        if not match:continue
        q=int(match[1])
        if kind=='heard':
            fixed=f'request {q} heard {int(match[2])} words'
            if match[3] is not None:fixed+=f', the last {int(match[3])} ms after the line ended'
        elif kind=='answered':fixed=f'request {q}: its answer is played: {ev.kind_of(match[2])}'
        elif kind=='held':fixed=f'request {q}: its answer is held back: held'
        elif kind=='speaker':fixed=f'request {q} piece {int(match[2])} handed to the speaker: {int(match[3])} ms of audio'
        elif kind=='first_audio':fixed=f'request {q} first answer audio {int(match[2])} ms after the words were heard'
        break
    if fixed is None:
        for pattern in ev.STARTS:
            match=pattern.fullmatch(message)
            if match:
                fixed=f"request {int(match[1])}: memory scope the room's: counts only"
                break
    if fixed is None:
        fixed='continuity observation'
    pid=f'[{unit.pid}]' if unit.pid is not None else ''
    return f'{ts:.6f} {host} lamp-voice{pid}: lamp-voice second: {fixed}\n'
