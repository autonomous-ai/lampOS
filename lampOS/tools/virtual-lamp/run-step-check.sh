#!/usr/bin/env bash
# run-step-check.sh IMAGE: a skill's `run` step works in the virtual lamp as people start it (no --privileged, no --security-opt), where the
# step's namespace fence cannot be made. A keyless lamp: a skill with a `run` step is pushed by a paired program, a face comes in front of
# the lamp (`lamp-sim people 1`), and the step's script runs and its line is said. A lamp with a (dummy) relay key: run steps stay off,
# saying why. Exit 0 when both held.
#   needs: docker. No ports are published.
set -u
IMAGE=${1:?usage: run-step-check.sh IMAGE}
NAME=lampos-virtual-runstep-$$
uid=1000; gid=1000; user=()
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m" --tmpfs "/run/lampos-tasks:rw,mode=0700,uid=$uid,gid=$gid,size=1m")
# Noon where the lamp is: in its quiet hours (22:00 to 07:00) a skill's run may not speak.
tmp+=(-e "TZ=Etc/GMT$(printf '%+d' $((10#$(date -u +%H) - 12)))")
logs() { docker exec "$NAME" sh -c 'tail -n 15 /lamp/current/tasks.log /lamp/current/lamp-skills.log 2>/dev/null'; }
fail() { echo "run-step: FAIL: $*" >&2; docker logs "$NAME" 2>&1 | tail -n 20 >&2; logs >&2; exit 1; }
trap 'docker rm -f "$NAME" >/dev/null 2>&1' EXIT
start() {
  docker rm -f "$NAME" >/dev/null 2>&1
  docker run -d --init --name "$NAME" ${user[@]+"${user[@]}"} "${tmp[@]}" "$@" "$IMAGE" >/dev/null || fail "docker run"
  for _ in $(seq 1 150); do docker logs "$NAME" 2>&1 | grep -q 'Open this on this computer' && return 0; sleep 0.5; done
  fail "the lamp did not come up"
}
start
# The pairing and the push are made inside the container, with the image's own `lamp`; the code and pin are never printed.
docker exec "$NAME" bash -c '
set -e
for _ in $(seq 1 40); do line=$(node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs --name runstep --grants skills,speak,look 2>/dev/null) && [ -n "$line" ] && LAMPOS_HOME=/tmp/runstep-home /opt/lampmcp-venv/bin/lamp ${line#lamp } >/dev/null 2>&1 && break; sleep 1; done
mkdir -p /tmp/run-step-check/scripts
cat > /tmp/run-step-check/SKILL.md <<EOF
---
name: run-step-check
description: Says one line from its own script when someone is there.
---

# Run step check

Its script says one line.
EOF
cat > /tmp/run-step-check/skill.toml <<EOF
kind = "installable"
version = "1.0.0"
grants = ["speak"]
[permissions]
speak = true
topics = ["humans/faces/tracked"]
[[trigger]]
name = "there"
topic = "humans/faces/tracked"
present = true
for = "1s"
cooldown = "5s"
[ask]
policy = "nudge"
[[do]]
run = "scripts/main.py"
EOF
cat > /tmp/run-step-check/scripts/main.py <<EOF
import asyncio

from lampos import Lamp


async def main():
    lamp = await Lamp.local()
    await lamp.say("The run step ran.", wait=True)
    await lamp.close()


asyncio.run(main())
EOF
LAMPOS_HOME=/tmp/runstep-home /opt/lampmcp-venv/bin/lamp skill push /tmp/run-step-check
' || fail "pair or skill push"
sleep 12 # lamp-skills takes a pushed skill within 5 s
ran=""
for _ in $(seq 1 6); do
  docker exec "$NAME" bash -c 'lamp-sim people 0 /lamp/current/.lampsim-try-*; sleep 7; lamp-sim people 1 /lamp/current/.lampsim-try-*' >/dev/null 2>&1
  for _ in $(seq 1 10); do docker exec "$NAME" grep -qs 'its script exited 0, said 1' /lamp/current/tasks.log && { ran=1; break; }; sleep 1; done
  [ -n "$ran" ] && break
done
[ -n "$ran" ] || fail "the run step's script did not run and say its line"
echo "run-step: keyless: the pushed skill's run step ran with no fence and its line was said"
# With a relay key (a dummy one) run steps stay off, and the start says why.
start -e LAMPOS_VOICE_RELAY_KEY=not-a-key -e LAMPOS_VOICE_RELAY_URL=https://relay.invalid/ai
for _ in $(seq 1 30); do docker logs "$NAME" 2>&1 | grep -q "run steps are off here (this lamp holds a relay key" && break; sleep 1; done
docker logs "$NAME" 2>&1 | grep -q "run steps are off here (this lamp holds a relay key" || fail "a lamp with a relay key did not say why run steps are off"
! docker exec "$NAME" sh -c 'cat /proc/[0-9]*/environ 2>/dev/null | tr "\0" "\n" | grep -q "^LAMP_TASKS_RUN_FENCE="' || fail "a lamp with a relay key has the fence-off switch set"
echo "run-step: with a relay key: run steps are off, saying why"
echo "run-step: OK"
