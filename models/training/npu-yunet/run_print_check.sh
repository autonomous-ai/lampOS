#!/bin/sh
# On the lamp: the face print's development check through pai-npu's own
# `print` path (load, f32 to half floats, run, answer), with no face at the
# lamp and no socket: `pai-npu print-check` over the pack's aligned faces.
#
#   sh run_print_check.sh [PACK] [OUT]
#     PACK  copied from the Mac (default /var/tmp/print-check): crops/*.f32
#           (who::align's values, a person's), models/<print model>.nb
#     OUT   the prints and times to copy back (default /var/tmp/print-check-out)
#
# PAI_NPU_BIN names the NPU binary to run (LAMP_NPU_BIN, its old name, is read
# when it is unset). The default is /opt/pai/npu/current/pai-npu, or on a lamp
# not yet moved to the new names /opt/lampOS/bin/lamp-npu.
# On exit PACK is removed (its crops are a person's) unless KEEP_PACK=1.
set -eu
PACK=${1:-/var/tmp/print-check}
OUT=${2:-/var/tmp/print-check-out}
BIN=${PAI_NPU_BIN:-${LAMP_NPU_BIN:-}}
if [ -z "$BIN" ]; then
  BIN=/opt/pai/npu/current/pai-npu
  [ -x "$BIN" ] || BIN=/opt/lampOS/bin/lamp-npu
fi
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
  for unit in pai-npu lamp-npu; do
    echo "$unit $(systemctl is-active "$unit" 2>/dev/null || echo unknown)"
  done
} > "$OUT/board.txt"
"$BIN" print-check --model "$MODEL" --crops "$PACK/crops" --out "$OUT" | tee "$OUT/run.txt"
echo "outputs in $OUT"
