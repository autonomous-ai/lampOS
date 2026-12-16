#!/bin/sh
# On the lamp: the face print's development check through lamp-npu's own
# `print` path (load, f32 to half floats, run, answer), with no face at the
# lamp and no socket: `lamp-npu print-check` over the pack's aligned faces.
#
#   sh run_print_check.sh [PACK] [OUT]
#     PACK  copied from the Mac (default /var/tmp/print-check): crops/*.f32
#           (who::align's values, a person's), models/<print model>.nb
#     OUT   the prints and times to copy back (default /var/tmp/print-check-out)
#
# LAMP_NPU_BIN names the lamp-npu binary to run (default /opt/lampOS/bin/lamp-npu).
# On exit PACK is removed (its crops are a person's) unless KEEP_PACK=1.
set -eu
PACK=${1:-/var/tmp/print-check}
OUT=${2:-/var/tmp/print-check-out}
BIN=${LAMP_NPU_BIN:-/opt/lampOS/bin/lamp-npu}
[ -x "$BIN" ] || { echo "no $BIN" >&2; exit 1; }
PACK=$(cd "$PACK" && pwd)
MODEL=$(ls "$PACK"/models/*.nb | head -n 1)
cleanup() { if [ "${KEEP_PACK:-0}" != 1 ]; then rm -rf "$PACK"; fi; }
trap cleanup EXIT INT TERM
umask 077
mkdir -p "$OUT"
{
  echo "date $(date -u +%FT%TZ)"; echo "host $(hostname)"
  echo "bin $(sha256sum "$BIN")"; echo "model $(sha256sum "$MODEL")"
  echo "lamp-npu $(systemctl is-active lamp-npu 2>/dev/null || echo unknown)"
} > "$OUT/board.txt"
"$BIN" print-check --model "$MODEL" --crops "$PACK/crops" --out "$OUT" | tee "$OUT/run.txt"
echo "outputs in $OUT"
