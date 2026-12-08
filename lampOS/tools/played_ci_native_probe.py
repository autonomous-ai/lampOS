"""Linux-only preflight: selected native observations, never fixture qualification."""
import argparse
import errno
import hashlib
import re
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import signal
import stat
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
NAMESPACES = ('user', 'pid', 'net', 'ipc', 'uts', 'mnt')
CAPS = ('CapInh', 'CapPrm', 'CapEff', 'CapBnd', 'CapAmb')
TOOLS = ('ssh', 'say', 'afplay', 'osascript', 'systemctl', 'pgrep', 'pkill')
MODES = ('normal', 'failure', 'timeout', 'injected-cancel', 'missing-bind')
# No sockets, devices or live command tools are opened by this diagnostic payload.
# The execed child reports its own identity/caps before sleeping at the barrier.
CHILD = r'''
import json,os,time
from pathlib import Path
status=dict(line.split(':',1) for line in Path('/proc/self/status').read_text().splitlines() if ':' in line)
print(json.dumps({'pid':os.getpid(),'status':status}),flush=True)
time.sleep(90)
'''
PAYLOAD = r'''
import errno,hashlib,json,os,stat,subprocess,sys,time
from pathlib import Path
wanted=json.loads(sys.argv[1]);mode=sys.argv[2]
# First instruction with a durable effect: absent on genuine setup refusal.
Path('/policy/process.log').write_text('entered')
seen={k:os.readlink('/proc/self/ns/'+k) for k in wanted['namespaces']}
assert all(seen[k]!=v for k,v in wanted['namespaces'].items()),seen
status=dict(line.split(':',1) for line in Path('/proc/self/status').read_text().splitlines() if ':' in line)
def identity(value):
    assert [int(v) for v in value['Uid'].split()]==[wanted['uid']]*4,value['Uid']
    assert [int(v) for v in value['Gid'].split()]==[wanted['gid']]*4,value['Gid']
    for key in wanted['caps']:
        assert int(value[key],16)==0,(key,value[key])
    assert value['NoNewPrivs'].strip()=='1'
identity(status)
assert wanted['uid']!=0
assert os.getpriority(os.PRIO_PROCESS,0)==19
assert 0<len(os.sched_getaffinity(0))<=2
assert dict(os.environ)==wanted['environment'],dict(os.environ)
assert os.fstat(0).st_rdev==os.stat('/dev/null').st_rdev and stat.S_ISCHR(os.fstat(0).st_mode)
assert os.uname().nodename=='played-ci'
for path in ('/dev/snd','/dev/video0','/run/systemd','/run/dbus','/home/runner','/var','/opt','/usr/local'):
    assert not Path(path).exists(),path
assert sorted(p.name for p in Path('/etc').iterdir())==['group','nsswitch.conf','passwd']
assert sorted(p.name for p in Path('/home').iterdir())==['fixture']
assert not list(Path('/run').iterdir())
mountinfo=Path('/proc/self/mountinfo').read_text()
mounts={}
for line in mountinfo.splitlines():
    before,after=line.split(' - ',1);fields=before.split()
    mounts[fields[4]]={'options':fields[5].split(','),'fstype':after.split()[0]}
for path in ['/']+wanted['readonly']:
    assert 'ro' in mounts[path]['options'],(path,mounts.get(path))
for path,kind in (('/proc','proc'),('/dev','tmpfs'),('/tmp','tmpfs'),('/home','tmpfs')):
    assert mounts[path]['fstype']==kind,(path,mounts.get(path))
    assert 'rw' in mounts[path]['options'],(path,mounts[path])
for path in ('/policy/deny.log','/policy/process.log'):
    assert 'rw' in mounts[path]['options'],(path,mounts.get(path))
for path,flags in (('/src/write-refused',os.O_CREAT|os.O_EXCL|os.O_WRONLY),
                   ('/root-write-refused',os.O_CREAT|os.O_EXCL|os.O_WRONLY),
                   ('/src/sentinel.txt',os.O_WRONLY),('/usr/bin/python3',os.O_WRONLY),
                   ('/etc/passwd',os.O_WRONLY)):
    try:
        fd=os.open(path,flags,0o600)
    except OSError as error:
        # DAC may deny root-owned files before the read-only mount check.
        # Their mountinfo must independently be ro; owned source probes
        # still require EROFS rather than accepting a permissions accident.
        allowed={errno.EROFS,errno.EACCES} if path in ('/usr/bin/python3','/etc/passwd') else {errno.EROFS}
        assert error.errno in allowed,(path,error)
    else:
        os.close(fd)
        raise AssertionError('write open accepted: '+path)
assert hashlib.sha256(Path('/src/sentinel.txt').read_bytes()).hexdigest()==wanted['source_sha256']
interfaces=[line.split(':',1)[0].strip() for line in Path('/proc/net/dev').read_text().splitlines() if ':' in line]
assert interfaces==['lo'],interfaces
routes4=Path('/proc/net/route').read_text()
for line in routes4.splitlines()[1:]:
    fields=line.split()
    assert fields[0]=='lo' and fields[1]!='00000000',line
routes6=Path('/proc/net/ipv6_route').read_text()
for line in routes6.splitlines():
    fields=line.split()
    # Linux includes inactive reject/default entries; preserve them as evidence.
    if int(fields[8],16)&1:
        assert fields[-1]=='lo' and not (fields[0]=='0'*32 and fields[1]=='00'),line
for tool in wanted['tools']:
    assert hashlib.sha256(Path('/usr/bin/'+tool).read_bytes()).hexdigest()==wanted['policy_sha256']
    result=subprocess.run(['/usr/bin/'+tool,'native-boundary-probe'],stdin=subprocess.DEVNULL,timeout=2)
    assert result.returncode==97,(tool,result.returncode)
child=subprocess.Popen(['/usr/bin/python3','-B','-I','-c',wanted['child']],stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,text=True)
child_ready=json.loads(child.stdout.readline())
assert child_ready['pid']==child.pid
identity(child_ready['status'])
end=time.monotonic()+2
while not Path('/proc/'+str(child.pid)+'/status').read_text().split('State:',1)[1].lstrip().startswith('S'):
    assert time.monotonic()<end,'child did not sleep'
    time.sleep(.01)
print(json.dumps({'ready':True,'pid':os.getpid(),'child_namespace_pid':child.pid,
    'namespaces':seen,'status':status,'uid_map':Path('/proc/self/uid_map').read_text(),
    'gid_map':Path('/proc/self/gid_map').read_text(),'groups':os.getgroups(),
    'mountinfo':mountinfo,'interfaces':interfaces,'routes4':routes4,'routes6':routes6,
    'nice':os.getpriority(os.PRIO_PROCESS,0),'affinity':sorted(os.sched_getaffinity(0)),
    'child':child_ready}),flush=True)
end=time.monotonic()+20
while Path('/policy/process.log').read_text()!='release':
    assert time.monotonic()<end,'release barrier expired'
    time.sleep(.01)
if mode=='normal': sys.exit(0)
if mode=='failure': sys.exit(17)
time.sleep(90)
'''


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def load_runner():
    spec = importlib.util.spec_from_file_location('played_runner', HERE / 'played_shell_ci.py')
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def fields(text):
    return {k: v.strip() for line in text.splitlines() if ':' in line
            for k, v in [line.split(':', 1)]}


def optional_read(path):
    try:
        return {'value': Path(path).read_text()}
    except OSError as error:
        return {'unavailable': str(error)}


def diagnostic(argv):
    try:
        result = subprocess.run(argv, stdin=subprocess.DEVNULL, capture_output=True,
                                text=True, timeout=5, env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'})
        return {'argv': argv, 'exit': result.returncode,
                'stdout': result.stdout[-65536:], 'stderr': result.stderr[-65536:]}
    except (OSError, subprocess.TimeoutExpired) as error:
        return {'argv': argv, 'unavailable': str(error)}


def policy_evidence():
    paths = ['/proc/self/status', '/proc/self/attr/current', '/proc/self/uid_map',
             '/proc/self/gid_map', '/sys/module/apparmor/parameters/enabled',
             '/sys/kernel/security/lsm', '/sys/kernel/security/apparmor/profiles',
             '/proc/sys/kernel/unprivileged_userns_clone',
             '/proc/sys/kernel/apparmor_restrict_unprivileged_userns',
             '/proc/sys/kernel/apparmor_restrict_unprivileged_unconfined',
             '/proc/sys/kernel/unprivileged_bpf_disabled', '/proc/sys/kernel/dmesg_restrict']
    paths += [str(p) for p in sorted(Path('/proc/sys/user').glob('max_*_namespaces'))]
    return {path: optional_read(path) for path in paths}


def provenance(runner):
    bwrap = Path('/usr/bin/bwrap')
    try:
        info = bwrap.stat()
        binary = {'sha256': runner.sha(bwrap), 'mode': oct(stat.S_IMODE(info.st_mode)),
                  'uid': info.st_uid, 'gid': info.st_gid}
        try:
            binary['security.capability'] = os.getxattr(bwrap, 'security.capability').hex()
        except OSError as error:
            if error.errno == errno.ENODATA:
                binary['security.capability'] = None
            else:
                binary['security.capability_unavailable'] = str(error)
    except (OSError, ValueError) as error:
        binary = {'unavailable': str(error)}
    return {'started_utc': datetime.now(timezone.utc).isoformat(),
            'checkout': diagnostic(['/usr/bin/git', '-C', str(HERE.parents[1]), 'rev-parse', 'HEAD']),
            'run': {key: os.environ.get(key) for key in
                    ('GITHUB_RUN_ID', 'GITHUB_RUN_ATTEMPT', 'GITHUB_SHA', 'ImageOS', 'ImageVersion', 'RUNNER_OS', 'RUNNER_ARCH')},
            'outer_python': {'executable': sys.executable, 'version': sys.version},
            'os_release': optional_read('/etc/os-release'), 'uname': list(os.uname()),
            'ids': {'uid': os.getresuid(), 'gid': os.getresgid(), 'groups': os.getgroups(),
                    'pid': os.getpid(), 'ppid': os.getppid(), 'sid': os.getsid(0)},
            'namespaces': {k: os.readlink('/proc/self/ns/' + k) for k in NAMESPACES},
            'inputs': {name: runner.sha(HERE / name) for name in runner.INPUTS},
            'workflow_sha256': runner.sha(HERE.parents[1] / '.github/workflows/lampos-played-shell.yml'),
            'payload_sha256': hashlib.sha256(PAYLOAD.encode()).hexdigest(),
            'bwrap': binary, 'policy': policy_evidence(),
            'bwrap_version': diagnostic(['/usr/bin/bwrap', '--version']),
            'sandbox_python': diagnostic(['/usr/bin/python3', '--version']),
            'packages': diagnostic(['/usr/bin/dpkg-query', '-W', '-f=${Package} ${Version} ${Architecture}\n',
                                    'bubblewrap', 'libc6', 'python3', 'apparmor']),
            'kernel_messages_before': diagnostic(['/usr/bin/dmesg', '--level=err,warn'])}


def runtime_evidence(commands):
    return {'dependencies': commands,
            'bwrap_help': diagnostic([commands['bwrap'], '--help']),
            'sandbox_python': diagnostic([commands['python3'], '--version'])}


def check_runtime(runtime):
    help_result = runtime['bwrap_help']
    require(help_result.get('exit') == 0, 'bwrap help unavailable')
    advertised = set(re.findall(r'--[a-z][a-z-]+', help_result['stdout'] + help_result['stderr']))
    required = {'--unshare-user', '--unshare-ipc', '--unshare-pid', '--unshare-net',
                '--unshare-uts', '--die-with-parent', '--cap-drop', '--uid', '--gid',
                '--hostname', '--clearenv', '--proc', '--dev', '--tmpfs', '--dir',
                '--symlink', '--ro-bind', '--bind', '--setenv', '--remount-ro', '--chdir'}
    require(required <= advertised, 'bwrap lacks required flags: ' + ', '.join(sorted(required-advertised)))
    version = runtime['sandbox_python']
    match = re.fullmatch(r'Python (\d+)\.(\d+)\.(\d+)\s*', version.get('stdout', ''))
    require(version.get('exit') == 0 and match is not None and
            tuple(map(int, match.groups())) >= (3, 10, 0), 'sandbox Python >=3.10 required')


def probe_command(command, wanted, mode, missing):
    cut = command.index('--')
    # Preserve every namespace/mount/environment option and the fixed nice prefix.
    require(command[cut+1:cut+4] == ['/usr/bin/nice', '-n', '19'], 'launch prefix drift')
    wanted = dict(wanted, readonly=[command[i+2] for i in range(cut) if command[i] == '--ro-bind'])
    result = command[:cut+4] + ['/usr/bin/python3', '-B', '-I', '-c', PAYLOAD, json.dumps(wanted), mode]
    if mode == 'missing-bind':
        indexes = [i for i in range(cut) if result[i] == '--ro-bind' and result[i+2] == '/src']
        require(len(indexes) == 1, 'source binding drift')
        result[indexes[0]+1] = str(missing)
    return result


def select_roles(rows, ready, uid, gid):
    """No process count or host/namespace numeric PID equivalence assumption."""
    selected = {}
    targets = {'init': 1, 'payload': ready['pid'], 'sleeping_child': ready['child_namespace_pid']}
    require(len(set(targets.values())) == 3, 'distinct namespace process identities required')
    for role, inner_pid in targets.items():
        matches = [r for r in rows if r['pid_namespace'] == ready['namespaces']['pid']
                   and len(r['nspid']) >= 2 and r['nspid'][-1] == inner_pid]
        require(len(matches) == 1, 'missing/ambiguous exact namespace identity: ' + role)
        row = matches[0]
        require(row['nspid'][0] == row['host_pid'], 'host NSpid mismatch')
        if role != 'init':
            require([int(v) for v in row['status']['Uid'].split()] == [uid]*4 and uid != 0,
                    'host payload/child uid mismatch')
            require([int(v) for v in row['status']['Gid'].split()] == [gid]*4,
                    'host payload/child gid mismatch')
        if role == 'sleeping_child':
            require(row['status']['State'].startswith('S'), 'identified child is not sleeping')
        selected[role] = row
    return selected


def capture_roles(parent, held, ready, uid, gid):
    rows = {}
    for fd in held:
        if parent.exited(fd):
            continue
        pid = int(fields(Path(f'/proc/self/fdinfo/{fd}').read_text())['Pid'])
        try:
            path = Path('/proc') / str(pid)
            status = fields((path / 'status').read_text())
            row = {'host_pid': pid, 'pid_namespace': os.readlink(path / 'ns/pid'),
                   'nspid': [int(v) for v in status['NSpid'].split()], 'status': status,
                   'uid_map': (path / 'uid_map').read_text(), 'gid_map': (path / 'gid_map').read_text()}
        except FileNotFoundError:
            continue
        # A stable handle plus live-before/live-after rejects a recycled PID read.
        if not parent.exited(fd):
            rows[pid] = row
    return select_roles(list(rows.values()), ready, uid, gid)


def setup_error(text):
    if 'loopback: Failed RTM_NEWADDR' in text:
        return ('Native sandbox setup failed before payload readiness (loopback RTM_NEWADDR). '
                'Ubuntu AppArmor user-namespace capability restrictions are a candidate; '
                'inspect native provenance/audit evidence. No fixture was started and no '
                'host execution or reduced-isolation retry was attempted.')
    return 'Native payload did not reach readiness; inspect its log. No fixture or fallback was started.'


def check_outcome(mode, code, caught, ready, calls, deny, log, missing):
    if mode == 'missing-bind':
        require(caught is None and type(code) is int and code != 0, 'missing bind did not refuse')
        require(not ready and calls == '' and deny == '', 'refusal entered payload')
        require(str(missing) in log and 'No such file or directory' in log,
                'refusal not attributable to required missing bind')
        return
    require(len(ready) == 1, 'no native child evidence')
    expected = {'normal': (0, None), 'failure': (17, None),
                'timeout': (None, 'TimeoutError'), 'injected-cancel': (None, 'InterruptedError')}
    require((code, caught) == expected[mode], 'native terminal outcome mismatch')
    require(calls == 'release', 'barrier was not released')
    require([json.loads(line) for line in deny.splitlines()] ==
            [{'tool': tool, 'args': ['native-boundary-probe']} for tool in TOOLS],
            'absolute-command denial evidence mismatch')


def run_case(runner, parent, commands, evidence, source, identity, wanted, mode):
    log = evidence / (mode + '.log')
    deny, calls = (evidence / (mode + suffix) for suffix in ('.deny.log', '.process.log'))
    deny.write_text(''); calls.write_text('')
    missing = source.parent / 'deliberately-absent-source'
    require(not missing.exists(), 'refusal path unexpectedly exists')
    command = probe_command(runner.sandbox_command('addon-say', commands, source,
                HERE / 'played_ci_policy.py', deny, calls, identity), wanted, mode, missing)
    runner.write_json(evidence / (mode + '.command.json'), command)
    original_observe = parent.observe_child
    held, ready, leaders = [], [], []
    row = {'mode': mode, 'qualified': False, 'ready_reached': False, 'barrier_released': False,
           'external_signal_tested': False, 'cleanup_returned': False}
    def observe(pid, flags, deadline, cancelled):
        if flags & os.WEXITED and not flags & os.WSTOPPED:
            leaders.append(pid)
            row['leader_host_pid'] = pid
            # Keep the leader's own stable handle even for pre-payload refusal.
            held.append(os.pidfd_open(pid))
            if mode != 'missing-bind':
                limit = min(deadline, time.monotonic() + 20)
                while time.monotonic() < limit:
                    text = log.read_text()
                    if text.startswith('{') and text.endswith('\n'):
                        ready.append(json.loads(text))
                        require(ready[0].get('ready') is True, 'invalid readiness record')
                        row['ready_reached'] = True
                        held.extend(parent.session_handles(pid))
                        row['roles'] = capture_roles(parent, held, ready[0], wanted['uid'], wanted['gid'])
                        # Slow readiness cannot count as the intended post-release timeout.
                        require(deadline - time.monotonic() >= 3, 'insufficient time after readiness')
                        calls.write_text('release')
                        row['barrier_released'] = True
                        if mode == 'injected-cancel':
                            cancelled[0] = signal.SIGTERM
                        break
                    terminal = os.waitid(os.P_PID, pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
                    if terminal is not None:
                        raise ValueError(setup_error(text))
                    time.sleep(.01)
                require(len(ready) == 1, 'native ready barrier absent')
        return original_observe(pid, flags, deadline, cancelled)
    parent.observe_child = observe
    try:
        caught, code = None, None
        try:
            with runner.null_stdin():
                code = parent.run_suite(command, {'LANG': 'C', 'LC_ALL': 'C',
                            'PLAYED_HOST_SECRET': 'must-not-enter'}, log, 30, commands['bash'])
        except (TimeoutError, InterruptedError) as error:
            caught = type(error).__name__
        # Parent exceptions containing cleanup errors are not caught as successes.
        row['cleanup_returned'] = True
        require(bool(held) and all(parent.exited(fd) for fd in held), 'captured owned process still live')
        require(len(leaders) == 1, 'leader observation missing')
        try:
            os.waitid(os.P_PID, leaders[0], os.WEXITED | os.WNOHANG | os.WNOWAIT)
        except ChildProcessError:
            row['leader_reaped'] = True
        else:
            raise ValueError('leader not reaped')
        check_outcome(mode, code, caught, ready, calls.read_text(), deny.read_text(), log.read_text(), missing)
        row.update(qualified=True, exit_code=code, exception=caught,
                   captured_owned_handles=len(held), all_captured_exited=True,
                   payload=ready[0] if ready else None)
    except BaseException as error:
        row['error'] = str(error)
        raise
    finally:
        parent.observe_child = original_observe
        for fd in held:
            os.close(fd)
        runner.write_json(evidence / (mode + '.json'), row)
    return row


def run(evidence):
    # Never invoke native process/cleanup APIs on a Mac, even for diagnostics.
    require(sys.platform == 'linux', 'Linux required; no native Mac probe')
    runner = load_runner()
    evidence.mkdir(mode=0o700)  # Fresh and separate from the six-suite evidence.
    report = {'schema': 1, 'qualified': False, 'cases': [],
              'scope': 'selected namespace/mount/identity/route and lifecycle observations',
              'limitations': ['no external signal delivery test; cancellation state injected',
                              'missing-bind refusal only; no forced namespace syscall denial',
                              'no socket reachability, IPC canary, FD or device inventory test',
                              'not broad confinement or six-fixture success']}
    runner.write_json(evidence / 'native.json', report)
    try:
        host = provenance(runner)
        runner.write_json(evidence / 'provenance.json', host)
        binary = host['bwrap']
        require('mode' in binary and not int(binary['mode'], 8) & 0o6000,
                'setuid/setgid or uninspectable bwrap is not supported')
        require('security.capability' in binary and binary['security.capability'] is None,
                'bwrap file capabilities present/unknown; require observed absence')
        commands = runner.prerequisites()
        runtime = runtime_evidence(commands)
        runner.write_json(evidence / 'runtime.json', runtime)
        check_runtime(runtime)
        parent = runner.load_parent()
        wanted = {'uid': os.getuid(), 'gid': os.getgid(), 'caps': CAPS, 'tools': TOOLS,
                  # bubblewrap --chdir sets PWD after --clearenv/--setenv.
                  'environment': dict(runner.suite_environment('addon-say'), PWD='/tmp'), 'child': CHILD,
                  'policy_sha256': runner.sha(HERE / 'played_ci_policy.py'),
                  'namespaces': {k: os.readlink('/proc/self/ns/' + k) for k in NAMESPACES}}
        host_name = os.uname().nodename
        with tempfile.TemporaryDirectory(prefix='played-native-') as tmp:
            work = Path(tmp)
            source = work / 'source'; source.mkdir()
            sentinel = source / 'sentinel.txt'; sentinel.write_text('nonempty disposable native source\n')
            wanted['source_sha256'] = runner.sha(sentinel)
            identity = work / 'identity'; identity.mkdir()
            (identity / 'passwd').write_text(f'fixture:x:{os.getuid()}:{os.getgid()}::/home/fixture:/bin/sh\n')
            (identity / 'group').write_text(f'fixture:x:{os.getgid()}:\n')
            (identity / 'nsswitch.conf').write_text('passwd: files\ngroup: files\nhosts: files\n')
            try:
                for mode in MODES:
                    report['cases'].append(run_case(runner, parent, commands, evidence, source, identity, wanted, mode))
                    runner.write_json(evidence / 'native.json', report)
            finally:
                report['source_unchanged'] = (sorted(p.name for p in source.iterdir()) == ['sentinel.txt']
                                              and runner.sha(sentinel) == wanted['source_sha256'])
                report['host_hostname_unchanged'] = os.uname().nodename == host_name
            require(report['source_unchanged'] and report['host_hostname_unchanged'], 'host/source changed')
        report['qualified'] = True
    except BaseException as error:
        report['error'] = str(error)
        raise
    finally:
        report['finished_utc'] = datetime.now(timezone.utc).isoformat()
        runner.write_json(evidence / 'native.json', report)
        runner.write_json(evidence / 'policy-after.json', policy_evidence())
        runner.write_json(evidence / 'kernel-messages-after.json', diagnostic(['/usr/bin/dmesg', '--level=err,warn']))
    print(json.dumps(report))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--evidence', type=Path, required=True)
    run(parser.parse_args().evidence.resolve())
