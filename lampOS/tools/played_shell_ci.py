"""Six frozen played shell fixtures; execution is Linux-only, isolated per suite."""
import argparse
from contextlib import contextmanager
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import pwd
import re
import shutil
import signal
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
PARENT_SHA256 = '47e17e09f6df2a0b5707df6808d28cab0735119079eb959ea7f30ec60199baf0'
PARENT_REVISION = '17c00fededd953b6a6c30b031db6cbc1baf5a92e'
SOURCE_REVISION = '7c9b0e9fde2bdcaad0c341d35c7c73d976b2036e'
REQUIRED = '''bash sh zsh python3 nice awk basename cat chmod chown cksum cmp cp cut
 date dirname env find grep head hostname id install ls mkdir mktemp mv paste perl
 rm sed seq shasum sleep sort stat tail tee touch tr uniq wc'''.split()
DENIED = '''ssh scp sshpass sftp rsync curl wget nc ncat netcat socat say afplay
 aplay arecord pw-play pw-record paplay parec spd-say piper ffmpeg ffplay
 systemctl systemd-run journalctl service sudo doas launchctl osascript screencapture
 lamp-bus lamp-skills lamp-voice-eval lamp-expression lamp-eyes lamp-body lamp-voice
 lamp-air lamp-keeper lamp-update cargo rustc make cmake ninja gh harness aws gcloud
 gsutil docker podman tar xargs killall setsid unshare mount bwrap'''.split()
POOLS = ('CARGO_BUILD_JOBS', 'RAYON_NUM_THREADS', 'OMP_NUM_THREADS',
         'OPENBLAS_NUM_THREADS', 'MKL_NUM_THREADS', 'VECLIB_MAXIMUM_THREADS',
         'NUMEXPR_NUM_THREADS')
INPUTS = ('played_shell_ci.py', 'played_ci_gate.py', 'played_ci_policy.py',
          'played_ci_sources.json', 'mocked_controls_ci.py', 'played_ci_native_probe.py')


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha(path):
    require(path.is_file() and not path.is_symlink(), 'nonregular input: ' + str(path))
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_parent():
    path = HERE / 'mocked_controls_ci.py'
    require(sha(path) == PARENT_SHA256, 'parent lifecycle differs from reviewed ' + PARENT_REVISION)
    return load_module('played_parent', path)


def prerequisites():
    require(__debug__, 'optimized Python disables parent assertions')
    require(sys.platform == 'linux', 'Linux required; no portability fallback')
    require(sys.version_info >= (3, 12), 'Python 3.12 or newer required')
    require(all(hasattr(os, n) for n in ('pidfd_open', 'waitid', 'WNOWAIT',
                                       'sched_getaffinity', 'sched_setaffinity')), 'missing Linux APIs')
    require(hasattr(signal, 'pidfd_send_signal'), 'missing pidfd signal API')
    require(signal.getsignal(signal.SIGCHLD) == signal.SIG_DFL, 'SIGCHLD must remain owned')
    require(os.getuid() != 0, 'non-root user required')
    require(os.getpriority(os.PRIO_PROCESS, 0) == 19, 'start runner with nice -n 19')
    cpus = sorted(os.sched_getaffinity(0))[:2]
    require(bool(cpus), 'no CPUs available')
    os.sched_setaffinity(0, cpus)
    require(len(os.sched_getaffinity(0)) <= 2, 'CPU affinity policy failed')
    commands = {name: shutil.which(name, path='/usr/bin:/bin') for name in REQUIRED + ['bwrap']}
    require(all(commands.values()), 'missing required tools: ' + ', '.join(n for n, p in commands.items() if not p))
    # Only merged-/usr Linux hosts are supported. No host /etc, /home, /run,
    # /var, /opt, /usr/local, system bus or audio-device mount enters a suite.
    for alias, target in (('/bin', '/usr/bin'), ('/lib', '/usr/lib')):
        require(Path(alias).resolve() == Path(target).resolve(), 'merged /usr required: ' + alias)
    for library in ('/usr/share/perl', '/usr/share/perl5'):
        require(Path(library).is_dir(), 'missing Perl library: ' + library)
    return {name: str(Path(path).resolve(strict=True)) for name, path in commands.items()}


def source_hashes(root, manifest):
    root = root.resolve(strict=True)
    require(manifest['revision'] == SOURCE_REVISION, 'wrong audited source revision')
    hashes = {}
    for row in manifest['files']:
        rel = Path(row['path'])
        require(not rel.is_absolute() and '..' not in rel.parts, 'invalid source path')
        path = root / rel
        require(path.resolve().is_relative_to(root.resolve()), 'source escaped root')
        require(all(not (root / Path(*rel.parts[:i])).is_symlink() for i in range(1, len(rel.parts) + 1)), 'source symlink')
        require(sha(path) == row['sha256'], 'source requires review: ' + str(rel))
        require(path.stat().st_mode & 0o777 == int(row['mode'], 8) & 0o777, 'source mode changed: ' + str(rel))
        hashes[str(rel)] = row['sha256']
    require(len(hashes) == len(manifest['files']) == 18, 'source closure cardinality')
    return hashes


def suite_environment(name):
    return dict({key: '2' for key in POOLS}, PATH='/usr/bin', HOME='/home/fixture',
                TMPDIR='/tmp/played-' + name, LANG='C', LC_ALL='C', TZ='UTC',
                ZSH='/usr/bin/zsh', PLAYED_CI_SUITE=name, CARGO_NET_OFFLINE='true')


def sandbox_command(name, commands, source, policy, deny, calls, identity):
    require(name in ('addon-say', 'cut-in-keeps', 'desk-kit', 'full-look-row', 'stand-in', 'stop-lines'), 'suite allowlist')
    # Fresh mount, PID, mandatory user, IPC, UTS and network namespaces. No
    # --new-session: the reviewed parent owns the outer unreaped leader's SID.
    argv = [commands['bwrap'], '--unshare-user', '--unshare-ipc', '--unshare-pid',
            '--unshare-net', '--unshare-uts', '--die-with-parent', '--cap-drop', 'ALL',
            '--uid', str(os.getuid()), '--gid', str(os.getgid()), '--hostname', 'played-ci',
            '--clearenv', '--proc', '/proc', '--dev', '/dev', '--tmpfs', '/tmp',
            '--dir', '/tmp/played-' + name, '--tmpfs', '/home', '--dir', '/home/fixture', '--dir', '/run',
            '--dir', '/usr/bin', '--dir', '/etc', '--dir', '/policy',
            '--symlink', 'usr/bin', '/bin', '--symlink', 'usr/lib', '/lib',
            '--ro-bind', '/usr/lib', '/usr/lib', '--ro-bind', str(source), '/src',
            '--ro-bind', str(identity / 'passwd'), '/etc/passwd',
            '--ro-bind', str(identity / 'group'), '/etc/group',
            '--ro-bind', str(identity / 'nsswitch.conf'), '/etc/nsswitch.conf',
            '--bind', str(deny), '/policy/deny.log', '--bind', str(calls), '/policy/process.log']
    if Path('/usr/lib64').exists():
        argv += ['--ro-bind', '/usr/lib64', '/usr/lib64', '--symlink', 'usr/lib64', '/lib64']
    # shasum's Perl standard modules, without the rest of host /usr/share.
    for library in ('/usr/share/perl', '/usr/share/perl5'):
        argv += ['--ro-bind', library, library]
    for tool in REQUIRED:
        argv += ['--ro-bind', commands[tool], '/usr/bin/' + tool]
    # Absolute /usr/bin/ssh, say, afplay, osascript also hit these canaries.
    # Native pgrep/pkill are never mounted at any path.
    for tool in DENIED + ['pgrep', 'pkill']:
        argv += ['--ro-bind', str(policy), '/usr/bin/' + tool]
    for key, value in suite_environment(name).items():
        argv += ['--setenv', key, value]
    return argv + ['--remount-ro', '/', '--chdir', '/tmp', '--', '/usr/bin/nice', '-n', '19',
                   '/usr/bin/bash', '/src/lampOS/tools/played/' + name + '-test.sh']


def fixture_identity(name, text, user):
    if name != 'stand-in':
        return user, '/tmp/played-' + name
    match = re.search(r"^ok   11\. PLAYED_REMOTE='(/tmp/played-stand-in/tmp\.[A-Za-z0-9]+)/played stand-in' is refused before anything is armed or written$", text, re.M)
    require(match is not None, 'stand-in fixture root not observable')
    return user, match.group(1)


@contextmanager
def null_stdin():
    # The unchanged parent helper inherits fd 0. This standalone sequential
    # runner gives its bwrap child /dev/null, and restores our fd even on error.
    saved = os.dup(0)
    try:
        with open(os.devnull, 'rb') as stream:
            os.dup2(stream.fileno(), 0)
            yield
    finally:
        try:
            os.dup2(saved, 0)
        finally:
            os.close(saved)


def write_json(path, value):
    path.write_text(json.dumps(value, indent=2, allow_nan=False) + '\n')


def run(root, evidence, revision, run_id, attempt):
    # Preconditions run before any child process is created, including bwrap.
    commands = prerequisites()
    parent = load_parent()
    gate = load_module('played_gate', HERE / 'played_ci_gate.py')
    policy = load_module('played_policy', HERE / 'played_ci_policy.py')
    require(re.fullmatch('[0-9a-f]{40}', revision) is not None, 'invalid checkout revision')
    require(run_id.isdecimal() and attempt.isdecimal(), 'invalid run identity')
    manifest = json.loads((HERE / 'played_ci_sources.json').read_text())
    before = source_hashes(root, manifest)
    inputs = {name: sha(HERE / name) for name in INPUTS}
    evidence.mkdir(mode=0o700)  # Existing/stale evidence is never reused.
    write_json(evidence / 'dependencies.json', commands)
    receipt = dict(schema=1, revision=revision, run_id=run_id, run_attempt=attempt,
                   execution_policy='played-linux-v1', platform='linux', source_unchanged=False,
                   source_before=before, source_after={}, runner_inputs=inputs,
                   parent_revision=PARENT_REVISION, suites=[])
    write_json(evidence / 'execution.json', receipt)
    (evidence / 'deny.log').write_text('')
    # Source copy is readonly in each namespace; host receipts/logs are not
    # mounted. Only the two per-suite canary files are writable host bindings.
    with tempfile.TemporaryDirectory(prefix='played-ci-') as tmp:
        work = Path(tmp)
        source = work / 'source'
        for row in manifest['files']:
            dest = source / row['path']
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(root / row['path'], dest)
        source_hashes(source, manifest)
        user = pwd.getpwuid(os.getuid()).pw_name
        gate.expected_lines('stand-in', user)
        identity = work / 'identity'
        identity.mkdir()
        (identity / 'passwd').write_text(f'{user}:x:{os.getuid()}:{os.getgid()}::/home/fixture:/bin/sh\n')
        (identity / 'group').write_text(f'fixture:x:{os.getgid()}:\n')
        (identity / 'nsswitch.conf').write_text('passwd: files\ngroup: files\nhosts: files\n')
        try:
            for name in gate.NAMES:
                logfile = evidence / (name + '.log')
                deny, calls = (evidence / (name + suffix) for suffix in ('.deny.log', '.process.log'))
                deny.write_text(''); calls.write_text('')
                command = sandbox_command(name, commands, source, HERE / 'played_ci_policy.py', deny, calls, identity)
                write_json(evidence / (name + '.command.json'), command)
                row = dict(name=name, executed=False, exit_code=None, timed_out=False, cleanup_ok=False,
                           elapsed_s=0, nice=19, pools=2, fixture_user=user,
                           fixture_root='/tmp/played-' + name, log_sha256=None)
                start = time.monotonic()
                try:
                    row['executed'] = True
                    with null_stdin():
                        row['exit_code'] = parent.run_suite(command, {'LANG': 'C', 'LC_ALL': 'C'}, logfile, 180, commands['bash'])
                    # Returning is the parent's contract for completed cleanup/reap;
                    # every exception leaves cleanup_ok false and fails the lane.
                    row['cleanup_ok'] = True
                    require(row['exit_code'] == 0, name + ': nonzero suite exit')
                    require(deny.read_bytes() == b'', name + ': denied external command')
                    policy.check_calls(name, calls.read_text())
                    text = logfile.read_text()
                    row['fixture_user'], row['fixture_root'] = fixture_identity(name, text, user)
                    gate.check_log(name, text, row['fixture_user'], row['fixture_root'])
                except BaseException as error:
                    row['timed_out'] = contains_timeout(error)
                    row['error'] = str(error)
                    raise
                finally:
                    row['elapsed_s'] = time.monotonic() - start
                    if logfile.is_file():
                        row['log_sha256'] = sha(logfile)
                    receipt['suites'].append(row)
                    write_json(evidence / 'execution.json', receipt)
        finally:
            # Source checks run on failure too; missing/mutated files cannot
            # become a successful receipt. No process cleanup is implemented here.
            after = source_hashes(root, manifest)
            source_hashes(source, manifest)
            require(inputs == {name: sha(HERE / name) for name in INPUTS}, 'runner inputs changed')
            receipt.update(source_after=after, source_unchanged=before == after)
            (evidence / 'deny.log').write_bytes(b''.join(p.read_bytes() for p in sorted(evidence.glob('*.deny.log'))))
            write_json(evidence / 'execution.json', receipt)
    result = gate.verify(str(evidence), revision, run_id, attempt)
    write_json(evidence / 'verified.json', result)
    print(json.dumps(result))


def contains_timeout(error):
    return isinstance(error, TimeoutError) or (isinstance(error, BaseExceptionGroup)
                                             and any(contains_timeout(e) for e in error.exceptions))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--evidence', type=Path, required=True)
    parser.add_argument('--revision', required=True)
    parser.add_argument('--run-id', required=True)
    parser.add_argument('--attempt', required=True)
    args = parser.parse_args()
    run(args.root.resolve(strict=True), args.evidence.resolve(), args.revision, args.run_id, args.attempt)


if __name__ == '__main__':
    main()
