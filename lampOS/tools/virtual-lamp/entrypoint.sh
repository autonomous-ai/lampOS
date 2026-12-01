#!/usr/bin/env bash
# The container's start (sim-2, 30 Nov): the try-it app (virtual-lamp.js with the page) on the lamp's parts in /usr/local/bin, the door on
# 0.0.0.0:7731 (publish it on 127.0.0.1 only), and a pairing for a program on the HOST written into the mounted folder:
#   /pairing/sdk  is a keyring: on the host, LAMPOS_HOME=<that folder>/sdk lets the SDK, lamp-mcp and OpenClaw drive this lamp
#   /pairing/pair.json  the host, port and page address, for scripts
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
PAIRING="${LAMP_PAIRING_DIR:-/pairing}"
DOOR="${LAMP_DOOR_PORT:-7731}"
PAGE="${LAMP_PAGE_PORT:-8737}"
IP="$(hostname -i | awk '{print $1}')"
[ -n "$IP" ] || { echo "lamp-container: no network address in this container" >&2; exit 2; }

# A program on the host reaches the door through Docker's bridge (172.17.0.1 here), not "the lamp's own network": lamp-control takes it with
# --remote on. Nothing beyond this computer's loopback can reach the door (the launcher publishes it on 127.0.0.1 only), and the camera and the
# microphone stay own-network-only in lamp-control whatever this says.
export LAMP_CONTROL_REMOTE=on
SIM=/opt/lampos/lampOS/sdk/js/examples/twin
# `--body mujoco` (virtual-lamp-docker.sh --body mujoco): the MuJoCo body, with the python the image keeps for it.
body=()
prev=""
for arg in "$@"; do [ "$prev" = --body ] && [ "$arg" = mujoco ] && body=(--mujoco-python /opt/mujoco-venv/bin/python); prev="$arg"; done
# The real voice (the second route a product lamp runs, on the team's one relay key): the BROWSER is the microphone and the speaker
# (--page-audio: a container has neither), the key comes from the mounted keys folder (lamp-sim keys set relay), and with no key lamp-sim
# says so in one line and the stand-in voice answers. LAMP_VOICE=off starts the lamp without it. No host sound device here: --no-speaker.
voice=(--no-speaker)
if [ "${LAMP_VOICE:-on}" = on ]; then voice+=(--page-audio --controls --real-voice=second); fi
node "$SIM/try.js" --lamp-sim /usr/local/bin/lamp-sim --bin-dir /usr/local/bin --glb /opt/lampos/robots/lamp/hardware/cad/glb/lamp.glb \
  --no-open --door-host 0.0.0.0 --port "$DOOR" --twin-port "$PAGE" --lan-address "$IP" "${voice[@]}" ${body[@]+"${body[@]}"} "$@" \
  > >(tee "$PRIV/try.log" | sed -u "s#http://$IP:#http://127.0.0.1:#g") 2>&1 &
TRY=$!
stop() { kill -TERM "$TRY" 2>/dev/null || true; wait "$TRY" 2>/dev/null || true; exit 0; }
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

# The page pairs itself first (one pairing code at a time, one try a second): wait until it has, then make ours.
for _ in $(seq 1 600); do grep -q "Open this on any device" "$PRIV/try.log" 2>/dev/null && break; kill -0 "$TRY" 2>/dev/null || { wait "$TRY"; exit $?; }; sleep 0.2; done
sleep 2
if [ -d "$PAIRING" ] && [ -w "$PAIRING" ]; then
  # A fresh certificate each start: the keyring is made again, the old one would not match.
  rm -rf "$PAIRING/sdk" && mkdir -m 700 "$PAIRING/sdk"
  given="$(/usr/local/bin/lamp-sim code "$dir" --bin-dir /usr/local/bin --grants body,light,speak,look,hear,sound,air,device,notes,skills,speech | tail -n 1)"
  code="$(printf '%s' "$given" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).code))')"
  pin="$(printf '%s' "$given" | node -e 'let s="";process.stdin.on("data",d=>s+=d).on("end",()=>console.log(JSON.parse(s).pin))')"
  node /opt/lampos/lampOS/tools/virtual-lamp/pair-host.mjs "$code" "$pin" "$DOOR" "$PAIRING/sdk"
  printf '{"host":"127.0.0.1","port":%s,"page_port":%s,"keyring":"sdk"}\n' "$DOOR" "$PAGE" > "$PAIRING/pair.json"
  echo
  echo "  A program on this computer: LAMPOS_HOME=<your mounted folder>/sdk   (the SDK, lamp-mcp, OpenClaw), the lamp at 127.0.0.1:$DOOR"
else
  echo "  No folder mounted at $PAIRING: no program on this computer is paired (the page works)."
fi
wait "$TRY"
