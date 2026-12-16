#!/bin/sh
# The NPU's faults on a lamp, for the eyes' fallback to their CPU models
# (#8964): with pai-eyes on PAI_EYES_NPU=on,mesh,print (or any `on`), it
# stops pai-npu, then hangs it (SIGSTOP) and lets it go (SIGCONT), then
# starts it with the print model moved away and puts it back, timing each
# step from the eyes' own journal. See tools/npu-faults.md for the lines to
# expect.
#
#   sudo sh tools/npu-faults.sh [STEP_S] [OUT]
#     STEP_S  seconds each step holds (default 60)
#     OUT     where the steps, the journal and the summary go
#             (default /var/tmp/npu-faults-<time>)
#
# PRINT_MODEL names the model moved away (default
# /opt/pai/npu/models/face_recognition_sface_112_int16_f16in.nb).
# Whatever happens, on exit pai-npu is let go, the model put back and
# pai-npu started. It reads only the journal's NPU and look lines: no
# frame, face or name.
set -eu
STEP=${1:-60}
OUT=${2:-/var/tmp/npu-faults-$(date +%s)}
MODEL=${PRINT_MODEL:-/opt/pai/npu/models/face_recognition_sface_112_int16_f16in.nb}
[ "$(id -u)" = 0 ] || { echo "run as root (systemctl and kill)" >&2; exit 1; }
[ -f "$MODEL" ] || { echo "no $MODEL" >&2; exit 1; }
umask 077
mkdir -p "$OUT"
START=$(date +%s)
pid() { systemctl show -p MainPID --value pai-npu; }
mark() { echo "$(date +%s) $1" | tee -a "$OUT/steps.txt"; }
restore() {
  p=$(pid)
  if [ -n "$p" ] && [ "$p" != 0 ]; then kill -CONT "$p" 2>/dev/null || true; fi
  if [ -f "$MODEL.away" ] && [ ! -f "$MODEL" ]; then mv "$MODEL.away" "$MODEL"; fi
  systemctl start pai-npu || true
}
trap restore EXIT INT TERM
{
  echo "host $(hostname)"
  echo "eyes $(systemctl show -p Environment --value pai-eyes | tr ' ' '\n' | grep PAI_EYES_NPU || echo 'PAI_EYES_NPU unset')"
  echo "pai-npu $(systemctl is-active pai-npu)"
} > "$OUT/board.txt"
cat "$OUT/board.txt"

mark "baseline"
sleep "$STEP"
mark "stop pai-npu"
systemctl stop pai-npu
sleep "$STEP"
mark "start pai-npu"
systemctl start pai-npu
sleep "$STEP"
mark "SIGSTOP pai-npu"
kill -STOP "$(pid)"
sleep "$STEP"
mark "SIGCONT pai-npu"
kill -CONT "$(pid)"
sleep "$STEP"
mark "print model away, pai-npu restarted"
mv "$MODEL" "$MODEL.away"
systemctl restart pai-npu
sleep $((STEP + 30))
mark "print model back"
mv "$MODEL.away" "$MODEL"
sleep $((STEP + 30))
mark "end"

journalctl -u pai-eyes -u pai-npu --since "@$START" -o short-unix --no-pager \
  | grep -E "PAI_EYES_NPU|breaker|frames, looked at|\[pai-npu\]" > "$OUT/journal.txt" || true

# Each step: the eyes' looks a 10 s and ms a look, the detector's NPU and
# CPU looks, and every breaker line, in order.
awk -v steps="$OUT/steps.txt" '
  BEGIN { n = 0; while ((getline line < steps) > 0) { split(line, f, " "); at[n] = f[1]; sub(/^[0-9]+ /, "", line); name[n] = line; n++ } }
  function step(t,   i) { for (i = n - 1; i >= 0; i--) if (t >= at[i]) return name[i]; return "before" }
  {
    t = int($1); s = step(t)
    if (s != last) { printf "\n== %s (+%d s)\n", s, t - at[0]; last = s }
    if ($0 ~ /frames, looked at/) {
      match($0, /looked at [0-9]+/); looks = substr($0, RSTART + 10, RLENGTH - 10)
      match($0, /[0-9.]+ ms a look/); ms = substr($0, RSTART, RLENGTH - 10)
      printf "  +%3d s  looks %3s  %5s ms a look\n", t - at[0], looks, ms
    } else if ($0 ~ /breaker|PAI_EYES_NPU=on, last 10 s|print=on|mesh, last minute|\[pai-npu\]/) {
      sub(/^[^ ]+ [^ ]+ [^ ]+ /, "")
      printf "  +%3d s  %s\n", t - at[0], $0
    }
  }' "$OUT/journal.txt" | tee "$OUT/summary.txt"
echo "outputs in $OUT"
