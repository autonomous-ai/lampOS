#!/bin/sh
# start.sh from a bare Ubuntu to a nod, against the simulated lamp (lm sim), within 120 s (#9674's
# setup goal). Run inside a throwaway container with the repository at /repo, read only:
#   docker run --rm -v "$PWD:/repo:ro" ubuntu:24.04 sh /repo/lampOS/dev/start-test.sh
# The time counted is start.sh's alone: the simulated lamp and its tools are set up first, apart.
set -eu
apt-get update -qq >/dev/null
apt-get install -y -qq --no-install-recommends curl ca-certificates python3 python3-venv >/dev/null 2>&1
cp -r /repo/lampOS/dev /tmp/dev
python3 -m venv /tmp/sim
/tmp/sim/bin/pip install -q build /tmp/dev/python
/tmp/sim/bin/python -m build -q --wheel -o /tmp/wheel /tmp/dev/python >/dev/null
/tmp/sim/bin/lm sim >/tmp/sim.log 2>&1 &
for _ in $(seq 1 100); do grep -q 'export LAMP=' /tmp/sim.log && break; sleep 0.1; done
lamp=$(grep -om1 'export LAMP=[^ ]*' /tmp/sim.log | cut -d= -f2)

# A new developer: an empty home, no uv, nothing of the kit's.
export HOME=/tmp/new
mkdir -p "$HOME"
began=$(date +%s)
timeout 120 env LAMPOS_KIT="$(ls /tmp/wheel/*.whl)" sh /repo/lampOS/dev/start.sh "$lamp" | tee /tmp/start.log
took=$(($(date +%s) - began))
grep -q '^it nodded\.' /tmp/start.log
# Run as a file from a clone, with no wheel named, it installs the clone's own kit.
cp -r /repo/lampOS/dev /tmp/clone
sh /tmp/clone/start.sh "$lamp" >/tmp/clone.log 2>&1 || { cat /tmp/clone.log; exit 1; }
grep -q '^kit .* from this checkout$' /tmp/clone.log && grep -q '^it nodded\.' /tmp/clone.log || { cat /tmp/clone.log; exit 1; }
echo "start.sh to a nod: ${took} s (limit 120)"
