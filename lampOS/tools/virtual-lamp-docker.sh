#!/usr/bin/env bash
# The virtual lamp in a container, ONE command, on macOS (Apple silicon or Intel, Docker Desktop) and Linux (sim-2, 30 Nov):
#
#   tools/virtual-lamp-docker.sh [--build]
#   tools/virtual-lamp-docker.sh keys set relay     (the voice relay's key, asked in this terminal, kept in $LAMPOS_VIRTUAL_HOME/keys)
#
# Starts the image (lampOS/tools/virtual-lamp/Dockerfile): the lamp, its 3D page and a door for a program of your own. It prints ONE
# page address (the token in it is the key; Ctrl-C stops and removes the container). Both ports are published on this computer's
# loopback only (127.0.0.1), so the lamp's door is not open to the network you are on: 7731 is the door for the SDK, lamp-mcp and
# OpenClaw, 8737 the page. The lamp's pairing for a program on THIS computer is written into a folder you keep,
# `$LAMPOS_VIRTUAL_HOME` (default ~/.lampos-virtual); use it with  export LAMPOS_HOME=~/.lampos-virtual/sdk
# The container has no camera and no microphone (a laptop's are not passed in); the page's buttons stand in for what a room does.
#   --build        build the image from this checkout first (20 to 25 minutes the first time) instead of pulling it
#   LAMPOS_DOOR_PORT / LAMPOS_PAGE_PORT   other ports on this computer when 7731 / 8737 are taken (the same number inside)
#   LAMPOS_VIRTUAL_IMAGE   the image to run (default ghcr.io/autonomous-ai/lampos-virtual:latest)
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"          # .../lampOS
image="${LAMPOS_VIRTUAL_IMAGE:-ghcr.io/autonomous-ai/lampos-virtual:latest}"
folder="${LAMPOS_VIRTUAL_HOME:-$HOME/.lampos-virtual}"
command -v docker >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is needed (Docker Desktop on a Mac, https://docs.docker.com/get-docker/)" >&2; exit 2; }
docker info >/dev/null 2>&1 || { echo "virtual-lamp-docker: Docker is installed but not running: start Docker Desktop (or the docker service)" >&2; exit 2; }

build=0
if [ "${1:-}" = --build ]; then build=1; shift; fi
[ "${1:-}" = -- ] && shift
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
# The host's time zone (an IANA name), so "what time is it" is the person's local time and not UTC: $TZ if set, else /etc/localtime's link
# (macOS: /var/db/timezone/zoneinfo/Asia/Bangkok; Linux: /usr/share/zoneinfo/...), else /etc/timezone, else timedatectl. Odd characters: none passed.
tz="${TZ:-}"; tz="${tz#:}"        # POSIX allows a leading colon (`:Asia/Bangkok`): the same name
case "$tz" in *[!A-Za-z0-9_+/-]*) tz="";; esac   # a $TZ that is no IANA name (`<+07>-7`): not passed, and the host's own name is looked for below
if [ -z "$tz" ]; then link="$(readlink /etc/localtime 2>/dev/null || true)"; case "$link" in */zoneinfo/*) tz="${link#*/zoneinfo/}";; esac; fi
[ -n "$tz" ] || tz="$(cat /etc/timezone 2>/dev/null || true)"
[ -n "$tz" ] || tz="$(timedatectl show -p Timezone --value 2>/dev/null || true)"
case "$tz" in ""|*[!A-Za-z0-9_+/-]*) tzarg=();; *) tzarg=(-e "TZ=$tz");; esac
exec docker run --rm --init --name lampos-virtual ${user[@]+"${user[@]}"} "${tmp[@]}" ${tzarg[@]+"${tzarg[@]}"} \
  -e "LAMP_DOOR_PORT=$door" -e "LAMP_PAGE_PORT=$page" -p "127.0.0.1:$door:$door" -p "127.0.0.1:$page:$page" \
  -v "$folder:/pairing" -v "$folder/keys:/home/lamp/.config/lampos" "$image" "$@"
