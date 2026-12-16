#!/usr/bin/env bash
# camera-demand-check.sh IMAGE: the developer kit's camera demand reaches lamp-sim whenever the camera is on demand, whether the entrypoint added --camera
# (the default) or you gave your own bare --camera; and not with --camera=always (always open) or the plain body (no camera). It reads the variable in lamp-sim's own
# environment inside the container and starts nothing else; no ports are published. Exit 0 when all four held.
set -u
IMAGE=${1:?usage: camera-demand-check.sh IMAGE}
NAME=lampos-virtual-camdemand-$$
uid=1000; gid=1000; user=()
if [ "$(uname -s)" = Linux ]; then uid="$(id -u)"; gid="$(id -g)"; user=(--user "$uid:$gid"); fi
tmp=(--tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m" --tmpfs "/run/lampos-tasks:rw,mode=0700,uid=$uid,gid=$gid,size=1m")
fail() { echo "camera-demand: FAIL: $*" >&2; docker logs "$NAME" 2>&1 | tail -n 15 >&2; exit 1; }
trap 'docker rm -f "$NAME" >/dev/null 2>&1' EXIT
# one WANT LABEL ARGS...: start the lamp with ARGS, then say whether lamp-sim has LAMP_SIM_CAMERA_WANTED (want yes) or not (want no).
one() {
  want=$1; label=$2; shift 2
  docker rm -f "$NAME" >/dev/null 2>&1
  docker run -d --init --name "$NAME" ${user[@]+"${user[@]}"} "${tmp[@]}" "$IMAGE" "$@" >/dev/null || fail "docker run ($label)"
  for _ in $(seq 1 150); do docker logs "$NAME" 2>&1 | grep -q 'Open this on this computer' && break; sleep 0.5; done
  got=$(docker exec "$NAME" sh -c 'for p in /proc/[0-9]*; do
      case "$(tr "\0" " " < $p/cmdline 2>/dev/null)" in "/usr/local/bin/lamp-sim "*) tr "\0" "\n" < $p/environ | grep -q "^LAMP_SIM_CAMERA_WANTED=" && echo yes || echo no; break ;; esac
    done')
  [ "$got" = "$want" ] || fail "$label: the kit's camera demand was '$got', wanted '$want'"
  echo "camera-demand: $label: $got, as it should"
}
one yes "default (--body mujoco)" --body mujoco
one yes "your own --camera" --body mujoco --camera
one no  "--camera=always" --body mujoco --camera=always
one no  "the plain body"
echo "camera-demand: OK"
