#!/bin/bash
# From the Mac: convert the palm detector and the hand landmarks on the x86-64
# host, in their own folder beside the toolkit's (<RDIR>, default
# scholes-npu-hands), reusing <SN>'s venv and ACUITY container, and bring the
# results back.
#
# Copies only: these tools, the two cut ONNX (cut_hands.py palm and hand)
# and make_hands_set.py's inputs: 192 and 224 px u8
# crops already made on the Mac from HaGRID stills and person-free desk
# pictures, about 105 MB (no whole picture leaves the Mac). The crops and their
# tensors are deleted from the host afterwards; the converted models, logs and
# simulator outputs stay until `clean`.
#
# Usage: run_remote_hands.sh <ssh host> <sets dir> <cut dir> <local results dir> [push|run|pull|clean|all]
set -euo pipefail
HOST=${1:?usage}; SETS=$(cd "${2:?sets}" && pwd); CUTS=$(cd "${3:?cuts}" && pwd); LOCAL=${4:?results dir}
STEP=${5:-all}
RDIR=scholes-npu-hands
SN=/home/ubuntu/scholes-npu
HERE=$(cd "$(dirname "$0")" && pwd)
SSH="ssh -o BatchMode=yes -o ServerAliveInterval=30 $HOST"
LABELS="palm:palm:palm_cut.onnx hand:hand:hand_cut.onnx"

push() {
  $SSH "mkdir -p $RDIR/tools $RDIR/in $RDIR/work/tmp $RDIR/home $RDIR/tmp $RDIR/cache $RDIR/config $RDIR/data $RDIR/shm $RDIR/logs"
  $SSH "cat > $RDIR/env.sh" <<EOF
# Keep every tool inside \$HOME/$RDIR; the toolkit, venv and container are $SN's.
HN=\$(cd \$(dirname \${BASH_SOURCE[0]}) && pwd)
SN=$SN
export HN SN
export HOME=\$HN/home
export TMPDIR=\$HN/tmp TMP=\$HN/tmp TEMP=\$HN/tmp UDOCKER_TMP=\$HN/tmp
export XDG_CACHE_HOME=\$HN/cache XDG_CONFIG_HOME=\$HN/config XDG_DATA_HOME=\$HN/data
export UDOCKER_DIR=\$SN/udocker
# CPU only: hide the GPUs from everything started here.
export CUDA_VISIBLE_DEVICES="" NVIDIA_VISIBLE_DEVICES=none
export OMP_NUM_THREADS=4 OPENBLAS_NUM_THREADS=4 MKL_NUM_THREADS=4
EOF
  $SSH "cat > $RDIR/acu.sh && chmod +x $RDIR/acu.sh" <<'EOF'
#!/bin/bash
# Run a command in the rootless ACUITY container. Only /work (= $HN/work) is
# shared; /dev holds null, zero and random only, so no GPU is reachable.
. "$(cd "$(dirname "$0")" && pwd)/env.sh"
exec nice -n 10 $SN/venv/bin/udocker --allow-root --quiet run --nobanner --nosysdirs \
  -v /proc -v /sys -v /dev/null -v /dev/zero -v /dev/urandom -v /dev/random \
  -v $HN/shm:/dev/shm -v $HN/work:/work \
  --env=CUDA_VISIBLE_DEVICES= --env=HOME=/root --env=TMPDIR=/work/tmp \
  --env=OMP_NUM_THREADS=4 --env=TF_NUM_INTRAOP_THREADS=4 --env=TF_NUM_INTEROP_THREADS=2 \
  --env=ACUITY_PATH=/root/acuity-toolkit-whl-6.30.22/bin \
  --env=VIV_SDK=/root/Vivante_IDE/VivanteIDE5.11.0/cmdtools \
  --env=VSIMULATOR_CONFIG=VIP9000NANODI_PID0X1000003B --env=VSIMULATOR_SHADER_CORE_COUNT=1 \
  --env=PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
  -w /work acuity /bin/bash -c "$*"
EOF
  scp -o BatchMode=yes -q "$HERE"/convert_hands.sh "$HERE"/hands_npu_io.py "$HERE"/make_inputmeta_hands.py \
    "$HERE"/acuity_run.py "$HERE"/nbg_io.py "$HERE"/nbg_sim.sh "$HOST:$RDIR/tools/"
  scp -o BatchMode=yes -q "$CUTS"/palm_cut.onnx "$CUTS"/hand_cut.onnx "$HOST:$RDIR/in/"
  COPYFILE_DISABLE=1 tar --no-mac-metadata -C "$SETS" -cf - palm hand | $SSH "mkdir -p $RDIR/in/sets && tar -C $RDIR/in/sets -xf -"
}

run() {
  # The two conversions at once (each ACUITY run takes 4 threads; the
  # simulator SIM_JOBS apps).
  for spec in $LABELS; do
    IFS=: read -r label kind cut <<< "$spec"
    $SSH "cd $RDIR && chmod +x tools/*.sh && H=\$(pwd) && (nohup tools/convert_hands.sh \$H $label $kind \$H/in/$cut \$H/in/sets/$kind > logs/$label.log 2>&1 < /dev/null &)"
  done
  echo "started; logs in $RDIR/logs/"
}

pull() {
  for spec in $LABELS; do
    IFS=: read -r label kind cut <<< "$spec"
    mkdir -p "$LOCAL/$label"
    scp -o BatchMode=yes -q -r "$HOST:$RDIR/work/$label/out" "$HOST:$RDIR/work/$label/npz" "$LOCAL/$label/"
    scp -o BatchMode=yes -q "$HOST:$RDIR/logs/$label.log" "$LOCAL/$label/"
  done
}

clean() {
  # The crops and their tensors are not kept on the host.
  $SSH "cd $RDIR && rm -rf in/sets work/*/sets work/*/npz work/*/simruns work/*/i16/inf work/tmp/* tmp/* shm/*"
}

case $STEP in
  push) push ;; run) run ;; pull) pull ;; clean) clean ;;
  all) push; run; echo "wait for the three logs' 'done', then: $0 $* pull, then clean" ;;
  *) echo "unknown step $STEP" >&2; exit 2 ;;
esac
