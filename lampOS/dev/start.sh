#!/bin/sh
# From nothing to a moving lamp in one command, on a Mac or Linux:
#   curl -LsSf https://raw.githubusercontent.com/autonomous-ai/lampOS/lamp-voice/lampOS/dev/start.sh | sh
# With several lamps around, name yours (from its label):
#   curl -LsSf .../start.sh | sh -s -- lamp-1a2b
# With no lamp, a virtual one in Docker (the image downloads while the kit installs):
#   curl -LsSf .../start.sh | sh -s -- --virtual
# It installs uv if there is none (which brings its own Python: no system Python, no sudo), then the
# lamp kit (lm), then runs `lm hello`: your lamp is found on this network and nods once. The lamp
# needs Connect SDK on in its app. LAMPOS_KIT names another wheel to install (CI: the checkout's).
# For --virtual: LAMPOS_VIRTUAL_IMAGE names another image; LAMPOS_KIT_PORT, LAMPOS_DOOR_PORT and
# LAMPOS_PAGE_PORT move its ports (8765, 7731, 8737, on this computer's loopback only).
set -eu

# All in a function, so a download cut off part way runs nothing.
main() {
    version=0.1.56
    # The virtual lamp's image. To be pinned by digest (name@sha256:...) once it is published.
    virtual_image=ghcr.io/autonomous-ai/lampos-virtual:latest
    kit=${LAMPOS_KIT:-https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-$version/lampos_kit-$version-py3-none-any.whl}
    given_path=$PATH
    PATH="$HOME/.local/bin:$PATH"
    virtual=
    if [ "${1:-}" = --virtual ]; then
        shift
        [ $# -eq 0 ] || { echo "start.sh: --virtual takes nothing after it (the virtual lamp has no name)" >&2; return 2; }
        virtual=yes
        virtual_check || return $?
    fi
    if ! command -v uv >/dev/null 2>&1; then
        echo "installing uv (https://docs.astral.sh/uv/)..."
        if command -v curl >/dev/null 2>&1; then
            curl -LsSf https://astral.sh/uv/install.sh | sh
        else
            wget -qO- https://astral.sh/uv/install.sh | sh
        fi
    fi
    echo "installing the lamp kit..."
    uv tool install --quiet --force --python 3.12 "$kit"
    bin=$(uv tool dir --bin)
    status=0
    if [ -n "$virtual" ]; then
        virtual_lamp || status=$?
    else
        "$bin/lm" hello "$@" || status=$?
    fi
    case ":$given_path:" in
        *":$bin:"*) ;;
        *) printf 'for lm in this terminal:\n  export PATH="%s:$PATH"\n' "$bin" ;;
    esac
    return "$status"
}

# Before anything is installed: Docker answers and the ports are free. Then the image starts
# downloading, so it comes while uv and the kit do.
virtual_check() {
    image=${LAMPOS_VIRTUAL_IMAGE:-$virtual_image}
    name=lampos-virtual
    kit_port=${LAMPOS_KIT_PORT:-8765}
    door_port=${LAMPOS_DOOR_PORT:-7731}
    page_port=${LAMPOS_PAGE_PORT:-8737}
    pull=
    pull_log=
    running=
    command -v docker >/dev/null 2>&1 || { echo "start.sh: a virtual lamp needs Docker (https://docs.docker.com/get-docker/)" >&2; return 2; }
    docker info >/dev/null 2>&1 || { echo "start.sh: Docker is installed but does not answer: start Docker Desktop (or the docker service), then run the same command again" >&2; return 2; }
    if docker ps --format '{{.Names}}' | grep -qx "$name"; then
        # The one running keeps the ports it was started with.
        kit_port=$(docker port "$name" 8765 2>/dev/null | head -n 1 | sed 's/.*://')
        [ -n "$kit_port" ] || { echo "start.sh: a container named $name is running without the kit's port: stop it (docker rm -f $name), then run the same command again" >&2; return 1; }
        running=yes
        return 0
    fi
    if docker ps -a --format '{{.Names}}' | grep -qx "$name"; then
        echo "start.sh: a stopped container named $name is there: remove it (docker rm $name), then run the same command again" >&2
        return 1
    fi
    for port in "$kit_port" "$door_port" "$page_port"; do
        if port_taken "$port"; then
            echo "start.sh: port $port is in use on this computer: stop what uses it, or pick another (LAMPOS_KIT_PORT, LAMPOS_DOOR_PORT, LAMPOS_PAGE_PORT)" >&2
            return 1
        fi
    done
    if docker image inspect "$image" >/dev/null 2>&1; then
        echo "image: already here"
        return 0
    fi
    pull_log=$(mktemp)
    trap virtual_clean EXIT
    trap 'exit 130' INT
    trap 'exit 143' TERM HUP
    pull_began=$(date +%s)
    docker pull "$image" >"$pull_log" 2>&1 &
    pull=$!
    echo "image: downloading $image while the kit installs..."
}

# curl's exit 7 is "nothing answered": anything else means something listens. No curl: Docker will say.
port_taken() {
    command -v curl >/dev/null 2>&1 || return 1
    answer=0
    curl -s -o /dev/null --max-time 2 "http://127.0.0.1:$1/" 2>/dev/null || answer=$?
    [ "$answer" -ne 7 ]
}

virtual_clean() {
    [ -z "$pull" ] || kill "$pull" 2>/dev/null || true
    [ -z "$pull_log" ] || rm -f "$pull_log"
}

virtual_lamp() {
    if [ -n "$running" ]; then
        echo "a virtual lamp is already running here: using it"
    else
        virtual_start || return $?
    fi
    # The door answers some seconds after the container starts.
    tries=0
    until "$bin/lm" --lamp "127.0.0.1:$kit_port" echo light/state --once --timeout 2 >/dev/null 2>&1; do
        tries=$((tries + 1))
        if [ "$tries" -ge 60 ] || ! docker ps --format '{{.Names}}' | grep -qx "$name"; then
            echo "start.sh: the virtual lamp did not come up. Its last lines:" >&2
            docker logs --tail 15 "$name" >&2 || true
            echo "remove it (docker rm -f $name), then run the same command again" >&2
            return 1
        fi
        sleep 1
    done
    "$bin/lm" hello "127.0.0.1:$kit_port" || return $?
    page=$(docker logs "$name" 2>&1 | grep -Eom1 'http://(localhost|127\.0\.0\.1):[0-9]+[^ ]*' || true)
    [ -z "$page" ] || echo "see it move: $page"
    echo "stop the virtual lamp: docker rm -f $name"
}

virtual_start() {
    if [ -n "$pull" ]; then
        waited=0
        while kill -0 "$pull" 2>/dev/null; do
            sleep 1
            waited=$((waited + 1))
            [ $((waited % 5)) -ne 0 ] || echo "image: still downloading ($(($(date +%s) - pull_began)) s)"
        done
        pulled=0
        wait "$pull" || pulled=$?
        pull=
        if [ "$pulled" -ne 0 ]; then
            echo "start.sh: the image did not download. Docker said:" >&2
            tail -n 5 "$pull_log" >&2
            echo "the lamp kit is installed; run the same command again" >&2
            return 1
        fi
        echo "image: ready ($(($(date +%s) - pull_began)) s)"
    fi
    # The lamp holds no key and mounts nothing of yours. Its folders are private to the user it runs as.
    uid=1000
    gid=1000
    user=
    if [ "$(uname -s)" = Linux ]; then
        uid=$(id -u)
        gid=$(id -g)
        user="--user $uid:$gid"
    fi
    zone=${TZ:-}
    if [ -z "$zone" ]; then
        link=$(readlink /etc/localtime 2>/dev/null || true)
        case "$link" in */zoneinfo/*) zone=${link#*/zoneinfo/} ;; esac
    fi
    case "$zone" in *[!A-Za-z0-9_+/-]*) zone= ;; esac
    echo "starting the virtual lamp..."
    # $user and the zone are split on purpose: none of them can hold a space.
    # shellcheck disable=SC2086
    docker run -d --init --name "$name" $user ${zone:+-e TZ=$zone} \
        --tmpfs "/lamp:rw,mode=0700,uid=$uid,gid=$gid,size=128m" \
        --tmpfs "/run/lampos-tasks:rw,mode=0700,uid=$uid,gid=$gid,size=1m" \
        -e "LAMP_DOOR_PORT=$door_port" -e "LAMP_PAGE_PORT=$page_port" \
        -p "127.0.0.1:$door_port:$door_port" -p "127.0.0.1:$page_port:$page_port" -p "127.0.0.1:$kit_port:8765" \
        "$image" >/dev/null || { echo "start.sh: Docker did not start the virtual lamp" >&2; return 1; }
}

main "$@"
