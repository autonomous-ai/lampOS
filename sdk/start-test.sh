#!/bin/sh
# start.sh from a bare Ubuntu to a nod, against the simulated lamp (pai sim), within 120 s (#9674's
# setup goal). Run inside a throwaway container with the repository at /repo, read only:
#   docker run --rm -v "$PWD:/repo:ro" ubuntu:24.04 sh /repo/sdk/start-test.sh
# The time counted is start.sh's alone: the simulated lamp and its tools are set up first, apart.
set -eu
apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends curl ca-certificates python3 python3-venv >/dev/null 2>&1
cp -r /repo/sdk /tmp/sdk
python3 -m venv /tmp/sim
/tmp/sim/bin/pip install -q build /tmp/sdk/python
/tmp/sim/bin/python -m build -q --wheel -o /tmp/wheel /tmp/sdk/python >/dev/null
/tmp/sim/bin/pai sim >/tmp/sim.log 2>&1 &
for _ in $(seq 1 100); do grep -q 'export ROBOT=' /tmp/sim.log && break; sleep 0.1; done
lamp=$(grep -om1 'export ROBOT=[^ ]*' /tmp/sim.log | cut -d= -f2)

# A new developer: an empty home, no uv, nothing of the kit's.
export HOME=/tmp/new
mkdir -p "$HOME"
began=$(date +%s)
timeout 120 env LAMPOS_KIT="$(ls /tmp/wheel/*.whl)" sh /repo/sdk/start.sh "$lamp" | tee /tmp/start.log
took=$(($(date +%s) - began))
grep -q '^it nodded\.' /tmp/start.log
# The export line it ends with is all a new terminal needs: pasted into a bare shell, pai works.
env -i HOME="$HOME" PATH=/usr/bin:/bin sh -ec "$(grep -A1 '^paste this first' /tmp/start.log | tail -n 1)
pai doctor" >/tmp/doctor.log || { cat /tmp/start.log /tmp/doctor.log; exit 1; }
# No lamp there: it still fails, and says what to do without one.
if env LAMPOS_KIT="$(ls /tmp/wheel/*.whl)" sh /repo/sdk/start.sh 127.0.0.1:9 >/tmp/none.log 2>&1; then
    cat /tmp/none.log; exit 1
fi
grep -Fqx "    \"$HOME/.local/bin/pai\" sim --background" /tmp/none.log || { cat /tmp/none.log; exit 1; }
if grep -q '^pai: ' /tmp/none.log; then cat /tmp/none.log; exit 1; fi # no error line for a missing lamp
# No lamp, pai's folder on PATH already and uv's not: the export line still brings uv, which the Python line runs.
if env UV_TOOL_BIN_DIR=/tmp/own PATH="/tmp/own:$PATH" LAMPOS_KIT="$(ls /tmp/wheel/*.whl)" sh /repo/sdk/start.sh 127.0.0.1:9 >/tmp/own.log 2>&1; then
    cat /tmp/own.log; exit 1
fi
env -i HOME="$HOME" PATH=/tmp/own:/usr/bin:/bin sh -ec "$(grep -A1 '^paste this first' /tmp/own.log | tail -n 1)
uv --version && pai --version" >/dev/null || { cat /tmp/own.log; exit 1; }
# uv's installer, with XDG_DATA_HOME set: no "shadowed" warning, and the script finds the uv it installed.
for data in /tmp/x/.local/share /tmp/elsewhere/share; do
    rm -rf /tmp/x /tmp/elsewhere; mkdir -p /tmp/x
    env -i HOME=/tmp/x XDG_DATA_HOME="$data" PATH=/usr/bin:/bin LAMPOS_KIT="$(ls /tmp/wheel/*.whl)" sh /repo/sdk/start.sh 127.0.0.1:9 >/tmp/xdg.log 2>&1 || true
    grep -Fqx 'The kit is installed. No robot answered.' /tmp/xdg.log || { cat /tmp/xdg.log; exit 1; }
    if grep -qi 'shadowed' /tmp/xdg.log; then cat /tmp/xdg.log; exit 1; fi
    if [ "$data" = /tmp/x/.local/share ] && grep -q 'share/\.\./' /tmp/xdg.log; then cat /tmp/xdg.log; exit 1; fi # no "share/../bin" anywhere
done
# Python programs: the activate line start.sh ends with brings import pai, and uv installs beside it.
env -i HOME="$HOME" PATH=/usr/bin:/bin bash -ec "$(tail -n 1 /tmp/start.log)
python -c 'import pai'"
env -i HOME="$HOME" PATH=/usr/bin:/bin bash -ec "$(grep -A1 '^paste this first' /tmp/start.log | tail -n 1)
$(tail -n 1 /tmp/start.log)
uv pip install -q pandas
python -c 'import pai, pandas'"
# Run as a file from a clone, with no wheel named, it installs the clone's own kit.
cp -r /repo/sdk /tmp/clone
sh /tmp/clone/start.sh "$lamp" >/tmp/clone.log 2>&1 || { cat /tmp/clone.log; exit 1; }
grep -q '^kit .* from this checkout$' /tmp/clone.log && grep -q '^it nodded\.' /tmp/clone.log || { cat /tmp/clone.log; exit 1; }
echo "start.sh to a nod: ${took} s (limit 120)"
