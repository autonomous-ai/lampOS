"""Opt-in stopped-buffer KR3 integration. No detector work during playback."""
import collections
import hashlib
import json
import math
import os
from pathlib import Path
import signal
import struct
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
QUALIFICATION = 'acoustic, qualification held (delayed-echo false positive), not room-validated'
VERSION = 'kr3-acoustic/1'
TOTAL_SECONDS = 300
TURN_SECONDS = 45
MAX_BYTES = 2_000_000


def unknown(reason='unattributed'):
    return {'version': VERSION, 'reason': reason}


def normalize(record):
    """Only closed, numeric detector output may enter a saved result."""
    from acoustic_report import latency
    _, reason = latency(record)
    if reason == 'invalid_record':
        return unknown()
    return dict(record) if record is not None else unknown()


def preflight(python):
    reply = subprocess.run([str(python), '-I', str(Path(__file__).resolve()), '--check'],
        capture_output=True, timeout=20, check=True, env=worker_env())
    value = json.loads(reply.stdout)
    if set(value) != {'numpy', 'scipy'} or not all(isinstance(v, str) for v in value.values()):
        raise ValueError('invalid acoustic dependency check')
    return value


def worker_env():
    return dict(os.environ, OPENBLAS_NUM_THREADS='1', OMP_NUM_THREADS='1',
                VECLIB_MAXIMUM_THREADS='1', MKL_NUM_THREADS='1')


def owned_windows(events, plays, result):
    """A journal window is an ownership/search guard, never a measured endpoint."""
    import evaluation
    from collections import Counter
    uncertainty = result.get('clock_uncertainty_s')
    offset = result.get('clock_offset_s')
    if (result.get('journal_capture_complete') is not True or
            result.get('measurement', {}).get('complete') is not True or
            type(uncertainty) not in (float, int) or not 0 <= uncertainty <= .1 or
            type(offset) not in (float, int) or not math.isfinite(offset)):
        return {}
    requests = evaluation.requests(events)
    epochs = {pid: i for i, pid in enumerate(dict.fromkeys(k[0] for k in requests))}
    mapped = {(epochs[k[0]], k[1]): q for k, q in requests.items()}
    by_id = {p.get('utterance_id', i): p for i, p in enumerate(plays)}
    play_counts = Counter(p.get('utterance_id', i) for i, p in enumerate(plays))
    boots = {}
    for _, unit, _ in events:
        if str(unit) == 'lamp-voice':
            boots.setdefault(getattr(unit, 'pid', None), set()).add(getattr(unit, 'boot', None))
    raw = {}
    for ts, unit, message in events:
        if str(unit) != 'lamp-voice':continue
        for kind, pattern in [*evaluation.GRAMMAR.items(),
                              *(('start', p) for p in evaluation.STARTS)]:
            match = pattern.fullmatch(message)
            if match:
                key = (getattr(unit, 'pid', None), int(match[1]))
                raw.setdefault(key, {}).setdefault(kind, set()).add((ts, message))
                break
    windows = {}
    for row in result['lines']:
        uid = row.get('utterance_id'); p = by_id.get(uid)
        q = mapped.get((row.get('request_epoch'), row.get('request_id')))
        # Scene E follows the reminder/media phase: the host has no proof that
        # all other sound sources are silent. Leave its acoustic result unknown.
        if (not p or not q or play_counts[uid] != 1 or row.get('scene') not in ('A', 'B', 'C') or
                row.get('direct') is not True or row.get('request_count') != 1 or
                row.get('outcome') != 'answered' or row.get('unknown_reason') or
                len(q['verdicts']) != 1 or q['verdicts'][0][1] != 'answered' or
                q['speech_start'] is None):
            continue
        seen = boots.get(q['key'][0], set())
        if q['key'][0] is None or len(seen) != 1 or None in seen:
            continue
        lifecycle = raw.get(q['key'], {})
        if any(len(lifecycle.get(k, ())) != 1 for k in ('start', 'heard', 'first_audio')):
            continue
        pieces = {}
        for ts, message in lifecycle.get('speaker', ()):
            match = evaluation.GRAMMAR['speaker'].fullmatch(message)
            pieces.setdefault(int(match[2]), set()).add((ts, int(match[3])))
        # Producer a58b31ce2/77ca969ffb starts pieces_said at 0, increments
        # before its piece-completion log, so the first piece is 1 (not 0).
        if (1 not in pieces or any(len(v) != 1 for v in pieces.values()) or
                any(n < 1 for n in pieces)):
            continue
        first_piece, duration = next(iter(pieces[1]))
        first, _ = next(iter(lifecycle['first_audio']))
        if duration <= 0 or first > first_piece or any(
                ts < first_piece for n, values in pieces.items() if n != 1 for ts, _ in values):
            continue
        # The piece log is after its packet loop. Only this separately logged
        # first-audio emit is suitable as a coarse initial-onset search anchor.
        handoff = first - offset
        window = (handoff - .2 - uncertainty, handoff + 1.5 + uncertainty)
        start, end = p['t0'] - .7, max(p['t1'] + .3, window[1] + .1)
        margin = .5 + uncertainty
        contaminated = any(other is not p and other['t0'] - margin < end and
                           other['t1'] + margin > start for other in plays)
        for other in requests.values():
            if other is q:continue
            other_raw = raw.get(other['key'], {})
            first_events = other_raw.get('first_audio', ())
            if not (other['audio'] or first_events or other['answered']):continue
            # A piece timestamp is completion, not onset. Missing onset proof
            # widens exclusion back to the request's earliest observation.
            inputs = [t for kind in ('start', 'heard') for t, _ in other_raw.get(kind, ())]
            lower = min((t for t, _ in first_events),
                        default=min(inputs, default=-float('inf'))) - offset
            upper = max((t + d / 1000 for t, d in other['audio']), default=float('inf')) - offset
            if lower - margin < end and upper + margin > start:
                contaminated = True
        # Reject nearby control/schedule/media activity, even when it might be
        # harmless. The empty-room condition alone does not exclude lamp tones.
        contaminated |= any(str(unit) in ('lamp-actions', 'lamp-controls', 'lamp-schedule')
            and start - margin <= ts - offset <= end + margin for ts, unit, _ in events)
        # Voice-origin reminder observations bypass evaluation.requests(). An
        # offer may precede its eventual speech by seconds: conservatively keep
        # all subsequent windows unknown for this run, even after completion.
        contaminated |= any(str(unit) == 'lamp-voice' and ts - offset <= end + margin and
            (message.startswith('lamp-voice schedule-consumer: reminder ') or
             message.startswith('lamp-voice: reminder turn ') or
             message.startswith('reminder timing invalid')) for ts, unit, message in events)
        if not contaminated:
            windows[uid] = window
    return windows


def payload(buffer, play, row, source, window):
    start, end = play['t0'] - .7, max(play['t1'] + .3, window[1] + .1)
    if buffer.error or not 0 < end - start <= 25:
        raise ValueError('capture_discontinuity')
    chunks = [(a, b, data) for a, b, data in buffer.chunks if a < end and b > start]
    total = sum(len(data) for _, _, data in chunks)
    if total > MAX_BYTES or len(chunks) > 20000:
        raise ValueError('capture_discontinuity')
    header = {'play': play, 'line': row, 'source': source, 'window': window,
              'chunks': [(a, b, len(data)) for a, b, data in chunks]}
    encoded = json.dumps(header, allow_nan=False).encode()
    if len(encoded) > 1_000_000:
        raise ValueError('capture_discontinuity')
    return struct.pack('!I', len(encoded)) + encoded + b''.join(data for _, _, data in chunks)


def analyze_one(python, data, timeout):
    process = subprocess.Popen([str(python), '-I', str(Path(__file__).resolve()), '--worker'],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
        env=worker_env(), start_new_session=True)
    try:
        stdout, _ = process.communicate(data, timeout=timeout)
        if process.returncode or len(stdout) > 4096:
            raise ValueError('analysis_failed')
        return normalize(json.loads(stdout))
    finally:
        if process.poll() is None:
            try:os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:pass
            process.wait(timeout=3)
        for stream in (process.stdin, process.stdout):
            if stream is not None:stream.close()


def annotate_stopped(buffer, plays, result, events, sources, python):
    """Bound all rendering/detection to five minutes after capture; preserve proxy."""
    started = time.monotonic()
    windows = owned_windows(events, plays, result)
    by_id = {p.get('utterance_id', i): p for i, p in enumerate(plays)}
    line_ids = collections.Counter(r.get('utterance_id') for r in result['lines'])
    requests = collections.Counter((r.get('request_epoch'), r.get('request_id'))
                                   for r in result['lines'] if r.get('request_id') is not None)
    failures = collections.Counter()
    for row in result['lines']:
        uid = row.get('utterance_id')
        row['acoustic'] = unknown('ineligible_turn' if row.get('outcome') not in
                                  ('answered', 'unknown') else 'unattributed')
        if (uid not in windows or line_ids[uid] != 1 or
                requests[(row.get('request_epoch'), row.get('request_id'))] != 1):continue
        if uid not in sources:
            row['acoustic'] = unknown('missing_reference');continue
        remaining = TOTAL_SECONDS - (time.monotonic() - started)
        if remaining <= 0:
            failures['analysis_budget_exhausted'] += 1;continue
        try:
            data = payload(buffer, by_id[uid], row, sources[uid], windows[uid])
        except (ValueError, TypeError, KeyError):
            row['acoustic'] = unknown('capture_discontinuity');continue
        try:
            row['acoustic'] = analyze_one(python, data, min(TURN_SECONDS, remaining))
        except subprocess.TimeoutExpired:
            failures['analysis_timeout'] += 1
        except (ValueError, OSError, subprocess.SubprocessError):
            failures['analysis_failed'] += 1
        finally:
            del data
    result['acoustic_diagnostic'] = {'qualification': QUALIFICATION,
        'detector_commit': 'a58b31ce2fb37ed1cc12c0776f09ea5ba6349715',
        'analysis_s': round(time.monotonic() - started, 3), 'failures': dict(failures),
        'room_validated': False, 'headline_eligible': False,
        'scope': 'direct A/B/C with exclusive attributed audio; E unverified after reminder phase',
        'source_sha256': {n: hashlib.sha256((HERE/n).read_bytes()).hexdigest()
                          for n in ('acoustic.py', 'acoustic_capture.py', 'acoustic_report.py')}}


def worker():
    # Only the synthetic ask is rendered to a temporary file. Real microphone
    # samples arrive over stdin and never reach a file, log or model service.
    import resource
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    import acoustic_capture
    from types import SimpleNamespace
    stream = sys.stdin.buffer
    n, = struct.unpack('!I', stream.read(4))
    if not 0 < n <= 1_000_000:raise ValueError('invalid_header')
    header = json.loads(stream.read(n)); chunks = []; total = 0
    for a, b, count in header['chunks']:
        total += count
        if type(count) is not int or count < 0 or total > MAX_BYTES:raise ValueError('invalid_pcm')
        data = bytearray(stream.read(count))
        if len(data) != count:raise ValueError('incomplete_pcm')
        chunks.append((a, b, data))
    ref = None
    try:
        ref = acoustic_capture.render_ask(*header['source'])
        record = acoustic_capture.turn_record(SimpleNamespace(error=None, chunks=chunks),
            header['play'], header['line'], (ref, 16000), header['window'])
        print(json.dumps(normalize(record), allow_nan=False), flush=True)
    finally:
        for _, _, data in chunks:data[:] = b'\0' * len(data)
        # render_ask returns a read-only bytes view; it contains synthetic audio.
        del ref


if __name__ == '__main__':
    sys.path.insert(0, str(HERE))
    if sys.argv[1:] == ['--check']:
        import numpy, scipy
        from scipy.sparse.linalg import cg
        import inspect
        assert 'rtol' in inspect.signature(cg).parameters
        print(json.dumps({'numpy': numpy.__version__, 'scipy': scipy.__version__}))
    elif sys.argv[1:] == ['--worker']:
        try:worker()
        except Exception:sys.exit(2)
    else:sys.exit(2)
