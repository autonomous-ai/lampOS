#!/bin/bash
# night.sh LAMP HARD_END RUNS PAIR... : back-to-back CORPUS runs of the frozen kit on one lamp until HARD_END (V2/Leo 4 Dec:
# "use every lamp until morning"). Each run is its own held run with the kit's full start checks (the same checks as a
# PREFLIGHT, as hard stops). The loop stops at the first run that does not end with a RESULT, or when < MIN minutes are left.
# Example: ./night.sh lamp-b028 06:30 "0 1 2" "june lucia" "hamish ines"
# cor3 (the kit owner, 5 Dec): a run whose expected end (now + MIN) crosses local midnight is not started: the loop sleeps
# to 00:01 and goes on (the kit VOIDs a run whose seed and plan dates differ). HARD_END is fixed ONCE, at the start, as an
# absolute time (today's HH:MM, or tomorrow's if already past), so a wait past midnight never rolls it a day on.
# NIGHT_DRY=1 NIGHT_NOW=<epoch>: a fake clock, nothing run, no sleep (the clock moves instead), each run takes MIN.
# cor12e (memory-builder, 7 Dec): ARMS default "on base": base = the installed build 17946 as shipped (row-batch.sh
# CORPUS_SWITCHES=base: no art staged, no switch, no env drop-in; the seed's probe is the art's lamp-voice). "off" stays valid.
# ARMS (was "on off": Leo, the corpus measures the new code first, off is the baseline): each run and pair runs every
# arm in the order given (CORPUS_SWITCHES=<arm>) on the SAME lamp with the SAME pair, so the arms compare within lamp and
# pair (arms.py reads the out file). A pair starts only when ALL its arms fit before HARD_END (len(ARMS) x MIN + 2 min)
# and before local midnight; else the loop stops, or waits to 00:01, as for one run. The log line, the log file name and
# the -next line name the arm. Run a frozen copy (freeze.sh writes night-<sha12>.sh, 0555): bash reads a script as it
# runs, so an edit under a live loop can corrupt it (5 Dec).
# cor11 (B, one count per unique ask): RUNS is ONE run number (it seeds the paraphrase draw, plan.py para_order), and
# each PAIR plays once in the set: a pair or a person named twice is refused (june in 4 of 9 runs made one ask count 5
# times in cor10). arms.py also keeps each (arm, ask) once across the out files it reads.
set -u
cd "$(dirname "$0")"
LAMP=$1 END=$2 RUNS=$3; shift 3
[[ $RUNS =~ ^[0-9]+$ ]] || { echo "STOP: RUNS is one run number (cor11: each pair plays once per run set), not '$RUNS'"; exit 1; }
d=$(printf '%s\n' $* | sort | uniq -d | paste -sd' ' -); [[ -z $d ]] || { echo "STOP: a person in two pairs ($d): each ask counts once per run set"; exit 1; }
[[ $LAMP == lamp-52e6 ]] && { echo "STOP: never Kai"; exit 1; }
[[ $LAMP == lamp-b028 || $LAMP == lamp-9adf || $LAMP == lamp-74ff || $LAMP == lamp-361f ]] || { echo "STOP: CORPUS nights run on Finn (lamp-b028), Alex (lamp-9adf), Nova (lamp-74ff) or Jade (lamp-361f), not $LAMP"; exit 1; }   # cor14: + Nova, Jade (as cor12d)
ARMS=${ARMS:-on base}; NA=$(wc -w <<<"$ARMS" | tr -d ' '); for a in $ARMS; do [[ $a == off || $a == on || $a == base ]] || { echo "STOP: ARMS holds off, on and/or base, not $a"; exit 1; }; done
# cor14 (Fifth's P1-b, 7 Dec): MIN defaults to the kit's own 240 (seed budget 150 + 44 asks); 90 cut the asks.
KIT=./run-cor16-46cbb0445a27.sh MIN=${CORPUS_MIN:-240} NEXTF=$HOME/lamp-rows/${LAMP#lamp-}-next DRYN=${NIGHT_DRY:-}
[[ -n $DRYN ]] && NEXTF=/dev/null
# cor13c/cor15 (Seventh 7 Dec): the build the lamp must have installed comes from the env (lamps round to 18217 on the
# stable feed), both or neither; the default is 17946. run-held.sh and the kit check it against the lamp's state.json.
[[ -n ${SEQ:-} && -z ${EXPECT_COMMIT:-} || -z ${SEQ:-} && -n ${EXPECT_COMMIT:-} ]] && { echo "STOP: set SEQ and EXPECT_COMMIT together"; exit 1; }
SEQ=${SEQ:-17946} EXPECT_COMMIT=${EXPECT_COMMIT:-c3f1ad57a64e26f056f921209cc11ee6d87ab156}
[[ $SEQ =~ ^[0-9]+$ && $EXPECT_COMMIT =~ ^[0-9a-f]{40}$ ]] || { echo "STOP: SEQ must be a number and EXPECT_COMMIT a full 40-hex commit"; exit 1; }
CLOCK=${NIGHT_NOW:-}
now() { [[ -n $DRYN ]] && echo "$CLOCK" || date +%s; }
hm() { date -r "$(now)" +%H:%M; }
nap_to() { if [[ -n $DRYN ]]; then CLOCK=$1; else sleep $(( $1 - $(date +%s) )); fi; }
trap ': >"$NEXTF"' EXIT
ENDS=$(date -j -f '%Y-%m-%d %H:%M:%S' "$(date -r "$(now)" +%F) $END:00" +%s); (( ENDS <= $(now) )) && ENDS=$((ENDS + 86400))
echo "$(hm) night $LAMP: HARD_END $END = $(date -r "$ENDS" '+%a %H:%M'), MIN $MIN, SEQ $SEQ ${EXPECT_COMMIT:0:10}"
left() { echo $(( (ENDS - $(now)) / 60 )); }
for r in $RUNS; do for pair in "$@"; do
  # the whole pair (every arm) must fit: before HARD_END, and before local midnight (else wait to 00:01)
  (( $(left) >= NA * MIN + 2 )) || { echo "$(hm) night $LAMP: $(left) min left, under $NA arm(s) x $MIN + 2 for run $r $pair: stop"; exit 0; }
  mid=$(( $(date -j -f '%Y-%m-%d %H:%M:%S' "$(date -r "$(now)" +%F) 00:00:00" +%s) + 86400 ))
  if (( $(now) + NA * MIN * 60 > mid )); then echo "$(hm) night $LAMP: run $r $pair ($ARMS) would end $(date -r $(( $(now) + NA * MIN * 60 )) +%H:%M), past midnight: waiting to 00:01"
    nap_to $(( mid + 60 )); (( $(left) >= NA * MIN + 2 )) || { echo "$(hm) night $LAMP: $(left) min left after the midnight wait, under $NA x $MIN + 2: stop"; exit 0; }; fi
  for arm in $ARMS; do
  log=night-${LAMP#lamp-}-$(date -r "$(now)" +%H%M)-r$r-${pair// /-}-$arm.log
  echo "kit-batch (memory) CORPUS night run $r $pair arm $arm ${KIT: -15:12} to $END" >"$NEXTF"
  echo "$(hm) night $LAMP: run $r $pair arm $arm -> $log"
  if [[ -n $DRYN ]]; then CLOCK=$(( CLOCK + MIN * 60 )); continue; fi
  CORPUS_SWITCHES=$arm CORPUS_RUN=$r CORPUS_MIN=$MIN LAMP=$LAMP ONLY=CORPUS CORPUS_PEOPLE="$pair" NO_PERSON=yes POSE_ONLY_OK=1 HARD_END=$END \
    SEQ=$SEQ EXPECT_COMMIT=$EXPECT_COMMIT ../run-held.sh "$LAMP" $((MIN + 5)) -- "$KIT" >"$log" 2>&1; rc=$?
  : >"$NEXTF"
  grep -m1 '^RESULT' "$log" | cut -c1-200
  grep -q '^RESULT' "$log" || { echo "$(hm) night $LAMP: no RESULT ($(grep -m1 -E '^STOP|hardstop' "$log" | cut -c1-160)): loop stopped"; exit 1; }
  # RESULT is printed even after a PUTBACK-FAIL and before a SHA-MISMATCH exit: never start the next run on a dirty lamp.
  (( rc == 0 )) && ! grep -qE 'PUTBACK-FAIL|^SHA-MISMATCH|SEQ: VOID' "$log" || { echo "$(hm) night $LAMP: rc=$rc $(grep -m1 -E 'PUTBACK-FAIL|^SHA-MISMATCH|SEQ: VOID' "$log" | cut -c1-160): loop stopped"; exit 1; }
done; done; done
echo "$(hm) night $LAMP: all runs done"
