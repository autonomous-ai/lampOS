"""Numeric row fixtures only; no owner, audio or launchctl invocation."""
import json
import os
from pathlib import Path
import sys
import time

world = Path(os.environ['DRY_WORLD_DIR'])
op, root, *args = sys.argv[1:]
root = Path(root)
with (world/'owner.log').open('a') as stream:
    stream.write(op+'\n')
generation = 'a'*32
if op == 'start':
    root.mkdir(mode=0o700)
    (root/'config.json').write_text(json.dumps({'generation':generation}))
    if (world/'owner-start-fail').exists():
        print('INCOMPLETE'); sys.exit(9)
    print(generation)
elif op == 'sample':
    print(time.monotonic())
elif op == 'renew':
    if (world/'owner-renew-fail').exists():
        sys.exit(9)
elif op == 'check':
    if (world/'owner-inactive').exists():
        print('INCOMPLETE'); sys.exit(9)
    print('ACTIVE')
elif op == 'finish':
    if (world/'owner-close-fail').exists() or (world/'owner-start-fail').exists():
        print('INCOMPLETE'); sys.exit(9)
    print('PRESERVED' if (world/'owner-preserved').exists() else 'UNCHANGED')
else:
    sys.exit(9)
