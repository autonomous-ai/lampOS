#!/usr/bin/env bash
# The container's start (sim-2, 30 Nov): the try-it app (virtual-lamp.js with the page) on the lamp's parts in /usr/local/bin, the door on
# 0.0.0.0:7731 (publish it on 127.0.0.1 only). A program on the HOST pairs with `lamp pair CODE --pin PIN --host 127.0.0.1 --port 7731`, as with a real
# lamp (the code from `tools/virtual-lamp-docker.sh pair`, the launcher's start line or the page's "add a computer").
# The lamp's sockets and bus stay in the container (short paths, hard links: a mount from a Mac carries neither).
set -euo pipefail
# lamp-sim wants the lamp's folder under a PRIVATE parent (0700, ours): a fresh one in /tmp (short, for the 103-byte socket paths), with
# `.config` pointing at the image's /home/lamp/.config, where a keys folder of yours is mounted (lamp-sim keys set relay).
KEYS_HOME="${KEYS_HOME:-/home/lamp}"
# A private parent all the way up: /lamp is a tmpfs the launcher mounts 0700 for our uid (lamp-sim also refuses a world-writable ancestor such
# as /tmp); without it, a folder under the image's own /home/lamp (user lamp, 0755).
base=/lamp; [ -d "$base" ] && [ -w "$base" ] || { base=/home/lamp/run; mkdir -p "$base"; chmod 700 "$base"; }
PRIV="$(mktemp -d "$base/h.XXXXXX")"; chmod 700 "$PRIV"
ln -s "$KEYS_HOME/.config" "$PRIV/.config"
export HOME="$PRIV"
if [ "${1:-}" = keys ]; then exec /usr/local/bin/lamp-sim "$@"; fi
DOOR="${LAMP_DOOR_PORT:-7731}"
PAGE="${LAMP_PAGE_PORT:-8737}"
IP="$(hostname -i | awk '{print $1}')"
[ -n "$IP" ] || { echo "lamp-container: no network address in this container" >&2; exit 2; }

# A program on the host reaches the door through Docker's bridge (172.17.0.1 here), not "the lamp's own network": lamp-control takes it with
# --remote on. Nothing beyond this computer's loopback can reach the door (the launcher publishes it on 127.0.0.1 only), and the camera and the
# microphone stay own-network-only in lamp-control whatever this says.
export LAMP_CONTROL_REMOTE=on
SIM=/opt/lampos/lampOS/sdk/js/examples/twin
# The lamp's memory (what it keeps from one day to the next), when a folder is mounted at /memory (tools/virtual-lamp-docker.sh mounts ~/.lampos-virtual/memory, 0700):
# the product's own lamp-memory service runs here unmodified, with the product unit's flags (deploy/product/lamp-memory.service), its records in /memory; the voice
# is told where its socket is (lamp-sim reads these two and sets the product's LAMP_MEMORY_* switches for the voice, real_voice.rs `memory_environment`).
MEM=/memory
if [ -d "$MEM" ] && [ -w "$MEM" ]; then
  mkdir -p -m 700 "$PRIV/mem"
  export LAMP_SIM_MEMORY_SOCKET="$PRIV/mem/memory.sock" LAMP_SIM_MEMORY_DIR="$MEM"
fi
# `--body mujoco` (virtual-lamp-docker.sh --body mujoco): the MuJoCo body, with the python the image keeps for it.
body=()
prev=""
for arg in "$@"; do [ "$prev" = --body ] && [ "$arg" = mujoco ] && body=(--mujoco-python /opt/mujoco-venv/bin/python); prev="$arg"; done
# The real voice (the second route a product lamp runs, on the team's one relay key): the BROWSER is the microphone and the speaker
# (--page-audio: a container has neither), the key comes from the mounted keys folder (lamp-sim keys set relay), and with no key lamp-sim
# says so in one line and the stand-in voice answers. LAMP_VOICE=off starts the lamp without it. No host sound device here: --no-speaker.
voice=(--no-speaker)
if [ "${LAMP_VOICE:-on}" = on ]; then voice+=(--page-audio --controls --real-voice=second); fi
# The door listens on this container's loopback; the relay takes what Docker publishes on $IP:$DOOR (from the gateway only) to it, so lamp-control sees
# loopback for a program on the host, and the camera, microphone and speaker are not refused as "beyond the lamp's own network" (tools/virtual-lamp/door-relay.mjs).
node /opt/lampos/lampOS/tools/virtual-lamp/door-relay.mjs "$IP" "$DOOR" &
RELAY=$!
node "$SIM/try.js" --lamp-sim /usr/local/bin/lamp-sim --bin-dir /usr/local/bin --glb /opt/lampos/robots/lamp/hardware/cad/glb/lamp.glb \
  --no-open --port "$DOOR" --twin-port "$PAGE" --publish-on "$IP" "${voice[@]}" ${body[@]+"${body[@]}"} "$@" \
  > >(tee "$PRIV/try.log" | sed -u "s#http://$IP:#http://127.0.0.1:#g") 2>&1 &
TRY=$!
MEMPID=""
stop() { kill -TERM "$TRY" "$RELAY" 2>/dev/null || true; wait "$TRY" 2>/dev/null || true; [ -z "$MEMPID" ] || kill -TERM "$MEMPID" 2>/dev/null || true; exit 0; }
trap stop TERM INT

# The lamp's folder is the try-it app's own (~/.lampsim-try-PID); wait for its door socket.
dir=""
for _ in $(seq 1 600); do
  for d in "$HOME"/.lampsim-try-*; do [ -S "$d/a.sock" ] && dir="$d" && break; done
  [ -n "$dir" ] && break
  kill -0 "$TRY" 2>/dev/null || { wait "$TRY"; exit $?; }
  sleep 0.2
done
[ -n "$dir" ] || { echo "lamp-container: the lamp did not come up" >&2; kill -TERM "$TRY"; exit 1; }

# A program of yours is NOT paired here, behind your back: it pairs the way it pairs with a real lamp, with a code. `pair.mjs` (run by the launcher with
# `docker exec`, and printed once by the launcher when the lamp is up) mints one from this lamp and shows it to whoever asked: never in this
# container's output (`docker logs`) and never in a file. `docker exec` has the image's HOME, not ours, so it finds this lamp through this link.
ln -sfn "$PRIV" "$base/current"
# lamp-memory as the product unit starts it, once the lamp's bus folder exists (the voice asks its socket per call): --dir the mounted folder, the tiered store
# in `shadow` as the unit has it. Not given here: --forget-socket/--forget-group lampos (the app's narrow forget socket, a group this container has not).
if [ -n "${LAMP_SIM_MEMORY_SOCKET:-}" ]; then
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  LAMP_MEMORY_TIERS=shadow /usr/local/bin/lamp-memory --dir "$MEM" --socket "$LAMP_SIM_MEMORY_SOCKET" --keep-days 30 --zone system --memory-days --bus-root "$dir/bus" >> "$PRIV/memory.log" 2>&1 &
  MEMPID=$!
fi
wait "$TRY"
