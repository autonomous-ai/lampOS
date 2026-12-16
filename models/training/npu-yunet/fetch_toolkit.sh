#!/bin/bash
# Fetch Allwinner's A733 ACUITY Docker image archive (docker_images_v2.0.x.zip)
# from the public share Radxa's A733 guide links, on the Linux host itself.
#
# The share serves each connection at about 20-30 KB/s, so one stream takes a
# day. This fetches 8 MiB byte ranges in parallel, each with its own fresh share
# session (a bare request without one returns HTML), joins them and checks the
# SHA-256 recorded on lampOS issue #8964.
#
# Usage: fetch_toolkit.sh <dir>   (writes <dir>/docker_images_v2.0.x.zip)
# Licence: Vivante EULA, use only. Never redistribute the archive or its image.
set -euo pipefail

DIR=${1:?usage: fetch_toolkit.sh <dir>}
JOBS=${JOBS:-64}
SHARE="https://netstorage.allwinnertech.com:5001/sharing/Mh23BhPHq"
FILE="https://netstorage.allwinnertech.com:5001/fsdownload/Mh23BhPHq/docker_images_v2.0.x.zip"
TOTAL=2903273080
SHA=d876a96a74905b92d09ae5681256dd5fc6c430b0ebbd612097142473ec87e287
OUT=docker_images_v2.0.x.zip

mkdir -p "$DIR/parts"
cd "$DIR"

if [ -f "$OUT" ] && echo "$SHA  $OUT" | sha256sum -c - >/dev/null 2>&1; then
  echo "already have $OUT"; exit 0
fi

chunk() {
  local i=$1 start=$2 end=$3 want=$(( $3 - $2 + 1 )) try
  for try in 1 2 3 4 5 6 7 8; do
    if [ -f "parts/$i.part" ] && [ "$(stat -c %s "parts/$i.part")" -eq "$want" ]; then return 0; fi
    curl -s -m 60 -c "parts/ck.$i" -o /dev/null "$SHARE" || true
    curl -sL -b "parts/ck.$i" -r "$start-$end" --speed-limit 2000 --speed-time 60 \
      -o "parts/$i.tmp" "$FILE" || true
    rm -f "parts/ck.$i"
    if [ -f "parts/$i.tmp" ] && [ "$(stat -c %s "parts/$i.tmp")" -eq "$want" ]; then
      mv "parts/$i.tmp" "parts/$i.part"; return 0
    fi
    rm -f "parts/$i.tmp"; sleep $(( try * 5 ))
  done
  echo "chunk $i failed" >&2; return 1
}
export -f chunk
export SHARE FILE

CH=$(( 8 * 1024 * 1024 ))
N=$(( (TOTAL + CH - 1) / CH ))
for ((k = 0; k < N; k++)); do
  s=$(( k * CH )); e=$(( s + CH - 1 )); [ $e -ge $TOTAL ] && e=$(( TOTAL - 1 ))
  printf "%05d %d %d\n" $k $s $e
done > ranges.txt

xargs -P "$JOBS" -L 1 bash -c 'chunk "$@"' _ < ranges.txt || true
have=$(ls parts/*.part 2>/dev/null | wc -l)
echo "chunks: $have/$N"
[ "$have" -eq "$N" ] || { echo "missing chunks: rerun to resume" >&2; exit 1; }

: > "$OUT"
for ((k = 0; k < N; k++)); do
  f=parts/$(printf %05d $k).part
  cat "$f" >> "$OUT" && rm -f "$f"
done
rmdir parts 2>/dev/null || true
echo "$SHA  $OUT" | sha256sum -c -
