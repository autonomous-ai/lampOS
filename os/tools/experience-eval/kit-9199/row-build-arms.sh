#!/bin/bash
# row-build-arms.sh (#10671, Seventh 15 Dec): two WHOLE builds on one lamp in one session, paired per line.
# Arm A = A_SEQ (A_COMMIT), arm B = B_SEQ (B_COMMIT), A below B. Each block: put the lamp on the arm's build with
# Fifth's restore-stable-lamp.sh and pin its feed there with feedhold.sh, then one plain row-9784.sh run of every scene
# (installed build as is, its own lock, YES, START/END and put-back). Each pair's order is drawn at random into
# OUT/order.txt (AB_ORDER=AB or BA fixes it). The blocks are copied as <build>-ab-<arm><pair>-<stamp>.json (+ .journal)
# and scored by ab_report.py with AB_BUILD_ARMS=1. At the end the lamp goes back to the build it was found on, unpinned.
#   LAMP=lamp-361f GW=hermes A_SEQ=20631 A_COMMIT=<40 hex> B_SEQ=20760 B_COMMIT=<40 hex> HOLD_UNTIL=17:15 \
#     NOT_AFTER=12:25 DAYTIME_OK=1 [PAIRS=2] [AB_ORDER=AB|BA] [ONLY_PAIR=N] [PREP=1] row-build-arms.sh
#   DAYTIME_OK=1 and the kit's YES file (KIT9784-YES-<hex>, line 1 = the kit sha) are row-9784.sh's own guards.
#   PREP=1 (same OUT= later): draws the orders and makes only the first install (silent, before a nap).
#   ONLY_PAIR=N (same OUT=): pair N alone. Between pairs the lamp stays pinned on its last build and -next line 1 stays
#     the driver's, so nobody books it; the put-back and the report come after the last pair.
#   DRY=1: prints every step, touches no lamp (DRY_SEQ, DRY_HELD, DRY_REFUSED, DRY_NEXT, DRY_NOW, DRY_BLOCK, DRY_RESTORE_FAIL, DRY_CLIMB_FAIL, DRY_STABLE stand in).
# Builds (RL HOLDs 15 Dec): the stable feed must name B (checked at the start). A drop to A uses restore-stable-lamp.sh
# with FIFTH_REFUSE_FROM=1, so B is refused and the updater does not climb back. A climb to B is the updater's own:
# the pin released, Fifth's unrefuse.sh (under the lamp lock) drops the one .refused entry and restarts lamp-update,
# then the driver waits up to CLIMB_CAP_MIN for installed = B with no switch under way (restore-stable-lamp.sh refuses
# a climb, "older than").
# Turn (P1-2): refuses unless -next line 1 is empty or the driver's; keeps line 1 "row-9784 (seventh) ... #10671"
# (row-9784's turn guard reads it as its own); a block that does not end DONE leaves line 1 "HELD: row-build-arms
# put-back STOP" and no put-back (a failed put-back stays held for a look, the Lead 13 Dec).
# Time (P2-2): no step starts inside 12:30-13:30 or if its cap would end after NOT_AFTER; HOLD_UNTIL is never in it.
# Gap (P2-4): after each block, scene B answered or late below 5 of its lines = VOID (the call and its line not taken
# as one).
#   PUTBACK=1 (same OUT=, a resume): only the put-back, so a drop (PREP=1 AB_ORDER=AB) and the climb back can be tried
#     on the lamp with no block.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
: "${LAMP:?lamp-xxxx}" "${GW:?hermes|openclaw}" "${A_SEQ:?}" "${A_COMMIT:?}" "${B_SEQ:?}" "${B_COMMIT:?}" "${HOLD_UNTIL:?HH:MM}"
: "${NOT_AFTER:?HH:MM, the last minute a step may end}"
export SCENES=${SCENES:-F,A,B,C,D,E,G}   # #10173: every scene
unset AB_BUILD_ARMS   # set only for this driver's own ab_report call, never for row-9784's
PAIRS=${PAIRS:-2} FIFTH=${FIFTH:-$HOME/lamp-rows/fifth} LOCK=${LOCK:-$HOME/lamp-rows/sixth/lamp-lock.sh}
RESTORE=$FIFTH/kit-gate/restore-stable-lamp.sh FEED=$FIFTH/feedhold.sh UNREFUSE=$FIFTH/kit-ab-19649/unrefuse.sh
HEX=${LAMP#lamp-} TURNF=${TURNF:-$HOME/lamp-rows/${LAMP#lamp-}-next}
RESTORE_CAP_MIN=15 CLIMB_CAP_MIN=15   # a restore took under 10 min on Finn/Alex; the updater's own climb about as long
export RUN_CAP_MIN=${RUN_CAP_MIN:-60}   # row-9784's hard cap for one block (a block of every scene ran ~37 min on Alex)
BLOCK_CAP_MIN=$((RUN_CAP_MIN + 10))   # row-9784 checks its cap every 240 s, then puts back (RL P2-1, 15 Dec)
[[ $PAIRS =~ ^[1-4]$ ]] || { echo "REFUSED: PAIRS=$PAIRS: 1..4"; exit 64; }
[[ -z ${AB_ORDER:-} || $AB_ORDER == AB || $AB_ORDER == BA ]] || { echo "REFUSED: AB_ORDER is AB or BA"; exit 64; }
for c in "$A_COMMIT" "$B_COMMIT"; do [[ $c =~ ^[0-9a-f]{40}$ ]] || { echo "REFUSED: a commit is 40 hex"; exit 64; }; done
(( A_SEQ < B_SEQ )) || { echo "REFUSED: A_SEQ must be below B_SEQ"; exit 64; }
mins() { echo $(( 10#${1%%:*} * 60 + 10#${1##*:} )); }
for t in "$HOLD_UNTIL" "$NOT_AFTER"; do [[ $t =~ ^[0-9]{2}:[0-9]{2}$ ]] || { echo "REFUSED: $t is not HH:MM"; exit 64; }; done
# NAP_FREE=1 (Leo 15 Dec 12:4x: Jade is in a closed room, the nap rule does not hold for it): no 12:30-13:30 check.
NAP_FREE=${NAP_FREE:-}; [[ -z $NAP_FREE || ( $NAP_FREE == 1 && $LAMP == lamp-361f ) ]] || { echo "REFUSED: NAP_FREE=1 is for lamp-361f only"; exit 64; }
[[ -n $NAP_FREE ]] || (( $(mins "$HOLD_UNTIL") < 750 || $(mins "$HOLD_UNTIL") > 810 )) || { echo "REFUSED: HOLD_UNTIL $HOLD_UNTIL is in the 12:30-13:30 nap"; exit 64; }
# P2-1: the helpers it runs are the ones read (sha256 prefixes).
for pin in "$RESTORE bf1a34f47053" "$FEED 6cfb4efe9f4f" "$LOCK a55b878c0665" "$UNREFUSE 0dfaf628bae0"; do
  set -- $pin; s=$(shasum -a 256 "$1" 2>/dev/null | cut -c1-12)
  [[ -n ${DRY:-} || $s == "$2" ]] || { echo "REFUSED: $1 is ${s:-unreadable}, not $2"; exit 64; }; done
OUT=${OUT:-$HOME/lamp-rows/seventh-10671/out-$HEX-$(date +%m%d-%H%M%S)-buildarms}
mkdir -p "$OUT/blocks" || exit 1
log() { echo "$(date +%H:%M:%S) $*" | tee -a "$OUT/log.txt"; }
do_() { log "+ $*"; [[ -n ${DRY:-} ]] && { [[ $1 != "$RESTORE" || -z ${DRY_RESTORE_FAIL:-} ]]; return; }; "$@"; }
L() { ssh -o BatchMode=yes -o ConnectTimeout=8 "orangepi@$LAMP.local" "$@"; }
stable_seq() { [[ -n ${DRY:-} ]] && { echo "${DRY_STABLE:-$B_SEQ}"; return; }
  curl -fsS -m 15 https://cdn.autonomous.ai/lampos/stable/lampos-manifest.json | jq -r .manifest | base64 -d | jq -r .sequence; }
switching() { [[ -n ${DRY:-} ]] && return 1; L 'sudo -n test -e /var/lib/lampos-update/journal.json -o -e /var/lib/lampos-update/self.json'; }   # root-only folder
# The Lead 15 Dec: the default agent is outside the measure, but both arms must have the same agent state; it is read
# before each block and logged (non-secret signs only: the agent drop-in's presence and /run/lampos-agent's names).
agent_state() { [[ -n ${DRY:-} ]] && { echo "${DRY_AGENT:-dry}"; return; }
  L 'printf "dropin=%s sockets=%s" "$(test -e /etc/systemd/system/lamp-control.service.d/agent.conf && echo there || echo none)" "$(ls /run/lampos-agent 2>/dev/null | tr "\n" , )"'; }
installed() { [[ -n ${DRY:-} ]] && { echo "${DRY_SEQ:-$B_SEQ}"; return; }; L 'sudo -n jq -r .installed.sequence /var/lib/lampos-update/state.json'; }
refused() { [[ -n ${DRY:-} ]] && { [[ " ${DRY_REFUSED:-} " == *" $1 "* ]]; return; }
  L "sudo -n jq -e --argjson s $1 '[.refused[]? | .sequence] | index(\$s) != null' /var/lib/lampos-update/state.json" >/dev/null; }
held() { [[ -n ${DRY:-} ]] && { [[ ${DRY_HELD:-0} == 1 ]]; return; }; "$FEED" "$LAMP" status | grep -q 'dropin=there'; }
dry_set() { [[ -n ${DRY:-} ]] && case $1 in seq) DRY_SEQ=$2;; hold) DRY_HELD=$2;; refuse) DRY_REFUSED="${DRY_REFUSED:-} $2";;
  unrefuse) DRY_REFUSED=" ${DRY_REFUSED:-} "; DRY_REFUSED=${DRY_REFUSED// $2 / };; esac; return 0; }
now_min() { [[ -n ${DRY:-} && -n ${DRY_NOW:-} ]] && { mins "$DRY_NOW"; return; }; mins "$(date +%H:%M)"; }
in_time() {   # in_time CAP_MIN WHAT: refuse a step inside the nap or one that would end after NOT_AFTER
  local n; n=$(now_min)
  if (( n + $1 > $(mins "$NOT_AFTER") )) || { [[ -z $NAP_FREE ]] && (( n < 810 && n + $1 > 750 )); }; then
    log "TIME: $2 needs $1 min from $(printf %02d:%02d $((n / 60)) $((n % 60))): past NOT_AFTER $NOT_AFTER or into the 12:30-13:30 nap"; return 1; fi; }
DLINE="row-9784 (seventh) $LAMP: #10671 build arms, held by row-build-arms.sh between blocks (out $OUT)"
turn_line() { [[ -n ${DRY:-} ]] && { echo "${DRY_NEXT:-}"; return; }; sed -n 1p "$TURNF" 2>/dev/null; }
turn_set() { [[ -n ${DRY:-} ]] && { DRY_NEXT=$1; return; }; { echo "$1"; tail -n +2 "$TURNF" 2>/dev/null; } >"$TURNF.bam" && mv "$TURNF.bam" "$TURNF"; }
turn_hold() {   # takes line 1 only when it is empty or the driver's (RL P2-1)
  local t; t=$(turn_line); [[ $t == "$DLINE" ]] && return 0
  [[ -z $t ]] && { turn_set "$DLINE"; return 0; }
  LEAVE=; stop_held "line 1 became another's: '$t'"; return 1; }
turn_free() { [[ $(turn_line) == "$DLINE" ]] || return 0; [[ -n ${DRY:-} ]] && { DRY_NEXT=; return; }
  tail -n +2 "$TURNF" >"$TURNF.bam"; mv "$TURNF.bam" "$TURNF"; }
STOPPED=   # set when the lamp must stay as it is for a look
stop_held() {   # a non-driver line 1 is kept below the HELD line, as row-9784's turn_stop does
  local t h="HELD: row-build-arms put-back STOP ($1): look at $LAMP before any row (out $OUT)"; STOPPED=1; t=$(turn_line)
  if [[ -n ${DRY:-} ]]; then DRY_NEXT=$h
  else { echo "$h"; [[ -n $t && $t != "$DLINE" ]] && echo "$t"; tail -n +2 "$TURNF" 2>/dev/null; } >"$TURNF.bam" && mv "$TURNF.bam" "$TURNF"; fi
  log "HELD: $1"; }
on_build() {   # on_build SEQ COMMIT: the lamp on SEQ, its feed pinned there, read back. rc 2 = not started (time)
  local now; now=$(installed)
  if [[ $now != "$1" ]]; then
    in_time $(( $1 < now ? RESTORE_CAP_MIN : CLIMB_CAP_MIN )) "the move to $1" || return 2
    if held; then do_ "$LOCK" "$LAMP" run seventh seventh "release for build $1" -- "$FEED" "$LAMP" release || return 1; dry_set hold 0; fi
    if (( $1 < now )); then   # a drop: refuse the build it leaves, so the stable feed cannot climb back mid-block
      ( cd "$FIFTH/kit-gate" && RESTORE_LAMP=$LAMP RESTORE_GW=$GW FIFTH_REFUSE_FROM=1 do_ "$RESTORE" "$1" "$2" ) || return 1
      dry_set refuse "$now"
    else                      # a climb: the updater's own, to the stable feed's build
      [[ $(stable_seq) == "$1" ]] || { log "REFUSED: the stable feed does not name $1"; return 1; }
      if refused "$1"; then
        do_ "$LOCK" "$LAMP" run seventh seventh "unrefuse $1" -- bash -c "ssh -o BatchMode=yes -o ConnectTimeout=8 orangepi@$LAMP.local 'bash -s $1 $now' <'$UNREFUSE'" || return 1
        dry_set unrefuse "$1"
      else do_ "$LOCK" "$LAMP" run seventh seventh "climb to $1" -- ssh -o BatchMode=yes -o ConnectTimeout=8 "orangepi@$LAMP.local" 'sudo -n systemctl restart lamp-update' || return 1; fi
      local end=$(( SECONDS + (${DRY:+0}${DRY:-$CLIMB_CAP_MIN}) * 60 ))
      [[ -n ${DRY:-} ]] && { [[ -z ${DRY_CLIMB_FAIL:-} ]] && DRY_SEQ=$1; }
      until [[ $(installed) == "$1" ]] && ! switching; do
        (( SECONDS < end )) || { log "REFUSED: $LAMP did not climb to $1 within $CLIMB_CAP_MIN min (on $(installed))"; return 1; }
        sleep 15; done
      log "climbed: $LAMP on $1 by its updater"
    fi
    dry_set seq "$1"
  fi
  if ! held; then do_ "$LOCK" "$LAMP" run seventh seventh "pin $1" -- "$FEED" "$LAMP" hold "$1" "$HOLD_UNTIL" || return 1; dry_set hold 1; fi
  now=$(installed); [[ $now == "$1" ]] || { log "REFUSED: $LAMP reads build '$now', not $1"; return 1; }
}
# The turn line first, before any lamp step (P1-2 a).
t1=$(turn_line)
[[ -z $t1 || $t1 == "$DLINE" ]] || { log "REFUSED: $TURNF line 1 is '$t1'"; exit 64; }
HELD0=0; held && HELD0=1
if [[ -s $OUT/order.txt ]]; then   # a resume (ONLY_PAIR=2 or after PREP): the hold must be the one this driver left (P2-5)
  FOUND=$(cat "$OUT/found.txt")
  [[ $t1 == "$DLINE" && $HELD0 == 1 && $(installed) == "$(cat "$OUT/last.txt" 2>/dev/null)" ]] || {
    log "REFUSED: a resume needs line 1 = the driver's and the lamp pinned on $(cat "$OUT/last.txt" 2>/dev/null) (held $HELD0, on $(installed))"; exit 64; }
else
  FOUND=$(installed)
  [[ $HELD0 == 0 ]] || { log "REFUSED: $LAMP's feed is already held (another's pin is theirs to move)"; exit 64; }
  [[ $FOUND == "$A_SEQ" || $FOUND == "$B_SEQ" ]] || { log "REFUSED: $LAMP is on '$FOUND', neither arm's build"; exit 64; }
  echo "$FOUND" >"$OUT/found.txt"
  for ((p = 1; p <= PAIRS; p++)); do
    echo "pair $p ${AB_ORDER:-$( (( $(od -An -N1 -tu1 /dev/urandom) % 2 )) && echo BA || echo AB)}" >>"$OUT/order.txt"; done
fi
[[ $(grep -c . "$OUT/order.txt") == "$PAIRS" ]] || { log "REFUSED: $OUT/order.txt has not $PAIRS pairs"; exit 64; }
[[ -z ${ONLY_PAIR:-} || ( $ONLY_PAIR =~ ^[1-4]$ && $ONLY_PAIR -le $PAIRS ) ]] || { log "REFUSED: ONLY_PAIR=$ONLY_PAIR"; exit 64; }
FOUND_COMMIT=$([[ $FOUND == "$A_SEQ" ]] && echo "$A_COMMIT" || echo "$B_COMMIT")
[[ $(stable_seq) == "$B_SEQ" ]] || { log "REFUSED: the stable feed names '$(stable_seq)', not B $B_SEQ"; exit 64; }
log "#10671 build arms on $LAMP: A $A_SEQ ${A_COMMIT:0:10}, B $B_SEQ ${B_COMMIT:0:10}, found $FOUND, $PAIRS pairs, not after $NOT_AFTER"
turn_hold || exit 1
putback() {   # back to the found build, unpinned, the turn line freed; never after a STOP
  [[ -n $STOPPED ]] && return 1
  local r; NOT_AFTER=23:59 on_build "$FOUND" "$FOUND_COMMIT"; r=$?
  (( r == 0 )) || { stop_held "not back on $FOUND (rc $r)"; return 1; }
  do_ "$LOCK" "$LAMP" run seventh seventh "release after #10671" -- "$FEED" "$LAMP" release || { stop_held "feed pin not released"; return 1; }
  dry_set hold 0; turn_free; log "put-back OK: $LAMP on $FOUND, feed unpinned"
}
# P2-3: a driver killed between blocks still puts back (or leaves the lamp HELD); a pause between pairs does not.
LEAVE=putback
trap '[[ $LEAVE == putback ]] && { LEAVE=; putback; }; [[ $LEAVE == held ]] && { LEAVE=; stop_held "the driver stopped during a block"; }' EXIT
trap 'exit 130' INT TERM HUP
if [[ -n ${PUTBACK:-} ]]; then
  [[ -s $OUT/last.txt ]] || { LEAVE=; log "REFUSED: PUTBACK=1 is a resume (OUT/last.txt)"; exit 64; }
  LEAVE=; putback; r=$?; log "PUTBACK: rc $r, $LAMP on $(installed)"; exit $r
fi
if [[ -n ${PREP:-} ]]; then
  a=$(head -n 1 "$OUT/order.txt" | cut -c8)
  if [[ $a == A ]]; then on_build "$A_SEQ" "$A_COMMIT"; else on_build "$B_SEQ" "$B_COMMIT"; fi; r=$?
  (( r == 0 )) || { [[ $r == 2 ]] && exit 1; LEAVE=; stop_held "PREP move failed"; exit 1; }
  installed >"$OUT/last.txt"; LEAVE=; log "PREP: block ${a}1 first; $LAMP on $(installed), pinned, line 1 held"; exit 0
fi
RC=0
for ((p = ${ONLY_PAIR:-1}; p <= ${ONLY_PAIR:-$PAIRS}; p++)); do
  ord=$(sed -n "${p}p" "$OUT/order.txt" | cut -d' ' -f3)
  log "pair $p: order ${ord:0:1} then ${ord:1:1}"
  for a in ${ord:0:1} ${ord:1:1}; do
    if [[ $a == A ]]; then seq=$A_SEQ c=$A_COMMIT; else seq=$B_SEQ c=$B_COMMIT; fi
    in_time $(( $([[ $(installed) == "$seq" ]] && echo 0 || echo "$RESTORE_CAP_MIN") + BLOCK_CAP_MIN )) "the move and block $a$p" || { RC=1; break 2; }
    on_build "$seq" "$c"; r=$?
    (( r == 0 )) || { RC=1; [[ $r == 2 ]] || { LEAVE=; stop_held "block $a$p could not be put on $seq"; }; break 2; }
    installed >"$OUT/last.txt"
    in_time "$BLOCK_CAP_MIN" "block $a$p" || { RC=1; break 2; }
    ag=$(agent_state); log "block $a$p agent: $ag"; echo "$a$p $seq $ag" >>"$OUT/agent.txt"
    log "block $a$p on $seq: row-9784.sh (plain, the installed build as is)"
    if [[ -n ${DRY:-} ]]; then r="RESULT: ${DRY_BLOCK:-DONE}: dry out /nonexistent"; log "+ LAMP=$LAMP $HERE/row-9784.sh"
    else LEAVE=held; r=$(LAMP=$LAMP "$HERE/row-9784.sh" 2>&1 | tee -a "$OUT/rows.txt" | grep '^RESULT:' | tail -n 1); LEAVE=putback; fi
    log "block $a$p: $r"
    if [[ $r != "RESULT: DONE"* ]]; then
      RC=1; [[ $r == "RESULT: REFUSED"* ]] && break 2   # refused before its lock: nothing on the lamp moved
      LEAVE=; stop_held "block $a$p: ${r:8:120}"; break 2; fi
    turn_hold || { RC=1; break 2; }   # row-9784 clears its line 1 at its end; the driver's comes straight back
    [[ -n ${DRY:-} ]] && continue
    d=${r##* out }; j=$(ls "$d"/"$seq"-baseline-*.json 2>/dev/null | grep -v '\.plays\.json$' | head -n 1)
    [[ -n $j ]] || { log "VOID: block $a$p has no $seq-baseline block in $d"; RC=1; break 2; }
    s=${j##*-baseline-}; s=${s%.json}
    cp "$j" "$OUT/blocks/$seq-ab-$a$p-$s.json" && cp "${j%.json}.journal" "$OUT/blocks/$seq-ab-$a$p-$s.journal" || { RC=1; break 2; }
    # P2-4: B's call and question are one line; 0 answered of B's lines means the lamp did not take them as one.
    nb=$(python3 -c 'import json,sys,collections as c; l=[x for x in json.load(open(sys.argv[1])).get("lines",[]) if x.get("scene")=="B"]; n=c.Counter(x.get("outcome") for x in l); print(n["answered"]+n["late"], len(l), dict(n))' "$j")
    log "block $a$p scene B answered or late $nb"
    set -- $nb; (( $1 >= 5 )) || { log "VOID: scene B answered or late $1 of $2 on $seq (< 5): the call and its line were not taken as one"; RC=1; break 2; }
  done
done
if [[ $RC == 0 && -n ${ONLY_PAIR:-} && $ONLY_PAIR != "$PAIRS" ]]; then
  LEAVE=; log "pair $ONLY_PAIR done; $LAMP stays on $(installed), pinned, line 1 held, for pair $((ONLY_PAIR + 1))"
  echo "RESULT: DONE: pair $ONLY_PAIR, out $OUT"; exit 0
fi
if [[ $LEAVE == putback ]]; then LEAVE=; putback || RC=1; fi
[[ -n ${DRY:-} ]] && { log "DRY done rc $RC"; exit $RC; }
if [[ $RC == 0 ]]; then AB_BUILD_ARMS=1 python3 -B -I "$HERE/ab_report.py" "$OUT/blocks" >"$OUT/ab-report.txt" 2>&1; r=$?
  log "ab_report rc $r: $(grep -m1 '^goal #10173' "$OUT/ab-report.txt")"; RC=$r; fi
echo "RESULT: $([[ $RC == 0 ]] && echo DONE || echo VOID): build arms, out $OUT"
exit $RC
