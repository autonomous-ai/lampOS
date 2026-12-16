#!/bin/bash
# Reviewer 1's and Reviewer 3's P2 on #9697: the renewer (the dead-man's heartbeat) stops with its runner. Runs the
# kit's own renewer block, cut from row-9784.sh, in a runner with stand-ins for the lock and the lamp, kills that runner
# with SIGKILL (no finish), and checks the heartbeat stops and lock-lost says why. Exit 0 = pass.
set -u
K=$(cd "$(dirname "$0")" && pwd); T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
block=$(sed -n '/^( t0=\$SECONDS; while sleep "\$RENEW_S"; do$/,/^RENEWER=\$!$/p' "$K/row-9784.sh")
[[ -n $block ]] || { echo "FAIL: renewer block not found"; exit 1; }
cat >"$T/runner.sh" <<RUN
OUT=$T AB=1 RENEW_S=1 RUN_CAP_MIN=90 LOCK=$T/lock LAMP=x HOLDER=h SESSION=s SD=/sd
heartbeat_sh() { echo '# simulated heartbeat'; }
q() { if [[ \$1 == "date +%s" ]]; then date +%s; else cat >/dev/null; date +%s%N >>"$T/beats"; fi; }   # each heartbeat touch the renewer sends the lamp
$block
wait "\$RENEWER"
RUN
printf '#!/bin/sh\nexit 0\n' >"$T/lock"; chmod +x "$T/lock"
bash "$T/runner.sh" & R=$!
sleep 3.5; kill -9 "$R"; wait "$R" 2>/dev/null
n0=$(wc -l <"$T/beats"); sleep 3; n1=$(wc -l <"$T/beats")
[[ $n0 -ge 2 ]] || { echo "FAIL: the renewer did not beat while the runner lived ($n0)"; exit 1; }
[[ $n1 -le $((n0 + 1)) ]] || { echo "FAIL: the heartbeat went on after the runner was killed ($n0 -> $n1)"; exit 1; }
grep -q "runner .* gone" "$T/lock-lost" 2>/dev/null || { echo "FAIL: lock-lost does not say the runner is gone"; exit 1; }
echo "PASS: $n0 beats while alive, $((n1 - n0)) after the kill, lock-lost: $(cat "$T/lock-lost")"
