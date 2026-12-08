import json
import os
import pathlib
import re
import shutil
import signal
import select
import sys
import subprocess
import tempfile
import time

# Only these audited entrypoints run; the similarly named product tools are live.
SUITES = [('air-trace', 55, 'all passed', 120),
          ('speaking-ab', 17, '0 failed', 120),
          ('vision-session', 19, '0 failed', 30)]
EXPECTED_NAMES = {
    "air-trace": [
        "dry run exits 0",
        "dry run runs nothing on the lamp",
        "dry run writes no case",
        "dry run names the recording",
        "a run exits 0 (the lamp's temp folder is removed)",
        "air_state.jsonl written",
        "voice_state.jsonl written",
        "the declaration comes first",
        "every line is a whole JSON line",
        "about 6 s of readings or more",
        "nothing else in the case folder",
        "clock set",
        "the marks are in",
        "the note is in",
        "PM2.5 before and after",
        "the verdict is left open",
        "the verdict's say is offered",
        "the lamp's temp folder is removed",
        "the recording is stopped",
        "only the side's commands ran on the lamp",
        "a log written",
        "the raw recording on the Mac is removed once the case is written",
        "a recorded case is kept (exit 3)",
        "and nothing ran on the lamp",
        "a placeholder is replaced",
        "its event line carried",
        "and no longer a placeholder",
        "no air/state reading exits 4",
        "and writes no case",
        "and removes the lamp's temp folder",
        "and stops the recording",
        "no Enter exits 5",
        "and writes no case",
        "and removes the lamp's temp folder",
        "and stops the recording",
        "an EVENT that is not a folder name exits 2",
        "another skill exits 2",
        "no raw recording is left by the runs that wrote nothing before it was stopped",
        "a dusty-air run exits 0 (the lamp's temp folder is removed)",
        "it records dusty-air's topics",
        "dusty-air's case holds its three topics",
        "the face is in",
        "the note is in",
        "dusty-air's line is offered, not smoky-air's",
        "and the lamp's temp folder is removed",
        "and the raw recording on the Mac",
        "a failed write exits nonzero (7)",
        "and writes no case",
        "and leaves no .part",
        "the raw recording is kept on the Mac",
        "and said where",
        "the lamp's copy is kept too",
        "and said where",
        "the recording is stopped",
        "nothing left in the lamp's temp"
    ],
    "speaking-ab": [
        "both runs go, off then on, and it ends",
        "on is the lamp's catalogue with the speaking section, off without",
        "each run swaps in the build and its catalogue by a runtime drop-in",
        "the drop-in runs the copied build, on off.json then on.json, with the unit's own options",
        "the counts: speaking steps, the base yaw range, each behaviour",
        "the voice's levels and Expression's offsets are counted",
        "at the end the drop-in is gone and Expression restarted on its own",
        "the lamp's own catalogue is never written",
        "--arms on runs only on, and restores",
        "--arms takes only off and on",
        "--levels-only runs with lamp-body down, Expression without --enable",
        "--levels-only says how the voice's last turns ended",
        "--levels-only counts each behaviour's starts and the voice against the scaled bars",
        "--levels-only Ctrl-C never touches lamp-body, and restores Expression",
        "lamp-voice down: refused before anything is said",
        "a --speaking file with no section is refused",
        "Ctrl-C: lamp-body gets SIGTERM, Expression is restored, no second run"
    ],
    "vision-session": [
        "start says the eyes are recording",
        "start writes the drop-in",
        "the drop-in clears the unit's ExecStart first",
        "the test build runs",
        "the session's own people",
        "the session's own who socket",
        "no known file",
        "the lamp's people untouched",
        "recording on, at the end",
        "the rest kept",
        "reloaded and restarted",
        "a second start is refused",
        "status counts the newest recording",
        "stop removes the drop-in",
        "stop says the product's eyes run",
        "stop warns of recordings left on the lamp",
        "stop warns of the session's face prints left",
        "nothing left, no warning",
        "a missing build is refused"
    ]
}


def check_log(name, count, terminal, path):
    lines = path.read_text().splitlines()
    passed = [m.group(1) for line in lines
              if (m := re.fullmatch(r'ok: (.+)', line))]
    assert len(passed) == count, (name, 'assertion count', len(passed), count)
    # Ordered names preserve air-trace's intentional repeated labels.
    assert passed == EXPECTED_NAMES[name], (name, 'assertion names/order changed')
    assert not any(re.match(r'^\s*FAIL\b', line, re.I) or
                   re.search(r'\b(?:skip(?:ped|ping)?|todo)\b', line, re.I)
                   for line in lines), (name, 'failure/skip notice')
    assert lines and lines[-1] == terminal, (name, 'missing terminal marker')
    assert lines.count(terminal) == 1, (name, 'duplicate terminal marker')
    return len(passed)


def check_report(results):
    assert [row['suite'] for row in results] == [row[0] for row in SUITES], 'suite report allowlist/order'
    for row, (name, count, terminal, seconds) in zip(results, SUITES):
        assert row['status'] == 'passed' and row['exit'] == 0, (name, 'failed report')
        assert row['named_assertions'] == row['expected'] == count, (name, 'report count')
        assert row['deadline_s'] == seconds and 0 <= row['elapsed_s'] < seconds + 10, (name, 'report duration')
        assert row['coverage'] == ('base only' if name == 'air-trace' else 'mock suite'), (name, 'coverage claim')


def check_guard(path):
    assert path.is_file() and path.stat().st_size == 0, 'external command canary fired/missing'


def exited(fd):
    poll = select.poll()
    poll.register(fd, select.POLLIN)
    return bool(poll.poll(0))


def session_handles(session):
    """Open stable process handles while the unreaped child pins its session ID."""
    assert session > 1 and session != os.getsid(0), 'refuse non-owned session'
    handles = []
    try:
        for entry in pathlib.Path('/proc').iterdir():
            if not entry.name.isdecimal():
                continue
            pid = int(entry.name)
            fd = None
            try:
                if os.getsid(pid) != session:
                    continue
                fd = os.pidfd_open(pid)
                # If the PID was recycled before open, reject the new generation.
                # Once opened, all signaling targets this handle, never the PID.
                if os.getsid(pid) == session and not exited(fd):
                    handles.append(fd)
                    fd = None
            except ProcessLookupError:
                pass
            finally:
                if fd is not None:
                    os.close(fd)
        return handles
    except BaseException:
        for fd in handles:
            os.close(fd)
        raise


def send_handles(handles, sig):
    errors = []
    for fd in handles:
        try:
            signal.pidfd_send_signal(fd, sig)
        except ProcessLookupError:
            pass
        except Exception as error:
            errors.append(error)
        finally:
            try:
                os.close(fd)
            except Exception as error:
                errors.append(error)
    if errors:
        raise ExceptionGroup('owned process signaling failed', errors)


def clean_session(session):
    # The caller has NOT reaped the session leader. Its numeric SID cannot be
    # assigned to a foreign session until cleanup and the final wait finish.
    send_handles(session_handles(session), signal.SIGTERM)
    time.sleep(0.2)
    deadline = time.monotonic() + 3
    while True:
        handles = session_handles(session)
        if not handles:
            return
        send_handles(handles, signal.SIGKILL)
        if time.monotonic() >= deadline:
            raise TimeoutError('owned processes still live after cleanup deadline')
        time.sleep(0.05)


def observe_child(pid, flags, deadline, cancelled):
    while True:
        if cancelled[0]:
            raise InterruptedError(f'runner cancelled by signal {cancelled[0]}')
        if time.monotonic() >= deadline:
            raise TimeoutError('suite deadline exceeded')
        status = os.waitid(os.P_PID, pid, flags | os.WNOHANG | os.WNOWAIT)
        if status is not None:
            return status
        time.sleep(0.01)


def run_suite(command, env, logfile, seconds, bash):
    # pidfd + waitid(WNOWAIT) are mandatory on this Linux-only CI lane. Never
    # substitute process-group signaling on hosts without these primitives.
    cancelled = [0]
    def cancel(signum, _frame):
        cancelled[0] = signum
    old_handlers = {sig: signal.getsignal(sig) for sig in (signal.SIGTERM, signal.SIGINT)}
    for sig in old_handlers:
        signal.signal(sig, cancel)
    p = None
    child_fd = None
    session = None
    failure = None
    cleanup_errors = []
    code = None
    try:
        with logfile.open('w') as output:
            deadline = time.monotonic() + seconds
            p = subprocess.Popen([bash, '-c', 'kill -STOP $$; exec "$@"', 'suite', *command],
                                 env=env, stdout=output, stderr=subprocess.STDOUT,
                                 start_new_session=True)
            child_fd = os.pidfd_open(p.pid)
            stopped = observe_child(p.pid, os.WSTOPPED | os.WEXITED,
                                    min(deadline, time.monotonic() + 5), cancelled)
            assert stopped.si_code == os.CLD_STOPPED, 'suite bootstrap did not stop'
            observed_session = os.getsid(p.pid)
            assert observed_session == p.pid, 'missing owned session'
            session = observed_session
            signal.pidfd_send_signal(child_fd, signal.SIGCONT)
            status = observe_child(p.pid, os.WEXITED, deadline, cancelled)
            code = status.si_status if status.si_code == os.CLD_EXITED else -status.si_status
            # No Popen.poll/wait here: cleanup needs the unreaped leader's SID.
    except BaseException as error:
        failure = error
    finally:
        try:
            if session is not None:
                try:
                    clean_session(session)
                except BaseException as error:
                    cleanup_errors.append(error)
        finally:
            # Enumeration/signaling failure must not skip own-child stop/reap.
            if p is not None:
                try:
                    if child_fd is not None:
                        signal.pidfd_send_signal(child_fd, signal.SIGKILL)
                    else:
                        p.kill()  # This direct child has never been reaped.
                except ProcessLookupError:
                    pass
                except BaseException as error:
                    cleanup_errors.append(error)
                try:
                    p.wait(timeout=2)
                except BaseException as error:
                    cleanup_errors.append(error)
            try:
                if child_fd is not None:
                    os.close(child_fd)
            except BaseException as error:
                cleanup_errors.append(error)
            finally:
                for sig, handler in old_handlers.items():
                    signal.signal(sig, handler)
    if failure is not None:
        if cleanup_errors:
            raise BaseExceptionGroup('suite and cleanup failed', [failure, *cleanup_errors])
        raise failure
    if cleanup_errors:
        raise BaseExceptionGroup('suite cleanup failed', cleanup_errors)
    if cancelled[0]:
        raise InterruptedError(f'runner cancelled by signal {cancelled[0]}')
    return code


def main():
    assert sys.platform == 'linux', 'pidfd cleanup requires Linux'
    assert all(hasattr(os, name) for name in ('pidfd_open', 'waitid', 'WNOWAIT')), 'missing process identity API'
    assert hasattr(signal, 'pidfd_send_signal'), 'missing pidfd signal API'
    assert signal.getsignal(signal.SIGCHLD) == signal.SIG_DFL, 'child reaping must remain owned'
    logs = pathlib.Path('mocked-control-logs').resolve()
    logs.mkdir(exist_ok=True)
    assert os.getuid() != 0, 'air-trace read-only-folder test requires non-root'
    # Resolve before installing guards. No inherited PATH enters a test process.
    required = '''bash sh python3 jq nice ps pgrep pkill shasum perl awk basename
    cat chmod cmp cp cut date dirname env find grep head install ls mkdir mktemp
    mv paste rm sed seq sleep sort tail tee tr uniq wc'''.split()
    commands = {name: shutil.which(name) for name in required}
    missing = [name for name, path in commands.items() if not path]
    (logs / 'dependencies.json').write_text(json.dumps(commands, indent=2) + '\n')
    assert not missing, ('missing mandatory dependencies', missing)
    (logs / 'versions.log').write_text('\n'.join(
        subprocess.check_output([commands[name], flag], text=True).strip()
        for name, flag in [('bash', '--version'), ('python3', '--version'), ('jq', '--version')]) + '\n')
    # A unique absolute root under RUNNER_TEMP, never a pre-existing HOME or /run.
    base = pathlib.Path(os.environ['RUNNER_TEMP']).resolve(strict=True)
    work = pathlib.Path(tempfile.mkdtemp(prefix='mocked-controls-', dir=base))
    bindir = work / 'bin'
    bindir.mkdir()
    for name, path in commands.items():
        (bindir / name).symlink_to(path)
    guard = logs / 'unexpected-commands.log'
    guard.write_text('')
    denied = '''ssh scp sshpass sftp rsync curl wget nc ncat netcat socat say afplay
    aplay arecord pw-play pw-record paplay parec spd-say piper ffmpeg ffplay
    systemctl systemd-run journalctl service sudo doas launchctl osascript
    lamp-bus lamp-skills lamp-voice-eval lamp-expression lamp-eyes lamp-body
    lamp-voice lamp-air lamp-keeper lamp-update cargo rustc make cmake ninja
    gh harness aws gcloud gsutil docker podman'''.split()
    for name in denied:
        p = bindir / name
        p.write_text('#!/bin/sh\nprintf "%s\\n" "$0" >> "$CONTROL_GUARD_LOG"\n'
                     'echo "Unexpected external command in offline tests" >&2\nexit 97\n')
        p.chmod(0o755)
    # All inherited live overrides, credentials, shell startup hooks and replay
    # binaries are absent. The suites create their own audited fakes before use.
    common = {'PATH': str(bindir), 'LANG': 'C', 'LC_ALL': 'C',
              'CONTROL_GUARD_LOG': str(guard), 'CARGO_NET_OFFLINE': 'true',
              'CARGO_BUILD_JOBS': '2', 'RAYON_NUM_THREADS': '2',
              'OMP_NUM_THREADS': '2', 'OPENBLAS_NUM_THREADS': '2',
              'MKL_NUM_THREADS': '2', 'VECLIB_MAXIMUM_THREADS': '2',
              'NUMEXPR_NUM_THREADS': '2'}
    (logs / 'scope.txt').write_text(
        'air-trace: 55 base shell checks only; optional LAMP_SKILLS Rust replay UNRUN.\n'
        'speaking-ab: 17; vision-session: 19. Synthetic fakes only.\n'
        'PATH guards are not a network/filesystem security sandbox.\n')
    results = []
    try:
        for name, count, terminal, seconds in SUITES:
            home, tmp = work / (name + '-home'), work / (name + '-tmp')
            home.mkdir(mode=0o700)
            tmp.mkdir(mode=0o700)
            assert home.is_relative_to(base) and tmp.is_relative_to(base)
            env = dict(common, HOME=str(home), TMPDIR=str(tmp))
            (logs / (name + '-environment.json')).write_text(json.dumps(env, indent=2) + '\n')
            command = [commands['nice'], '-n', '19', commands['bash'],
                       f'lampOS/tools/{name}-test.sh']
            start = time.monotonic()
            result = {'suite': name, 'command': command, 'deadline_s': seconds,
                      'expected': count, 'coverage': 'base only' if name == 'air-trace' else 'mock suite'}
            try:
                code = run_suite(command, env, logs / (name + '.log'), seconds,
                                 commands['bash'])
                result['exit'] = code
                check_guard(guard)  # Also reject a swallowed exit 97.
                assert code == 0, (name, 'nonzero suite exit', code)
                result['named_assertions'] = check_log(name, count, terminal, logs / (name + '.log'))
                result['status'] = 'passed'
            except Exception as error:
                result.update(status='failed', error=str(error))
                raise
            finally:
                result['elapsed_s'] = round(time.monotonic() - start, 2)
                results.append(result)
                (logs / 'summary.json').write_text(json.dumps(results, indent=2) + '\n')
                print(json.dumps(result), flush=True)
        check_guard(guard)
        check_report(json.loads((logs / 'summary.json').read_text()))
    finally:
        shutil.rmtree(work)


if __name__ == '__main__':
    main()
