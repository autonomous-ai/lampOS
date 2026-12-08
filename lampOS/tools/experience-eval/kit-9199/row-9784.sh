#!/bin/bash
# row-9784.sh (Seventh, 8 Dec, #9784): the first builder's experience eval (kit-9199) as a team kit. One BASELINE run
# on the build installed on a team lamp, nothing overridden: scenes A-E spoken with `say` (macOS voices, allowed by the
# lead for kits) at volume 70 on the lamp's speaker Mac, the lamp's journals followed, scored by run.py. Speaker "-"
# (Kai): `say` plays on THIS Mac. Any other speaker (e.g. Jade, "jade"): each line is rendered here with `say -o` (same
# voice and rate), converted to wav and played on that Mac by ~/lamp-rows/v2/play-at.sh (blocks until it ends); its
# volume is read/set/put back over play-at.sh's own ssh ControlPath. Then, only with EMPTY_ROOM=1 (the operator's word
# that nobody is in the room) and speaker "-", diagnostics.py's separate blocks (no-call room talk, repeats, an 8 s
# timer), which need no microphone (they play with `say` here, so a remote speaker skips them). No --judge-answers: the Mac's microphone is never opened, so answer
# correctness stays unknown. No day zone (--no-day-zone): nothing is bound or restarted on the lamp. The interleaved
# A/B (interleave.py) is not run here.
#
#   LAMP=lamp-52e6 row-9784.sh                 the live run (needs V2's YES, the turn line, the lock, 22:00-07:00)
#   LAMP=lamp-52e6 PREFLIGHT_ONLY=1 row-9784.sh  every read and guard ("would PASS/REFUSE"), nothing changed
#   DRY=1 (or STUB=1) ...                      stubs on PATH (ssh, say, osascript) and a stub lock: no lamp, no ssh
#   row-9784.sh sha                            prints the kit's sha12 (what V2 writes on the YES file's line 1)
#
# The team rules followed (KIT-PRIMER; skill-builder's row-8706q.sh / row-9760.sh):
#   - lamp from ~/lamp-rows/v2/lamps.tsv by LAMP (lamphost.sh): not in it = REFUSED. A speaker other than "-" needs
#     ~/lamp-rows/v2/<speaker>-mac and that Mac's volume read over ssh, or the mac-volume guard REFUSES. Kai (lamp-52e6) is allowed for this kit (Leo 8 Dec 13:30): scenes + diagnostics only, no
#     face, owner or memory leg (the kit has none).
#   - frozen copy: a launch copies the kit's .py/.sh files to $KIT_HOME/frozen/<sha12>/ (mode 0555) and runs that copy;
#     sha12 = sha256 over the files' sha256 list, so an edit to any of them is a new kit and needs a new YES.
#   - YES: $KIT_HOME/KIT9784-YES-<hex>, line 1 = the kit's sha12, written by V2, never by the kit.
#   - turn: ~/lamp-rows/<hex>-next line 1: written by the kit when empty, ours when its first word is row-9784, any
#     other line REFUSES; at the end only our line 1 is cleared ("; then" rest and other lines kept).
#   - lock: ~/seventh-watch/lamp-lock.sh (pinned) try / renew every RENEW_S / release; KEPT when the put-back fails.
#   - START / END lines appended to $KIT_HOME/posts.txt (V2 relays them).
#   - put-back by sha: lamp/state.sh read before and after (build, running exe sha256 of the six units, every file
#     under /run/systemd/system with its sha256, Speaker on cards 0/2, the live mute); restore.sh run again (cancels
#     only test-made reminders, moves its own files aside with mv -n, never rm, never systemctl revert) and must say
#     TEST-MADE-LEFT 0 and RESTORE-DONE. Any miss = STOPPED, lock kept.
#   - the speaker Mac's output volume read, set to 70 for the run, put back.
set -u
NAME=row-9784 ISSUE=9784 HOLDER=seventh MACVOL=70
KIT_HOME=${KIT_HOME:-$HOME/lamp-rows/seventh-9784}   # YES file, frozen copies, out-*, posts.txt: never in a repo
LOCK_SHA=a55b878c0665

# The kit's files: what is frozen and hashed: the .py/.sh of the kit folder and lamp/ only (no venv, results, tests or
# the DRY's own files: a row runs none of them).
kit_files() { (cd "$1" && find . ./lamp -maxdepth 1 -type f \( -name '*.py' -o -name '*.sh' \) ! -name 'test_*' ! -name 'dry-*' |
  LC_ALL=C sort -u); }
kit_sha() { (cd "$1" && kit_files . | xargs shasum -a 256 | shasum -a 256 | cut -c1-12); }

if [[ ${1:-} == sha ]]; then kit_sha "$(cd "$(dirname "$0")" && pwd)"; exit 0; fi
# ---- frozen copy (bash reads a script as it runs: an edit mid-run would change the run)
if [[ -z ${FROZEN_OF:-} ]]; then
  SRC=$(cd "$(dirname "$0")" && pwd); K=$(kit_sha "$SRC"); FZ=$KIT_HOME/frozen/$K
  if [[ ! -d $FZ ]]; then
    mkdir -p "$KIT_HOME/frozen" && T=$(mktemp -d "$KIT_HOME/frozen/.part.XXXXXX") &&
      (cd "$SRC" && kit_files . | tar -cf - -T -) | tar -xf - -C "$T" && mv "$T" "$FZ" &&
      find "$FZ" -exec chmod 0555 {} + || { echo "RESULT: REFUSED the frozen copy $FZ could not be made"; exit 2; }
  fi
  export FROZEN_OF=$SRC/row-9784.sh; exec /bin/bash "$FZ/row-9784.sh" "$@"
fi
HERE=$(cd "$(dirname "$0")" && pwd); KSHA=${HERE##*/}
[[ $(kit_sha "$HERE") == "$KSHA" && -z $(find "$HERE" ! -perm 0555 | head -n 1) ]] ||
  { echo "RESULT: REFUSED the frozen copy $HERE is not kit $KSHA at mode 0555"; exit 2; }

MODE=live; [[ -n ${PREFLIGHT_ONLY:-} ]] && MODE=preflight; [[ -n ${DRY:-}${STUB:-} ]] && MODE=dry   # DRY always wins
. "$HERE/lamphost.sh"; lamp_from_table || exit 2
HEX=${LAMP#lamp-}
TURNF=${TURNF:-$HOME/lamp-rows/$HEX-next}
LOCK=${LOCK_CMD:-$HOME/seventh-watch/lamp-lock.sh}
YESF=$KIT_HOME/KIT9784-YES-$HEX POSTS=$KIT_HOME/posts.txt
RENEW_S=${RENEW_S:-240} RUN_CAP_MIN=${RUN_CAP_MIN:-90}
PLAYAT=${PLAYAT_CMD:-$HOME/lamp-rows/v2/play-at.sh}
volcmd() { if [[ $1 == set ]]; then echo "set volume output volume $2 without output muted"; else echo 'output volume of (get volume settings)'; fi; }
if [[ $LSPEAKER == - ]]; then SPK="this Mac"
  macvol() { osascript -e "$(volcmd "$@")"; }
else   # skill-builder's row-8706q / run-9766w macvol: the Mac beside the lamp, over play-at.sh's own ControlPath
  SPKHOST=$(head -n 1 "${PLAYAT%/*}/$LSPEAKER-mac" 2>/dev/null); SPK="$LSPEAKER's Mac (${SPKHOST:-no ${PLAYAT%/*}/$LSPEAKER-mac})"
  macvol() { [[ -n $SPKHOST ]] && ssh -n -o BatchMode=yes -o ConnectTimeout=5 -o ControlMaster=auto -o "ControlPath=${PLAYAT%/*}/.cm-%C" \
    -o ControlPersist=10m "$SPKHOST" "osascript -e $(printf %q "$(volcmd "$@")")"; }
  export PLAY_AT=$PLAYAT LAMP_SPEAKER=$LSPEAKER   # run.py plays each line with play-at.sh
fi
if [[ $MODE == dry ]]; then   # a DRY never reaches a real lamp, lock, turn line, Mac volume or speaker Mac
  for c in ssh say osascript afconvert; do [[ $(command -v $c) == "${DRY_BIN:-/nonexistent}/$c" ]] ||
    { echo "REFUSED: DRY with the real $c ($(command -v $c)): put dry/ stubs first on PATH (DRY_BIN)"; exit 64; }; done
  [[ $PLAYAT == "$HOME/lamp-rows/v2/play-at.sh" ]] && { echo "REFUSED: DRY with the real play-at.sh (PLAYAT_CMD)"; exit 64; }
  [[ $LOCK == "$HOME/seventh-watch/"* || $TURNF == "$HOME/lamp-rows/"* || $KIT_HOME == "$HOME/lamp-rows/"* ]] &&
    { echo "REFUSED: DRY with a real lock, turn line or kit home"; exit 64; }
else
  [[ $(shasum -a 256 "$LOCK" 2>/dev/null | cut -c1-12) == "$LOCK_SHA" ]] || { echo "PIN-FAIL $LOCK is not $LOCK_SHA"; exit 2; }
fi
OUT=$KIT_HOME/out-$HEX-$(date +%m%d-%H%M%S)-$MODE; mkdir -p "$OUT"
WHAT="#$ISSUE experience-eval BASELINE on $LAMP ($LNAME), installed build as is, scenes A-E from $SPK (say, Mac $MACVOL)${EMPTY_ROOM:+ + diagnostics}, kit $KSHA"
SESSION=$NAME-$(date +%H%M)
log() { echo "$(date +%H:%M:%S) $*" | tee -a "$OUT/log.txt"; }
FAILS=0
guard() { log "GUARD $1: $2 -> $3"; [[ $3 == pass || $3 == NOTE ]] || FAILS=$((FAILS + 1)); [[ $3 == pass || $3 == NOTE ]]; }
CM="-o ControlMaster=auto -o ControlPath=$HOME/.ssh/cm-ee9784-%C -o ControlPersist=10m"
q() { ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 $CM "$LAMP_SSH_TARGET" "$@"; }
state() { q 'bash -s' <"$HERE/lamp/state.sh" 2>&1; }
hour() { echo $((10#${DRY_HOUR:-$(date +%H)})); }
post() { echo "$(date '+%Y-%m-%d %H:%M') seventh $NAME $1 $LAMP: $2" >>"$POSTS"; log "POST $1: $2"; }

log "$NAME kit $KSHA (frozen ${HERE}, from ${FROZEN_OF}), $LAMP ($LNAME, $LAMP_SSH_TARGET), mode $MODE"
# ---- the guards (PREFLIGHT_ONLY reads them all and changes nothing)
l1=$(sed -n 1p "$YESF" 2>/dev/null)
guard yes "$YESF line 1 '${l1:-none}', kit $KSHA" "$([[ $l1 == "$KSHA" ]] && echo pass || echo REFUSE)"
t1=$(sed -n 1p "$TURNF" 2>/dev/null); tw=${t1%% *}; tw=${tw%%[;,]*}; TURN=
if [[ -z $t1 ]]; then TURN=write; guard turn "$TURNF line 1 empty: the kit writes '$NAME (seventh) ...'" pass
elif [[ $tw == "$NAME" ]]; then TURN=ours; guard turn "$TURNF line 1 '$t1' is ours" pass
else guard turn "$TURNF line 1 '$t1' is another's" REFUSE; fi
# DAYTIME_OK=1 (only with V2's YES naming a daytime slot): no mic is opened, so the night rule (First's mic judging)
# does not bind; people passing are normal (Leo 4 Dec). Default: night only.
h=$(hour); if [[ ${DAYTIME_OK:-} == 1 && ! ( $h -ge 22 || $h -lt 7 ) ]]; then guard night "hour $h, DAYTIME_OK=1: a daytime slot by V2's YES (no mic opened)" NOTE
else guard night "hour $h (the run needs 22:00-07:00: Leo's night slot, nobody at the desk; DAYTIME_OK=1 by V2's YES for a day slot)" "$([[ $h -ge 22 || $h -lt 7 ]] && echo pass || echo REFUSE)"; fi
"$LOCK" "$LAMP" status >"$OUT/lock-status.txt" 2>&1; rc=$?
guard lock "$LAMP lock status exit $rc ($(tr '\n' ' ' <"$OUT/lock-status.txt" | cut -c1-160))" "$([[ $rc == 0 ]] && echo pass || echo REFUSE)"
state >"$OUT/state-before.txt"
nexe=$(grep -c '^exe lamp-[a-z]* active [0-9a-f]\{64\}$' "$OUT/state-before.txt")
guard state "$(grep -c . "$OUT/state-before.txt") lines, $(grep '^build ' "$OUT/state-before.txt"), $nexe of 6 units active with an exe sha" \
  "$([[ $(tail -n 1 "$OUT/state-before.txt") == STATE-READ && $nexe == 6 ]] && echo pass || echo REFUSE)"
V0=$(macvol get); guard mac-volume "$SPK at ${V0:-unread (unreachable?)}, set to $MACVOL for the run, put back after" "$([[ $V0 =~ ^[0-9]+$ ]] && echo pass || echo REFUSE)"
if [[ $LSPEAKER != - && $V0 =~ ^[0-9]+$ ]]; then   # a second read times one ssh round trip on the now-open master
  a=$(python3 -c 'import time; print(time.time())'); macvol get >/dev/null; b=$(python3 -c 'import time; print(time.time())')
  export PLAY_AT_RTT_S=$(python3 -c "print(round($b - $a, 3))")
  guard play-at "$PLAYAT, LAMP_SPEAKER=$LSPEAKER, ssh round trip ${PLAY_AT_RTT_S} s (added to the play clock uncertainty)" "$([[ -x $PLAYAT ]] && echo pass || echo REFUSE)"
fi
pyok=$(python3 -B -I -c "import sys; sys.path.insert(0, '$HERE'); import run, diagnostics; print('ok', sys.version.split()[0])" 2>&1 | tail -n 1)
guard python "$pyok" "$([[ $pyok == ok* ]] && echo pass || echo REFUSE)"
guard empty-room "EMPTY_ROOM=${EMPTY_ROOM:-unset}, speaker $LSPEAKER: diagnostics $([[ -n ${EMPTY_ROOM:-} && $LSPEAKER == - ]] && echo run || echo skipped)" NOTE
if [[ $MODE == preflight ]]; then
  log "precheck (read only):"; cat "$HERE/lamp/call.sh" "$HERE/lamp/precheck.sh" | q 'bash -s' 2>&1 | tee -a "$OUT/log.txt"
  echo "RESULT: PREFLIGHT $([[ $FAILS == 0 ]] && echo "would PASS" || echo "would REFUSE ($FAILS guard(s))") $NAME on $LAMP kit $KSHA; out $OUT"; exit $((FAILS ? 2 : 0))
fi
[[ $FAILS == 0 ]] || { echo "RESULT: REFUSED $NAME on $LAMP: $FAILS guard(s) ($(grep -- '-> REFUSE' "$OUT/log.txt" | sed 's/.*GUARD //' | cut -d: -f1 | tr '\n' ' ')); out $OUT"; exit 2; }

# ---- the run
turn_clear() { local line rest
  line=$(sed -n 1p "$TURNF" 2>/dev/null); [[ ${line%%[ ;,]*} == "$NAME" ]] || { log "turn: line 1 '${line:-empty}' is not ours: left as is"; return 0; }
  rest=; [[ $line == *"; then "* ]] && rest=${line#*; then }
  { printf '%s\n' "$rest" | grep .; tail -n +2 "$TURNF"; } >"$TURNF.ee9784"; mv "$TURNF.ee9784" "$TURNF"; log "turn: line 1 cleared (left: ${rest:-nothing})"; }
if [[ $TURN == write ]]; then
  { echo "$NAME (seventh) $LNAME: $WHAT"; tail -n +2 "$TURNF" 2>/dev/null; } >"$TURNF.ee9784" && mv "$TURNF.ee9784" "$TURNF"; log "turn: line 1 written"; fi
"$LOCK" "$LAMP" try "$HOLDER" "$SESSION" "$WHAT" >>"$OUT/log.txt" 2>&1 || { turn_clear; echo "RESULT: REFUSED $NAME on $LAMP: the lock was not taken; out $OUT"; exit 2; }
log "lock taken: $HOLDER $SESSION"
RES= PY= RENEWER= STOPREQ=
stop_py() { [[ -n $PY ]] && kill -0 "$PY" 2>/dev/null && { pkill -TERM -P "$PY"; kill -TERM "$PY"; }; return 0; }
finish() { local pb= x
  trap - EXIT INT TERM
  [[ -n $RENEWER ]] && kill "$RENEWER" 2>/dev/null; stop_py; wait 2>/dev/null
  [[ -n $V0 ]] && macvol set "$V0" >/dev/null && log "Mac volume back to $V0"
  x=$(cat "$HERE/lamp/call.sh" "$HERE/lamp/restore.sh" | q 'bash -s' 2>&1); printf '%s\n' "$x" >"$OUT/restore.txt"
  [[ $x == *RESTORE-DONE* && $x != *RESTORE-INCOMPLETE* ]] || pb="$pb; restore.sh did not finish"
  grep -q '^TEST-MADE-LEFT 0' <<<"$x" || pb="$pb; test-made reminders left: $(grep TEST-MADE-LEFT <<<"$x" || echo unread)"
  state >"$OUT/state-after.txt"
  [[ $(tail -n 1 "$OUT/state-after.txt") == STATE-READ ]] || pb="$pb; state after unread"
  diff "$OUT/state-before.txt" "$OUT/state-after.txt" >"$OUT/state-diff.txt" || pb="$pb; not as found: $(grep '^[<>]' "$OUT/state-diff.txt" | head -n 4 | tr '\n' ' ')"
  [[ -e $OUT/lock-lost ]] && RES="STOPPED: the lock was lost mid-run ($(cat "$OUT/lock-lost")); ${RES:-}"
  if [[ -n $pb ]]; then RES="STOPPED: put-back not OK, look at the lamp before any other row, lock KEPT:${pb#;}; ${RES:-no verdict}"
  else RES="${RES:-VOID: ended with no verdict}; put-back OK (restore, test-made 0, build/exe/run files/speaker/mute = as found)"
    "$LOCK" "$LAMP" release "$HOLDER" "$SESSION" >>"$OUT/log.txt" 2>&1 && log "lock released" || RES="$RES; lock release FAILED"; fi
  turn_clear
  post END "$RES"; echo "RESULT: $RES; out $OUT" | tee -a "$OUT/log.txt"; }
trap finish EXIT; trap 'STOPREQ=1; RES="VOID: STOPPED by a signal"; stop_py' INT TERM
macvol set "$MACVOL" >/dev/null; v=$(macvol get); [[ $v == "$MACVOL" ]] || { RES="VOID: the volume of $SPK is $v, not $MACVOL"; exit 1; }
post START "$WHAT, about 50 min$([[ ${DAYTIME_OK:-} == 1 ]] && echo ", DAYTIME_OK=1 (a day slot by V2's YES)")"
( t0=$SECONDS; while sleep "$RENEW_S"; do
    "$LOCK" "$LAMP" renew "$HOLDER" "$SESSION" >/dev/null 2>&1 || { echo "renew failed $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    (( SECONDS - t0 > RUN_CAP_MIN * 60 )) && { echo "RUN_CAP_MIN $RUN_CAP_MIN passed" >"$OUT/lock-lost"; break; }
  done; p=$(cat "$OUT/py.pid" 2>/dev/null); [[ -n $p ]] && { pkill -TERM -P "$p"; kill -TERM "$p"; } 2>/dev/null ) &
RENEWER=$!
EVAL_RESULTS=$OUT nice -n 5 python3 -B -I "$HERE/run.py" --label baseline --no-day-zone ${SCENES:+--scenes "$SCENES"} >>"$OUT/run.txt" 2>&1 &
PY=$!; echo "$PY" >"$OUT/py.pid"; wait "$PY"; RC=$?
while [[ -n $STOPREQ ]] && kill -0 "$PY" 2>/dev/null; do wait "$PY"; done
case $RC in 0) RES="DONE: baseline scored ($(ls "$OUT"/*-baseline-*.txt 2>/dev/null | head -n 1))";; 2) RES="VOID: run.py rc 2 (EARSHOT-FAIL: the lamp did not hear this Mac)";;
  3) RES="VOID: run.py rc 3 (a reminder or timer due within 60 min)";; 5) RES="VOID: run.py rc 5 (PLAY-FAIL: a line did not play on the lamp's Mac)";; 4) RES="VOID: run.py rc 4 (not quiet for 12 min)";; *) RES="${RES:-VOID: run.py rc $RC}";; esac
log "run.py rc $RC: $RES"
if [[ $RC == 0 && -n ${EMPTY_ROOM:-} && $LSPEAKER == - && -z $STOPREQ && ! -e $OUT/lock-lost ]]; then
  python3 -B -I "$HERE/diagnostics.py" --execute --empty-room --output "$OUT/diagnostics.json" >>"$OUT/run.txt" 2>&1 & PY=$!; echo "$PY" >"$OUT/py.pid"
  wait "$PY"; d=$?; RES="$RES; diagnostics rc $d ($(head -c 300 "$OUT/diagnostics.txt" 2>/dev/null | tr '\n' ' '))"
fi
exit 0
