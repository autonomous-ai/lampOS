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
unset XDG_CONFIG_HOME # lamp-sim would look for the keys there, where the no-key rule below does not
# The zone the launcher gave (-e TZ), where the lamp's parts read it; none or an odd name: UTC.
zone=/usr/share/zoneinfo/Etc/UTC
[[ "${TZ:-}" =~ ^[A-Za-z0-9_+/-]+$ ]] && [ -f "/usr/share/zoneinfo/$TZ" ] && zone="/usr/share/zoneinfo/$TZ"
ln -sfn "$zone" /tmp/lampos-localtime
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
# The MuJoCo body renders in software (OSMesa/llvmpipe) and its numpy/BLAS start a thread per CPU: on a small Docker VM that is every CPU, 100 or more threads, and the voice's capture loop
# waits behind them (stalls past the privacy reading's 50 ms, then "reference RecoveryExhausted", a restart). One thread each for the maths, two for the renderer, and the body 19 nicer than
# the voice (`--render-nice`, unless you gave your own): the render is slower under load, the voice and its capture stay on time.
export OMP_NUM_THREADS="${OMP_NUM_THREADS:-1}" OPENBLAS_NUM_THREADS="${OPENBLAS_NUM_THREADS:-1}" MKL_NUM_THREADS="${MKL_NUM_THREADS:-1}" LP_NUM_THREADS="${LP_NUM_THREADS:-2}"
nice=(--render-nice 19)
for arg in "$@"; do case "$arg" in --render-nice|--render-nice=*) nice=() ;; esac; done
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
# The lamp's camera, for a program with the camera grant (the SDK's cameraSnapshot): with the MuJoCo body it is the body's head camera, drawn only while a computer
# asks (lamp-sim's `--camera`, on demand), so it is on unless you gave your own --camera flag. The plain body has no camera in a container (no host device): it stays
# closed, and this says so.
camera=()
# Whether the camera is on demand: this script's own --camera, or your own bare --camera (not --camera=always, which is always open, nor another value).
camera_on_demand=no
if [ "${#body[@]}" -gt 0 ]; then
  have=no; for arg in "$@"; do case "$arg" in --camera|--camera=*) have=yes ;; esac; done
  [ "$have" = no ] && camera=(--camera) && camera_on_demand=yes
  for arg in "$@"; do [ "$arg" = --camera ] && camera_on_demand=yes; done
  for arg in "$@"; do [ "$arg" = --camera=always ] && camera_on_demand=no; done
else
  echo "lamp-container: the camera stays closed on the plain body (a container has no camera device): start with --body mujoco for the lamp's head camera" >&2
fi
# The real voice (the second route a product lamp runs, on the team's one relay key): the BROWSER is the microphone and the speaker
# (--page-audio: a container has neither), the key comes from the mounted keys folder (lamp-sim keys set relay), and with no key lamp-sim
# says so in one line and the stand-in voice answers. LAMP_VOICE=off starts the lamp without it. No host sound device here: --no-speaker.
voice=(--no-speaker)
if [ "${LAMP_VOICE:-on}" = on ]; then voice+=(--page-audio --controls --real-voice=second); fi
# The real lamp-skills, lamp-actions and lamp-schedule (started below with LAMP_SKILLS on): lamp-sim sets the voice's skills and schedule switches only then.
if [ "${LAMP_SKILLS:-on}" = on ] && [ -x /usr/local/bin/lamp-skills ] && [ -x /usr/local/bin/lamp-actions ] && [ -x /usr/local/bin/lamp-schedule ] && [ -d /opt/lampos/builtin-skills ]; then voice+=(--services-outside); fi
# The lamp's own agent, OpenClaw (below): lamp-sim is told the REAL lamp-tasks serves DIR/tasks, so no stand-in brain answers `agent.task`.
agent=()
OC=/var/lib/lampos-openclaw
RELAY_FILE="$KEYS_HOME/.config/lampos/voice-keys.toml"
if [ "${LAMP_AGENT:-on}" = on ] && [ -x "$OC/npm/node_modules/.bin/openclaw" ] && [ -r "$RELAY_FILE" ]; then agent=(--tasks-outside); fi
if [ "${LAMP_AGENT:-on}" = on ] && [ ! -x "$OC/npm/node_modules/.bin/openclaw" ] && [ -r "$RELAY_FILE" ]; then echo "lamp-container: this is the lite image: it has no agent of the lamp's own (OpenClaw). Start with --build --full for it" >&2; fi
# A skill's `run` step, on a lamp with NO relay key: Docker refuses the step's namespace fence, so it runs with none (the container is the
# boundary) and its script could read whatever this user can: off while a key is here. lamp-tasks checks again before each run.
runsteps=no
if [ -s "$RELAY_FILE" ] || [ -n "$(env | grep -m1 '^LAMPOS_VOICE_')" ]; then
  echo "lamp-container: a skill's run steps are off here (this lamp holds a relay key, and a skill's script could read it)" >&2
elif [ -w /run/lampos-tasks ]; then
  runsteps=yes
  mkdir -p -m 700 "$PRIV/run-control"; ln -sfn "$PRIV/run-control" /tmp/lampos-run-control
  # lamp-control (started by lamp-sim below) mints a run's token on the product's switches.
  export LAMP_SKILL_TASKS=on LAMP_TASK_NO_YES=on LAMP_CONTROL_RUN_SOCKET_USER=same-user
fi
# The door listens on this container's loopback; the relay takes what Docker publishes on $IP:$DOOR (from the gateway only) to it, so lamp-control sees
# loopback for a program on the host, and the camera, microphone and speaker are not refused as "beyond the lamp's own network" (tools/virtual-lamp/door-relay.mjs).
node /opt/lampos/lampOS/tools/virtual-lamp/door-relay.mjs "$IP" "$DOOR" &
RELAY=$!
# A developer kit client that subscribes to camera/jpeg gets the SIMULATED head camera, as on a lamp: the bridge writes this file while subscribed and lamp-sim
# opens the head for it. In this container's own private folder; only with the on-demand camera and the kit on.
if [ "${LAMP_KIT:-on}" = on ] && [ "$camera_on_demand" = yes ]; then export LAMP_SIM_CAMERA_WANTED="$PRIV/camera-wanted" LAMP_BRIDGE_CAMERA_WANTED="$PRIV/camera-wanted"; fi
# Expression (lamp-expression, started below): the body takes its moves and the voice tells it what it hears and says only with the product units' own two
# switches, so they are set before lamp-sim starts the body and the voice. LAMP_EXPRESSION=off starts the lamp without it.
if [ "${LAMP_EXPRESSION:-on}" = on ] && [ -x /usr/local/bin/lamp-expression ]; then export LAMP_EXPRESSION_BODY=on LAMP_EXPRESSION_OUT=on; fi
# Phonon, the lamp's own voice on the CPU (`LAMP_PHONON=on`, off by default: the stand-in voice stays as it is, so the timing the guide's programs see does not move).
# lamp-phonon is the product's binary built for this machine (crates/phonon, pure Rust, no key, no cloud): its first start fetches the model (about 65 MB, from its pinned
# commit, every file checked against its pinned SHA-256) into /phonon when a folder is mounted there (the launcher mounts ~/.lampos-virtual/phonon), else into a folder of
# this run. The stand-in voice (a keyless lamp, or `LAMP_VOICE=off`) then says a line through it and the page plays the sound, as the page plays the real voice. Until it
# serves, and for a line it cannot say, the stand-in speaks as before. As the unit holds it on a lamp: one tensor thread, and a ceiling of 600 MB (MemoryMax): the loop below
# ends it above that and starts it again (at most five starts, as the unit's StartLimitBurst). LAMP_PHONON_VOICE=Name picks another of its voices (Freya is the default).
if [ "${LAMP_PHONON:-off}" = on ]; then
  if [ -x /usr/local/bin/lamp-phonon ]; then
    PH="$PRIV/phonon"; mkdir -p -m 700 "$PH/cred"
    PHSTATE="$PH/state"; [ -d /phonon ] && [ -w /phonon ] && PHSTATE=/phonon; mkdir -p -m 700 "$PHSTATE"
    printf '%s\n' "${LAMP_PHONON_VOICE:-Freya}" > "$PH/cred/own_phonon.voice"; chmod 600 "$PH/cred/own_phonon.voice"
    export LAMP_SIM_PHONON_SOCKET="$PH/phonon.sock" LAMP_SIM_PHONON_VOICE="${LAMP_PHONON_VOICE:-Freya}"
    echo "lamp-container: Phonon is on: the stand-in voice speaks through lamp-phonon once it serves (its first start fetches the model, about 65 MB; log: $PH.log)" >&2
    (
      for _ in 1 2 3 4 5; do
        LAMP_PHONON_THREADS=1 LAMP_PHONON_PIN=all CREDENTIALS_DIRECTORY="$PH/cred" \
          /usr/local/bin/lamp-phonon serve --socket "$PH/phonon.sock" --state "$PHSTATE" &
        pid=$!
        while kill -0 "$pid" 2>/dev/null; do
          rss=$(awk '/^VmRSS:/{print $2}' "/proc/$pid/status" 2>/dev/null || true)
          if [ "${rss:-0}" -gt 614400 ]; then echo "lamp-phonon: above its 600 MB ceiling, ended" >&2; kill -KILL "$pid" 2>/dev/null || true; fi
          sleep 2
        done
        wait "$pid" 2>/dev/null || true; rm -f "$PH/phonon.sock"; sleep 5
      done
      : > "$PH/phonon.failed"   # lamp-sim then lets the stand-in speak again instead of answering "not ready"
      echo "lamp-phonon: stopped five times in a row; the stand-in voice speaks as before" >&2
    ) >> "$PH.log" 2>&1 &
  else
    echo "lamp-container: LAMP_PHONON=on, but this image has no lamp-phonon: the stand-in voice speaks as before" >&2
  fi
fi
node "$SIM/try.js" --lamp-sim /usr/local/bin/lamp-sim --bin-dir /usr/local/bin --glb /opt/lampos/robots/lamp/hardware/cad/glb/lamp.glb \
  --no-open --port "$DOOR" --twin-port "$PAGE" --publish-on "$IP" "${voice[@]}" ${nice[@]+"${nice[@]}"} ${agent[@]+"${agent[@]}"} ${body[@]+"${body[@]}"} ${camera[@]+"${camera[@]}"} "$@" \
  > >(tee "$PRIV/try.log" | sed -u "s#http://$IP:#http://127.0.0.1:#g") 2>&1 &
TRY=$!
MEMPID=""; AGENTPIDS=(); KITPIDS=()
stop() {
  for p in ${KITPIDS[@]+"${KITPIDS[@]}"} ${AGENTPIDS[@]+"${AGENTPIDS[@]}"}; do kill -TERM "$p" 2>/dev/null || true; done
  kill -TERM "$TRY" "$RELAY" 2>/dev/null || true; [ -z "${SKILLSPID:-}" ] || kill -TERM "$SKILLSPID" 2>/dev/null || true; [ -z "${ACTIONSPID:-}" ] || kill -TERM "$ACTIONSPID" 2>/dev/null || true; [ -z "${SCHEDPID:-}" ] || kill -TERM "$SCHEDPID" 2>/dev/null || true; [ -z "${EXPRPID:-}" ] || kill -TERM "$EXPRPID" 2>/dev/null || true; wait "$TRY" 2>/dev/null || true; [ -z "$MEMPID" ] || kill -TERM "$MEMPID" 2>/dev/null || true; exit 0; }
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

# The lamp's built-in skills, as a lamp has them: every core skill installed in the skills folder (`lamp-skills install`, as lamp-update does), and the
# lamp-skills service running on it as lamp-skills.service starts it, so the voice's tools folder (LAMP_SKILLS_DIR, `skills-tools` here) holds each skill's
# function. Without them the voice offers only its own 13 functions and "make the light blue" is answered "I cannot change the light colour".
# LAMP_SKILLS=off starts the lamp without them. The logs are in the lamp's private folder.
SKILLSPID=""; ACTIONSPID=""
# Timers and reminders: lamp-schedule as lamp-schedule.service runs it (its store in the lamp's private folder, the system's zone, the kernel clock), started before
# lamp-actions, which offers the schedule's functions (set_timer, set_reminder ...) when LAMP_SCHEDULE_TOOLS is on and the socket answers.
SCHEDPID=""
if [ "${LAMP_SKILLS:-on}" = on ] && [ -x /usr/local/bin/lamp-schedule ]; then
  mkdir -p -m 700 "$dir/schedule" "$dir/schedule/store" "$dir/schedule-delivery"
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  ( LAMP_SCHEDULE_EVERY=on exec /usr/local/bin/lamp-schedule serve --enable --dir "$dir/schedule/store" --socket "$dir/schedule/call.sock" --zone system --bus-root "$dir/bus" --kernel-clock >> "$PRIV/schedule.log" 2>&1 ) &
  SCHEDPID=$!
fi
# Expression as lamp-expression.service runs it: it plans what the lamp shows while it listens, thinks and speaks, moves a little on its own while idle, sleeps by
# the system zone's night (all of that only while the voice runs, which needs a relay key), and says expression/state (the clock `lamp.light()` asks by). Left out: the unit's LAMP_UNPLUG and LAMP_BODY_ENERGY (set on four parts
# together). With no voice nothing draws its light cues (expression/light): the ring here takes light requests and the person's light only.
EXPRPID=""
if [ "${LAMP_EXPRESSION_BODY:-}" = on ]; then
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  ( LAMP_REST_REQUESTS=on exec /usr/local/bin/lamp-expression serve --enable --bus-root "$dir/bus" --catalogue /etc/lampOS/expression/expression.json --zone system --kernel-clock --head-touch >> "$PRIV/expression.log" 2>&1 ) &
  EXPRPID=$!
fi
# The lamp's executive (lamp-actions, as lamp-actions.service runs it): the voice's light functions come from it, offered while the ring's owner says what it
# shows (--bus-root). No mixer here (the volume is lamp-sim's own stand-in), so no volume functions; output caps off (no persistent caps folder).
if [ "${LAMP_SKILLS:-on}" = on ] && [ -x /usr/local/bin/lamp-actions ]; then
  mkdir -p -m 700 "$dir/actions"
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  ( LAMP_SCHEDULE_TOOLS=on LAMP_SCHEDULE_SOCKET="$dir/schedule/call.sock" LAMP_SCHEDULE_EVERY=on LAMP_SCHEDULE_MOVE=on LAMP_TIMER_ASKS_HOW_LONG=on LAMP_REMINDERS_HIDDEN_COUNT=on \
    LAMP_SHORT_DONE=on LAMP_VOLUME_KEPT=on LAMP_REQUESTED_AUDIO=on \
    exec /usr/local/bin/lamp-actions --dir "$dir/actions" --bus-root "$dir/bus" >> "$PRIV/actions.log" 2>&1 ) &
  ACTIONSPID=$!
fi
if [ "${LAMP_SKILLS:-on}" = on ] && [ -x /usr/local/bin/lamp-skills ] && [ -d /opt/lampos/builtin-skills ]; then
  mkdir -p -m 700 "$dir/skills" "$dir/skills-state" "$dir/skills-tools"
  for s in /opt/lampos/builtin-skills/*/; do
    [ -f "$s/skill.toml" ] || continue
    /usr/local/bin/lamp-skills install --dir "$dir/skills" --state-dir "$dir/skills-state" "${s%/}" >> "$PRIV/skills-install.log" 2>&1 || true
  done
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  # With run steps this one lamp-skills serves them too (one owner of the tools folder and call socket): lamp-tasks takes a skill's folder only under
  # the lamp's own two paths, so they lead to this lamp's folders. A lamp holding a relay key (runsteps=no) gets neither the paths nor the tasks socket.
  skills="$dir/skills"
  if [ "$runsteps" = yes ]; then
    mkdir -p -m 700 "$dir/skills-dev"
    rmdir /var/lib/lampOS/skills /var/lib/lampOS/skills-dev 2>/dev/null || true
    ln -sfn "$dir/skills" /var/lib/lampOS/skills; ln -sfn "$dir/skills-dev" /var/lib/lampOS/skills-dev
    skills=/var/lib/lampOS/skills
  fi
  ( [ "$runsteps" != yes ] || export LAMP_SKILLS_TASKS_SOCKET=/run/lampos-tasks/skill-task.sock LAMP_SKILLS_DEV_DIR=/var/lib/lampOS/skills-dev
    LAMP_SKILLS_ASK=skip LAMP_SKILL_ROUTINES=on LAMP_OUTPUT_CAPS=on LAMP_LIGHT_REQUESTS=on LAMP_BODY_POSE_ASK=on LAMP_SKILL_READS=on LAMP_SKILL_LINK_NOTE=on LAMP_PRIVATE_ROOM=on LAMP_TOLD_WHEN_ASKED=on LAMP_GUARD_WORDS_V2=on LAMP_REQUESTED_AUDIO=on \
    exec /usr/local/bin/lamp-skills --dir "$skills" --bus-root "$dir/bus" --gaze-socket "$dir/gaze.sock" --mood-socket "$dir/mood.sock" --say-socket "$dir/say.sock" --actions-socket "$dir/actions/call.sock" \
      --tools-dir "$dir/skills-tools" --state-dir "$dir/skills-state" --zone system >> "$PRIV/lamp-skills.log" 2>&1 ) &
  SKILLSPID=$!
  # lamp-policy beside lamp-skills, as the product's unit runs it (lamp-policy.service), on unless LAMP_POLICY=off (there is no shadow mode here: without --act hello and --gate nothing listens to skills/ask, and nothing publishes voice/arrival since #2825, so a shadow run would decide nothing).
  # Its decisions of the hello and of a skill's ask are made by the hard rules in code (never over talk, 20 minutes between hellos, one an hour to a person, the people's
  # quiet-hours rules): without it Welcome back's hello is asked on skills/ask and never answered, so it is not said. The judge model's key is the product's alone: the
  # file here is a placeholder (never a key, never sent), and the judge's address is a closed port on this machine, so nothing leaves it; the rules decide at once, and the
  # judge's shadow question fails and is logged. Without --gate-by-rule, as the unit has it, a news or unprompted ask falls back to its rule when the judge cannot be reached.
  case "${LAMP_POLICY:-on}" in
    off) ;;
    *)
      if [ -x /usr/local/bin/lamp-policy ]; then
        POL="$PRIV/policy"; mkdir -p -m 700 "$POL/log"
        ( umask 077; printf '%s\n' 'placeholder-no-judge-key-in-the-virtual-lamp' > "$POL/judge-key.placeholder" )
        /usr/local/bin/lamp-policy --zone system --hello --act hello --gate --hello-by-rule --rules --key-file "$POL/judge-key.placeholder" --endpoint http://127.0.0.1:9/decisions --log-dir "$POL/log" --bus-root "$dir/bus" >> "$PRIV/lamp-policy.log" 2>&1 &
        KITPIDS+=($!)
        echo "lamp-container: lamp-policy is on: the hello and a skill's ask are decided by its rules, no judge model is asked (log: $PRIV/lamp-policy.log)" >&2
      else
        echo "lamp-container: this image has no lamp-policy: nothing decides a skill's ask" >&2
      fi ;;
  esac
fi

# A program of yours is NOT paired here, behind your back: it pairs the way it pairs with a real lamp, with a code. `pair.mjs` (run by the launcher with
# `docker exec`, and printed once by the launcher when the lamp is up) mints one from this lamp and shows it to whoever asked: never in this
# container's output (`docker logs`) and never in a file. `docker exec` has the image's HOME, not ours, so it finds this lamp through this link.
ln -sfn "$PRIV" "$base/current"

# The lamp's own agent, as the product runs it, three parts in this one container (one user, one network namespace, so 127.0.0.1:7741 and :18789 are shared):
#   1. the forwarder (lamp-cloud's hermes_llm, example `forwarder`): OpenClaw's model calls go to 127.0.0.1:7741 and on to the company relay on the SAME relay key
#      the voice has (the keys folder, [relay] key), with the bearer token the forwarder keeps in /var/lib/lampos-cloud/hermes-token. The key is read here into
#      this one process's environment, never into an argument or the output.
#   2. OpenClaw's gateway on 127.0.0.1:18789 (`openclaw gateway run`, the product's own `gateway` block, a fresh token each start in
#      /var/lib/lampos-openclaw/gateway-token), as lamp-update leaves it.
#   3. lamp-tasks (the product's unit: its flags and its switches, deploy/product/lamp-tasks.service) on DIR/tasks, which lamp-control hands `agent.task` to.
#      Test environment of the virtual lamp only (not in the product unit): LAMP_TASKS_COMPUTER_TASKS=on (a paired computer with the agent grant starts a task) and
#      LAMP_TASKS_COMPUTER_CALLER=same-user (lamp-control is no systemd unit here).
if [ "${#agent[@]}" -gt 0 ]; then
  relay_key="$(sed -n '/^\[relay\]/,/^\[/{s/^key *= *"\(.*\)" *$/\1/p}' "$RELAY_FILE" | head -n 1)"
  if [ -z "$relay_key" ]; then
    echo "lamp-container: no relay key (lamp-sim keys set relay): OpenClaw's model calls have no key, so no agent runs" >&2
  else
    LAMP_RELAY_KEY="$relay_key" /usr/local/bin/lamp-forwarder --state /var/lib/lampos-cloud >> "$PRIV/forwarder.log" 2>&1 &
    AGENTPIDS+=($!)
    unset relay_key
    ( umask 077; head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n' > "$OC/gateway-token" )
    [ -e "$OC/state/openclaw.json" ] || ( umask 077; printf '{"gateway":{"mode":"local","bind":"loopback","port":18789,"auth":{"mode":"token","token":"%s"}}}\n' "$(cat "$OC/gateway-token")" > "$OC/state/openclaw.json" )
    # An earlier run's token is in a kept state folder's config: it is this run's token that the file and the config must agree on.
    sed -i "s/\"token\": *\"[0-9a-f]*\"/\"token\":\"$(cat "$OC/gateway-token")\"/" "$OC/state/openclaw.json"
    # OpenClaw keeps one MCP runtime (one lamp-mcp, one connection to the door) per SESSION until the gateway stops (mcp.sessionIdleTtlMs unset or 0): a session
    # per run filled the door's 4 connections per peer after 3 runs. A minute idle, and its lamp-mcp ends (stdin closed) and lets go of the door.
    # The lamp's say, light and look for OpenClaw: lamp-mcp (Python venv) as an MCP server in openclaw.json, on a pairing of its own. The pairing is minted here by the
    # same pair.mjs a person's program uses, with the grants a say/light/look agent needs and NO camera, microphone or speaker; its code and pin go straight to
    # `lamp pair` and are never printed or written, and the paired home is private (0700, in the lamp's own private folder, gone with the container's run).
    MCPHOME="$PRIV/oc-mcp"; mkdir -p -m 700 "$MCPHOME"
    # lamp-control takes a minute to be ready to mint a code after the lamp's socket is there: asked again (up to a minute) as the launcher's own pairing is.
    # The page pairs itself once the lamp is up, and lamp-control keeps ONE pending code: a code asked for in that moment is undone, so the whole step (a code, then `lamp pair` with it) is tried
    # again, up to 30 times, until one takes.
    pairok=no
    for _ in $(seq 1 30); do
      pairline="$(node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs --name openclaw --grants speak,speech,light,body,look 2>/dev/null)" && [ -n "$pairline" ] || { pairline=""; sleep 1; continue; }
      read -r -a pairwords <<< "$pairline"; pairwords[0]=/opt/lampmcp-venv/bin/lamp
      if LAMPOS_HOME="$MCPHOME" "${pairwords[@]}" >/dev/null 2>&1; then pairok=yes; break; fi
      sleep 2
    done
    if [ "$pairok" = yes ]; then
        node -e 'const fs=require("fs"),f=process.argv[1],c=JSON.parse(fs.readFileSync(f,"utf8"));
          c.mcp=c.mcp||{};c.mcp.sessionIdleTtlMs=60000;c.mcp.servers=c.mcp.servers||{};c.mcp.servers.lamp={command:"/opt/lampmcp-venv/bin/lamp-mcp",args:["--home",process.argv[2]]};
          c.tools=c.tools||{};c.tools.toolSearch={enabled:false};fs.writeFileSync(f,JSON.stringify(c,null,2)+"\n",{mode:0o600});' "$OC/state/openclaw.json" "$MCPHOME" \
          || echo "lamp-container: openclaw.json could not take the lamp-mcp entry" >&2
        # The lamp's guidance for the agent (its AGENTS.md in the work folder lamp-tasks gives it): said once, kept when it is there already.
        WORK=/var/lib/lampos-tasks/harnesses/lamp-tasks/lamp; mkdir -p -m 700 "$WORK"
        if ! grep -qs 'lamp-mcp: the lamp' "$WORK/AGENTS.md"; then
          cat >> "$WORK/AGENTS.md" <<'EOF'

## The lamp (lamp-mcp: the lamp's body here)
You are the lamp's brain; the lamp's body is reached through the MCP tools of the `lamp` server:
- To say something out loud, call `lamp__lamp_say` with the words. There is no speech provider for the `tts` tool: never use it.
- To light the ring, call `lamp__lamp_light` (colour, level, for_ms). To look somewhere, call `lamp__lamp_look` (yaw and pitch in degrees, or at face/ahead).
- A call answered "taken" means the lamp says or does it once the person isn't talking: do not retry in a loop.
- Do small, natural things, only what the task asks: never move, light up or speak on your own.
EOF
        fi
    else echo "lamp-container: the lamp-mcp pairing did not take: OpenClaw has no lamp tools" >&2; fi
    unset pairline pairwords
    # The forwarder keeps its local token in /var/lib/lampos-cloud/hermes-token (made at its first start); OpenClaw's lampos provider takes it as LAMP_HERMES_TOKEN.
    for _ in $(seq 1 100); do [ -s /var/lib/lampos-cloud/hermes-token ] && break; sleep 0.2; done
    # The host's time zone (the launcher's -e TZ): OpenClaw answers "what time is it" in agents.defaults.userTimezone, else in the process's own zone, and `env -i` below
    # drops TZ, so the agent said UTC to a person on +07. Written into its config (a missing or odd name is not written) and passed on the start line.
    if [ -n "${TZ:-}" ]; then
      node -e 'const fs=require("fs"),f=process.argv[1],z=process.argv[2];if(!/^[A-Za-z0-9_+\/-]+$/.test(z))process.exit(0);const c=JSON.parse(fs.readFileSync(f,"utf8"));
        c.agents=c.agents||{};c.agents.defaults=c.agents.defaults||{};c.agents.defaults.userTimezone=z;fs.writeFileSync(f,JSON.stringify(c,null,2)+"\n",{mode:0o600});' "$OC/state/openclaw.json" "$TZ" \
        || echo "lamp-container: openclaw.json could not take the time zone" >&2
    fi
    ( cd "$OC/state" && exec env -i ${TZ:+TZ="$TZ"} HOME="$OC" OPENCLAW_STATE_DIR="$OC/state" PATH="$OC/node/bin:/usr/bin:/bin" LAMP_HERMES_TOKEN="$(cat /var/lib/lampos-cloud/hermes-token 2>/dev/null)" LAMP_SEARCH_TOKEN="$(cat /var/lib/lampos-cloud/search-token 2>/dev/null)" OPENCLAW_NO_AUTO_UPDATE=1 \
      "$OC/npm/node_modules/.bin/openclaw" gateway run >> "$PRIV/openclaw-gateway.log" 2>&1 ) &
    AGENTPIDS+=($!)
    # lamp-tasks' own rules (found by running it as a plain user): its socket folder is private to this user (0700), the targets file is the user's own (0600) and names the
    # lamp's one target, OpenClaw, which the Harness stub cannot provide.
    mkdir -p -m 700 "$dir/tasks" /var/lib/lampos-tasks/store; chmod 700 /var/lib/lampos-tasks/store
    ( umask 077; printf '%s\n' '{"version":1,"targets":{"lamp":{"machine_id":"0123456789abcdef0123456789abcdef","project":"~/harnesses/lamp-tasks/lamp","engine":"openclaw"}}}' > /var/lib/lampos-tasks/targets.json )
    LAMP_TASKS_STEPS=on LAMP_HARNESS_HOLD_UPDATES=on LAMP_SKILL_TASKS=off LAMP_OPENCLAW_ON_LAMP=on LAMP_OPENCLAW_V1_TOOLS=on LAMP_TASKS_RESUME_CLOSED=on LAMP_TASKS_ONE_SESSION=on \
      LAMP_TASKS_KEPT_SESSION=on LAMP_TASKS_OPENCLAW_DIRECT=on LAMP_TASKS_COMPUTER_TASKS=on LAMP_TASKS_COMPUTER_CALLER=same-user HOME=/var/lib/lampos-tasks \
      /usr/local/bin/lamp-tasks serve --enable --progress --engines-from-machines --targets-from-machines claude --set-up-later --sign-in-by-code --bus-root "$dir/bus" --app-socket "$dir/tasks/app.sock" --socket "$dir/tasks/request.sock" \
      --voice-socket "$dir/tasks/voice.sock" --dir /var/lib/lampos-tasks/store --targets /var/lib/lampos-tasks/targets.json --harness /usr/local/bin/harness >> "$PRIV/tasks.log" 2>&1 &
    AGENTPIDS+=($!)
  fi
fi
if [ "$runsteps" = yes ]; then
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  # The skills folders and lamp-control's admin socket under the lamp's own paths (lamp-tasks and lamp-control name them).
  mkdir -p -m 700 "$dir/skills" "$dir/skills-dev" "$dir/skills-state" "$dir/tasks" /var/lib/lampos-tasks/store; chmod 700 /var/lib/lampos-tasks/store
  rmdir /var/lib/lampOS/skills /var/lib/lampOS/skills-dev 2>/dev/null || true
  ln -sfn "$dir/skills" /var/lib/lampOS/skills; ln -sfn "$dir/skills-dev" /var/lib/lampOS/skills-dev
  ln -sfn "$dir/a.sock" "$PRIV/run-control/admin.sock"
  ( umask 077; printf '%s\n' '{"version":1,"targets":{"lamp":{"machine_id":"0123456789abcdef0123456789abcdef","project":"~/harnesses/lamp-tasks/lamp","engine":"openclaw"}}}' > /var/lib/lampos-tasks/targets.json )
  # Test environment of the virtual lamp only, never in a product unit: no fence, no own cgroup, lamp-skills is no systemd unit here.
  LAMP_TASKS_RUN_FENCE=off LAMP_TASKS_RUN_KEY_FILE="$RELAY_FILE" LAMP_TASKS_RUN_CGROUP=off LAMP_TASKS_SKILL_CALLER=same-user HOME=/var/lib/lampos-tasks \
    /usr/local/bin/lamp-tasks serve --enable --bus-root "$dir/bus" --socket "$dir/tasks/request.sock" \
    --voice-socket "$dir/tasks/voice.sock" --dir /var/lib/lampos-tasks/store --targets /var/lib/lampos-tasks/targets.json --harness /usr/local/bin/harness >> "$PRIV/tasks.log" 2>&1 &
  AGENTPIDS+=($!)
  if [ -z "$SKILLSPID" ]; then # LAMP_SKILLS=off: a lamp-skills for the run steps alone
    LAMP_SKILLS_TASKS_SOCKET=/run/lampos-tasks/skill-task.sock LAMP_SKILLS_ASK=skip LAMP_SKILLS_DEV_DIR=/var/lib/lampOS/skills-dev \
      /usr/local/bin/lamp-skills --dir /var/lib/lampOS/skills --bus-root "$dir/bus" --gaze-socket "$dir/gaze.sock" --mood-socket "$dir/mood.sock" \
      --actions-socket "$dir/actions/call.sock" --say-socket "$dir/say.sock" --tools-dir "$dir/skills-tools" --state-dir "$dir/skills-state" >> "$PRIV/lamp-skills.log" 2>&1 &
    AGENTPIDS+=($!)
  fi
  echo "lamp-container: a skill's run steps run here with no fence (this lamp holds no relay key; the container is the boundary)" >&2
  # No key, no chat model and no agent: think fast and think slow answer one fixed line each, on the sockets the kit's bridge asks.
  node /opt/lampos/lampOS/tools/virtual-lamp/think-standin.mjs /run/lampos-tasks/think.sock /run/lampos-tasks >> "$PRIV/think-standin.log" 2>&1 &
  KITPIDS+=($!)
  echo "lamp-container: think fast is a stand-in here: no model is asked, every prompt gets one fixed line (no relay key)" >&2
  echo "lamp-container: think slow is a stand-in here: no agent runs, every task is answered with one fixed plan after 3 s (no relay key)" >&2
fi
# lamp-memory as the product unit starts it, once the lamp's bus folder exists (the voice asks its socket per call): --dir the mounted folder, the tiered store
# in `shadow`, word searches by match count, a recall fused and the correction pull on, as the unit has them. Not given here: --forget-socket/--forget-group lampos (the app's narrow forget socket, a group this container has not).
if [ -n "${LAMP_SIM_MEMORY_SOCKET:-}" ]; then
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  LAMP_MEMORY_TIERS=shadow LAMP_MEMORY_RANK_MATCH_FIRST=on LAMP_MEMORY_RECALL_FUSED=on LAMP_MEMORY_CORRECTION_PULL=on /usr/local/bin/lamp-memory --dir "$MEM" --socket "$LAMP_SIM_MEMORY_SOCKET" --keep-days 30 --zone system --memory-days --bus-root "$dir/bus" >> "$PRIV/memory.log" 2>&1 &
  MEMPID=$!
fi
# The developer kit's door (dev/bridge: `lm` and `import lamp`, port 8765), against this lamp's own bus and sockets. A real lamp has it behind the developer
# switch; this one is your own computer's, so it is ON, and LAMP_KIT=off (the launcher's --no-kit) leaves it out. It asks no pairing, so it listens on this
# container's loopback only, behind the same relay as the door (the host side of the published port, which the launcher puts on 127.0.0.1).
if [ "${LAMP_KIT:-on}" = on ] && [ -x /usr/local/bin/lamp-bridge ]; then
  for _ in $(seq 1 100); do [ -d "$dir/bus" ] && break; sleep 0.2; done
  # The bridge, and a program written for a lamp, look for each part's socket under /run: links to where this container's parts put theirs.
  KIT="$dir/kit-run"
  mkdir -p -m 700 "$KIT" "$KIT/lampos-say" "$KIT/lampos-body" "$KIT/lampos-schedule" "$KIT/lampos-memory" "$KIT/lampos-eyes"
  ln -sfn "$KIT" /tmp/lampos-kit      # where the image's /run/lampos-* links lead
  ln -sfn "$dir/say.sock" "$KIT/lampos-say/say.sock"
  ln -sfn "$dir/mood.sock" "$KIT/lampos-body/mood.sock"
  ln -sfn "$dir/gaze.sock" "$KIT/lampos-body/gaze.sock"
  ln -sfn "$dir/actions" "$KIT/lampos-actions"
  ln -sfn "$dir/skills-tools" "$KIT/lampos-skills"
  ln -sfn "$dir/schedule/call.sock" "$KIT/lampos-schedule/call.sock"
  ln -sfn "$PRIV/mem/memory.sock" "$KIT/lampos-memory/memory.sock"
  ln -sfn "$dir/sight.jpg" "$KIT/lampos-eyes/sight.jpg"
  # tasks/call, with the agent (lamp-tasks serves it); think/fast is bound by lamp-tasks itself in the same folder.
  # With no key the think stand-in owns request.sock there.
  [ "$runsteps" = yes ] || [ ! -w /run/lampos-tasks ] || ln -sfn "$dir/tasks/request.sock" /run/lampos-tasks/request.sock
  node /opt/lampos/lampOS/tools/virtual-lamp/who-standin.mjs "$KIT/lampos-eyes/who.sock" >> "$PRIV/who-standin.log" 2>&1 &
  KITPIDS+=($!)
  # A program of yours on the lamp (apps/deploy) runs as this container's one user, with no sandbox, and the door asks no pairing: ON only while the lamp holds
  # no relay key for it to read. With a key it is refused, saying why (the apps folder's name is the refusal).
  if [ -s "$RELAY_FILE" ] || [ -n "$(env | grep -m1 '^LAMPOS_VOICE_')" ]; then
    apps="/dev/null/off: this virtual lamp holds a relay key, and a program of yours could read it"
    echo "lamp-container: the developer kit may not deploy programs here (this lamp holds a relay key)" >&2
  else
    apps="$dir/apps"; mkdir -p -m 700 "$apps"
    echo "lamp-container: the developer kit may deploy programs here (this lamp holds no relay key)" >&2
  fi
  /usr/local/bin/lamp-bridge --bind 127.0.0.1 --port 8765 --bus-root "$dir/bus" --apps "$apps" >> "$PRIV/bridge.log" 2>&1 &
  KITPIDS+=($!)
  node /opt/lampos/lampOS/tools/virtual-lamp/door-relay.mjs "$IP" 8765 &
  KITPIDS+=($!)
fi
wait "$TRY"
