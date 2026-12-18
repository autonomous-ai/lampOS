#!/bin/sh
# Run an NPU check pack (YuNet, the face mesh or SFace) on a lamp with
# /opt/vpm_run/vpm_run.
#
#   sh /tmp/npu-check/run_on_lamp.sh [PACK] [OUT]
#     PACK  the pack copied from the Mac (default /tmp/npu-check):
#           models/*.nb, inputs/<name>.dat, names.txt, and outputs.txt
#           (how many outputs each model gives; 12, YuNet's, without it).
#           A model with its own inputs-<model>/ folder (an input of
#           another type, as SFace's float16-input .nb) reads its inputs
#           there, and one with its own names-<model>.txt runs only those.
#     OUT   the outputs folder to copy back (default /tmp/npu-check-out)
#
# For each model and each input it runs vpm_run once (-l 1 -b 0) with a
# sample.txt naming the .nb, the input and its [output] files; vpm_run
# writes an [output] file ending .dat as the output buffer's raw bytes
# (vpm_run.c, save_file), in the .nb's own dtype and VIPLite order (NCHW,
# innermost first). Each run's "run time for this network" and "profile
# inference time" lines go to OUT/<model>/runtimes.tsv. Then 200 loops on the
# first input with outputs bypassed (-l 200 -b 1), every iteration's lines
# kept in OUT/<model>/timing.tsv.
#
# vpm_run is copied into a private temporary folder and run from there. On
# exit that folder is removed, and so is PACK (its inputs are frames of a
# person) unless KEEP_PACK=1. Nothing else is written; OUT is all that stays.
# It changes no service and installs nothing. If the NPU service (pai-npu, or
# lamp-npu before the move) holds the NPU, the state is recorded; stop nothing
# here.
set -eu
PACK=${1:-/tmp/npu-check}
OUT=${2:-/tmp/npu-check-out}
LOOPS=${LOOPS:-200}
VPM=${VPM:-/opt/vpm_run/vpm_run}

[ -x "$VPM" ] || { echo "no $VPM" >&2; exit 1; }
[ -f "$PACK/names.txt" ] || { echo "no $PACK/names.txt" >&2; exit 1; }
PACK=$(cd "$PACK" && pwd)
OUTPUTS=12
if [ -f "$PACK/outputs.txt" ]; then OUTPUTS=$(head -n 1 "$PACK/outputs.txt"); fi
LAST=$((OUTPUTS - 1))
umask 077
WORK=$(mktemp -d "${WORKROOT:-/tmp}/npu-run.XXXXXX")
cleanup() {
  rm -rf "$WORK"
  if [ "${KEEP_PACK:-0}" != 1 ]; then rm -rf "$PACK"; fi
}
trap cleanup EXIT INT TERM
mkdir -p "$OUT"
cp "$VPM" "$WORK/vpm_run"
cd "$WORK"

# The board and runtime, for the record.
{
  echo "date $(date -u +%FT%TZ)"
  echo "host $(hostname)"
  uname -a
  for f in "$VPM" /usr/lib/libVIPhal.so /usr/lib/libNBGlinker.so; do
    if [ -f "$f" ]; then echo "sha256 $(sha256sum "$f")"; fi
  done
  for unit in pai-npu lamp-npu; do
    echo "$unit $(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
  done
  dmesg 2>/dev/null | grep -i -m 3 viplite || echo "dmesg: not readable"
  # Each NBG's first 16 bytes ("VPMN", format version, PID): ours, and any
  # .nb already on the lamp that its runtime loads, to compare.
  for nb in "$PACK"/models/*.nb /opt/vpm_run/*.nb /var/lib/pai-npu/*.nb /var/lib/pai-npu/*/*.nb \
      /var/lib/lampos-npu/*.nb /var/lib/lampos-npu/*/*.nb; do
    if [ -r "$nb" ]; then echo "nbg $nb $(head -c 16 "$nb" | od -A n -t x1 | tr -s ' ')"; fi
  done
  for nb in "$PACK"/models/*.nb; do echo "model $(sha256sum "$nb")"; done
} > "$OUT/board.txt" 2>&1
if [ -f /opt/vpm_run/readme.txt ]; then cp /opt/vpm_run/readme.txt "$OUT/vpm_run-readme.txt"; fi
./vpm_run -h > "$OUT/vpm_run-help.txt" 2>&1 || true

# "run time for this network 0: N us." and "profile inference time=Nus, cycle=N"
# lines of one log, as "run_us<TAB>profile_us<TAB>cycles" rows.
pick_times() {
  grep -E "run time for this network|profile inference time=" "$1" | \
    sed -n -e 's/.*run time for this network [0-9]*: \([0-9]*\) us.*/R \1/p' \
           -e 's/.*profile inference time=\([0-9]*\)us, cycle=\([0-9]*\).*/P \1 \2/p' | \
    awk '$1 == "R" { r = $2 } $1 == "P" { print r "\t" $2 "\t" $3 }'
}

for nb in "$PACK"/models/*.nb; do
  model=$(basename "$nb" .nb)
  M=$OUT/$model
  IN=$PACK/inputs
  if [ -d "$PACK/inputs-$model" ]; then IN=$PACK/inputs-$model; fi
  NAMES=$PACK/names.txt
  if [ -f "$PACK/names-$model.txt" ]; then NAMES=$PACK/names-$model.txt; fi
  mkdir -p "$M/raw" "$M/logs"
  printf 'name\trun_us\tprofile_us\tcycles\n' > "$M/runtimes.tsv"
  ok=0; failed=0
  while read -r name; do
    [ -n "$name" ] || continue
    {
      echo "[network]"; echo "$nb"
      echo "[input]"; echo "$IN/$name.dat"
      echo "[output]"
      i=0; while [ $i -lt "$OUTPUTS" ]; do echo "$M/raw/${name}_o$i.dat"; i=$((i + 1)); done
    } > sample.txt
    if ./vpm_run -s sample.txt -l 1 -b 0 > "$M/logs/$name.log" 2>&1 && [ -s "$M/raw/${name}_o$LAST.dat" ]; then
      pick_times "$M/logs/$name.log" | sed "s/^/$name\t/" >> "$M/runtimes.tsv"
      ok=$((ok + 1))
    else
      failed=$((failed + 1))
      echo "$model $name failed (see logs/$name.log)" >&2
      # A model the runtime refuses fails on every input: stop at the first.
      [ $ok -eq 0 ] && break
    fi
  done < "$NAMES"
  echo "$model: $ok runs, $failed failed" | tee -a "$OUT/summary.txt"

  first=$(head -n 1 "$NAMES")
  if [ $ok -gt 0 ]; then
    printf '[network]\n%s\n[input]\n%s\n' "$nb" "$IN/$first.dat" > sample.txt
    ./vpm_run -s sample.txt -l "$LOOPS" -b 1 > "$M/logs/timing-$first.log" 2>&1 || echo "$model timing run failed" >&2
    printf 'run_us\tprofile_us\tcycles\n' > "$M/timing.tsv"
    pick_times "$M/logs/timing-$first.log" >> "$M/timing.tsv"
    echo "$model: $(($(wc -l < "$M/timing.tsv") - 1)) timing loops on $first" | tee -a "$OUT/summary.txt"
  fi
done
echo "outputs in $OUT"
