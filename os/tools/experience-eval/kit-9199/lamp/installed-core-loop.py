"""Foreground installed R0/R session. Importing this module performs no I/O.

Only the explicit main entry point operates on the lamp. System is injectable
so the protocol, filesystem and process checks can be exercised offline.
"""
import copy
import fcntl
import hashlib
import io
import json
import math
import os
from pathlib import Path
import re
import select
import signal
import stat
import subprocess
import sys
import time

LIMIT = 128 * 1024
FILE_LIMIT = 1024 * 1024
BINARY_LIMIT = 512 * 1024 * 1024
SHOW_SHA256 = 'c62258cd50e46ff73625090aa53b4d2b211b2da50696e575a7a1b4d32fb784cf'
NAMES = ('lamp-voice', 'lamp-policy', 'lamp-skills', 'lamp-world', 'lamp-name')
LOOP_NAMES = NAMES[:4]
TAG = 'zzzz-eval-installed-loop.conf'
LOOP_FLAGS = ('LAMP_HEARD_CALL_TAKES_NEXT_LINE', 'LAMP_REMINDER_WAITS_FOR_POLICY',
              'LAMP_VOICE_WORLD_CONTEXT', 'LAMP_VOICE_ASK_POLICY', 'LAMP_VOICE_GOALS')
FLAGS = {
    'lamp-voice': LOOP_FLAGS + ('LAMP_SECOND_PREPARED', 'LAMP_SIMPLE_CALL',
                               'LAMP_ENDPOINT_CALLED_QUESTION'),
    'lamp-policy': ('LAMP_REMINDER_WAITS_FOR_POLICY',),
    'lamp-skills': ('LAMP_SKILLS_ASK', 'LAMP_REMINDER_WAITS_FOR_POLICY'),
    'lamp-world': ('LAMP_WORLD',),
    'lamp-name': (),
}
PROPERTIES = ('LoadState', 'ActiveState', 'MainPID', 'FragmentPath', 'SourcePath',
              'DropInPaths', 'Transient', 'NeedDaemonReload')


class Refusal(Exception):
    """Only fixed, implementation-defined codes cross the protocol boundary."""


def fail(code):
    raise Refusal(code)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            fail('invalid_request')
        result[key] = value
    return result


def decode(raw):
    try:
        if len(raw) > LIMIT:
            fail('request_too_large')
        return json.loads(raw, object_pairs_hook=unique_keys,
                          parse_constant=lambda _: fail('invalid_request'))
    except (ValueError, UnicodeError, RecursionError):
        fail('invalid_request')


def hex_string(value, length):
    return isinstance(value, str) and re.fullmatch('[0-9a-f]{%d}' % length, value) is not None


def validate_receipt(value):
    if (not isinstance(value, dict)
            or set(value) != {'schema', 'build', 'sha256', 'capability'}
            or value['schema'] != 'installed-core-loop-build/1'
            or value['capability'] != 'core-loop-r0-r/1'):
        fail('invalid_receipt')
    build = value['build']
    hashes = value['sha256']
    if (not isinstance(build, dict) or set(build) != {'sequence', 'commit'}
            or type(build['sequence']) is not int or build['sequence'] <= 0
            or not hex_string(build['commit'], 40)
            or not isinstance(hashes, dict) or set(hashes) != set(LOOP_NAMES)
            or not all(hex_string(v, 64) for v in hashes.values())):
        fail('invalid_receipt')
    return copy.deepcopy(value)


def arm_flags(arm):
    if arm not in ('R0', 'R'):
        fail('invalid_arm')
    value = 'on' if arm == 'R' else 'off'
    return {
        'lamp-voice': {**dict.fromkeys(LOOP_FLAGS, value),
                       'LAMP_SECOND_PREPARED': 'off', 'LAMP_SIMPLE_CALL': 'on'},
        'lamp-policy': {'LAMP_REMINDER_WAITS_FOR_POLICY': value},
        'lamp-skills': {'LAMP_SKILLS_ASK': 'policy' if arm == 'R' else 'skip',
                        'LAMP_REMINDER_WAITS_FOR_POLICY': value},
        'lamp-world': {'LAMP_WORLD': value},
    }


def contents(token, arm):
    if not hex_string(token, 32):
        fail('invalid_token')
    marker = '# installed-core-loop/1 ' + token + '\n[Service]\n'
    return {name: (marker + ''.join('Environment=' + key + '=' + value + '\n'
                                   for key, value in sorted(flags.items()))).encode()
            for name, flags in arm_flags(arm).items()}


def parse_flags(name, raw):
    entries = raw.split(b'\0')
    result = {}
    for key in FLAGS[name]:
        values = [item[len(key) + 1:] for item in entries if item.startswith(key.encode() + b'=')]
        result[key] = ('unset' if not values else values[0].decode('ascii')
                       if len(values) == 1 and values[0] in (b'on', b'off', b'policy', b'skip')
                       else 'other')
    return result


def starttime(raw):
    try:
        # comm can itself contain spaces and parentheses. Field 22 follows it.
        return int(raw.rsplit(b')', 1)[1].split()[19])
    except (IndexError, ValueError):
        fail('process_unverified')


class System:
    def __init__(self, root='/'):
        self.root = Path(root).resolve()
        self.deadline = None
        self.cleaning = False

    def path(self, absolute):
        return self.root / absolute.lstrip('/')

    def installed_path(self, name):
        return self.path('/opt/lampOS/' + name.removeprefix('lamp-') + '/current/' + name)

    def own_path(self, name):
        return self.path('/run/systemd/system/' + name + '.service.d/' + TAG)

    def check_deadline(self):
        if not self.cleaning and self.deadline is not None and time.time() >= self.deadline:
            fail('deadline_expired')

    def read(self, path, limit=FILE_LIMIT, nofollow=False):
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | (os.O_NOFOLLOW if nofollow else 0))
        try:
            if not stat.S_ISREG(os.fstat(fd).st_mode):
                fail('unsafe_file')
            data = bytearray()
            while True:
                self.check_deadline()
                part = os.read(fd, min(65536, limit + 1 - len(data)))
                if not part:
                    return bytes(data)
                data.extend(part)
                if len(data) > limit:
                    fail('file_too_large')
        finally:
            os.close(fd)

    def sha(self, path):
        fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        try:
            if not stat.S_ISREG(os.fstat(fd).st_mode):
                fail('unsafe_file')
            total = 0
            result = hashlib.sha256()
            while True:
                self.check_deadline()
                block = os.read(fd, 1024 * 1024)
                if not block:
                    return result.hexdigest()
                total += len(block)
                if total > BINARY_LIMIT:
                    fail('file_too_large')
                result.update(block)
        finally:
            os.close(fd)

    def call(self, *args):
        """Bound execution and combined output without unbounded communicate()."""
        self.check_deadline()
        timeout = 25.0
        if self.deadline is not None and not self.cleaning:
            timeout = min(timeout, max(0.001, self.deadline - time.time()))
        # A separate process group also bounds descendants of the pinned bash.
        proc = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                stderr=subprocess.PIPE, start_new_session=True,
                                env={'PATH': '/usr/sbin:/usr/bin:/sbin:/bin', 'LC_ALL': 'C'})
        end = time.monotonic() + timeout
        buffers = {proc.stdout: bytearray(), proc.stderr: bytearray()}
        pending = set(buffers)
        total = 0
        try:
            for pipe in pending:
                os.set_blocking(pipe.fileno(), False)
            while pending:
                remaining = end - time.monotonic()
                if remaining <= 0:
                    fail('command_timeout')
                ready, _, _ = select.select(list(pending), [], [], min(remaining, 0.5))
                for pipe in ready:
                    block = os.read(pipe.fileno(), min(65536, LIMIT + 1 - total))
                    if not block:
                        pending.remove(pipe)
                    else:
                        total += len(block)
                        if total > LIMIT:
                            fail('command_output_too_large')
                        buffers[pipe].extend(block)
            remaining = end - time.monotonic()
            if remaining <= 0:
                fail('command_timeout')
            try:
                code = proc.wait(timeout=remaining)
            except subprocess.TimeoutExpired:
                fail('command_timeout')
            if code:
                fail('command_failed')
            try:
                return buffers[proc.stdout].decode('utf-8')
            except UnicodeError:
                fail('command_output_invalid')
        finally:
            # Kill even if the leader exited but a descendant retained a pipe.
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait(timeout=25)
            for pipe in buffers:
                pipe.close()

    def unit(self, name):
        text = self.call('systemctl', 'show', name + '.service',
                         *('--property=' + key for key in PROPERTIES))
        pairs = [line.split('=', 1) for line in text.splitlines()]
        if any(len(pair) != 2 for pair in pairs):
            fail('unit_unverified')
        result = unique_keys(pairs)
        if set(result) != set(PROPERTIES):
            fail('unit_unverified')
        return result

    def runtime(self, path):
        roots = (str(self.path('/run')) + '/',
                 str(self.path('/etc/systemd/system.control')) + '/')
        return any(str(path).startswith(root) or os.path.realpath(path).startswith(root)
                   for root in roots)

    def observe_file(self, path):
        """Include inode identity and symlink targets in private race evidence."""
        path = Path(path)
        info = path.lstat()
        ident = (info.st_dev, info.st_ino, info.st_mode, info.st_size, info.st_mtime_ns)
        if stat.S_ISLNK(info.st_mode):
            return (ident, 'symlink', os.readlink(path))
        if stat.S_ISREG(info.st_mode):
            return (ident, 'file', self.read(path, nofollow=True))
        if stat.S_ISDIR(info.st_mode):
            return (ident, 'directory')
        return (ident, 'other')

    def override_observations(self):
        seen = {}
        foreign = False
        total_bytes = 0

        def remember(path, observation):
            nonlocal total_bytes
            if len(seen) >= 1024:
                fail('too_many_overrides')
            if observation[1] == 'file':
                total_bytes += len(observation[2])
                if total_bytes > 4 * FILE_LIMIT:
                    fail('override_data_too_large')
            seen[str(path)] = observation

        roots = ('/run/systemd/system', '/run/systemd/system.control',
                 '/run/systemd/transient', '/etc/systemd/system',
                 '/etc/systemd/system.control', '/usr/lib/systemd/system',
                 '/lib/systemd/system')
        for absolute in roots:
            root = self.path(absolute)
            runtime = absolute.startswith('/run/') or absolute.endswith('.control')
            if os.path.lexists(root) and root.is_symlink():
                # /lib itself may alias /usr/lib; the unit directory may not.
                foreign = True
                remember(root, self.observe_file(root))
                continue
            for name in NAMES:
                direct = root / (name + '.service')
                if runtime and os.path.lexists(direct):
                    foreign = True
                    remember(direct, self.observe_file(direct))
            for dirname in [n + '.service.d' for n in NAMES] + ['lamp-.service.d', 'service.d']:
                directory = root / dirname
                if not os.path.lexists(directory):
                    continue
                observation = self.observe_file(directory)
                remember(directory, observation)
                if observation[1] != 'directory':
                    foreign = True
                    continue
                shared = dirname in ('lamp-.service.d', 'service.d')
                # Bound enumeration even for a directory full of irrelevant files.
                with os.scandir(directory) as entries:
                    count = 0
                    for entry in entries:
                        count += 1
                        if count > 1024:
                            fail('too_many_overrides')
                        if not entry.name.endswith('.conf'):
                            continue
                        path = Path(entry.path)
                        item = self.observe_file(path)
                        remember(path, item)
                        ours = any(path == self.own_path(n) for n in LOOP_NAMES)
                        if shared or item[1] != 'file' or (runtime and not ours):
                            foreign = True
        return seen, foreign

    def process(self, name, unit):
        try:
            pid = int(unit['MainPID'])
            if pid < 0:
                fail('process_unverified')
        except ValueError:
            fail('process_unverified')
        active = unit['ActiveState'] == 'active'
        result = {'pid': pid, 'active': active, 'source': 'none', 'sha256': None,
                  'starttime': None, 'flags': dict.fromkeys(FLAGS[name], 'unset'),
                  'gate_by_rule': False}
        private = None
        if pid:
            proc = self.path('/proc/' + str(pid))
            before = starttime(self.read(proc / 'stat'))
            target = os.readlink(proc / 'exe')
            executable_sha = self.sha(proc / 'exe')
            env = self.read(proc / 'environ')
            argv = self.read(proc / 'cmdline')
            after = starttime(self.read(proc / 'stat'))
            if before != after or os.readlink(proc / 'exe') != target:
                fail('snapshot_changed')
            result.update(source='installed' if target == os.path.realpath(self.installed_path(name)) else 'other',
                          sha256=executable_sha, starttime=before,
                          flags=parse_flags(name, env) if active else dict.fromkeys(FLAGS[name], 'unset'),
                          gate_by_rule=name == 'lamp-policy' and b'--gate-by-rule' in argv.split(b'\0'))
            private = (target, digest(env), digest(argv), before)
        return result, private

    def acquire_lock(self):
        path = self.path('/var/lib/lampos-update/lock')
        fd = os.open(path, os.O_RDWR | os.O_CREAT | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
        try:
            if not stat.S_ISREG(os.fstat(fd).st_mode):
                fail('unsafe_update_lock')
            try:
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                fail('update_lock_busy')
            return fd
        except BaseException:
            os.close(fd)
            raise

    def directory_fd(self, path, create=False):
        """Walk every component without symlinks and operate relative to its fd."""
        path = Path(path)
        fd = os.open('/', os.O_RDONLY | os.O_DIRECTORY)
        try:
            for part in path.parts[1:]:
                if create and part == path.name:
                    try:
                        os.mkdir(part, 0o755, dir_fd=fd)
                    except FileExistsError:
                        pass
                next_fd = os.open(part, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=fd)
                os.close(fd)
                fd = next_fd
            return fd
        except BaseException:
            os.close(fd)
            raise

    def owned_bytes(self, directory, filename):
        fd = os.open(filename, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory)
        try:
            info = os.fstat(fd)
            if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
                fail('ownership_lost')
            data = os.read(fd, FILE_LIMIT + 1)
            if len(data) > FILE_LIMIT:
                fail('ownership_lost')
            current = os.stat(filename, dir_fd=directory, follow_symlinks=False)
            if (info.st_dev, info.st_ino) != (current.st_dev, current.st_ino):
                fail('ownership_lost')
            return data, (info.st_dev, info.st_ino)
        finally:
            os.close(fd)

    def remove_owned(self, path, allowed):
        try:
            directory = self.directory_fd(path.parent)
        except FileNotFoundError:
            return False
        try:
            try:
                data, identity = self.owned_bytes(directory, path.name)
            except FileNotFoundError:
                return False
            if data not in allowed:
                fail('ownership_lost')
            # Re-read immediately before unlink; marker alone never authorizes it.
            if self.owned_bytes(directory, path.name) != (data, identity):
                fail('ownership_lost')
            os.unlink(path.name, dir_fd=directory)
            return True
        finally:
            os.close(directory)

    def write_owned(self, path, data, allowed):
        directory = self.directory_fd(path.parent, create=True)
        try:
            try:
                old, identity = self.owned_bytes(directory, path.name)
            except FileNotFoundError:
                old = None
            if old is not None:
                if old not in allowed or self.owned_bytes(directory, path.name) != (old, identity):
                    fail('ownership_lost')
                os.unlink(path.name, dir_fd=directory)
            # Exclusive creation never overwrites a competing session's file.
            fd = os.open(path.name, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                         0o644, dir_fd=directory)
            try:
                view = memoryview(data)
                while view:
                    written = os.write(fd, view)
                    if written <= 0:
                        fail('write_failed')
                    view = view[written:]
                os.fsync(fd)
            finally:
                os.close(fd)
        finally:
            os.close(directory)


class Session:
    def __init__(self, system=None):
        self.system = system or System()
        self.lock_fd = None
        self.initial = None
        self.may_own = False
        self.token = None
        self.receipt = None
        self.show_source = None
        self.canonical = None

    def begin(self, request):
        if self.token is not None:
            fail('already_started')
        if (not isinstance(request, dict) or set(request) !=
                {'action', 'token', 'receipt', 'show_source', 'show_sha256', 'deadline'}
                or request['action'] != 'begin' or not hex_string(request['token'], 32)):
            fail('invalid_begin')
        receipt = validate_receipt(request['receipt'])
        source = request['show_source']
        if (not isinstance(source, str) or len(source.encode()) > LIMIT
                or request['show_sha256'] != SHOW_SHA256 or digest(source.encode()) != SHOW_SHA256):
            fail('show_producer_unverified')
        deadline = request['deadline']
        now = time.time()
        if (type(deadline) not in (int, float) or not math.isfinite(deadline)
                or not now < deadline <= now + 9 * 3600):
            fail('invalid_deadline')
        self.system.deadline = deadline
        self.lock_fd = self.system.acquire_lock()
        self.token, self.receipt, self.show_source = request['token'], receipt, source
        self.canonical = {arm: contents(self.token, arm) for arm in ('R0', 'R')}
        reply = self.reply()
        if reply['snapshot']['own']:
            fail('unexpected_owned_files')
        self.initial = copy.deepcopy(reply['snapshot'])
        return reply

    def allowed(self, name):
        return tuple(self.canonical[arm][name] for arm in ('R0', 'R'))

    def collect(self):
        system = self.system
        system.check_deadline()
        if self.lock_fd is None:
            fail('not_started')
        # Ensure the pathname still identifies the inode whose flock we hold.
        lock = system.path('/var/lib/lampos-update/lock').lstat()
        held = os.fstat(self.lock_fd)
        if not stat.S_ISREG(lock.st_mode) or (lock.st_dev, lock.st_ino) != (held.st_dev, held.st_ino):
            fail('update_lock_changed')
        state = decode(system.read(system.path('/var/lib/lampos-update/state.json'), LIMIT))
        installed = state.get('installed') if isinstance(state, dict) else None
        if not isinstance(installed, dict):
            fail('installed_build_mismatch')
        installed = {key: installed.get(key) for key in ('sequence', 'commit')}
        if type(installed['sequence']) is not int or installed != self.receipt['build']:
            fail('installed_build_mismatch')
        result = {'installed': installed, 'installed_sha256': {}, 'installed_paths_sha256': {},
                  'boot_sha256': digest(system.read(system.path('/proc/sys/kernel/random/boot_id'))),
                  'updater_lock': True, 'units': {}, 'running': {}, 'foreign_runtime': False,
                  'own': {}, 'expected_own': {arm: {n: digest(data) for n, data in values.items()}
                                             for arm, values in self.canonical.items()}}
        overrides, foreign = system.override_observations()
        private = {'overrides': overrides, 'units': {}, 'processes': {}, 'config': {}}
        result['foreign_runtime'] = foreign
        for name in NAMES:
            path = system.installed_path(name)
            result['installed_paths_sha256'][name] = digest(os.fsencode(os.path.realpath(path)))
            result['installed_sha256'][name] = system.sha(path)
            if name in LOOP_NAMES and result['installed_sha256'][name] != self.receipt['sha256'][name]:
                fail('installed_hash_mismatch')
            unit = system.unit(name)
            private['units'][name] = unit
            fragment = unit['FragmentPath']
            paths = unit['DropInPaths'].split()
            ours = system.own_path(name) if name in LOOP_NAMES else None
            if ours is not None and os.path.lexists(ours):
                observed = system.observe_file(ours)
                data = observed[2] if observed[1] == 'file' else b''
                owned = observed[1] == 'file' and data in self.allowed(name)
                result['own'][name] = {'owned': owned, 'sha256': digest(data)}
                if not owned:
                    result['foreign_runtime'] = True
            for raw in [fragment, unit['SourcePath'], *paths]:
                if raw and system.runtime(raw) and (ours is None or Path(raw) != ours):
                    result['foreign_runtime'] = True
            if unit['Transient'] != 'no':
                result['foreign_runtime'] = True
            prefix_ok = any(fragment.startswith(str(system.path(root)) + '/') for root in
                            ('/etc/systemd/system', '/usr/lib/systemd/system', '/lib/systemd/system'))
            installed_unit = unit['LoadState'] == 'loaded' and prefix_ok and not system.runtime(fragment)
            configs = []
            for raw in [fragment, unit['SourcePath'], *paths]:
                if not raw or (ours is not None and Path(raw) == ours) or system.runtime(raw):
                    continue
                p = Path(raw)
                if raw in paths and (p.is_symlink() or p.parent.is_symlink()
                                     or p.parent.name != name + '.service.d'):
                    result['foreign_runtime'] = True
                data = system.read(p)
                record = (raw, os.path.realpath(p), digest(data))
                configs.append(record)
                private['config'][raw] = (system.observe_file(p), record)
            result['units'][name] = {'installed': installed_unit,
                                     'reload_needed': unit['NeedDaemonReload'] != 'no',
                                     'config_sha256': digest(json.dumps(configs, separators=(',', ':')).encode())}
            result['running'][name], private['processes'][name] = system.process(name, unit)
        return result, private

    def snapshot(self, with_evidence=False):
        first, evidence = self.collect()
        second, again = self.collect()
        if first != second or evidence != again:
            fail('snapshot_changed')
        if first['foreign_runtime']:
            fail('foreign_runtime_override')
        for name in NAMES:
            unit, running = first['units'][name], first['running'][name]
            if not unit['installed']:
                fail('installed_unit_missing')
            if unit['reload_needed']:
                fail('unit_reload_pending')
            if running['gate_by_rule']:
                fail('gate_by_rule_present')
            if any(value == 'other' for value in running['flags'].values()):
                fail('process_flags_unverified')
            inactive_world = name == 'lamp-world' and not running['active'] and running['pid'] == 0
            if not inactive_world and (not running['active'] or running['pid'] <= 0
                                       or running['source'] != 'installed'
                                       or running['sha256'] != first['installed_sha256'][name]):
                fail('running_process_unverified')
        return (first, evidence) if with_evidence else first

    def reply(self):
        before, evidence = self.snapshot(with_evidence=True)
        text = self.system.call('bash', '-c', self.show_source, 'installed-core-loop-show', 'show')
        after, again = self.snapshot(with_evidence=True)
        if before != after or evidence != again:
            fail('changed_during_show')
        reply = {'ok': True, 'snapshot': after, 'show': text}
        if len(json.dumps(reply).encode()) + 1 > LIMIT:
            fail('reply_too_large')
        return reply

    def restart(self, world_active):
        self.system.call('systemctl', 'daemon-reload')
        for name in ('lamp-policy', 'lamp-skills'):
            self.system.call('systemctl', 'restart', name + '.service')
        self.system.call('systemctl', 'restart' if world_active else 'stop', 'lamp-world.service')
        self.system.call('systemctl', 'restart', 'lamp-voice.service')

    def arm(self, arm, approved):
        if self.initial is None:
            fail('not_started')
        if arm not in ('R0', 'R'):
            fail('invalid_arm')
        fresh = self.snapshot()
        # JSON type identity matters: Python otherwise equates True and 1.
        try:
            equal = json.dumps(fresh, sort_keys=True) == json.dumps(approved, sort_keys=True)
        except (TypeError, ValueError):
            equal = False
        if not equal:
            fail('approved_snapshot_changed')
        # All preflight checks finish before this flag and the first mkdir/write.
        self.may_own = True
        for name in LOOP_NAMES:
            self.system.write_owned(self.system.own_path(name), self.canonical[arm][name], self.allowed(name))
        self.restart(arm == 'R')
        reply = self.reply()
        snapshot = reply['snapshot']
        for name, flags in arm_flags(arm).items():
            if snapshot['own'].get(name) != {'owned': True, 'sha256': digest(self.canonical[arm][name])}:
                fail('arm_unverified')
            if name == 'lamp-world' and arm == 'R0':
                if snapshot['running'][name]['active'] or snapshot['running'][name]['pid']:
                    fail('arm_unverified')
            elif any(snapshot['running'][name]['flags'][key] != value for key, value in flags.items()):
                fail('arm_unverified')
        endpoint = 'LAMP_ENDPOINT_CALLED_QUESTION'
        if snapshot['running']['lamp-voice']['flags'][endpoint] != self.initial['running']['lamp-voice']['flags'][endpoint]:
            fail('covariate_changed')
        return reply

    def restore_files(self):
        """Cleanup authorization depends only on canonical bytes and this token."""
        if not self.may_own:
            return
        bad = False
        # A damaged file must not prevent removal of other canonical own files.
        for name in LOOP_NAMES:
            try:
                self.system.remove_owned(self.system.own_path(name), self.allowed(name))
            except (OSError, Refusal):
                bad = True
        if bad:
            fail('cleanup_failed')
        # Do not restart into a foreign or unexpectedly changed configuration.
        try:
            overrides, foreign = self.system.override_observations()
            if foreign:
                fail('cleanup_failed')
            for name in NAMES:
                unit = self.system.unit(name)
                if unit['Transient'] != 'no' or self.system.runtime(unit['FragmentPath']):
                    fail('cleanup_failed')
                paths = [unit['FragmentPath'], unit['SourcePath'], *unit['DropInPaths'].split()]
                records = []
                for raw in paths:
                    if not raw:
                        continue
                    if Path(raw) == self.system.own_path(name) and name in LOOP_NAMES:
                        continue
                    if self.system.runtime(raw):
                        fail('cleanup_failed')
                    records.append((raw, os.path.realpath(raw), digest(self.system.read(raw))))
                observed_hash = digest(json.dumps(records, separators=(',', ':')).encode())
                if observed_hash != self.initial['units'][name]['config_sha256']:
                    fail('cleanup_failed')
            self.restart(self.initial['running']['lamp-world']['active'])
        except Exception:
            fail('cleanup_failed')

    def verify_restored(self, snapshot):
        if self.initial is None:
            return
        for key in ('installed', 'installed_sha256', 'installed_paths_sha256', 'boot_sha256', 'units'):
            if snapshot[key] != self.initial[key]:
                fail('restoration_unverified')
        if snapshot['own']:
            fail('restoration_unverified')
        for name in NAMES:
            for key in ('active', 'source', 'sha256', 'flags', 'gate_by_rule'):
                if snapshot['running'][name][key] != self.initial['running'][name][key]:
                    fail('restoration_unverified')

    def restore(self):
        self.restore_files()
        reply = self.reply()
        self.verify_restored(reply['snapshot'])
        self.may_own = False
        return reply

    def close(self):
        try:
            if self.may_own:
                self.system.cleaning = True
                self.restore_files()
                self.verify_restored(self.snapshot())
                self.may_own = False
        except Exception:
            fail('cleanup_failed')
        finally:
            self.system.cleaning = False
            if self.lock_fd is not None:
                os.close(self.lock_fd)
                self.lock_fd = None

    def dispatch(self, request):
        if not isinstance(request, dict):
            fail('invalid_request')
        action = request.get('action')
        if action == 'begin':
            return self.begin(request)
        if self.initial is None:
            fail('not_started')
        if action == 'arm' and set(request) == {'action', 'arm', 'approved'}:
            return self.arm(request['arm'], request['approved'])
        if set(request) != {'action'}:
            fail('invalid_request')
        if action == 'probe':
            return self.reply()
        if action == 'restore':
            return self.restore()
        fail('invalid_action')


class JsonLines:
    def __init__(self, input_fd, output):
        self.fd, self.output = input_fd, output
        self.buffer = bytearray()
        self.output_failed = False

    def read(self, deadline):
        while True:
            if time.time() >= deadline:
                fail('deadline_expired')
            newline = self.buffer.find(b'\n')
            if newline >= 0:
                if newline + 1 > LIMIT:
                    fail('request_too_large')
                raw = bytes(self.buffer[:newline])
                del self.buffer[:newline + 1]
                return decode(raw)
            if len(self.buffer) > LIMIT:
                fail('request_too_large')
            ready, _, _ = select.select([self.fd], [], [], min(0.5, max(0, deadline - time.time())))
            if not ready:
                continue
            part = os.read(self.fd, min(65536, LIMIT + 1 - len(self.buffer)))
            if not part:
                if self.buffer:
                    fail('incomplete_request')
                return None
            self.buffer.extend(part)

    def write(self, reply, deadline=None):
        if self.output_failed:
            fail('output_unavailable')
        raw = (json.dumps(reply, separators=(',', ':'), ensure_ascii=True) + '\n').encode()
        if len(raw) > LIMIT:
            fail('reply_too_large')
        end = min(time.time() + 25, deadline) if deadline is not None else time.time() + 25
        if time.time() >= end:
            fail('output_timeout')
        # StringIO is solely the nonblocking in-memory test transport. Production
        # bypasses TextIO buffering/flush, which can block after select reports ready.
        if isinstance(self.output, io.StringIO):
            self.output.write(raw.decode())
            return
        fd = self.output if isinstance(self.output, int) else self.output.fileno()
        blocking = os.get_blocking(fd)
        try:
            os.set_blocking(fd, False)
            pending = memoryview(raw)
            while pending:
                remaining = end - time.time()
                if remaining <= 0:
                    fail('output_timeout')
                _, ready, _ = select.select([], [fd], [], min(remaining, 0.5))
                if not ready:
                    continue
                try:
                    written = os.write(fd, pending[:8192])
                except BlockingIOError:
                    continue
                if written <= 0:
                    fail('output_closed')
                pending = pending[written:]
        except BaseException:
            # Never append an error JSON object to a partially delivered line.
            self.output_failed = True
            raise
        finally:
            os.set_blocking(fd, blocking)


def serve(channel, session, before_cleanup=None):
    error = None
    initial_deadline = time.time() + 25
    try:
        while True:
            request = channel.read(session.system.deadline or initial_deadline)
            if request is None:
                break
            response = session.dispatch(request)
            channel.write(response, deadline=session.system.deadline or initial_deadline)
    except Refusal as caught:
        error = str(caught)
    except BaseException:
        error = 'session_failed'
    finally:
        if before_cleanup is not None:
            before_cleanup()
        try:
            session.close()
        except BaseException:
            error = 'cleanup_failed'
    if error:
        try:
            channel.write({'ok': False, 'reason': error}, deadline=time.time() + 1)
        except BaseException:
            pass
    return 1 if error else 0


def main():
    session = Session()
    previous = {}

    def interrupted(_signum, _frame):
        # A second signal must not interrupt the own-file cleanup path.
        for sig in previous:
            signal.signal(sig, signal.SIG_IGN)
        fail('interrupted')

    for sig in (signal.SIGTERM, signal.SIGHUP, signal.SIGINT):
        previous[sig] = signal.signal(sig, interrupted)
    try:
        return serve(JsonLines(sys.stdin.fileno(), sys.stdout), session,
                     lambda: [signal.signal(sig, signal.SIG_IGN) for sig in previous])
    finally:
        for sig, handler in previous.items():
            signal.signal(sig, handler)


if __name__ == '__main__':
    try:
        exit_code = main()
    except BaseException:
        # Never expose raw exception details, argv or environments on stderr.
        exit_code = 1
    sys.exit(exit_code)
