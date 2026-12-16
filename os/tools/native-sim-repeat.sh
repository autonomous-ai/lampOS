#!/usr/bin/env bash
# native-sim-repeat.sh LAMP_SIM N [LOAD]: starts the unpacked bundle's lamp-sim N times (each in its own folder under a temporary
# one, 12 s each, silent), and fails if any start's body ended and was restarted ("lamp-body ended" in the log). LOAD busy loops
# run beside it to starve the servo stand-in as a loaded machine does. Prints each failing start's body stop (body.log's exit report).
set -u
sim=$1; n=${2:-20}; load=${3:-0}
work=$(mktemp -d); chmod 700 "$work"
hogs=()
for _ in $(seq 1 "$load"); do ( while :; do :; done ) & hogs+=($!); done
bad=0
for i in $(seq 1 "$n"); do
  dir=$work/$i; mkdir -m 700 "$dir"
  PAI_SIM_SPEAKER=silent LAMP_SIM_SPEAKER=silent "$sim" run "$dir" --kit=18765 --listen 127.0.0.1:17731 > "$dir/sim.log" 2>&1 &
  pid=$!
  sleep 12
  if grep -aEq "(lamp|pai)-body ended" "$dir/sim.log"; then
    bad=$((bad + 1))
    echo "start $i: body ended: $(grep -a '"port"' "$dir/body.log" | head -n 1 | python3 -c 'import sys, json; print(json.loads(sys.stdin.read())["body"].get("stop"))' 2>/dev/null)"
  fi
  kill -INT "$pid" 2>/dev/null; wait "$pid" 2>/dev/null; sleep 1
done
[ "${#hogs[@]}" -eq 0 ] || kill "${hogs[@]}" 2>/dev/null
echo "native-sim-repeat: $bad of $n starts had the body end (load $load); logs in $work"
[ "$bad" -eq 0 ]
