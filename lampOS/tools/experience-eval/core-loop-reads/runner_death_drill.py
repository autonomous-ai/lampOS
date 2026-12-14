#!/usr/bin/env python3
"""Explicit operator-only fresh-renewal drill. Importing/verify never uses a device."""
import argparse
import hashlib
import importlib
import json
import math
import os
from pathlib import Path
import re
import shlex
import signal
import stat
import subprocess
import sys
import time

KIT_COMMIT = '5289c4efaaea7237ab904211617b5b4c106387f8'
KIT_PINS = {'lamp/call.sh': 'bcd329c2724f8614da4d8ac06ec192cfa8881bcb881323037011d041f0691e8b',
 'lamp/recovery-stage.sh': 'c3a929d8fd343760e34677900023337f6bbd06ed2718d69b75d53b8ef26721fd',
 'lamp/state-compare.sh': '14d5cf71b40cc6dc0e5ee32cfc5ef523b7421d29934ccd9aaa3f5a82dca8883c',
 'lamp/state.sh': 'ee16b0f68422405da218c7c972c2a8ffffab0cf09f54b3a43ffa8648b8cd6f3c',
 'lamp/timer-dispatch.sh': '3cbe15357c2faa0d7a7c7f4a30b2f510873a71cc070804306c333e3a5810a140',
 'lamp/timer-generation.sh': '67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb',
 'lamp/timer-idle.sh': '2ffb22eee16e8ef1878d706f8a824bb1d0f7ee1b913a8ddfc0e5ab913696ea3f',
 'lamp/voice-ready.sh': 'fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa',
 'recovery_assets.py': '96648a7dd8f16f0e1f4181caa0eca116fb49436253f8e123c486799f79910dee',
 'row-9784.sh': '71a278f0ff4672a58562587ec36a33f92b300658329064461169b479d338c94d',
 'speaker_client.py': '6d276d331a310dc04ec413f71d281d793ce688759a5bf0c9b357dfd84edbc86a',
 'speaker_device.py': 'e5fc2988cd16f9ebf7e05f48449794c6d2b53a33c02cf2ca219bd9e3d9804352',
 'speaker_owner.py': '010d2247982f41290bf62dad8bbd9c6e7367fd46ec9a1adb05c62bed4b891fdb',
 'speaker_state.py': '753f650bfda5af000dbd913d7d0f82d46357267773d26edfd4ae532ae5d19278',
 'timer_client.py': '86d88b2a9046c4feb94b9887c2c4634074cc989547dfed7ea6028f427ef1f09c'}
PREPARE_SECONDS = 180
RECOVERY_SECONDS = 900
# Conservative clock rounding. Never subtract polling, transport or host cleanup.
UNCERTAINTY_SECONDS = 0.01
STAGE = '/var/lib/ee9784-ab'
TOKEN = re.compile(r'[0-9a-f]{32}')


class Incomplete(Exception):
    pass


def read_regular(path, limit=4194304):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, 'rb') as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size > limit:
            raise Incomplete('file shape')
        value = stream.read(limit + 1)
        if len(value) != info.st_size:
            raise Incomplete('file changed')
        return value


def new_file(path, value):
    data = value if isinstance(value, bytes) else value.encode()
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'wb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    fd = os.open(path.parent, os.O_RDONLY)
    try:
        os.fsync(fd)
    finally:
        os.close(fd)


def new_json(path, value):
    new_file(path, json.dumps(value, sort_keys=True, allow_nan=False) + '\n')


def freeze_kit(source, destination):
    # Only a complete copy of exactly these pinned files can be imported/executed.
    frozen = {name: read_regular(source/name) for name in KIT_PINS}
    for name, content in frozen.items():
        if hashlib.sha256(content).hexdigest() != KIT_PINS[name]:
            raise Incomplete('kit pin: ' + name)
    if destination is not None:
        destination.mkdir(mode=0o700)
        (destination/'lamp').mkdir(mode=0o700)
        for name, content in frozen.items():
            new_file(destination/name, content)
    return frozen


def load_kit(path):
    freeze_kit(path, None)
    sys.path.insert(0, str(path))
    return tuple(importlib.import_module(n) for n in ('recovery_assets', 'timer_client', 'speaker_owner'))


def bounded(command, *, timeout, data=None):
    # Commands never receive a shell-created argument list; remote script text is
    # supplied only on stdin. Kill only this owned transport group on timeout.
    process = subprocess.Popen(command, stdin=subprocess.PIPE if data is not None else subprocess.DEVNULL,
                               stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
    try:
        out, err = process.communicate(data, timeout=timeout)
    except subprocess.TimeoutExpired:
        os.killpg(process.pid, signal.SIGKILL)
        process.communicate()
        raise Incomplete('command deadline') from None
    return process.returncode, out, err


def remote(config, body, seconds=25):
    argv = ['ssh', '-T', '-o', 'BatchMode=yes', '-o', 'StrictHostKeyChecking=yes',
            '-o', 'ConnectTimeout=8', '-o', 'ServerAliveInterval=3',
            '-o', 'ServerAliveCountMax=2', config['target'], 'sudo -n /bin/bash -s']
    return bounded(argv, timeout=seconds, data=body.encode())


def required(config, body, seconds=25):
    rc, out, err = remote(config, body, seconds)
    if rc or err:
        raise Incomplete('remote evidence incomplete')
    return out.decode('ascii')


def remaining(clock, deadline, cap):
    value = min(cap, deadline-clock())
    if value <= 0:
        raise Incomplete('deadline')
    return value


def generate(kit, out, user, baseline, upload, operation, sample=None):
    source = (kit/'row-9784.sh').read_text()
    functions = source[source.index('back_sh() {'):source.index('\nlog "$NAME kit')]
    if operation not in ('stage_sh', 'arm_sh B', 'read_sh', 'pre_sh', 'heartbeat_sh'):
        raise Incomplete('generator')
    env = dict(HERE=str(kit), LAMP='lamp-dbda', LAMP_USER=user, SD=STAGE,
               CONF='zzzz-ee9784-ab.conf', DMU='ee9784-ab-deadman', DM_MIN='30',
               DM_STALE_S='600', DM_RESTORE_S='200', AB_UNITS='lamp-voice',
               AB_BIN_UNITS='', AB0=baseline, RECOVERY_UPLOAD=str(upload))
    prefix = '\n'.join(k+'='+shlex.quote(v) for k,v in env.items())
    # Same found executable, no changed product environment. The empty B drop-in
    # exercises restart/restoration without silently rolling back the installed build.
    script = prefix + '\nAB_B=("lamp-voice -")\n' + functions + '\n'
    script += ('heartbeat_sh '+str(sample) if operation == 'heartbeat_sh' else operation) + '\n'
    rc, body, err = bounded(['/bin/bash'], data=script.encode(), timeout=5)
    if rc or err:
        raise Incomplete('generator incomplete')
    if operation == 'stage_sh':
        # Only an inner Bash line number, never the command or its arguments.
        marker = b"<<'STAGE_BODY'\n"
        if body.count(marker) != 1:
            raise Incomplete('stage framing')
        diagnostic = b"""set -E; trap 'echo "STAGE-LINE $LINENO" >&2' ERR\n"""
        body = body.replace(marker, marker + diagnostic)
    name = operation.replace(' ', '-') + (('-'+str(sample)) if sample is not None else '') + '.sh'
    new_file(out/name, body)
    return body.decode()


def lock_guard(owner):
    # The helper takes the shared team lock before launch and keeps it through
    # recovery. This observer never steals, refreshes, removes or releases it.
    return 'set -eu\n[ "$(cut -f1 /run/lampos-test-lock/owner)" = '+shlex.quote(owner)+' ]\n'


def schedule_script(store=None, identity=None, revision=None):
    if store is not None and (not TOKEN.fullmatch(store) or type(identity) is not int or
                              not 0 < identity < 2**64 or type(revision) is not int or
                              not 0 < revision < 2**64):
        raise Incomplete('fixture identity')
    args = '' if store is None else ' '+store+' '+str(identity)+' '+str(revision)
    return "timeout -k 1s 8s python3 -"+args+" <<'SCHEDULE_READ'\n"+r'''
import json,socket,sys

def rpc(request):
    with socket.socket(socket.AF_UNIX) as s:
        s.settimeout(2); s.connect('/run/lampos-schedule/call.sock')
        s.sendall((json.dumps(request,separators=(',',':'))+'\n').encode())
        data=b''
        while b'\n' not in data:
            chunk=s.recv(4096)
            if not chunk or len(data)+len(chunk)>8192: raise ValueError()
            data+=chunk
        if not data.endswith(b'\n') or data.count(b'\n')!=1: raise ValueError()
        return json.loads(data)

def status():
    v=rpc({'op':'status'})
    store=v.get('store_id'); rev=v.get('revision')
    if v.get('ok') is not True or not isinstance(store,str) or len(store)!=32 or any(c not in '0123456789abcdef' for c in store): raise ValueError()
    if type(rev) is not int or not 0<=rev<2**64: raise ValueError()
    count=v.get('items')
    if type(count) is not int or not 0<=count<=128: raise ValueError()
    return store,rev,count

before=status()
if len(sys.argv)==1:
    print(json.dumps(dict(store_id=before[0],revision=before[1]),separators=(',',':')))
else:
    store,identity,revision=sys.argv[1],int(sys.argv[2]),int(sys.argv[3])
    if before[0]!=store or before[1]<revision: raise ValueError()
    cursor=seen=0
    for _ in range(128):
        page=rpc({'op':'list_set','after_id':cursor,'limit':8,'pending_only':False})
        if page.get('ok') is not True or page.get('store_id')!=store or type(page.get('revision')) is not int or page['revision']!=before[1]: raise ValueError()
        items=page.get('items')
        if not isinstance(items,list) or len(items)>8: raise ValueError()
        for item in items:
            value=item.get('id')
            if type(value) is not int or not cursor<value<2**64 or value==identity: raise ValueError()
            cursor=value; seen+=1
            if seen>before[2]: raise ValueError()
        next_id=page.get('next_after_id','missing')
        if next_id is None:
            if seen!=before[2] or status()!=before: raise ValueError()
            print('{"version":1,"fixture_absent":1}')
            break
        if not items or type(next_id) is not int or next_id!=cursor: raise ValueError()
    else: raise ValueError()
SCHEDULE_READ
'''


def stage_request(config, body, seconds, root):
    rc, out, err = remote(config, body, seconds)
    if rc or err:
        lines = re.findall(rb'^STAGE-LINE ([0-9]{1,7})$', err, re.M)
        new_json(root/'stage-failure.json', {
            'exit': rc, 'stdout_bytes': len(out), 'stderr_bytes': len(err),
            'inner_line': int(lines[0]) if len(lines) == 1 else None,
        })
        raise Incomplete('stage transport or script')
    return out.decode('ascii')


def runner(root):
    config = json.loads(read_regular(root/'config.json'))
    kit = root/'kit'
    assets, timer, speaker = load_kit(kit)
    clock = speaker.clock
    until = config['started'] + PREPARE_SECONDS
    prefix = lock_guard(config['lock_owner'])
    phase = 'login'
    try:
        # sudo's root is not the login user. Query the transport login separately,
        # with an exact bounded numeric/id command and no environment dump.
        rc, out, err = bounded(['ssh','-T','-o','BatchMode=yes','-o','StrictHostKeyChecking=yes',
                               '-o','ConnectTimeout=8',config['target'],'id -un'],
                              timeout=remaining(clock,until,10))
        user = out.decode('ascii').strip()
        if rc or err or not re.fullmatch('[a-z_][a-z0-9_-]{0,31}',user):
            raise Incomplete('login identity')
        phase = 'baseline'
        before = required(config, prefix+(kit/'lamp/state.sh').read_text(), remaining(clock,until,15))
        if 'mute "muted":false\n' not in before:
            raise Incomplete('privacy closed or unknown')
        new_file(root/'state-before.txt',before)
        phase = 'freeze'
        generation = assets.freeze(root/'timer',root/'voice',root/'state-before.txt',root/'upload.sh')
        new_json(root/'generation.json',{'generation':generation})
        phase = 'voice_read'
        read = generate(kit,root,user,'',root/'upload.sh','read_sh')
        ab0 = required(config,prefix+read,remaining(clock,until,10))
        if not re.fullmatch(r'lamp-voice active [0-9a-f]{64}\nAB-READ\n',ab0):
            raise Incomplete('found voice')
        ab0 = ab0.splitlines()[0]
        phase = 'preflight'
        pre = generate(kit,root,user,ab0,root/'upload.sh','pre_sh')
        response = required(config,prefix+pre,remaining(clock,until,10))
        if 'PRE-BAD' in response or response.splitlines()[-1:] != ['AB-PRE-DONE']:
            raise Incomplete('stage admission')
        # Save host output state before launch. start() writes no audio settings;
        # it refuses anything other than volume 70 and unmuted as found.
        phase = 'speaker_start'
        sg = speaker.start(root/'speaker-owner',1800)
        new_json(root/'speaker.json',{'generation':sg})
        phase = 'stage_generate'
        stage = generate(kit,root,user,ab0,root/'upload.sh','stage_sh')
        phase = 'stage_request'
        staged = stage_request(config,prefix+stage,remaining(clock,until,130),root)
        phase = 'stage_receipt'
        new_file(root/'stage.txt',staged)
        if (staged.splitlines().count('RECOVERY-STAGED '+generation) != 1 or
                staged.splitlines()[-1:] != ['STAGED-OK'] or
                'stale 600 s, hard 30 min' not in staged):
            raise Incomplete('stage not confirmed')
        phase = 'arm'
        armed = required(config,prefix+generate(kit,root,user,ab0,root/'upload.sh','arm_sh B'),
                         remaining(clock,until,65))
        if armed.splitlines()[-1:] != ['ARM-OK']:
            raise Incomplete('arm not confirmed')
        if required(config,prefix+read,remaining(clock,until,10)) != ab0+'\nAB-READ\n':
            raise Incomplete('restarted voice differs from found executable')
        phase = 'schedule'
        schedule = unique_json(required(config,prefix+schedule_script(),remaining(clock,until,10)))
        if set(schedule) != {'store_id','revision'} or not TOKEN.fullmatch(schedule['store_id']):
            raise Incomplete('schedule identity')
        new_json(root/'schedule-before.json',schedule)
        # One durable, fixed scene-D fixture. No retry on a refused/missing reply.
        def transport(command, seconds):
            rc, out, err = remote(config,prefix+command+'\n',remaining(clock,until,seconds))
            return rc,out.decode('ascii'),err.decode('ascii')
        phase = 'fixture'
        created = unique_json(timer.dispatch(generation,root/'fixture',transport))
        receipts = list(root.glob('fixture.timer-*.receipt.json'))
        if len(receipts) != 1:
            raise Incomplete('fixture receipt')
        retained = unique_json(read_regular(receipts[0]))
        receipt = timer.owned_receipt(json.dumps(retained['receipt'],separators=(',',':')))
        if retained['generation'] != generation or retained['state'] != 'owned':
            raise Incomplete('fixture correlation')
        new_file(root/'fixture-owned','1\n')
        phase = 'renew'
        sample = required(config,prefix+'date +%s\n',remaining(clock,until,10)).strip()
        if not re.fullmatch('[0-9]{1,12}',sample):
            raise Incomplete('clock sample')
        speaker.renew(root/'speaker-owner',sg,speaker.clock())
        heartbeat = generate(kit,root,user,ab0,root/'upload.sh','heartbeat_sh',int(sample))
        required(config,prefix+heartbeat,remaining(clock,until,10))
        observed = required(config,prefix+'stat -c %Y '+STAGE+'/alive\n',remaining(clock,until,10)).strip()
        if observed != sample:
            raise Incomplete('fresh renewal not observed')
        new_json(root/'kill-ready.json',{'generation':generation,'lease':int(sample),'pid':os.getpid(),
                 'speaker_generation':sg,'voice':ab0,'clock':'mach_continuous_time', 'at':clock(),
                 'fixture_id':receipt['id'],'fixture_revision':receipt['revision'],'store_id':schedule['store_id']})
        # This process owns all renewals; after the readied boundary it does no
        # further work. Its observer kills this exact unreaped child process.
        while True:
            time.sleep(1)
    except Exception as exc:
        new_json(root/'runner-incomplete.json', {
            'phase': phase, 'reason': type(exc).__name__,
            'deadline': isinstance(exc, Incomplete) and str(exc) in ('command deadline', 'deadline'),
        })
        return 3


def observation_script(generation, lease, owner):
    if not TOKEN.fullmatch(generation) or type(lease) is not int or lease < 0:
        raise Incomplete('observation identity')
    # Only reads after SIGKILL: never invoke back.sh, timer restore or a heartbeat.
    return lock_guard(owner) + r'''
[ -f /run/ee9784-ab-putback.lock ] && [ ! -L /run/ee9784-ab-putback.lock ]
exec 9</run/ee9784-ab-putback.lock
flock -w 1 9
if [ -e /var/lib/ee9784-ab ]; then
  [ "$(stat -c %Y /var/lib/ee9784-ab/alive)" -le LEASE ]
  echo PENDING; exit 0
fi
archive=
for p in /var/lib/ee9784-aside/*/staged; do
  [ -d "$p" ] && [ ! -L "$p" ] || continue
  [ -f "$p/receipts/generation" ] || continue
  [ "$(cat "$p/receipts/generation")" = GENERATION ] || continue
  [ -z "$archive" ]; archive=$p
done
[ -n "$archive" ]
[ "$(stat -c %Y "$archive/alive")" -le LEASE ]
[ -f "$archive/closing" ] && [ -f "$archive/receipts/closed" ]
[ "$(systemctl show -p ActiveState --value ee9784-ab-deadman.timer)" = inactive ]
[ "$(systemctl show -p ActiveState --value ee9784-ab-deadman.service)" = inactive ]
[ "$(systemctl show -p MainPID --value ee9784-ab-deadman.service)" = 0 ]
for watcher in ee9784-ab-deadman.service ee9784-ab-deadman.timer; do
  job=$(systemctl show -p Job --value "$watcher")
  case "$job" in ''|0) ;; *) exit 1;; esac
done
for unit in lamp-voice lamp-update; do
  [ ! -e /run/systemd/system/$unit.service.d/zzzz-ee9784-ab.conf ]
  [ ! -L /run/systemd/system/$unit.service.d/zzzz-ee9784-ab.conf ]
done
[ "$(systemctl show -p ActiveState --value lamp-update)" = "$(cat "$archive/updater-was")" ]
# Admission requires one completed retained recovery attempt, not an old log line.
complete=0
for a in "$archive"/recovery-attempt.*; do
  [ -f "$a/timer-restored.json" ] && [ -f "$a/state-equal.json" ] && [ -f "$a/voice-ready.json" ] || continue
  grep -Eq '^\{"code":0,"delivery":0,"due_unix_ms":0,"id":0,"revision":(0|[1-9][0-9]{0,19}),"state":2,"version":1\}$' "$a/timer-restored.json" || continue
  [ "$(cat "$a/state-equal.json")" = '{"version":1,"state_equal":1}' ] || continue
  complete=$((complete+1))
done
[ "$complete" -ge 1 ]
# Verify bytes before executing the read-only observers from the retained stage.
[ "$(sha256sum <"$archive/state.sh" | cut -d' ' -f1)" = STATE_PIN ]
[ "$(sha256sum <"$archive/state-compare.sh" | cut -d' ' -f1)" = COMPARE_PIN ]
[ "$(sha256sum <"$archive/recovery-assets/voice-ready.sh" | cut -d' ' -f1)" = READY_PIN ]
# State is sent to the host for comparison; never create new evidence on the lamp.
printf 'STATE-BEGIN\n'
timeout -k 1s 8s bash "$archive/state.sh"
printf 'STATE-END\n'
timeout --signal=KILL 8s sh "$archive/recovery-assets/voice-ready.sh" "$archive/recovery-assets/recovery-voice" VOICE_PIN
'''.replace('GENERATION',generation).replace('LEASE',str(lease)).replace('STATE_PIN',KIT_PINS['lamp/state.sh']).replace('COMPARE_PIN',KIT_PINS['lamp/state-compare.sh']).replace('READY_PIN',KIT_PINS['lamp/voice-ready.sh']).replace('VOICE_PIN','f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991')


def unique_json(text):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise Incomplete('duplicate JSON field')
            result[key] = value
        return result
    return json.loads(text, object_pairs_hook=unique)


def validate_observation(text, baseline):
    if not text.startswith('STATE-BEGIN\n') or text.count('STATE-END\n') != 1:
        raise Incomplete('state framing')
    state, ready = text[len('STATE-BEGIN\n'):].split('STATE-END\n')
    if state != baseline:
        raise Incomplete('state differs')
    value = unique_json(ready)
    if (set(value) != {'version','ready','code','age_us','span_us'} or
            any(type(v) is not int for v in value.values()) or
            (value['version'],value['ready'],value['code']) != (1,1,0) or
            not 0 <= value['age_us'] < 500000 or not 0 <= value['span_us'] <= 2000000):
        raise Incomplete('voice evidence')
    return value


def kill_owned(process, clock):
    if process.poll() is not None:
        raise Incomplete('runner already ended')
    started = clock()
    process.kill()  # Popen's own unreaped child only; never a supplied PID/group.
    if process.wait(timeout=5) != -signal.SIGKILL:
        raise Incomplete('runner death not confirmed')
    return started, clock()


def observer(root):
    config = json.loads(read_regular(root/'config.json'))
    _, _, speaker = load_kit(root/'kit')
    clock = speaker.clock
    log = (root/'runner.log').open('xb')
    p = subprocess.Popen([sys.executable,'-B','-I',str(Path(__file__).resolve()),'_runner',str(root)],
                         stdin=subprocess.DEVNULL,stdout=log,stderr=log,start_new_session=True)
    ready = None
    try:
        while clock() < config['started']+PREPARE_SECONDS:
            if (root/'kill-ready.json').exists():
                try:
                    ready = unique_json(read_regular(root/'kill-ready.json'))
                except (OSError, json.JSONDecodeError):
                    # The exclusive file becomes visible before its writer fsyncs.
                    # Retry a partial read within the same preparation deadline.
                    time.sleep(.1); continue
                break
            if p.poll() is not None:
                raise Incomplete('runner preparation failed')
            time.sleep(.1)
        if ready is None or ready.get('pid') != p.pid or not TOKEN.fullmatch(ready.get('generation','')):
            raise Incomplete('preparation deadline or identity')
        killed, exited = kill_owned(p,clock)
        new_json(root/'death.json',{'pid':p.pid,'before_sigkill':killed,'confirmed_exit':exited,
                                  'clock':'mach_continuous_time','signal':signal.SIGKILL})
        deadline = killed+RECOVERY_SECONDS-UNCERTAINTY_SECONDS
        script = observation_script(ready['generation'],ready['lease'],config['lock_owner'])
        script += schedule_script(ready['store_id'],ready['fixture_id'],ready['fixture_revision'])
        # Include the fresh manager/cgroup check from pinned source in every final
        # observation. Its generation and unit arguments are fixed, never guessed.
        script += '\ntimeout -k 1s 8s sh -s '+ready['generation']+' lamp-voice lamp-update <<\'IDLE\'\n'
        script += (root/'kit/lamp/timer-idle.sh').read_text()+'\nIDLE\n'
        baseline = read_regular(root/'state-before.txt').decode('ascii')
        n = 0
        while clock() < deadline:
            rc,out,err = remote(config,script,remaining(clock,deadline,30))
            n += 1
            new_json(root/f'observation-{n:04}.json',{'at':clock(),'rc':rc,'stdout':out.decode('ascii',errors='replace'),
                                                   'stderr':err.decode('ascii',errors='replace')})
            if rc == 0 and not err and out.startswith(b'STATE-BEGIN\n'):
                lines = out.decode('ascii').splitlines()
                if lines[-2:] != ['{"version":1,"fixture_absent":1}', '{"version":1,"timer_jobs_idle":1}']:
                    raise Incomplete('manager observation')
                validate_observation('\n'.join(lines[:-2])+'\n',baseline)
                with speaker.locked(root/'speaker-owner'):
                    sc, ss = speaker.state(root/'speaker-owner',ready['speaker_generation'])
                # A later matching snapshot cannot prove what triggered closure.
                if ss['phase'] == 'closed' and ss.get('reason') != 'lease_expired':
                    raise Incomplete('speaker closure: '+str(ss.get('reason','missing reason')))
                if ss['phase'] == 'closed' and ss.get('active') is None and ss.get('result') == 'unchanged' and ss.get('after') == sc['original']:
                    if type(ss.get('owner_group')) is not int or ss['owner_group'] <= 1:
                        raise Incomplete('speaker owner identity')
                    if speaker.group_exists(ss['owner_group']):
                        time.sleep(.2); continue
                    # The autonomous owner has exited. Removing its idle launchd
                    # registration is host housekeeping, reported explicitly.
                    speaker.unload(root/'speaker-owner',ready['speaker_generation'])
                    current_output = speaker.Backend().snapshot()
                    if current_output != sc['original']:
                        raise Incomplete('host output changed')
                    # Finish collection and durable evidence before its end clock.
                    # result.json is a later report of this measured interval.
                    new_json(root/'complete-evidence.json',{'remote_observation':n,
                             'speaker_after':current_output,'speaker_reason':ss['reason'],'owner_job_unloaded':True,
                             'owner_group':ss['owner_group'],'runner_exit':p.returncode})
                    completed = clock()
                    if completed+UNCERTAINTY_SECONDS > killed+RECOVERY_SECONDS:
                        raise Incomplete('recovery deadline')
                    new_json(root/'result.json',{'result':'PASS','clock':'mach_continuous_time',
                             'before_sigkill':killed,'completed':completed,
                             'elapsed_upper_seconds':completed-killed+UNCERTAINTY_SECONDS,
                             'host_idle_registration_removed_by_observer':True,
                             'round':'fresh-renewal-owned-fixture','native_playback_tested':False})
                    return 0
            time.sleep(min(2,max(0,deadline-clock())))
        raise Incomplete('recovery deadline')
    except Exception as exc:
        # Never force recovery or clear the team lock to rescue a verdict.
        if p.poll() is None:
            p.kill(); p.wait(timeout=5)
        new_json(root/'result.json',{'result':'INCOMPLETE','reason':type(exc).__name__,
                                   'detail':str(exc),'lock_retained':True})
        return 3
    finally:
        log.close()


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest='operation',required=True)
    v = sub.add_parser('verify'); v.add_argument('--kit',type=Path,required=True)
    launch = sub.add_parser('launch')
    for name in ('kit','timer','voice','output'):
        launch.add_argument('--'+name,type=Path,required=True)
    launch.add_argument('--target',required=True,help='private SSH config alias for lamp-dbda')
    launch.add_argument('--lock-owner',required=True)
    launch.add_argument('--lamp',choices=['lamp-dbda'],required=True)
    launch.add_argument('--slot-confirmed',action='store_true',required=True)
    for name in ('_runner','_observe'):
        sub.add_parser(name).add_argument('root',type=Path)
    args = ap.parse_args()
    if args.operation == 'verify':
        freeze_kit(args.kit,None); print('KIT-PINS-OK '+KIT_COMMIT); return 0
    if args.operation == '_runner': return runner(args.root)
    if args.operation == '_observe': return observer(args.root)
    if sys.platform != 'darwin' or not re.fullmatch('[a-zA-Z0-9_][a-zA-Z0-9_-]{0,63}',args.target) or not re.fullmatch('[a-zA-Z0-9_-]{1,64}',args.lock_owner):
        raise Incomplete('operator arguments')
    args.output = args.output.absolute()
    args.output.mkdir(mode=0o700)  # Exclusive; retained evidence is never overwritten.
    freeze_kit(args.kit,args.output/'kit')
    assets,_,speaker = load_kit(args.output/'kit')
    for name,path in [('timer',args.timer),('voice',args.voice)]:
        size,pin = assets.ARTIFACTS['recovery-'+name]
        data = read_regular(path,size)
        if len(data)!=size or hashlib.sha256(data).hexdigest()!=pin:
            raise Incomplete('artifact pin')
        new_file(args.output/name,data)
    new_json(args.output/'config.json',{'target':args.target,'lock_owner':args.lock_owner,
             'lamp':'lamp-dbda','started':speaker.clock(),'kit_commit':KIT_COMMIT})
    # Frozen copy survives source edits and an agent session ending.
    new_file(args.output/'runner_death_drill.py',read_regular(Path(__file__).resolve()))
    with (args.output/'observer.log').open('xb') as log:
        process = subprocess.Popen([sys.executable,'-B','-I',str(args.output/'runner_death_drill.py'),
                                    '_observe',str(args.output)],stdin=subprocess.DEVNULL,
                                   stdout=log,stderr=log,start_new_session=True)
    print('DETACHED observer_pid='+str(process.pid)+'; read private result.json; keep the lamp lock')
    return 0


if __name__ == '__main__':
    try:
        raise SystemExit(main())
    except Exception as exc:
        print('DRILL-INCOMPLETE: '+str(exc),file=sys.stderr)
        raise SystemExit(3)
