#!/bin/bash
# The holder stages only these three sealed files, using one fresh private path.
set -euo pipefail
cd "$(dirname "$0")"
shasum -a 256 -c SHA256SUMS >/dev/null
ssh=(ssh -T -oBatchMode=yes -oConnectTimeout=5 lamp-dbda)
"${ssh[@]}" 'set -eu
test "$(hostname -s)" = lamp-dbda
sudo -n test ! -e /run/lamp-row-9216/state.json
sudo -n mkdir -m 0755 -- /var/lib/lamp-row-9216'
for name in board.py capture.py lamp-voice; do
    "${ssh[@]}" "sudo -n tee /var/lib/lamp-row-9216/$name >/dev/null" < "$name"
done
"${ssh[@]}" 'cd /var/lib/lamp-row-9216 && sudo -n chmod 0755 board.py capture.py lamp-voice'
awk '$2=="board.py" || $2=="capture.py" || $2=="lamp-voice"' SHA256SUMS |
    "${ssh[@]}" 'cd /var/lib/lamp-row-9216 && sha256sum -c -'
