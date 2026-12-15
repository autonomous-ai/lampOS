#!/bin/bash
# row-build-arms.sh (#10671, Seventh 15 Dec): two WHOLE builds on one lamp in one session, paired per line.
# Arm A = A_SEQ (A_COMMIT), arm B = B_SEQ (B_COMMIT). Each block: put the lamp on the arm's build with Fifth's
# restore-stable-lamp.sh and pin it there with feedhold.sh (finn-down.sh's steps), then one plain row-9784.sh run
# (installed build as is, its own lock, YES, START/END and put-back). Each pair's order is drawn at random (AB_ORDER=AB
# or BA fixes it), logged in order.txt. The blocks are copied as <build>-ab-<arm><pair>-<stamp>.json (+ .journal) and
# scored by ab_report.py with AB_BUILD_ARMS=1. At the end the lamp goes back to the build it was found on, and its
# feed hold back to how it was found (held on that build, or not held).
#   LAMP=lamp-361f GW=hermes A_SEQ=20631 A_COMMIT=<40 hex> B_SEQ=20760 B_COMMIT=<40 hex> HOLD_UNTIL=17:15 \
#     [PAIRS=2] [AB_ORDER=AB|BA] row-build-arms.sh
#   PREP=1 ... (same OUT= later): draws every pair's order into OUT/order.txt and puts the lamp on the first block's
#     build only (a silent install before a nap); the run with the same OUT= then follows that order.
#   DRY=1 ...: prints every step, touches no lamp.
#   ONLY_PAIR=N ... (same OUT=): runs pair N alone (pair 1 before a nap, pair 2 after it). The lamp stays on its last
#     block's build, pinned, between them; the put-back and the report come after the last pair.
# Refuses a lamp whose feed is already held (another's pin and dead-man are theirs to move).
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
: "${LAMP:?lamp-xxxx}" "${GW:?hermes|openclaw}" "${A_SEQ:?}" "${A_COMMIT:?}" "${B_SEQ:?}" "${B_COMMIT:?}" "${HOLD_UNTIL:?HH:MM}"
export SCENES=${SCENES:-F,A,B,C,D,E,G}   # #10173: every scene
PAIRS=${PAIRS:-2} FIFTH=${FIFTH:-$HOME/lamp-rows/fifth} LOCK=${LOCK:-$HOME/lamp-rows/sixth/lamp-lock.sh}
[[ $PAIRS =~ ^[1-4]$ ]] || { echo "REFUSED: PAIRS=$PAIRS: 1..4"; exit 64; }
[[ -z ${AB_ORDER:-} || $AB_ORDER == AB || $AB_ORDER == BA ]] || { echo "REFUSED: AB_ORDER is AB or BA"; exit 64; }
for c in "$A_COMMIT" "$B_COMMIT"; do [[ $c =~ ^[0-9a-f]{40}$ ]] || { echo "REFUSED: a commit is 40 hex"; exit 64; }; done
OUT=${OUT:-$HOME/lamp-rows/seventh-10671/out-${LAMP#lamp-}-$(date +%m%d-%H%M%S)-buildarms}
mkdir -p "$OUT/blocks" || exit 1
log() { echo "$(date +%H:%M:%S) $*" | tee -a "$OUT/log.txt"; }
do_() { log "+ $*"; [[ -n ${DRY:-} ]] && return 0; "$@"; }
installed() { [[ -n ${DRY:-} ]] && { echo "${DRY_SEQ:-$A_SEQ}"; return; }
  ssh -o BatchMode=yes -o ConnectTimeout=8 "orangepi@$LAMP.local" 'sudo -n jq -r .installed.sequence /var/lib/lampos-update/state.json'; }
held() { [[ -n ${DRY:-} ]] && { [[ ${DRY_HELD:-0} == 1 ]]; return; }; "$FIFTH/feedhold.sh" "$LAMP" status | grep -q 'dropin=there'; }
# DRY stand-ins follow what the real steps would leave: the build after a restore, the hold after hold/release.
dry_set() { [[ -n ${DRY:-} ]] && case $1 in seq) DRY_SEQ=$2;; hold) DRY_HELD=$2;; esac; return 0; }
on_build() {   # on_build SEQ COMMIT: the lamp on SEQ and its feed held there; refuses unless it reads back SEQ
  local now; now=$(installed)
  if [[ $now != "$1" ]]; then
    held && { do_ "$LOCK" "$LAMP" run seventh seventh "release for build $1" -- "$FIFTH/feedhold.sh" "$LAMP" release || return 1; dry_set hold 0; }
    ( cd "$FIFTH/kit-gate" && RESTORE_LAMP=$LAMP RESTORE_GW=$GW FIFTH_REFUSE_FROM=0 do_ ./restore-stable-lamp.sh "$1" "$2" ) || return 1
    dry_set seq "$1"
  fi
  held || { do_ "$LOCK" "$LAMP" run seventh seventh "pin $1" -- "$FIFTH/feedhold.sh" "$LAMP" hold "$1" "$HOLD_UNTIL" || return 1; dry_set hold 1; }
  now=$(installed); [[ $now == "$1" ]] || { log "REFUSED: $LAMP reads build '$now', not $1"; return 1; }
}
FOUND=$(installed) FOUND_HELD=0; held && FOUND_HELD=1
[[ -s $OUT/order.txt ]] && { FOUND=$(cat "$OUT/found.txt") FOUND_HELD=0; }   # after PREP: found as PREP read it
[[ $FOUND_HELD == 0 || -s $OUT/order.txt ]] || { log "REFUSED: $LAMP's feed is already held"; exit 64; }
[[ -z ${ONLY_PAIR:-} || ( $ONLY_PAIR =~ ^[1-4]$ && $ONLY_PAIR -le $PAIRS ) ]] || { log "REFUSED: ONLY_PAIR=$ONLY_PAIR"; exit 64; }
[[ $FOUND == "$A_SEQ" || $FOUND == "$B_SEQ" ]] || { log "REFUSED: $LAMP is on '$FOUND', neither arm's build"; exit 64; }
FOUND_COMMIT=$([[ $FOUND == "$A_SEQ" ]] && echo "$A_COMMIT" || echo "$B_COMMIT")
log "#10671 build arms on $LAMP: A $A_SEQ ${A_COMMIT:0:10}, B $B_SEQ ${B_COMMIT:0:10}, found $FOUND (held $FOUND_HELD), $PAIRS pairs"
putback() {   # back to the found build; the hold as found
  on_build "$FOUND" "$FOUND_COMMIT" || { log "PUTBACK-FAIL: not back on $FOUND"; return 1; }
  [[ $FOUND_HELD == 1 ]] || do_ "$LOCK" "$LAMP" run seventh seventh "release after #10671" -- "$FIFTH/feedhold.sh" "$LAMP" release && dry_set hold 0
}
if [[ ! -s $OUT/order.txt ]]; then
  echo "$FOUND" >"$OUT/found.txt"
  for ((p = 1; p <= PAIRS; p++)); do
    echo "pair $p ${AB_ORDER:-$( (( $(od -An -N1 -tu1 /dev/urandom) % 2 )) && echo BA || echo AB)}" >>"$OUT/order.txt"; done
fi
[[ $(grep -c . "$OUT/order.txt") == "$PAIRS" ]] || { log "REFUSED: $OUT/order.txt has not $PAIRS pairs"; exit 64; }
if [[ -n ${PREP:-} ]]; then
  a=$(head -n 1 "$OUT/order.txt" | cut -c8)
  if [[ $a == A ]]; then on_build "$A_SEQ" "$A_COMMIT"; else on_build "$B_SEQ" "$B_COMMIT"; fi
  r=$?; log "PREP: block ${a}1 first; $LAMP on $(installed), rc $r"; exit $r
fi
RC=0
for ((p = ${ONLY_PAIR:-1}; p <= ${ONLY_PAIR:-$PAIRS}; p++)); do
  ord=$(sed -n "${p}p" "$OUT/order.txt" | cut -d' ' -f3)
  log "pair $p: order ${ord:0:1} then ${ord:1:1}"
  for a in ${ord:0:1} ${ord:1:1}; do
    if [[ $a == A ]]; then seq=$A_SEQ c=$A_COMMIT; else seq=$B_SEQ c=$B_COMMIT; fi
    on_build "$seq" "$c" || { log "VOID: block $a$p could not be put on $seq"; RC=1; break 2; }
    log "block $a$p on $seq: row-9784.sh (plain, the installed build as is)"
    [[ -n ${DRY:-} ]] && { log "+ LAMP=$LAMP $HERE/row-9784.sh"; continue; }
    r=$(LAMP=$LAMP "$HERE/row-9784.sh" 2>&1 | tee -a "$OUT/rows.txt" | grep '^RESULT:' | tail -n 1)
    log "block $a$p: $r"
    [[ $r == "RESULT: DONE"* ]] || { log "VOID: block $a$p did not finish DONE"; RC=1; break 2; }
    d=${r##* out }; j=$(ls "$d"/"$seq"-baseline-*.json 2>/dev/null | grep -v '\.plays\.json$' | head -n 1)
    [[ -n $j ]] || { log "VOID: block $a$p has no $seq-baseline block in $d"; RC=1; break 2; }
    s=${j##*-baseline-}; s=${s%.json}
    cp "$j" "$OUT/blocks/$seq-ab-$a$p-$s.json" && cp "${j%.json}.journal" "$OUT/blocks/$seq-ab-$a$p-$s.journal" || { RC=1; break 2; }
  done
done
if [[ $RC == 0 && -n ${ONLY_PAIR:-} && $ONLY_PAIR != "$PAIRS" ]]; then
  log "pair $ONLY_PAIR done; $LAMP stays on $(installed), pinned, for pair $((ONLY_PAIR + 1))"; echo "RESULT: DONE: pair $ONLY_PAIR, out $OUT"; exit 0
fi
putback || RC=1
[[ -n ${DRY:-} ]] && { log "DRY done"; exit $RC; }
AB_BUILD_ARMS=1 python3 -B -I "$HERE/ab_report.py" "$OUT/blocks" >"$OUT/ab-report.txt" 2>&1; r=$?
log "ab_report rc $r: $(grep -m1 '^goal #10173' "$OUT/ab-report.txt")"
echo "RESULT: $([[ $RC == 0 && $r == 0 ]] && echo DONE || echo VOID): build arms, out $OUT"
exit $RC
