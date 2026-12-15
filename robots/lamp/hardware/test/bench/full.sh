# usage: full.sh ID IP — factory env, and on PASS the burn-in, reset and power-off
D=$(dirname "$0")
r=$(bash "$D/fenv.sh" $1 $2 2>&1 </dev/null | tee /dev/stderr; exit ${PIPESTATUS[0]}) || { echo "STOPPED: the factory run did not start: left on, not reset"; exit 1; }
grep -q "PASS unset" <<<"$r" || { echo "STOPPED at factory env: left on, not reset"; exit 1; }
bash "$D/finish.sh" $1 $2
