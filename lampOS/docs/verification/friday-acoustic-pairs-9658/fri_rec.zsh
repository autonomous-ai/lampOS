#!/bin/zsh -f
# fri_rec.zsh: the holder Mac's recorder for #9658's Friday three-arm kit (friday_run.py's record_start / record_stop /
# record_stopped). From the live-run kit's recorder (night-fns seg_start / seg_stop: the pinned lamp-bus-lv, root, its own
# folder, setsid nohup, a --seconds cap, pkill -TERM by folder). Nothing here prints a word said or heard, or any sound.
# PM 12:10: numbers-only topics, as the #9422 holder records: voice/turn, voice/timing, voice/playout. No voice/said,
# voice/exchange or mic1 sound (Friday runs in the working day; a person at the desk would land in them).
#   fri_rec.zsh start   ATTEMPT SEGMENT   one ssh: pin check, then one bus recorder into the case's lamp folder; then SEGMENT/lamp_minus_mac_ns from one ssh session (best of 8)
#   fri_rec.zsh stop    ATTEMPT SEGMENT   one ssh: stop the case's recorder; once none runs, pull its bus/ into SEGMENT;
#                                         safe to call twice
#   fri_rec.zsh stopped ATTEMPT SEGMENT   prints `stopped` only when no recorder of the case runs and the pull is in SEGMENT
# Needs LAMP_SSH in the environment (the holder's env.sh, sourced before friday_run.py; never printed here).
# The lamp folders stay in /var/tmp/lamp-fri-9658 (about 0.3 MB a case); the holder removes them after the run, by hand.
emulate -L zsh; setopt pipe_fail
PIN=0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93
TOPICS="voice/turn voice/timing voice/playout"                               # PM 12:10: numbers only
CAP_S=150                                                                     # a case is about 45 s; the cap ends a lost one
SSHO=(-T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=8)
op=$1; a=$2; seg=$3
[[ $op == (start|stop|stopped) && $a == <1-999> && -n $seg && -d $seg ]] || { print -u2 "usage: fri_rec.zsh start|stop|stopped ATTEMPT SEGMENT"; exit 2; }
[[ -n $LAMP_SSH ]] || { print -u2 "fri_rec: LAMP_SSH is not set"; exit 2; }
D=/var/tmp/lamp-fri-9658/$(printf %03d $a)

case $op in
start)
  [[ -e $seg/bus || -e $seg/lamp_minus_mac_ns ]] && { print -u2 "fri_rec: $seg already holds a recording"; exit 3; }
  ssh $SSHO "$LAMP_SSH" sh -s <<LAMP || exit 4
[ "\$(sha256sum /var/tmp/lamp-bus-lv 2>/dev/null | cut -c1-64)" = $PIN ] || { echo "fri_rec: lamp-bus-lv is not as pinned" >&2; exit 5; }
sudo -n test -e $D && { echo "fri_rec: $D exists" >&2; exit 6; }
sudo -n sh -c "umask 077; mkdir -p /var/tmp/lamp-fri-9658 && mkdir $D $D/bus" || exit 7
sudo -n sh -c "umask 077; setsid nohup /var/tmp/lamp-bus-lv --root /run/lampos-bus record $D/bus $TOPICS --seconds $CAP_S --max-mb 100 > $D/bus.log 2>&1 < /dev/null &"
sleep 1; n=\$(sudo -n pgrep -fc "[l]amp-bus-lv.*record $D/"); [ "\$n" = 1 ] || { echo "fri_rec: \$n of 1 recorder running" >&2; exit 8; }
LAMP
  # The lamp's clock less this Mac's: one ssh session, 8 exchanges; the one with the shortest round trip counts.
  /usr/local/bin/python3.12 -I - "$LAMP_SSH" "$seg/lamp_minus_mac_ns" "${SSHO[@]}" <<'PY' || exit 9
import subprocess, sys, time
host, out, opts = sys.argv[1], sys.argv[2], sys.argv[3:]
p = subprocess.Popen(['ssh', *opts, host, 'python3 -u -c "import sys,time\nfor _ in sys.stdin: print(time.time_ns(), flush=True)"'],
                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
best = None
for _ in range(8):
    t0 = time.time_ns(); p.stdin.write('\n'); p.stdin.flush(); lamp = int(p.stdout.readline()); t1 = time.time_ns()
    if best is None or t1 - t0 < best[0]:
        best = (t1 - t0, lamp - (t0 + t1) // 2)
p.stdin.close(); p.wait(timeout=10)
if best is None or best[0] > 200_000_000:
    sys.exit(f'fri_rec: no clock reading with a round trip under 200 ms (best {best})')
with open(out, 'x') as f:
    f.write(f'{best[1]}\n')
print(f'fri_rec: lamp_minus_mac_ns {best[1]} (round trip {best[0] // 1000} us)', file=sys.stderr)
PY
  ;;
stop)
  ssh $SSHO "$LAMP_SSH" "sudo -n pkill -TERM -f '[l]amp-bus-lv.*record $D/'; sleep 2; sudo -n pgrep -fc '[l]amp-bus-lv.*record $D/'" | read -r left
  [[ $left == 0 ]] || { print -u2 "fri_rec: ${left:-?} recorders of $D still running"; exit 4; }
  [[ -e $seg/bus ]] && exit 0                                  # pulled already
  ssh $SSHO "$LAMP_SSH" "sudo -n tar -C $D -cf - bus" | tar -C $seg -xf - || { print -u2 "fri_rec: pull of $D failed"; exit 5; }
  print -u2 "fri_rec: pulled $(ls $seg/bus | wc -l | tr -d ' ') bus files"
  ;;
stopped)
  left=$(ssh $SSHO "$LAMP_SSH" "sudo -n pgrep -fc '[l]amp-bus-lv.*record $D/'")
  [[ $left == 0 && -s $seg/lamp_minus_mac_ns && -d $seg/bus ]] && print stopped || print "not stopped (${left:-?} running)"
  ;;
esac
