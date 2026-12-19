#!/usr/bin/env bash
# The virtual lamp in a container, ONE command, on macOS (Apple silicon or Intel, Docker Desktop) and Linux (sim-2, 30 Nov):
#
#   tools/virtual-lamp-docker.sh [--build [--full]] [--body mujoco] [--no-kit]
#   tools/virtual-lamp-docker.sh keys set relay     (the voice relay's key, asked in this terminal, kept in $LAMPOS_VIRTUAL_HOME/keys; `keys set relay --stdin` takes one line piped in)
#   tools/virtual-lamp-docker.sh pair [--name NAME] [--grants a,b]   (a fresh pairing code for a program of yours, in the command a real lamp takes)
#   tools/virtual-lamp-docker.sh sim people 1 | sim air co2_ppm=1500 | sim hear "good night lamp" | sim sound door   (what pai-sim does by hand on a lamp: the lamp's own folder is found in the container, you never type it)
#
# Starts the image (os/tools/virtual-lamp/Dockerfile): the lamp, its 3D page and a door for a program of your own. It prints ONE
# page address (a plain http://localhost:PORT/, no key: the page answers only to this computer and its own address; Ctrl-C stops and removes the container). Both ports are published on this computer's
# loopback only (127.0.0.1), so the lamp's door is not open to the network you are on: 7731 is the door for the SDK, lamp-mcp and
# OpenClaw, 8737 the page. A program of yours pairs the way it pairs with a REAL lamp: this command prints one line, `lamp pair CODE --pin PIN --host
# 127.0.0.1 --port 7731 --name my-computer`, in this terminal once the lamp is up (the page's "add a computer" button and `pair` below make another; a code
# lives five minutes). The code and pin are shown here and on the page and nowhere else: never in `docker logs`, never in a file. A pairing code gives no
# camera, microphone or speaker unless you ask: `pair --grants body,light,camera`.
# The container gets no host camera and no host microphone or speaker (Docker Desktop passes none in). Instead the PAGE is the lamp's microphone and speaker (the
# browser asks for the microphone once: say "hey lamp"; the real voice needs the relay key, `keys set relay` above), and the room's camera wall is the browser's camera,
# only when you click "camera wall" and the browser grants it (drawn on the wall, kept nowhere). The page's buttons stand in for the rest of what a room does.
# The lamp’s camera (a program's cameraSnapshot, the page's camera row) is the MuJoCo body's head camera: with `--body mujoco` it is on, drawn only while a program asks
# (pai-sim's `--camera`; pass your own `--camera=always` to keep it on). The plain body has no camera in a container: it stays closed, and the start says so.
#   --build        build the image from this checkout first (20 to 25 minutes the first time) instead of pulling it; it uses 1 compile job per 3 GB of the memory Docker has
#                  (2 on Docker Desktop's default 6 GB, at most 4); LAMPOS_BUILD_JOBS=N overrides
#   --full         with --build: the full image, which adds the lamp's agent (OpenClaw, for a lamp with a relay key) and lamp-mcp; without it the lite image is built
#   --no-kit       leave the developer kit out. Without it `pai` and `import pai` (sdk/) work on this lamp with no pairing: `export ROBOT=127.0.0.1:8765`
#                  (published on 127.0.0.1 only; any program on this computer can use it); LAMPOS_KIT_PORT picks another port. Deploying a program (apps/deploy)
#                  works only on a lamp with NO relay key (it runs beside it, with no sandbox); with a key set it is refused. `keys set` wants the lamp stopped.
#   LAMPOS_DOOR_PORT / LAMPOS_PAGE_PORT   other ports on this computer when 7731 / 8737 are taken (the same number inside)
#   Memory: what the lamp keeps from one day to the next (pai-memory, the product's own service, run unmodified in the container) lives in $LAMPOS_VIRTUAL_HOME/memory (0700),
#                  so it survives a restart, --build and a new image. The lamp's agent (OpenClaw) keeps its own state there too (memory/openclaw-state: its sessions and what it remembers;
#                  memory/tasks: its work folder and pai-tasks' store), so what you told it is still known after a restart. To make the lamp forget everything, stop it and delete that folder (rm -rf ~/.lampos-virtual/memory).
#   tools/virtual-lamp-docker.sh forget-session    (lamp stopped) clear the agent's conversation, keep its notes and memory
#   LAMPOS_VIRTUAL_IMAGE   the image to run (default ghcr.io/autonomous-ai/lampos-virtual-lamp:stable, built from the stable feed's commit)
#   LAMPOS_VIRTUAL_NAME    the container's name (default lampos-virtual): used by the run, `pair`, `sim` and the stop; give each lamp on one computer its own, with its own ports
set -euo pipefail
# The command this launcher is run as, in the tips it prints. A template that runs it from another folder (the template's scripts/lamp.sh runs it from .vendor/)
# sets LAMPOS_PAIR_HINT to what the person types there ("scripts/lamp.sh pair"); unset, the tips name this file.
hint="${LAMPOS_PAIR_HINT:-$0 pair}"; me="${hint% pair}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"          # .../os
image="${LAMPOS_VIRTUAL_IMAGE:-ghcr.io/autonomous-ai/lampos-virtual-lamp:stable}"
LOCAL_TAG=lampos-virtual:local
folder="${LAMPOS_VIRTUAL_HOME:-$HOME/.lampos-virtual}"
name="${LAMPOS_VIRTUAL_NAME:-lampos-virtual}"          # the container; the image is lampos-virtual too, by its own variable
command -v docker >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is needed (Docker Desktop on a Mac, https://docs.docker.com/get-docker/)" >&2; exit 2; }
docker info >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is installed but not running: start Docker Desktop (or the docker service)" >&2; exit 2; }

# --build may stand anywhere among the arguments (`--body mujoco --build` as well as `--build --body mujoco`); the rest goes to the container.
build=0; full=(); kit=on; rest=()
for arg in "$@"; do if [ "$arg" = --build ]; then build=1; elif [ "$arg" = --full ]; then full=(--target full); elif [ "$arg" = --no-kit ]; then kit=off; else rest+=("$arg"); fi; done
set -- ${rest[@]+"${rest[@]}"}
[ "${1:-}" = -- ] && shift
# An image you built here with --build is the one to run (and to set the relay key in) next time, unless you name another.
if [ "$build" = 0 ] && [ -z "${LAMPOS_VIRTUAL_IMAGE:-}" ] && docker image inspect "$LOCAL_TAG" >/dev/null 2>&1; then image="$LOCAL_TAG"; fi
if [ ${#full[@]} -gt 0 ] && [ "$build" = 0 ]; then echo "virtual-lamp-docker: --full goes with --build (or LAMPOS_VIRTUAL_IMAGE=ghcr.io/autonomous-ai/lampos-virtual-lamp:stable-full)" >&2; exit 2; fi
if [ "$build" = 1 ]; then
  image="${LAMPOS_VIRTUAL_IMAGE:-lampos-virtual:local}"
  root="$(cd "$here/.." && pwd)"
  [ -f "$root/robots/lamp/hardware/cad/glb/lamp.glb" ] && ! head -c 40 "$root/robots/lamp/hardware/cad/glb/lamp.glb" | grep -q git-lfs \
    || { echo "virtual-lamp-docker: the lamp's 3D model is a Git LFS pointer: run \`git lfs pull\` first" >&2; exit 2; }
  # One rustc needs about 3 GB: with Docker Desktop's default 6 GB two at a time fit, four ran out of memory. LAMPOS_BUILD_JOBS=N sets it.
  mem_kb="$(docker info --format '{{.MemTotal}}' 2>/dev/null | awk '{print int($1/1024)}')"
  jobs="${LAMPOS_BUILD_JOBS:-$(awk -v kb="${mem_kb:-0}" 'BEGIN{j=int(kb/1024/1024/3); if(j<1)j=1; if(j>4)j=4; print j}')}"
  echo "virtual-lamp-docker: building with $jobs parallel compile jobs (Docker has ${mem_kb:-?} KB of memory; LAMPOS_BUILD_JOBS=N to change)" >&2
  docker build ${full[@]+"${full[@]}"} --build-arg "JOBS=$jobs" -f "$here/tools/virtual-lamp/Dockerfile" -t "$image" "$root"
fi

# `pair`: a fresh code from the running lamp, one line (the command a real lamp takes), shown here only.
if [ "${1:-}" = pair ]; then
  shift
  docker ps --format '{{.Names}}' | grep -qx "$name" || { echo "virtual-lamp-docker: no virtual lamp is running (start it first)" >&2; exit 1; }
  exec docker exec "$name" node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs "$@"
fi
# `sim ARGS...`: pai-sim's own stimuli on the running lamp (`people 1`, `air co2_ppm=1500`, `hear TEXT`, `sound door`, `touch tap`, `hand`), with the lamp's folder
# (the newest .lampsim-try-* of the container's /lamp/current) added as the last argument: a team never types it.
if [ "${1:-}" = sim ]; then
  shift
  [ $# -gt 0 ] || { echo "usage: $0 sim people 1 | sim air co2_ppm=1500 | sim hear TEXT | sim sound door | sim touch tap | sim hand" >&2; exit 2; }
  docker ps --format '{{.Names}}' | grep -qx "$name" || { echo "virtual-lamp-docker: no virtual lamp is running (start it first)" >&2; exit 1; }
  dir="$(docker exec "$name" sh -c 'ls -dt /lamp/current/.lampsim-try-* 2>/dev/null | head -n 1')"
  [ -n "$dir" ] || { echo "virtual-lamp-docker: the lamp is not up yet (its folder is not there): wait for its start line, then try again" >&2; exit 1; }
  sim=lamp-sim
  if docker exec "$name" test -x /usr/local/bin/pai-sim; then sim=pai-sim; fi
  exec docker exec "$name" "$sim" "$@" "$dir"
fi
# `forget-session`: the agent's conversation is cleared and its NOTES are kept: the lamp must be stopped. What is removed is OpenClaw's sessions (memory/openclaw-state/agents) and pai-tasks' store (the
# kept session's pointer and its records, memory/tasks/store); MEMORY.md, USER.md and memory/ in the agent's work folder (memory/tasks/harnesses/...) and the voice's memory stay. Delete the whole
# $LAMPOS_VIRTUAL_HOME/memory folder to make the lamp forget everything.
if [ "${1:-}" = forget-session ]; then
  if docker ps --format '{{.Names}}' | grep -qx "$name"; then echo "virtual-lamp-docker: stop the lamp ($name) first: its session is in use" >&2; exit 1; fi
  rm -rf "$folder/memory/openclaw-state/agents" "$folder/memory/tasks/store" "$folder/memory/thread.json"
  echo "virtual-lamp-docker: the agent's conversation is cleared; its notes and the voice's memory are kept ($folder/memory)"
  exit 0
fi
door="${LAMPOS_DOOR_PORT:-7731}"; page="${LAMPOS_PAGE_PORT:-8737}"
for port in "$door" "$page"; do
  [ "${1:-}" = keys ] && break
  if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then echo "virtual-lamp-docker: port $port is in use on this computer (another virtual lamp?): stop it, or pick others with LAMPOS_DOOR_PORT=N LAMPOS_PAGE_PORT=N" >&2; exit 2; fi
done
mkdir -p "$folder/keys" "$folder/memory/openclaw-state" "$folder/memory/tasks" && chmod 700 "$folder" "$folder/keys" "$folder/memory" "$folder/memory/openclaw-state" "$folder/memory/tasks"
# On Linux the container writes the folder as you; Docker Desktop on a Mac maps the owner by itself.
user=(); uid=1000; gid=1000
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
# The lamp's own folder: a tmpfs that is private (0700) to the user the container runs as; pai-sim refuses a folder under a world-writable one.
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m")
# pai-tasks binds its think socket (the kit's think/fast) only in a private folder of its own user.
# Mount existing host data at the paths used by this image, including older tags.
if ! docker image inspect "$image" >/dev/null 2>&1; then docker pull "$image" >/dev/null; fi
layout=$(docker image inspect --format '{{index .Config.Labels "ai.autonomous.sim.layout"}}' "$image")
runtime=lampos; program=lamp
if [ "$layout" = pai ]; then runtime=pai; program=pai; fi
tmp+=(--tmpfs "/run/$runtime-tasks:rw,mode=0700,uid=$uid,gid=$gid,size=1m")
# The keys store (pai-sim keys ...): a folder of yours, 0700, outside any git tree, mounted where pai-sim looks for it.
if [ "${1:-}" = keys ]; then
  # A running keyless lamp may hold programs of yours: a key set now would be theirs to read.
  if [ "${2:-}" = set ] && docker ps --format '{{.Names}}' | grep -qx "$name"; then echo "virtual-lamp-docker: stop the lamp ($name) first, then set the key (it is read at the start)" >&2; exit 1; fi
  # -t only when this terminal is one: `keys set relay --stdin` with one line piped in (a setup script that read the key from a file) is refused by Docker under -t.
  tty=(); [ -t 0 ] && tty=(-t)
  exec docker run --rm -i ${tty[@]+"${tty[@]}"} ${user[@]+"${user[@]}"} "${tmp[@]}" -v "$folder/keys:/home/lamp/.config/lampos" "$image" "$@"
fi
# The developer kit's door (`pai`, `import pai`): 8765 on this computer's loopback, no pairing. A taken 8765 leaves the kit out of this start; a port you named and is taken stops it.
kitport="${LAMPOS_KIT_PORT:-8765}"
if [ "$kit" = on ] && (exec 3<>"/dev/tcp/127.0.0.1/$kitport") 2>/dev/null; then
  if [ -n "${LAMPOS_KIT_PORT:-}" ]; then echo "virtual-lamp-docker: port $kitport is in use on this computer: pick another LAMPOS_KIT_PORT, or --no-kit" >&2; exit 2; fi
  echo "virtual-lamp-docker: port $kitport is in use on this computer, so this lamp starts without the developer kit (pai): LAMPOS_KIT_PORT=N picks another" >&2; kit=off
fi
if [ "$kit" = on ]; then
  kitarg=(-p "127.0.0.1:$kitport:8765")
  echo "virtual-lamp-docker: the developer kit (pai, import pai): export ROBOT=127.0.0.1:$kitport   (no pairing; this computer only; --no-kit leaves it out)" >&2
else
  kitarg=(-e PAI_KIT=off -e LAMP_KIT=off)
fi
# The host's time zone (an IANA name), so "what time is it" is the person's local time and not UTC: $TZ if set, else /etc/localtime's link
# (macOS: /var/db/timezone/zoneinfo/Asia/Bangkok; Linux: /usr/share/zoneinfo/...), else /etc/timezone, else timedatectl. Odd characters: none passed.
tz="${TZ:-}"; tz="${tz#:}"        # POSIX allows a leading colon (`:Asia/Bangkok`): the same name
case "$tz" in *[!A-Za-z0-9_+/-]*) tz="";; esac   # a $TZ that is no IANA name (`<+07>-7`): not passed, and the host's own name is looked for below
if [ -z "$tz" ]; then link="$(readlink /etc/localtime 2>/dev/null || true)"; case "$link" in */zoneinfo/*) tz="${link#*/zoneinfo/}";; esac; fi
[ -n "$tz" ] || tz="$(cat /etc/timezone 2>/dev/null || true)"
[ -n "$tz" ] || tz="$(timedatectl show -p Timezone --value 2>/dev/null || true)"
case "$tz" in ""|*[!A-Za-z0-9_+/-]*) tzarg=();; *) tzarg=(-e "TZ=$tz");; esac
echo "virtual-lamp-docker: try: $0 sim people 1   (someone walks in; also: sim air co2_ppm=1500, sim hear \"good night lamp\", sim sound door)" >&2
# The container runs in the background of this command so that, once the lamp is up, THIS command can print the pairing line itself: what the
# container prints goes to `docker logs`, and a code must not be kept there.
# Phonon, the lamp's own voice on the CPU: a keyless lamp talks with it (docs/simulator-lamp.md). Its model is kept in $LAMPOS_VIRTUAL_HOME/phonon,
# so only the first start fetches it. Not with a relay key (the real voice speaks) or on a silent run (PAI_SIM_SPEAKER=silent, nobody listening).
phonon=yes; if [ -s "$folder/keys/voice-keys.toml" ]; then phonon=no; fi
speakerarg=()
if [ "${PAI_SIM_SPEAKER-${LAMP_SIM_SPEAKER-}}" = silent ]; then
  phonon=no
  speakerarg=(-e PAI_SIM_SPEAKER=silent -e LAMP_SIM_SPEAKER=silent)
fi
phononarg=()
if [ "$phonon" = yes ]; then
  mkdir -p "$folder/phonon" && chmod 700 "$folder/phonon"
  phononarg=(-v "$folder/phonon:/phonon"); voice="${PAI_PHONON_VOICE:-${LAMPOS_PHONON_VOICE:-}}"; [ -z "$voice" ] || phononarg+=(-e "PAI_PHONON_VOICE=$voice" -e "LAMP_PHONON_VOICE=$voice")
  # An image from before Phonon says nothing: ask the image for the binary and say so here (exit 1 = no binary; any other failure is the run's to report).
  has=0; docker run --rm --entrypoint test "$image" -x "/usr/local/bin/$program-phonon" >/dev/null || has=$?
  if [ "$has" = 1 ]; then
    echo "virtual-lamp-docker: the image $image has no Phonon (the lamp's own voice), so this lamp will not talk with it. Get a newer image (docker pull $image) or build one from this checkout (--build)." >&2
  elif [ ! -s "$folder/phonon/phonon-31m-en/model.q8.gguf" ]; then
    # The first start downloads the voice: said here once, before the model is kept.
    echo "virtual-lamp-docker: Phonon: not ready: downloading the voice (about 65 MB, this first start only). Until it is in, say answers 'not ready' and makes no sound." >&2
  fi
fi
# The voice's same-voice check (docs/simulator-lamp.md): its model (about 30 MB, the product's pinned release, checked by size and SHA-256) is kept in $LAMPOS_VIRTUAL_HOME/models, so only the first start with a key fetches it.
mkdir -p "$folder/models" && chmod 700 "$folder/models"
docker run --rm --init --name "$name" ${user[@]+"${user[@]}"} "${tmp[@]}" ${phononarg[@]+"${phononarg[@]}"} ${speakerarg[@]+"${speakerarg[@]}"} -v "$folder/models:/models" ${tzarg[@]+"${tzarg[@]}"} \
  -e "PAI_DOOR_PORT=$door" -e "PAI_PAGE_PORT=$page" -e "LAMP_DOOR_PORT=$door" -e "LAMP_PAGE_PORT=$page" -p "127.0.0.1:$door:$door" -p "127.0.0.1:$page:$page" "${kitarg[@]}" \
  -v "$folder/keys:/home/lamp/.config/lampos" -v "$folder/memory:/memory" \
  -v "$folder/memory/openclaw-state:/var/lib/$runtime-openclaw/state" -v "$folder/memory/tasks:/var/lib/$runtime-tasks" "$image" "$@" &
lamp=$!
(
  for _ in $(seq 1 600); do
    kill -0 "$lamp" 2>/dev/null || exit 0
    if line="$(docker exec "$name" node /opt/lampos/lampOS/tools/virtual-lamp/pair.mjs 2>/dev/null)" && [ -n "$line" ]; then
      printf '\n  To pair a program of your own (the same command as for a real lamp; this code lives 5 minutes; `%s` makes another):\n\n    %s\n\n' "$hint" "$line"
      exit 0
    fi
    sleep 1
  done
) &
poller=$!
stopping() { docker stop "$name" >/dev/null 2>&1 || true; kill "$poller" 2>/dev/null || true; wait "$lamp" 2>/dev/null; exit 0; }
trap stopping INT TERM
wait "$lamp" && status=0 || status=$?
kill "$poller" 2>/dev/null || true
exit "$status"
