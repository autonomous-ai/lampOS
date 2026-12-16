"""Local speaker playback owner; start only as an explicitly requested launchd job.

Requires volume 70, unmuted, as found. Never writes system audio settings.
The existing row runner does not yet use this component.
"""
import argparse
import ctypes
from contextlib import contextmanager
import fcntl
import hashlib
import io
import json
import math
import os
from pathlib import Path
import plistlib
import re
import signal
import stat
import subprocess
import sys
import time
import threading
import uuid
import wave

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
STALE = 600
# Two native probes plus one volume read can hold the lock for up to 21 seconds.
# Closing also waits up to five seconds for its owned player.
LOCK_WAIT = 30
MAX_CLIP_BYTES = 12 * 1024 * 1024
MAX_REQUESTS = 2048
MAX_TOTAL_BYTES = 1024 * 1024 * 1024
TERMINAL = ('closed', 'incomplete')


class Incomplete(Exception):
    pass


_CLOCK = None


def clock():
    """Lease clock counts Mac sleep (mach_continuous_time, SDK mach_time.h)."""
    global _CLOCK
    if sys.platform != 'darwin':
        return time.monotonic()  # Portable synthetic tests only; real audio requires macOS.
    if _CLOCK is None:
        class Timebase(ctypes.Structure):
            _fields_ = [('numer', ctypes.c_uint32), ('denom', ctypes.c_uint32)]
        library = ctypes.CDLL('/usr/lib/libSystem.B.dylib')
        library.mach_timebase_info.argtypes = [ctypes.POINTER(Timebase)]
        library.mach_timebase_info.restype = ctypes.c_int
        library.mach_continuous_time.argtypes = []
        library.mach_continuous_time.restype = ctypes.c_uint64
        scale = Timebase()
        if library.mach_timebase_info(ctypes.byref(scale)) != 0 or not scale.numer or not scale.denom:
            raise Incomplete()
        _CLOCK = (library, scale.numer / scale.denom / 1_000_000_000)
    library, factor = _CLOCK
    return library.mach_continuous_time() * factor


def token(value):
    return isinstance(value, str) and re.fullmatch('[0-9a-f]{32}', value) is not None


def save(path, value):
    temporary = path.with_name(path.name + '.part')
    with temporary.open('x') as stream:
        json.dump(value, stream, separators=(',', ':'), allow_nan=False)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)
    fd = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def read(path):
    if path.is_symlink() or not path.is_file() or path.stat().st_size > 16384:
        raise Incomplete()
    result = json.loads(path.read_text())
    if not isinstance(result, dict):
        raise Incomplete()
    return result


@contextmanager
def locked(root):
    st = root.lstat()
    if root.is_symlink() or st.st_uid != os.geteuid() or st.st_mode & 0o077:
        raise Incomplete()
    with (root / 'lock').open('a') as lock:
        end = clock() + LOCK_WAIT
        while True:
            try:
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                break
            except BlockingIOError:
                if clock() >= end:
                    raise Incomplete()
                time.sleep(.02)
        yield


def state(root, generation):
    config, current = read(root / 'config.json'), read(root / 'state.json')
    if not token(generation) or config.get('generation') != generation or current.get('generation') != generation:
        raise Incomplete()
    if (config.get('schema') != 1 or current.get('phase') not in ('prepared', 'active', 'closing', *TERMINAL) or
            type(config.get('hard')) not in (int, float) or not math.isfinite(config['hard']) or
            type(current.get('sample')) not in (int, float) or not math.isfinite(current['sample']) or
            not 0 <= current['sample'] < config['hard'] or
            (current.get('active') is not None and not token(current['active'])) or
            (current.get('owner_group') is not None and
             (type(current['owner_group']) is not int or current['owner_group'] <= 1))):
        raise Incomplete()
    return config, current


def fresh(config, current, now):
    return now < config['hard'] and 0 <= now - current['sample'] < STALE


def device_probe():
    # Bound potentially blocked native calls in a separate, read-only process.
    program = ('import json,sys; sys.path.insert(0, ' + repr(str(HERE)) +
               '); from speaker_device import identity; print(json.dumps(identity()))')
    reply = subprocess.run([sys.executable, '-B', '-I', '-c', program],
                           capture_output=True, text=True, timeout=3)
    if reply.returncode != 0:
        raise Incomplete()
    value = json.loads(reply.stdout)
    if (not isinstance(value, dict) or set(value) != {'device_id', 'uid_sha256'} or
            type(value['device_id']) is not int or not 0 < value['device_id'] <= 0xffffffff or
            not isinstance(value['uid_sha256'], str) or not re.fullmatch('[0-9a-f]{64}', value['uid_sha256'])):
        raise Incomplete()
    return value


class Backend:
    def snapshot(self):
        import speaker_state
        before = device_probe()
        _, volume, muted = speaker_state.parse(speaker_state.invoke('get'))
        after = device_probe()
        if before != after:
            raise Incomplete()
        return dict(device=before, volume=volume, muted=muted)

    def play(self, path, duration):
        # Stay in the owner's launchd process group, including on owner failure.
        return subprocess.Popen(['/usr/bin/afplay', '-t', str(duration + 1), str(path)],
                                stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                stderr=subprocess.DEVNULL)


def prepare(root, lifetime, backend=None, now=None):
    if type(lifetime) is not int or not 1 <= lifetime <= 21600:
        raise Incomplete()
    backend = backend or Backend()
    snapshot = backend.snapshot()
    if snapshot.get('volume') != 70 or snapshot.get('muted') is not False:
        raise Incomplete()
    generation = uuid.uuid4().hex
    now = clock() if now is None else now
    os.umask(0o077)
    root.mkdir(mode=0o700)  # No adoption or replacement of an existing run.
    for part in ('code', 'clips', 'requests', 'replies'):
        (root / part).mkdir(mode=0o700)
    hashes = {}
    for name in ('speaker_owner.py', 'speaker_state.py', 'speaker_device.py'):
        content = (HERE / name).read_bytes()
        destination = root / 'code' / name
        with destination.open('xb') as stream:
            stream.write(content)
            stream.flush()
            os.fsync(stream.fileno())
        destination.chmod(0o400)
        hashes[name] = hashlib.sha256(content).hexdigest()
    label = 'ai.lampos.eval.speaker.' + generation
    save(root / 'config.json', dict(schema=1, generation=generation, original=snapshot,
                                   hard=now + lifetime, label=label, hashes=hashes))
    save(root / 'state.json', dict(generation=generation, phase='prepared', sample=now,
                                  owner_group=None, active=None, reason='prepared'))
    plist = dict(Label=label, ProgramArguments=[sys.executable, '-B', '-I',
        str(root / 'code' / 'speaker_owner.py'), 'serve', str(root), generation],
        RunAtLoad=True, LimitLoadToSessionType='Background',
        KeepAlive={'SuccessfulExit': False}, AbandonProcessGroup=False,
        ExitTimeOut=5, ThrottleInterval=5, StandardOutPath='/dev/null', StandardErrorPath='/dev/null')
    with (root / 'owner.plist').open('xb') as stream:
        plistlib.dump(plist, stream)
    return generation


def close(root, generation, reason='runner_end'):
    with locked(root):
        _, current = state(root, generation)
        if current['phase'] not in TERMINAL:
            current.update(phase='closing', reason=reason)
            save(root / 'state.json', current)
        return current


def renew(root, generation, sampled, now=None):
    live_clock = now is None
    now = clock() if live_clock else now
    if type(sampled) not in (int, float) or not math.isfinite(sampled) or sampled > now:
        raise Incomplete()
    with locked(root):
        if live_clock:
            now = clock()  # Lock contention counts against the lease too.
        config, current = state(root, generation)
        if current['phase'] != 'active' or not fresh(config, current, now):
            raise Incomplete()
        current['sample'] = max(current['sample'], sampled)
        save(root / 'state.json', current)


def clip_duration(content):
    if len(content) > MAX_CLIP_BYTES:
        raise Incomplete()
    with wave.open(io.BytesIO(content), 'rb') as clip:
        if not 8000 <= clip.getframerate() <= 96000:
            raise Incomplete()
        duration = clip.getnframes() / clip.getframerate()
        if (clip.getcomptype() != 'NONE' or clip.getsampwidth() != 2 or clip.getnchannels() not in (1, 2)
                or not 0 < duration <= 30):
            raise Incomplete()
        if len(clip.readframes(clip.getnframes())) != clip.getnframes() * clip.getnchannels() * 2:
            raise Incomplete()
    return duration


def enqueue(root, generation, path):
    if path.is_symlink() or not stat.S_ISREG(path.stat().st_mode):
        raise Incomplete()
    with path.open('rb') as stream:
        content = stream.read(MAX_CLIP_BYTES + 1)
    if len(content) > MAX_CLIP_BYTES:
        raise Incomplete()
    duration = clip_duration(content)
    key = uuid.uuid4().hex
    with locked(root):
        config, current = state(root, generation)
        if current['phase'] != 'active' or not fresh(config, current, clock()):
            raise Incomplete()
        if (len(list((root / 'requests').iterdir())) >= MAX_REQUESTS or
                sum(p.stat().st_size for p in (root / 'clips').iterdir()) + len(content) > MAX_TOTAL_BYTES):
            raise Incomplete()
        with (root / 'clips' / (key + '.wav')).open('xb') as stream:
            stream.write(content)
            stream.flush()
            os.fsync(stream.fileno())
        save(root / 'requests' / (key + '.json'), dict(generation=generation, key=key,
             sha256=hashlib.sha256(content).hexdigest(), duration=duration))
    return key


def group_exists(group):
    if type(group) is not int or group <= 1:
        raise Incomplete()
    try:
        os.killpg(group, 0)
        return True
    except ProcessLookupError:
        return False


def stop_player(player):
    if player is None or player.poll() is not None:
        return
    player.terminate()
    try:
        player.wait(timeout=2)
    except subprocess.TimeoutExpired:
        player.kill()
        player.wait(timeout=3)


def watch_player(player):
    observed = {'done': threading.Event(), 't1': None}
    def wait_for_exit():
        try:
            player.wait()
            observed['t1'] = time.time()
        finally:
            observed['done'].set()
    # One waiter for the one active child. Settings probes do not delay its timestamp.
    thread = threading.Thread(target=wait_for_exit, daemon=True)
    thread.start()
    return observed


def completed_at(observed):
    if not observed['done'].wait(timeout=1) or observed['t1'] is None:
        raise Incomplete()
    return observed['t1']


def respond(root, key, status, **fields):
    if not token(key):
        raise Incomplete()
    path = root / 'replies' / (key + '.json')
    if not path.exists():
        save(path, dict(key=key, status=status, **fields))
    request = root / 'requests' / (key + '.json')
    archived = request.with_suffix('.done')
    if request.exists():
        if archived.exists():
            raise Incomplete()
        request.rename(archived)


def serve(root, generation, backend=None):
    backend = backend or Backend()
    try:
        owner_lock = (root / 'owner.lock').open('a')
    except OSError:
        return  # The startup caller records failure and removes its job.
    with owner_lock:
        try:
            fcntl.flock(owner_lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return  # Another owner holds this generation; leave its state alone.
        try:
            if os.getpgrp() != os.getpid():
                raise Incomplete()
            with locked(root):
                config, current = state(root, generation)
                for name, expected in config['hashes'].items():
                    if hashlib.sha256((root / 'code' / name).read_bytes()).hexdigest() != expected:
                        raise Incomplete()
                if current['phase'] == 'closed':
                    return
                old_group = current.get('owner_group')
                if old_group and old_group != os.getpgrp() and group_exists(old_group):
                    raise Incomplete()  # Never signal a persisted PID/group that could have been reused.
                if current['phase'] != 'prepared':
                    current.update(phase='closing', reason='owner_restart')
                elif (not fresh(config, current, clock()) or backend.snapshot() != config['original'] or
                      not fresh(config, current, clock())):
                    current.update(phase='closing', reason='startup_changed')
                else:
                    current['phase'] = 'active'
                current['owner_group'] = os.getpgrp()
                save(root / 'state.json', current)
        except Exception:
            # No playback can have started in this invocation. Keep readable evidence,
            # then exit successfully so launchd leaves this failed startup inactive.
            mark_incomplete(root, generation, 'startup_incomplete')
            return
        player, active, started, deadline, checked = None, None, None, None, 0
        observed = None
        try:
            while True:
                with locked(root):
                    config, current = state(root, generation)
                    now = clock()
                    if current['phase'] == 'active' and not fresh(config, current, now):
                        current.update(phase='closing', reason='lease_expired')
                    if current['phase'] == 'active' and now - checked >= 1:
                        if backend.snapshot() != config['original']:
                            current.update(phase='closing', reason='settings_changed')
                        checked = clock()
                    # Native reads can consume the remaining lease. Check again before intake.
                    now = clock()
                    if current['phase'] == 'active' and not fresh(config, current, now):
                        current.update(phase='closing', reason='lease_expired')
                    if current['phase'] != 'active':
                        # Close intake before stopping any player or checking final state.
                        current['phase'] = 'closing'
                        save(root / 'state.json', current)
                        stop_player(player)
                        if active:
                            respond(root, active, 'stopped')
                        for path in (root / 'requests').glob('*.json'):
                            respond(root, path.stem, 'closed')
                        after = backend.snapshot()
                        current.update(phase='closed', active=None, result=(
                            'unchanged' if after == config['original'] else 'preserved'), after=after)
                        save(root / 'state.json', current)
                        return
                    if player is not None and (player.poll() is not None or now >= deadline):
                        # CPython's Popen waitpid lock coordinates this poll with
                        # the exit waiter. A deadline racing its returncode update
                        # may conservatively report failed instead of ok.
                        timed_out = player.poll() is None
                        stop_player(player)
                        status = 'ok' if not timed_out and player.returncode == 0 else 'failed'
                        respond(root, active, status, t0=started, t1=completed_at(observed))
                        player, active = None, None
                        current['active'] = None
                        if status != 'ok':
                            current.update(phase='closing', reason='play_failed')
                        save(root / 'state.json', current)
                    if player is None and current['phase'] == 'active':
                        for request in sorted((root / 'requests').glob('*.json')):
                            if (root / 'replies' / request.name).exists():
                                continue
                            job = read(request)
                            if job.get('generation') != generation or job.get('key') != request.stem or not token(request.stem):
                                raise Incomplete()
                            clip = root / 'clips' / (request.stem + '.wav')
                            if (clip.is_symlink() or not clip.is_file() or clip.stat().st_size > MAX_CLIP_BYTES or
                                    type(job.get('duration')) not in (int, float) or
                                    not math.isfinite(job['duration']) or not 0 < job['duration'] <= 30):
                                raise Incomplete()
                            content = clip.read_bytes()
                            if (hashlib.sha256(content).hexdigest() != job.get('sha256') or
                                    clip_duration(content) != job['duration']):
                                raise Incomplete()
                            active = request.stem
                            current['active'] = active
                            save(root / 'state.json', current)  # Intent and owner group precede the fork.
                            started = time.time()
                            player = backend.play(clip, job['duration'])
                            observed = watch_player(player)
                            deadline = clock() + job['duration'] + 5
                            break
                time.sleep(.1)
        except Exception:
            stop_player(player)
            with locked(root):
                _, current = state(root, generation)
                current.update(phase='incomplete', reason='owner_incomplete')
                save(root / 'state.json', current)
            raise


def mark_incomplete(root, generation, reason, **fields):
    try:
        with locked(root):
            _, current = state(root, generation)
            current.update(phase='incomplete', reason=reason, **fields)
            save(root / 'state.json', current)
    except Exception:
        # A malformed/unwritable receipt remains incomplete. The startup caller
        # still removes its exact launchd job independently of this state write.
        return False
    return True


def stop_job(generation):
    if not token(generation):
        raise Incomplete()
    target = f'user/{os.geteuid()}/ai.lampos.eval.speaker.{generation}'
    result = subprocess.run(['launchctl', 'bootout', target], capture_output=True, timeout=10)
    if result.returncode not in (0, 3):  # 3 = already absent, still verify below.
        raise Incomplete()
    result = subprocess.run(['launchctl', 'print', target], capture_output=True, timeout=5)
    if result.returncode != 113:  # launchctl's service-not-found status, not any error.
        raise Incomplete()


def start(root, lifetime):
    generation = prepare(root, lifetime)
    try:
        process = subprocess.run(['launchctl', 'bootstrap', f'user/{os.geteuid()}', str(root / 'owner.plist')],
                                 capture_output=True, timeout=10)
        if process.returncode != 0:
            raise Incomplete()
        until = clock() + 8
        while clock() < until:
            with locked(root):
                _, current = state(root, generation)
                if current['phase'] == 'active':
                    return generation
                if current['phase'] != 'prepared':
                    raise Incomplete()
            time.sleep(.1)
        raise Incomplete()
    except Exception:
        try:
            close(root, generation, 'startup_incomplete')
        except Exception:
            pass
        removed = False
        try:
            stop_job(generation)
            removed = True
        finally:
            mark_incomplete(root, generation, 'startup_incomplete', job_unloaded=removed)
            # Separate evidence also works when the main state cannot be read.
            save(root / 'startup-failure.json', dict(generation=generation,
                 phase='incomplete', job_unloaded=removed))
        raise


def unload(root, generation):
    with locked(root):
        _, current = state(root, generation)
        closed = current['phase'] == 'closed' and current.get('active') is None
        incomplete = current['phase'] == 'incomplete' and (
            current.get('owner_group') is None or not group_exists(current['owner_group']))
        if not (closed or incomplete):
            raise Incomplete()
    stop_job(generation)
    with locked(root):
        _, current = state(root, generation)
        current['job_unloaded'] = True
        save(root / 'state.json', current)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('operation', choices=('start', 'serve', 'sample', 'renew', 'play', 'close', 'status', 'unload'))
    parser.add_argument('root', type=Path)
    parser.add_argument('value', nargs='?')
    parser.add_argument('extra', nargs='?')
    args = parser.parse_args()
    root = args.root.absolute()
    os.umask(0o077)
    try:
        if args.operation == 'start':
            print(start(root, int(args.value)))
        elif args.operation == 'unload':
            unload(root, args.value)
        elif args.operation == 'serve':
            serve(root, args.value)
        elif args.operation == 'renew':
            renew(root, args.value, float(args.extra))
        elif args.operation == 'sample':
            with locked(root):
                state(root, args.value)
            print(clock())
        elif args.operation == 'close':
            print(json.dumps(close(root, args.value)))
        elif args.operation == 'status':
            with locked(root):
                print(json.dumps(state(root, args.value)[1]))
        elif args.operation == 'play':
            key = enqueue(root, args.value, Path(args.extra))
            until = clock() + 45
            while clock() < until:
                path = root / 'replies' / (key + '.json')
                if path.exists():
                    result = read(path)
                    print(json.dumps(result))
                    return 0 if result['status'] == 'ok' else 9
                time.sleep(.05)
            close(root, args.value, 'play_reply_incomplete')
            raise Incomplete()
    except Exception:
        print('SPEAKER-OWNER-INCOMPLETE', file=sys.stderr)
        return 9
    return 0


if __name__ == '__main__':
    sys.exit(main())
