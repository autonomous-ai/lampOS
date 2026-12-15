#!/bin/bash
# autolamp.sh — hands-free bench round (kyle-aus, 3 Dec: "auto scan network and run, im not here to type").
# Every minute: find lamps on 192.168.111.0/24 and
#   no record (fresh boot)       -> factory env
#   PASS today (or ship verdict) -> burn-in --quick (recorded + API), SEN63C (rst.sh), reset + power off;
#                                   a saved burn-in counts only as PASS or heat-only FAIL, any other FAIL is left
#   FAIL / old / unknown         -> reported once, left alone; a power-cycle after a fix retries it
# Never touches EXCLUDE lamps, lamps busy with another run, or lamps it is already working on.
S=$(cd "$(dirname "$0")" && pwd); export PATH=$S:$PATH
T=$S/../tools
A=${AUTOLAMP_DIR:-$HOME/.factory-lamp/auto}; LOG=$A/events.log; mkdir -p $A
EXCLUDE=" lamp-0c89 lamp-75c9 "      # opidev1 (the hotspot checker), the software team's lamp
O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"
ev(){ echo "$(date +%H:%M:%S) $*" >> $LOG; }
rsh(){ sshpass -p orangepi ssh -n $O orangepi@$1 "$2" 2>/dev/null; }
rscript(){ local ip=$1 f=$2; shift 2; sshpass -p orangepi ssh $O orangepi@$ip "bash -s -- $*" < $f 2>/dev/null; }
mark(){ echo "$2 $(date +%s)" > $A/$1.state; }

placekey(){
  sshpass -p orangepi scp -q $O $HOME/.factory-lamp/device-tests.key orangepi@$1:/dev/shm/dtk 2>/dev/null &&
  sshpass -p orangepi scp -q $O $T/device-tests.sh orangepi@$1:/tmp/dt.sh 2>/dev/null &&
  rsh $1 'echo orangepi | sudo -S -p "" sh -c "mkdir -p /run/lamp-test && chmod 700 /run/lamp-test && mv /dev/shm/dtk /run/lamp-test/device-tests.key && chmod 600 /run/lamp-test/device-tests.key"'
}

do_factory(){ # id ip
  local id=$1 ip=$2 out=$A/$1-fenv.out
  placekey $ip
  ev "START $id ($ip): factory env"
  local cal=no; [ -f $A/$id.calibrate ] && cal=yes
  CALIBRATE=$cal bash $S/fenv.sh $id $ip > $out 2>&1 &
  local fp=$! rel=0 saidcal=0 saidin=0
  while kill -0 $fp 2>/dev/null; do
    if [ $saidcal = 0 ] && grep -q 'servo calibration' $out; then ev "NEED $id: CALIBRATE - move all 5 joints, touch both pads, press button, press reset, fold arm"; saidcal=1; fi
    if [ $saidin = 0 ] && grep -q '4c2 inputs' $out && [ $saidcal = 0 ]; then ev "NEED $id: INPUTS - touch both pads twice, press both buttons"; saidin=1; fi
    sleep 5
  done
  local last; last=$(grep -E '^[0-9:]+ (PASS|FAIL)' $out | tail -1 | cut -d' ' -f2- | cut -c1-200)
  case "$last" in
    PASS*) ev "PASS $id: factory env"; rm -f $A/$id.calibrate; return 0;;
    *) ev "FAIL $id: ${last:-no result (see $out)}"; mark $id failed; return 1;;
  esac
}

do_burn(){ # id ip
  local id=$1 ip=$2
  placekey $ip
  ev "BURN $id: burn-in --quick"
  bash $S/burn.sh $id $ip > $A/$id-burn.out 2>&1 || {
    ev "ERROR $id: burn-in did not run to its end (see $id-burn.out) - left as is"; mark $id failed; return 1; }
  local r; r=$(rscript $ip $S/remote/burnrec.sh $id | grep '^BURNREC|' | tail -1)
  IFS='|' read -r _ kind v pk m s t sent <<<"$r"
  case "$kind" in
    pass) ev "BURN-IN $id: PASS peak ${pk}C; $sent"; return 0;;
    heat) ev "BURN-IN $id: FAIL heat only, peak ${pk}C (shipped as usual); $sent"; return 0;;
    none|"") ev "ERROR $id: no burn-in result (lamp unreachable?) - left as is"; mark $id failed; return 1;;
    *) ev "FAIL $id: burn-in memory $m storage $s thermal $t peak ${pk}C - left on; $sent"; mark $id failed; return 1;;
  esac
}

do_reset(){ # id ip ship
  local id=$1 ip=$2 sc=rst.sh; [ "$3" = 1 ] && sc=rst-ship.sh
  ev "RESET $id: factory reset + power off"
  local out; out=$(bash $S/$sc $id $ip 2>&1 | tail -30); echo "$out" > $A/$id-reset.out
  if grep -q "VERDICT: SEN63C FAIL" <<<"$out"; then
    ev "FAIL $id: $(grep -m1 "^SEN63C $id:" <<<"$out" | cut -d' ' -f3- | cut -c1-200) - not reset, left on"; mark $id failed
  elif grep -q "VERDICT: all ok" <<<"$out" && grep -q "lamp-$id: off" <<<"$out"; then
    ev "DONE $id: reset + off ($(grep -m1 '^temp:' <<<"$out"), $(grep -m1 '^build:' <<<"$out" | cut -d' ' -f1-2))"; mark $id done
  else
    ev "ERROR $id: reset/off: $(tail -2 <<<"$out" | tr '\n' ' ' | cut -c1-200)"; mark $id failed
  fi
}

run_lamp(){ # id ip action ship
  local id=$1 ip=$2 act=$3 ship=$4
  mkdir $A/$id.lock 2>/dev/null || return
  trap "rmdir $A/$id.lock 2>/dev/null" EXIT
  case $act in
    factory) do_factory $id $ip && do_burn $id $ip && do_reset $id $ip 0;;
    burn)    do_burn $id $ip && do_reset $id $ip $ship;;
    reset)   do_reset $id $ip $ship;;
  esac
}

decide(){ # LAMP|h|up|r|ate|blk|ship|bi|busy|setup|st   ip
  local ip=$2; IFS='|' read -r _ h up r ate blk ship bi busy setup st <<<"$1"
  local id=${h#lamp-} now; now=$(date +%s)
  [[ $EXCLUDE == *" $h "* ]] && return
  [ -d $A/$id.lock ] && return
  [ "${busy:-0}" -gt 0 ] && return
  if [ -f $A/$id.force ]; then rm -f $A/$id.force $A/$id.state; ev "FORCE $id ($ip): full round asked by the lead"; run_lamp $id $ip factory $ship &
    return; fi
  if [ -f $A/$id.state ]; then
    read -r k e < $A/$id.state
    [ "$k" = done ] && return
    if [ $(( now - up )) -gt $(( e + 60 )) ]; then rm -f $A/$id.state; ev "SEEN $id rebooted since last result: retrying"; else return; fi
  fi
  local day=$(( now - 86400 )) act=
  if [ -z "$r" ]; then
    if [ "$setup" = 1 ] && [ "$up" -gt 7200 ]; then ev "SKIP $id ($ip): set up, no factory record, up $((up/3600)) h - not a bench lamp? say the ID to run it"; mark $id reported; return; fi
    act=factory
  elif [ "$ship" = 1 ] && [ "$ate" -gt "$day" ]; then act=burn
  elif [ "$r" = FAIL ]; then
    if [ "$ate" -gt "$day" ]; then act=factory; else ev "SKIP $id ($ip): old FAIL record ($st) - say the ID to rerun"; mark $id reported; return; fi
  elif [ "$r" = PASS ]; then
    if [ "$blk" = 1 ]; then ev "SKIP $id ($ip): factory PASS but servo stress FAIL after it - needs a fix"; mark $id reported; return; fi
    if [ "$ate" -le "$day" ]; then ev "SKIP $id ($ip): PASS from $(date -r $ate +%d/%m) (older than 24 h) - say the ID to finish it"; mark $id reported; return; fi
    act=burn
  else
    ev "SKIP $id ($ip): unreadable record '$r' ($st)"; mark $id reported; return
  fi
  # A saved burn-in skips the burn only when it passed or failed on heat alone (info.sh judges it);
  # a failed or unreadable one is reported and left: a memory or storage fault is not reset (#9298).
  if [ "$act" = burn ] && [ -n "$bi" ]; then
    case "$bi" in
      pass|heat) act=reset;;
      *) ev "SKIP $id ($ip): burn-in FAIL on record (not heat only) - left on; needs a fix, say the ID to rerun"; mark $id reported; return;;
    esac
  fi
  run_lamp $id $ip $act $ship &
}

# autolamp.sh run ID IP: one lamp's full round now (the lead named it)
if [ "$1" = run ]; then ev "FORCE $2 ($3): full round asked by the lead"; run_lamp $2 $3 factory 0; exit 0; fi
ev "autolamp started (pid $$)"
while true; do
  for i in $(seq 2 254); do ping -c1 -W 300 -t1 192.168.111.$i >/dev/null 2>&1 & done; wait
  pids=""
  for ip in $(arp -an | grep -v incomplete | grep -v permanent | grep -o '192\.168\.111\.[0-9]*' | sort -u); do
    ( nc -z -G 2 $ip 22 2>/dev/null || exit; l=$(rscript $ip $S/remote/info.sh | grep '^LAMP|' | tail -1); [ -n "$l" ] && echo "$l $ip" > $A/scan.$ip ) &
    pids="$pids $!"
  done
  # one lamp that hangs its probe must not stop the scan (17:38, a probe hung 20+ s)
  ( sleep 30; kill $pids 2>/dev/null ) & wd=$!
  [ -n "$pids" ] && wait $pids 2>/dev/null; kill $wd 2>/dev/null
  for f in $A/scan.*; do [ -f "$f" ] || continue; read -r line ip < "$f"; rm -f "$f"; decide "$line" "$ip"; done
  sleep 60
done
