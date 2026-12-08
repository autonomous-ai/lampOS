#!/bin/sh
# Desk Mac: sh http-tail-18572-slot.sh KIT NEW_OUTPUT_DIR
# The second entry point is called from the fresh remote staging directory.
set -eu
umask 077
guard_sha=c23af8cdb90e0f5ee05668a3d1ddb56f590159239b10fc54d173f1fe2f1a3972
if [ "$#" -eq 1 ] && [ "$1" = "--collect" ]; then
    printf '%s  %s\n' "$guard_sha" http-tail-18572.py | sha256sum -c - >&2
    probe=0
    python3 -I http-tail-18572.py /etc/lampOS/voice/second.json "$PWD/results" >guard.log || probe=$?
    # Every path after running the probe explicitly accounts for secondary errors.
    collect=0
    cat guard.log >&2 || collect=1
    if [ ! -d results ]; then
        collect=1
        mkdir results || { [ "$probe" -eq 0 ] && exit 1; exit "$probe"; }
    fi
    cp guard.log results/guard.log || collect=1
    if pid=$(systemctl show lamp-voice.service -p MainPID --value); then
        case "$pid" in ''|*[!0-9]*|0|1) collect=1 ;;
            *) sha256sum "/proc/$pid/exe" >results/installed-voice.sha256 || collect=1 ;;
        esac
    else
        collect=1
    fi
    if [ "$probe" -ne 0 ] || [ "$collect" -ne 0 ]; then
        if [ -f results/report.txt ]; then
            mv results/report.txt results/unqualified-report.txt || collect=1
        fi
    fi
    printf 'probe_status=%s\ncollection_status=%s\n' "$probe" "$collect" >results/status.txt || collect=1
    archive=0
    tar -C results -cf - . || archive=$?
    printf 'probe_status=%s collection_status=%s archive_status=%s\n' "$probe" "$collect" "$archive" >&2 || :
    if [ "$probe" -ne 0 ]; then exit "$probe"; fi
    if [ "$collect" -ne 0 ] || [ "$archive" -ne 0 ]; then exit 1; fi
    exit 0
fi

[ "$#" -eq 2 ] || { echo 'usage: http-tail-18572-slot.sh KIT NEW_OUTPUT_DIR' >&2; exit 2; }
kit=$(CDPATH='' cd -- "$1" && pwd)
self=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)/$(basename -- "$0")
mkdir "$2"
dest=$(CDPATH='' cd -- "$2" && pwd)
(
    cd "$kit"
    printf '%s  %s\n' "$guard_sha" http-tail-18572.py | shasum -a 256 -c - >&2
    shasum -a 256 -c SHA256SUMS >&2
    COPYFILE_DISABLE=1 tar -cf "$dest/payload.tar" lamp-voice http-tail-probe.sh http-tail-report.py SHA256SUMS http-tail-18572.py
)
COPYFILE_DISABLE=1 tar -rf "$dest/payload.tar" -C "$(dirname -- "$self")" "$(basename -- "$self")"
remote=0
ssh -T -oBatchMode=yes lamp-dbda 'set -eu
d=$(mktemp -d /var/lib/9658-http-tail.XXXXXX)
printf "staging %s\n" "$d" >&2
trap '\''rc=$?; rm -rf -- "$d" || { if [ "$rc" -eq 0 ]; then rc=1; fi; }; exit "$rc"'\'' EXIT
cd "$d"
tar -xf -
sh http-tail-18572-slot.sh --collect' <"$dest/payload.tar" >"$dest/results.partial.tar" || remote=$?
local_status=0
rm -f "$dest/payload.tar" || local_status=1
if [ "$remote" -eq 0 ]; then
    if tar -xOf "$dest/results.partial.tar" ./status.txt >"$dest/status.tmp" &&
       grep -qx 'probe_status=0' "$dest/status.tmp" &&
       grep -qx 'collection_status=0' "$dest/status.tmp" &&
       tar -tf "$dest/results.partial.tar" | grep -qx './report.txt'; then
        if [ "$local_status" -eq 0 ]; then
            mv "$dest/results.partial.tar" "$dest/results.tar" || local_status=1
        fi
    else
        local_status=1
    fi
fi
printf 'remote_status=%s local_status=%s\n' "$remote" "$local_status" >"$dest/receipt.txt" || local_status=1
[ "$remote" -eq 0 ] || exit "$remote"
exit "$local_status"
