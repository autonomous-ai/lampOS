"""Numeric speaker state for dry runs only; never calls AppleScript or SSH."""
import os
from pathlib import Path
import sys

root = Path(os.environ['DRY_WORLD_DIR'])
suffix = os.environ.get('DRY_VOLUME_SUFFIX', '')
source = sys.argv[2]
with (root / ('osascript' + suffix + '.log')).open('a') as log:
    log.write('osascript -e ' + source + '\n')
header = source.splitlines()[0].split()
assert header[:2] == ['--', 'ee9784-speaker']
vpath, mpath = root / ('macvol' + suffix), root / ('macmute' + suffix)
v = int(vpath.read_text())
m = mpath.read_text().strip() if mpath.exists() else 'false'
if header[2] == 'get':
    print(f'STATE {v} {m}')
else:
    expected, target = map(int, header[3:])
    marker = root / 'mac-change-before-set'
    if marker.exists() and target == 70:
        v = 24
        vpath.write_text(str(v))
        marker.rename(root / 'mac-change-observed')
    if v != expected or m == 'true':
        print(f'KEPT {v} {m}')
    elif (root / 'mac-restore-fail').exists() and expected == 70:
        print('INCOMPLETE')
        sys.exit(9)
    else:
        vpath.write_text(str(target))
        if (root / 'mac-set-uncertain').exists() and target == 70:
            print('INCOMPLETE')
            sys.exit(9)
        print(f'SET {target} {m}')
