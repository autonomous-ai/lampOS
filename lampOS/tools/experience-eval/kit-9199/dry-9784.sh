#!/bin/bash
# dry-9784.sh (#9784): row-9784.sh against stubs only (dry/bin ssh, say, osascript, afconvert on PATH; dry/lock.sh;
# dry/lamps.tsv; dry/play-at.sh + dry/jade-mac for a lamp whose speaker is another Mac),
# one sandbox per case under a temp dir: no lamp, no ssh, no sound, no real lock or turn line. Writes dry-9784.txt.
#   ./dry-9784.sh          every case; exit 0 only when all pass
set -u
K=$(cd "$(dirname "$0")" && pwd); TOP=$(mktemp -d "${TMPDIR:-/tmp}/dry-9784.XXXXXX"); OUTF=$K/dry-9784.txt
KSHA=$(/bin/bash "$K/row-9784.sh" sha); N=0 P=0
echo "dry-9784 $(date "+%Y-%m-%d %H:%M") kit $KSHA (sandbox TMP = a temp dir)" | tee "$OUTF"

# world NAME: a fresh sandbox; sets W (stub lamp + Mac), H (KIT_HOME), T (turn file)
world() { W=$TOP/$1/world H=$TOP/$1/home T=$TOP/$1/turn; mkdir -p "$W" "$H"; : >"$T"
  echo 35 >"$W/macvol"; echo 45 >"$W/macvol-remote"; echo "$KSHA" >"$H/KIT9784-YES-${2#lamp-}"
  printf '%s\n' "build 18407" "exe lamp-actions active $(printf 'a%.0s' {1..64})" "exe lamp-controls active $(printf 'b%.0s' {1..64})" \
    "exe lamp-name active $(printf 'c%.0s' {1..64})" "exe lamp-policy active $(printf 'd%.0s' {1..64})" \
    "exe lamp-schedule active $(printf 'e%.0s' {1..64})" "exe lamp-voice active $(printf 'f%.0s' {1..64})" \
    "mute \"muted\":false" "run /run/systemd/system/lamp-update.service.d/zzz-fifth-feedhold.conf $(printf '1%.0s' {1..64})" \
    "speaker card0 [80%] [on]" "speaker card2 " >"$W/state.txt"; }
# kit LAMP [VAR=value ...]: row-9784.sh in the sandbox; its output in $R
kit() { local l=$1; shift
  R=$(env "$@" PATH="$K/dry/bin:$PATH" DRY=1 DRY_BIN="$K/dry/bin" DRY_WORLD_DIR="$W" DRY_HOUR=${DRY_HOUR:-23} KIT_HOME="$H" \
    TURNF="$T" LOCK_CMD="$K/dry/lock.sh" PLAYAT_CMD="$K/dry/play-at.sh" LAMPS_TSV="$K/dry/lamps.tsv" LAMP="$l" RENEW_S=2 /bin/bash "$K/row-9784.sh" 2>&1); }
check() { N=$((N + 1)); local name=$1; shift; local bad=
  while [[ $# -gt 0 ]]; do eval "$1" || bad="$bad [$1]"; shift; done
  if [[ -z $bad ]]; then P=$((P + 1)); echo "CASE $name: PASS ($(grep -E '^(RESULT|REFUSED)' <<<"$R" | tail -n 1 | sed "s|$TOP|TMP|g" | cut -c1-170))" | tee -a "$OUTF"
  else { echo "CASE $name: FAIL:$bad"; echo "$R" | tail -n 15 | sed 's/^/    /'; } | tee -a "$OUTF"; fi; }
has() { grep -q -- "$1" <<<"$R"; }
logs() { grep -q -- "$2" "$W/$1" 2>/dev/null; }

world pass lamp-0001; kit lamp-0001
check pass 'has "RESULT: VOID: run.py rc 2 (EARSHOT-FAIL"' 'has "put-back OK"' 'logs lock.log "try seventh row-9784"' \
  'logs lock.log "release seventh row-9784"' '[[ ! -e $W/lock ]]' '[[ -z $(sed -n 1p "$T") ]]' \
  'grep -q " START lamp-0001" "$H/posts.txt"' 'grep -q " END lamp-0001: VOID: run.py rc 2" "$H/posts.txt"' \
  '[[ $(cat $W/macvol) == 35 ]]' 'logs osascript.log "set volume output volume 70"' 'logs say.log "The lamp test starts now."' \
  '! logs ssh.log "day-zone"' 'logs lock.log "renew seventh row-9784"' '[[ -z $(find "$H/frozen" -type f ! -perm 0555) ]]'

world lockheld lamp-0001; echo "fifth row-x" >"$W/lock"; kit lamp-0001
check lock-held 'has "GUARD lock: lamp-0001 lock status exit 1"' 'has "RESULT: REFUSED"' '! logs lock.log " try "' \
  '[[ $(cat $W/lock) == "fifth row-x" ]]' '[[ -z $(sed -n 1p "$T") ]]' '[[ ! -e $H/posts.txt ]]' '[[ ! -e $W/say.log ]]'

world yes lamp-0001; echo "0123456789ab" >"$H/KIT9784-YES-0001"; kit lamp-0001
check wrong-yes-sha 'has "GUARD yes: .* line 1 .0123456789ab., kit $KSHA -> REFUSE"' 'has "RESULT: REFUSED"' '! logs lock.log " try "' '[[ ! -e $W/say.log ]]'

world turn lamp-0001; echo "row-8706q (skill-builder) Alex; then fifth gate" >"$T"; kit lamp-0001
check another-turn 'has "GUARD turn: .* is another.s -> REFUSE"' 'has "RESULT: REFUSED"' \
  '[[ $(cat "$T") == "row-8706q (skill-builder) Alex; then fifth gate" ]]' '! logs lock.log " try "'

world ours lamp-0001; printf '%s\n' "row-9784 (seventh) Zed; then fifth gate" "second line" >"$T"; kit lamp-0001
check own-turn-cleared 'has "put-back OK"' '[[ $(sed -n 1p "$T") == "fifth gate" && $(sed -n 2p "$T") == "second line" ]]'

world pbfail lamp-0001; touch "$W/putback-fail"; kit lamp-0001
check putback-fail-stopped 'has "RESULT: STOPPED: put-back not OK"' 'has "lock KEPT"' '! logs lock.log release' \
  '[[ -e $W/lock ]]' 'grep -q " END lamp-0001: STOPPED" "$H/posts.txt"' '[[ $(cat $W/macvol) == 35 ]]'

world kai lamp-52e6; kit lamp-52e6
check kai-allowed 'has "lamp-52e6 (Kai, orangepi@lamp-52e6.local)"' 'has "put-back OK"' '! has REFUSED' 'logs lock.log "release seventh"'

world unknown lamp-ffff; kit lamp-ffff
check unknown-lamp 'has "REFUSED: lamp-ffff is not in"' '[[ ! -e $W/ssh.log && ! -e $W/lock.log ]]'

world jade lamp-361f; kit lamp-361f
check remote-speaker-plays-via-play-at 'has "GUARD mac-volume: jade.s Mac (macbookpro@jade-dry) at 45"' \
  'has "GUARD play-at: .* LAMP_SPEAKER=jade, ssh round trip"' 'has "put-back OK"' 'logs play-at.log "play-at jade .*/line.wav"' \
  'logs say.log "say -o .*line.aiff .*The lamp test starts now."' 'logs afconvert.log "-f WAVE -d LEI16"' \
  '! grep -v -- "-o " "$W/say.log" | grep -q .' '[[ $(cat $W/macvol-remote) == 45 ]]' '[[ $(cat $W/macvol) == 35 && ! -e $W/osascript.log ]]' \
  'logs ssh.log "macbookpro@jade-dry osascript -e set.*volume.*70"'

world jadedown lamp-361f; touch "$W/mac-down"; kit lamp-361f
check remote-speaker-unreachable-refused 'has "GUARD mac-volume: jade.s Mac .* unread (unreachable?).* -> REFUSE"' 'has "RESULT: REFUSED"' \
  '! logs lock.log " try "' '[[ ! -e $W/play-at.log && ! -e $W/say.log ]]' '[[ -z $(sed -n 1p "$T") ]]'

world jadefail lamp-361f; touch "$W/play-fail"; kit lamp-361f
check remote-play-fails-void 'has "VOID: run.py rc 5 (PLAY-FAIL"' 'has "put-back OK"' '! has "DONE: baseline scored"'

world finn lamp-b028; kit lamp-b028
check remote-speaker-no-mac-file-refused 'has "GUARD mac-volume: finn.s Mac (no .*finn-mac) at unread"' 'has "RESULT: REFUSED"' '! logs lock.log " try "'

world day lamp-0001; DRY_HOUR=14 kit lamp-0001
check daytime 'has "GUARD night: hour 14 .* -> REFUSE"' 'has "RESULT: REFUSED"' '! logs lock.log " try "'

world dayok lamp-0001; DRY_HOUR=14 DAYTIME_OK=1 kit lamp-0001
check daytime-ok-by-yes 'has "GUARD night: hour 14, DAYTIME_OK=1: .* -> NOTE"' 'has "put-back OK"' 'grep -q "START.*DAYTIME_OK=1" "$H/posts.txt"'

world nostub lamp-0001
R=$(env -u DRY_BIN DRY=1 DRY_WORLD_DIR="$W" KIT_HOME="$H" TURNF="$T" LOCK_CMD="$K/dry/lock.sh" PLAYAT_CMD="$K/dry/play-at.sh" LAMPS_TSV="$K/dry/lamps.tsv" \
  LAMP=lamp-0001 /bin/bash "$K/row-9784.sh" 2>&1)
check dry-without-stubs-refused 'has "REFUSED: DRY with the real ssh"' '[[ ! -e $W/ssh.log ]]'

echo "DRY $P/$N PASS" | tee -a "$OUTF"
[[ $P == "$N" ]]
