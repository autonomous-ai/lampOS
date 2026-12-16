"""Freeze checked recovery inputs into a private host-side upload script.

This module never contacts a lamp or runs an artifact. The row transports the
result inside its existing bounded, caller-locked staging transaction.
"""
import base64
import hashlib
import os
from pathlib import Path
import stat
import subprocess
import sys
import uuid

import timer_client

HERE = Path(__file__).resolve().parent
STAGE = '/var/lib/ee9784-ab'
ARTIFACTS = {
    'recovery-timer': (3168408, timer_client.BINARY_SHA),
    'recovery-voice': (1015344, 'f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991'),
}
SCRIPTS = ('timer-generation.sh', 'timer-dispatch.sh', 'voice-ready.sh',
           'recovery-stage.sh', 'state.sh', 'state-compare.sh')


def read_regular(path, limit, exact=None):
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(fd, 'rb') as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1 or info.st_size > limit:
            raise ValueError()
        if exact is not None and info.st_size != exact:
            raise ValueError()
        content = stream.read(limit + 1)
        if len(content) != info.st_size:
            raise ValueError()
        return content


def freeze(timer, voice, baseline, output):
    files = {}
    for name, path in [('recovery-timer', timer), ('recovery-voice', voice)]:
        size, pin = ARTIFACTS[name]
        content = read_regular(path, size, size)
        if hashlib.sha256(content).hexdigest() != pin:
            raise ValueError()
        files[name] = content
    for name in SCRIPTS:
        files[name] = read_regular(HERE/'lamp'/name, 131072)
    for name, pin in [('timer-generation.sh', timer_client.WRAPPER_SHA),
                      ('timer-dispatch.sh', timer_client.DISPATCH_SHA),
                      ('voice-ready.sh', 'fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa')]:
        if hashlib.sha256(files[name]).hexdigest() != pin:
            raise ValueError()
    files['state-before.txt'] = read_regular(baseline, 4194304)
    # Validate exactly the bytes placed in the upload, rather than reopening a
    # mutable baseline after validation. The checker accepts a private snapshot.
    evidence = Path(str(output)+'.baseline')
    timer_client.durable_new(evidence, {'sha256': hashlib.sha256(files['state-before.txt']).hexdigest()})
    snapshot = Path(str(output)+'.state')
    fd = os.open(snapshot, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'wb') as stream:
        stream.write(files['state-before.txt'])
    checked = subprocess.run(['sh', str(HERE/'lamp/state-compare.sh'), str(snapshot), str(snapshot)],
                             stdin=subprocess.DEVNULL, capture_output=True, timeout=3)
    if checked.returncode != 0:
        raise ValueError()
    generation = uuid.uuid4().hex
    lines = ['# Sealed recovery input; generated on the host, no local paths embedded.',
             'umask 077', 'RECOVERY_GENERATION='+generation]
    # These are fixed root paths, never caller-controlled shell words.
    lines += ['for p in / /var /var/lib '+STAGE+'; do',
              '  [ -d "$p" ] && [ ! -L "$p" ] || exit 3',
              '  m=$(/usr/bin/stat -c "%u:%a:%h" -- "$p") || exit 3',
              '  printf "%s\\n" "$m" | grep -Eq "^0:[0-7]{1,4}:[1-9][0-9]*$" || exit 3',
              '  case "$m" in *"', '") exit 3;; esac',
              '  mode=${m#*:}; mode=${mode%%:*}; [ "$((0$mode & 0022))" = 0 ] || exit 3',
              'done', 'mkdir -m 0700 '+STAGE+'/incoming']
    for name, content in files.items():
        destination = STAGE+'/incoming/'+name
        lines += ['/usr/bin/base64 --decode >'+destination+" <<'RECOVERY_BYTES'",
                  base64.b64encode(content).decode(), 'RECOVERY_BYTES',
                  'chmod 0400 '+destination,
                  'printf "%s\\n" "'+hashlib.sha256(content).hexdigest()+'  '+destination+'" | /usr/bin/sha256sum -c --quiet']
    for name in ('state.sh', 'state-compare.sh', 'state-before.txt'):
        lines += ['/usr/bin/install -m 0400 '+STAGE+'/incoming/'+name+' '+STAGE+'/'+name]
    fd = os.open(output, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w') as stream:
        stream.write('\n'.join(lines)+'\n')
        stream.flush()
        os.fsync(stream.fileno())
    return generation


def main():
    try:
        if len(sys.argv) != 5:
            raise ValueError()
        freeze(*sys.argv[1:])
    except (OSError, ValueError, subprocess.SubprocessError):
        print('RECOVERY-INPUTS-INCOMPLETE', file=sys.stderr)
        return 3
    print('RECOVERY-INPUTS-OK')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
