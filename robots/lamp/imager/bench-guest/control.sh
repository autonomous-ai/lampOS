#!/bin/bash
set -euo pipefail
grep -qx 'BOARD=orangepi4pro' /etc/orangepi-release
grep -qx 'VERSION=1.0.6' /etc/orangepi-release
python3 - <<'PY'
import json
from pathlib import Path

state = json.loads(Path('/var/lib/lampos-update/state.json').read_bytes())
if state['installed']['sequence'] != 20876:
    raise SystemExit('unexpected control build')
print('BENCH:control-20876')
PY
