#!/bin/bash
# dry-build-arms.sh (#10671): row-build-arms.sh with DRY=1 (no lamp, no ssh) over the cases of RL's HOLD (15 Dec);
# each case checks the exit code and the lines that must (+) or must not (-) appear. Exit 0 only when all pass.
cd "$(dirname "$0")" || exit 1
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
E=(LAMP=lamp-361f GW=hermes A_SEQ=20631 A_COMMIT=0165f4d7ba5a385e6582b792173b54db8311be68 B_SEQ=20760
   B_COMMIT=d32579c63302ae1d01450662330bf835bb288066 HOLD_UNTIL=17:15 NOT_AFTER=12:25 OUT=$T/o DRY=1 TURNF=$T/next)
DL="row-9784 (seventh) lamp-361f: #10671 build arms, held by row-build-arms.sh between blocks (out $T/o)"
PASS=0 N=0
case_() {   # case_ NAME RC "+must|-mustnot ..." VAR=value ...
  local name=$1 rc=$2 checks=$3 out r ok=1; shift 3; N=$((N + 1))
  out=$(env "${E[@]}" "$@" ./row-build-arms.sh 2>&1); r=$?
  [[ $r == "$rc" ]] || ok=
  while IFS= read -r c; do [[ -z $c ]] && continue
    case ${c:0:1} in +) grep -qF -- "${c:1}" <<<"$out" || ok=;; -) grep -qF -- "${c:1}" <<<"$out" && ok=;; esac; done <<<"$checks"
  if [[ -n $ok ]]; then PASS=$((PASS + 1)); echo "CASE $name: PASS"; else echo "CASE $name: FAIL (rc $r)"; echo "$out" | sed 's/^/    /'; fi; }
rm -rf "$T/o"; case_ pair1-from-B 0 $'+restore-stable-lamp.sh 20631\n+hold 20631 17:15\n+pair 1 done\n-unrefuse' DRY_SEQ=20760 DRY_NOW=08:30 AB_ORDER=BA ONLY_PAIR=1
case_ pair2-resume-unrefuses-then-climbs 0 $'+unrefuse 20760\n+climbed: lamp-361f on 20760\n-restore-stable-lamp.sh 20760\n+put-back OK: lamp-361f on 20760' DRY_SEQ=20631 DRY_HELD=1 DRY_REFUSED=20760 "DRY_NEXT=$DL" DRY_NOW=13:30 ONLY_PAIR=2 NOT_AFTER=16:45
rm -rf "$T/o"; case_ another-line-1 64 $'+REFUSED: \n-restore-stable' DRY_SEQ=20760 "DRY_NEXT=PUTBACK-STOP row-9784: look"
rm -rf "$T/o"; case_ block-stopped-is-held 1 $'+HELD: block B1\n-put-back OK\n-release after' DRY_SEQ=20760 DRY_NOW=08:30 AB_ORDER=BA "DRY_BLOCK=STOPPED: put-back not OK"
rm -rf "$T/o"; case_ restore-refused-is-held 1 $'+HELD: block A1 could not be put on 20631\n-row-9784.sh (plain' DRY_SEQ=20760 DRY_NOW=08:30 AB_ORDER=AB DRY_RESTORE_FAIL=1
rm -rf "$T/o"; case_ nap-before-move 1 $'+TIME: the move and block A1\n-restore-stable-lamp.sh 20631' DRY_SEQ=20760 DRY_NOW=11:50 AB_ORDER=AB ONLY_PAIR=1
rm -rf "$T/o"; case_ hold-until-in-nap 64 '+is in the 12:30-13:30 nap' DRY_SEQ=20760 HOLD_UNTIL=12:45
rm -rf "$T/o"; case_ found-held 64 '+already held' DRY_SEQ=20760 DRY_HELD=1
rm -rf "$T/o"; case_ found-other-build 64 "+neither arm's build" DRY_SEQ=20500
rm -rf "$T/o"; case_ climb-fails-is-held 1 $'+did not climb to 20760\n+HELD: block B1 could not be put on 20760\n-put-back OK' DRY_SEQ=20760 DRY_NOW=08:30 AB_ORDER=AB DRY_CLIMB_FAIL=1
rm -rf "$T/o"; case_ stable-feed-not-B 64 $'+the stable feed names\n-restore-stable' DRY_SEQ=20760 DRY_STABLE=20800
rm -rf "$T/o"; case_ prep-drop 0 $'+restore-stable-lamp.sh 20631\n+PREP: block A1 first' DRY_SEQ=20760 DRY_NOW=08:40 AB_ORDER=AB PREP=1
case_ putback-climbs 0 $'+unrefuse 20760\n+climbed: lamp-361f on 20760\n+put-back OK' DRY_SEQ=20631 DRY_HELD=1 DRY_REFUSED=20760 "DRY_NEXT=$DL" DRY_NOW=10:00 PUTBACK=1
rm -rf "$T/o"; case_ nap-free-jade 0 $'+block B1 on 20760\n-TIME:' DRY_SEQ=20760 DRY_NOW=12:45 AB_ORDER=BA NAP_FREE=1 ONLY_PAIR=1 NOT_AFTER=16:45
rm -rf "$T/o"; case_ nap-free-other-lamp 64 '+NAP_FREE=1 is for lamp-361f only' LAMP=lamp-9adf DRY_SEQ=20760 NAP_FREE=1
echo "DRY $PASS/$N PASS"; [[ $PASS == "$N" ]]
