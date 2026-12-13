"""Check the standalone consent copy in a new private tree, without installing a skill."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import time


RECORDS = {'camera': b'fixture-camera\n', 'seen_more': b'fixture-coach\n'}


def require(ok, message):
    if not ok:
        raise ValueError(message)


def snapshot(folder, records):
    info = folder.lstat()
    require(stat.S_ISDIR(info.st_mode) and info.st_uid == os.geteuid()
            and stat.S_IMODE(info.st_mode) == 0o755, 'unexpected folder metadata')
    require({p.name for p in folder.iterdir()} == records.keys(), 'unexpected record set')
    result = {}
    for name, expected in records.items():
        path = folder / name
        info = path.lstat()
        require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1
                and info.st_uid == os.geteuid() and stat.S_IMODE(info.st_mode) == 0o644
                and info.st_size == len(expected), 'unexpected record metadata')
        require(path.read_bytes() == expected, 'unexpected record contents')
        result[name] = (info.st_dev, info.st_ino, info.st_mtime_ns)
    return result


def check(binary, digest):
    binary = binary.resolve(strict=True)
    require(binary.is_file() and hashlib.sha256(binary.read_bytes()).hexdigest() == digest,
            'binary digest mismatch')
    elapsed = []
    with tempfile.TemporaryDirectory(prefix='unit-consent-') as tmp:
        root = Path(tmp).resolve()
        state = root / 'lampos-skills-state'
        copied = root / 'lampos-skills-consent'
        state.mkdir(mode=0o700)
        first = None
        for suffix in (b'', b'fixture-later\n'):
            for name, content in RECORDS.items():
                (state / name).write_bytes(content + suffix)
            started = time.monotonic_ns()
            subprocess.run([str(binary), 'consent-move', '--state-dir', str(state)],
                           cwd=root, env={'HOME': str(root), 'PATH': '/usr/bin:/bin'},
                           umask=0o022, timeout=10, check=True, stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            elapsed.append((time.monotonic_ns() - started) // 1000)
            require(set(root.iterdir()) == {state, copied}, 'unexpected fixture paths')
            require({p.name for p in state.iterdir()} == RECORDS.keys(), 'unexpected legacy files')
            for name, content in RECORDS.items():
                require((state / name).read_bytes() == content + suffix, 'legacy input changed')
            current = snapshot(copied, RECORDS)
            if first is None:
                first = current
            else:
                require(current == first, 'second copy rewrote a decision')
    return dict(binary_sha256=digest, uid=os.geteuid(), first_us=elapsed[0],
                repeat_us=elapsed[1], fixture_removed=not root.exists())


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('binary', type=Path)
    parser.add_argument('sha256')
    args = parser.parse_args()
    print(json.dumps(check(args.binary, args.sha256), sort_keys=True))
