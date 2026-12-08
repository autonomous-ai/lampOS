#!/bin/bash
# Inside the ACUITY container: build the exported _nbg_unify app against
# Vivante's simulator and run the .nb once per raw input, each in its own
# directory (the app writes output<i>_<dims>.dat into its working directory).
# About 9 s a picture for YuNet at 320x256; JOBS at once.
#
# Usage: nbg_sim.sh <nbg_unify dir> <dir of .dat inputs> <runs dir> [JOBS]
set -euo pipefail
NBG=$(cd "$1" && pwd); IN=$(cd "$2" && pwd); RUNS=$3; JOBS=${4:-3}
mkdir -p "$RUNS"; RUNS=$(cd "$RUNS" && pwd)
export USE_IDE_LIB=1 VIVANTE_SDK_DIR=$VIV_SDK/vsimulator
unset VSI_USE_IMAGE_PROCESS
export LD_LIBRARY_PATH=$VIV_SDK/vsimulator/lib:$VIV_SDK/common/lib:$VIV_SDK/vsimulator/lib/x64_linux
cd "$NBG"
make -f makefile.linux > build.log 2>&1 || { tail -20 build.log; exit 1; }
APP=$NBG/$(sed -n 's/^TARGET_NAME *= *//p' makefile.linux)
export APP NBG RUNS
one() {
  local name; name=$(basename "$1" .dat)
  mkdir -p "$RUNS/$name" && cd "$RUNS/$name"
  "$APP" "$NBG/network_binary.nb" "$1" > run.log 2>&1 || { echo "run $name failed"; return 1; }
  ls output*.dat > /dev/null
}
export -f one
ls "$IN"/*.dat | xargs -P "$JOBS" -I{} bash -c 'one {}'
echo "simulated $(ls -d "$RUNS"/*/ | wc -l) inputs"
