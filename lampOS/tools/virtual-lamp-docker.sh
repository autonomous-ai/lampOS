#!/usr/bin/env bash
# The virtual lamp in a container, ONE command, on macOS (Apple silicon or Intel, Docker Desktop) and Linux (sim-2, 30 Nov):
#
#   tools/virtual-lamp-docker.sh [--build] [--body mujoco]
#   tools/virtual-lamp-docker.sh keys set relay     (the voice relay's key, asked in this terminal, kept in $LAMPOS_VIRTUAL_HOME/keys)
#
# Starts the image (lampOS/tools/virtual-lamp/Dockerfile): the lamp, its 3D page and a door for a program of your own. It prints ONE
# page address (a plain http://localhost:PORT/, no key: the page answers only to this computer and its own address; Ctrl-C stops and removes the container). Both ports are published on this computer's
# loopback only (127.0.0.1), so the lamp's door is not open to the network you are on: 7731 is the door for the SDK, lamp-mcp and
# OpenClaw, 8737 the page. The lamp's pairing for a program on THIS computer is written into a folder you keep,
# `$LAMPOS_VIRTUAL_HOME` (default ~/.lampos-virtual); use it with  export LAMPOS_HOME=~/.lampos-virtual/sdk
# The container gets no host camera and no host microphone or speaker (Docker Desktop passes none in). Instead the PAGE is the lamp's microphone and speaker (the
# browser asks for the microphone once: say "hey lamp"; the real voice needs the relay key, `keys set relay` above), and the room's camera wall is the browser's camera,
# only when you click "camera wall" and the browser grants it (drawn on the wall, kept nowhere). The page's buttons stand in for the rest of what a room does.
#   --build        build the image from this checkout first (20 to 25 minutes the first time) instead of pulling it
#   LAMPOS_DOOR_PORT / LAMPOS_PAGE_PORT   other ports on this computer when 7731 / 8737 are taken (the same number inside)
#   LAMPOS_VIRTUAL_IMAGE   the image to run (default ghcr.io/autonomous-ai/lampos-virtual:latest)
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"          # .../lampOS
image="${LAMPOS_VIRTUAL_IMAGE:-ghcr.io/autonomous-ai/lampos-virtual:latest}"
LOCAL_TAG=lampos-virtual:local
folder="${LAMPOS_VIRTUAL_HOME:-$HOME/.lampos-virtual}"
command -v docker >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is needed (Docker Desktop on a Mac, https://docs.docker.com/get-docker/)" >&2; exit 2; }
docker info >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is installed but not running: start Docker Desktop (or the docker service)" >&2; exit 2; }

# --build may stand anywhere among the arguments (`--body mujoco --build` as well as `--build --body mujoco`); the rest goes to the container.
build=0; rest=()
for arg in "$@"; do if [ "$arg" = --build ]; then build=1; else rest+=("$arg"); fi; done
set -- ${rest[@]+"${rest[@]}"}
[ "${1:-}" = -- ] && shift
# Nothing is published yet: an image you built here with --build is the one to run (and to set the relay key in) next time, unless you name another.
if [ "$build" = 0 ] && [ -z "${LAMPOS_VIRTUAL_IMAGE:-}" ] && docker image inspect "$LOCAL_TAG" >/dev/null 2>&1; then image="$LOCAL_TAG"; fi
if [ "$build" = 1 ]; then
  image="${LAMPOS_VIRTUAL_IMAGE:-lampos-virtual:local}"
  root="$(cd "$here/.." && pwd)"
  [ -f "$root/robots/lamp/hardware/cad/glb/lamp.glb" ] && ! head -c 40 "$root/robots/lamp/hardware/cad/glb/lamp.glb" | grep -q git-lfs \
    || { echo "virtual-lamp-docker: the lamp's 3D model is a Git LFS pointer: run \`git lfs pull\` first" >&2; exit 2; }
  docker build -f "$here/tools/virtual-lamp/Dockerfile" -t "$image" "$root"
fi

door="${LAMPOS_DOOR_PORT:-7731}"; page="${LAMPOS_PAGE_PORT:-8737}"
for port in "$door" "$page"; do
  [ "${1:-}" = keys ] && break
  if (exec 3<>"/dev/tcp/127.0.0.1/$port") 2>/dev/null; then echo "virtual-lamp-docker: port $port is in use on this computer (another virtual lamp?): stop it, or pick others with LAMPOS_DOOR_PORT=N LAMPOS_PAGE_PORT=N" >&2; exit 2; fi
done
mkdir -p "$folder/keys" && chmod 700 "$folder" "$folder/keys"
# On Linux the container writes the folder as you; Docker Desktop on a Mac maps the owner by itself.
user=(); uid=1000; gid=1000
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
# The lamp's own folder: a tmpfs that is private (0700) to the user the container runs as; lamp-sim refuses a folder under a world-writable one.
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m")
# The keys store (lamp-sim keys ...): a folder of yours, 0700, outside any git tree, mounted where lamp-sim looks for it.
if [ "${1:-}" = keys ]; then
  exec docker run --rm -it ${user[@]+"${user[@]}"} "${tmp[@]}" -v "$folder/keys:/home/lamp/.config/lampos" "$image" "$@"
fi
exec docker run --rm --init --name lampos-virtual ${user[@]+"${user[@]}"} "${tmp[@]}" \
  -e "LAMP_DOOR_PORT=$door" -e "LAMP_PAGE_PORT=$page" -p "127.0.0.1:$door:$door" -p "127.0.0.1:$page:$page" \
  -v "$folder:/pairing" -v "$folder/keys:/home/lamp/.config/lampos" "$image" "$@"
