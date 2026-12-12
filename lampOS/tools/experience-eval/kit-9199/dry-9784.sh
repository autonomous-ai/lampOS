#!/bin/bash
# dry-9784.sh (#9784): row-9784.sh against stubs only (dry/bin ssh, say, osascript, afconvert on PATH; dry/lock.sh;
# dry/lamps.tsv; dry/play-at.sh + dry/jade-mac for a lamp whose speaker is another Mac),
# dry/bin/gh + dry/run-stub.py for AB=1; one sandbox per case under a temp dir: no lamp, no ssh, no sound, no real lock or turn line. Writes dry-9784.txt.
#   ./dry-9784.sh          every case; exit 0 only when all pass
set -u
K=$(cd "$(dirname "$0")" && pwd); TOP=$(mktemp -d "${TMPDIR:-/tmp}/dry-9784.XXXXXX"); OUTF=$K/dry-9784.txt
KSHA=$(/bin/bash "$K/row-9784.sh" sha); N=0 P=0
echo "dry-9784 $(date "+%Y-%m-%d %H:%M") kit $KSHA (sandbox TMP = a temp dir)" | tee "$OUTF"

# world NAME: a fresh sandbox; sets W (stub lamp + Mac), H (KIT_HOME), T (turn file)
world() { W=$TOP/$1/world H=$TOP/$1/home T=$TOP/$1/turn; mkdir -p "$W" "$H"; : >"$T"
  echo 35 >"$W/macvol"; echo 45 >"$W/macvol-remote"; echo false >"$W/macmute"; echo false >"$W/macmute-remote"; echo "$KSHA" >"$H/KIT9784-YES-${2#lamp-}"
  printf '%s\n' "build ${WBUILD:-18407}" "exe lamp-actions active $(printf 'a%.0s' {1..64})" "exe lamp-controls active $(printf 'b%.0s' {1..64})" \
    "exe lamp-name active $(printf 'c%.0s' {1..64})" "exe lamp-policy active $(printf 'd%.0s' {1..64})" \
    "exe lamp-schedule active $(printf 'e%.0s' {1..64})" "exe lamp-voice active $(printf 'f%.0s' {1..64})" \
    "mute \"muted\":false" "run /run/systemd/system/lamp-update.service.d/zzz-fifth-feedhold.conf $(printf '1%.0s' {1..64})" \
    "speaker card0 [80%] [on]" "speaker card2 " >"$W/state.txt"; }
# kit LAMP [VAR=value ...]: row-9784.sh in the sandbox; its output in $R
kit() { local l=$1; shift
  R=$(env PLAYING_COMMENTS="$K/dry/playing.json" "$@" PATH="$K/dry/bin:$PATH" DRY=1 DRY_BIN="$K/dry/bin" DRY_WORLD_DIR="$W" DRY_HOUR=${DRY_HOUR:-23} KIT_HOME="$H" \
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

world pbfail lamp-0001; touch "$W/putback-fail"; : >"$TOP/pbfail/keep"; kit lamp-0001 LAMP_LOCK_KEEP="$TOP/pbfail/keep"
check putback-fail-stopped 'has "RESULT: STOPPED: put-back not OK"' 'has "lock KEPT"' '! logs lock.log release' \
  'grep -q "^row-9784 put-back STOP on lamp-0001: not as found" "$TOP/pbfail/keep"' '[[ $(sed -n 1p "$T") == "PUTBACK-STOP row-9784: look at the lamp" ]]' \
  '[[ -e $W/lock ]]' 'grep -q " END lamp-0001: STOPPED" "$H/posts.txt"' '[[ $(cat $W/macvol) == 35 ]]'

world kai lamp-52e6; kit lamp-52e6
check kai-allowed 'has "lamp-52e6 (Kai, orangepi@lamp-52e6.local)"' 'has "put-back OK"' '! has REFUSED' 'logs lock.log "release seventh"'
# LAMP_USER / LAMP_SSH_OPTS (#10108's ROW, the PM 19:33): a lamp whose login and key are not the team's.
world lu lamp-52e6; kit lamp-52e6 LAMP_USER=lampuser 'LAMP_SSH_OPTS=-i /keys/k1 -o IdentitiesOnly=yes'
check lamp-user-and-ssh-opts 'has "lamp-52e6 (Kai, lampuser@lamp-52e6.local)"' 'has "put-back OK"' '! has REFUSED' \
  'grep -q -- "-i /keys/k1 -o IdentitiesOnly=yes lampuser@lamp-52e6.local" "$W/ssh.log"' '! grep -q "orangepi@" "$W/ssh.log"'
world lb lamp-52e6; kit lamp-52e6 'LAMP_SSH_OPTS=-o ProxyCommand=$(touch /tmp/lv4-should-not-exist)'
check lamp-ssh-opts-shell-word-refused 'has "REFUSED: LAMP_SSH_OPTS word"' '[[ ! -e /tmp/lv4-should-not-exist && ! -s $W/ssh.log ]]'
world lc lamp-52e6; kit lamp-52e6 'LAMP_USER=root;x'
check lamp-user-not-a-login-refused 'has "REFUSED: LAMP_USER"'

world muted lamp-0001; echo true >"$W/macmute"; kit lamp-0001
check mac-muted-refused 'has "GUARD mac-mute: .*STATE 35 true -> REFUSE"' '[[ $(cat "$W/macvol") == 35 ]]' '! logs osascript.log "set volume output volume"' '! logs lock.log " try "'
world mutedremote lamp-361f; echo true >"$W/macmute-remote"; kit lamp-361f
check remote-mac-muted-refused 'has "GUARD mac-mute: .*STATE 45 true -> REFUSE"' '[[ $(cat "$W/macvol-remote") == 45 ]]' '! logs osascript-remote.log "set volume output volume"'
world macrace lamp-0001; touch "$W/mac-change-before-set"; kit lamp-0001
check mac-changed-before-set-kept 'has "VOID: speaker Mac setup not confirmed (KEPT 24 false)"' '[[ $(cat "$W/macvol") == 24 ]]' '! logs osascript.log "set volume output volume 35"'
world macuncertain lamp-0001; touch "$W/mac-set-uncertain"; kit lamp-0001
check mac-setup-uncertain-held 'has "STOPPED: put-back not OK"' 'has "speaker Mac setup completion unknown"' '! logs lock.log release'
world macrestore lamp-0001; touch "$W/mac-restore-fail"; kit lamp-0001
check mac-restore-unread-held 'has "STOPPED: put-back not OK"' 'has "speaker Mac restoration unread"' '! logs lock.log release'

world unknown lamp-ffff; kit lamp-ffff
check unknown-lamp 'has "REFUSED: lamp-ffff is not in"' '[[ ! -e $W/ssh.log && ! -e $W/lock.log ]]'

world jade lamp-361f; kit lamp-361f
check remote-speaker-plays-via-play-at 'has "GUARD mac-volume: jade.s Mac (macbookpro@jade-dry) at 45"' \
  'has "GUARD play-at: .* LAMP_SPEAKER=jade, ssh round trip"' 'has "put-back OK"' 'logs play-at.log "play-at jade .*/line.wav"' \
  'logs say.log "say -o .*line.aiff .*The lamp test starts now."' 'logs afconvert.log "-f WAVE -d LEI16"' \
  '! grep -v -- "-o " "$W/say.log" | grep -q .' '[[ $(cat $W/macvol-remote) == 45 ]]' '[[ $(cat $W/macvol) == 35 && ! -e $W/osascript.log ]]' \
  'logs osascript-remote.log "set volume output volume 70"'

world jadedown lamp-361f; touch "$W/mac-down"; kit lamp-361f
check remote-speaker-unreachable-refused 'has "GUARD mac-volume: jade.s Mac .* unread (unreachable?).* -> REFUSE"' 'has "RESULT: REFUSED"' \
  '! logs lock.log " try "' '[[ ! -e $W/play-at.log && ! -e $W/say.log ]]' '[[ -z $(sed -n 1p "$T") ]]'

world jadefail lamp-361f; touch "$W/play-fail"; kit lamp-361f
check remote-play-fails-void 'has "VOID: run.py rc 5 (PLAY-FAIL"' 'has "put-back OK"' '! has "DONE: baseline scored"'

world nomac lamp-0002; kit lamp-0002
check remote-speaker-no-mac-file-refused 'has "GUARD mac-volume: nomac.s Mac (no .*nomac-mac) at unread"' 'has "RESULT: REFUSED"' '! logs lock.log " try "'

world day lamp-0001; DRY_HOUR=14 kit lamp-0001
check daytime 'has "GUARD night: hour 14 .* -> REFUSE"' 'has "RESULT: REFUSED"' '! logs lock.log " try "'

world dayok lamp-0001; DRY_HOUR=14 DAYTIME_OK=1 kit lamp-0001
check daytime-ok-by-yes 'has "GUARD night: hour 14, DAYTIME_OK=1: .* -> NOTE"' 'has "put-back OK"' 'grep -q "START.*DAYTIME_OK=1" "$H/posts.txt"'

world nostub lamp-0001
R=$(env -u DRY_BIN DRY=1 DRY_WORLD_DIR="$W" KIT_HOME="$H" TURNF="$T" LOCK_CMD="$K/dry/lock.sh" PLAYAT_CMD="$K/dry/play-at.sh" LAMPS_TSV="$K/dry/lamps.tsv" \
  LAMP=lamp-0001 /bin/bash "$K/row-9784.sh" 2>&1)
check dry-without-stubs-refused 'has "REFUSED: DRY with the real ssh"' '[[ ! -e $W/ssh.log ]]'

# ---- AB=1 (#9784, Wed 9 Dec): the #9820-only config as pinned (lamp-body + LAMP_BODY_CALL_NEEDS_LINE=on), a stub
# artifact (its zip digest and lamp-body sha stand in for ART_PIN and the pinned sha: DRY_ART_PIN / DRY_AB_SHA, DRY
# only), dry/bin/gh answering the reads, dry/run-stub.py for run.py (arm A one held call, arm B none).
# The cases below are the AB_ARM=9820 arm (8-9 Dec) unless ARM=9861 (#9861's lamp-voice + scene F) is given.
abhead() { sed -n "s/^ *$1) AB_PR=[0-9]* AB_HEAD=\([0-9a-f]\{40\}\).*/\1/p" "$K/row-9784.sh"; }
abart() { local d=$TOP/$1/art u=${2:-lamp-body}; AB_HEAD=$(abhead "${ARM:-9820}"); mkdir -p "$d"; printf 'stub %s, reads LAMP_BODY_CALL_NEEDS_LINE or LAMP_RECALL_CHECKING_LINE or LAMP_NAME_ALONE_LOOKS or LAMP_NAME_ALONE_GREETED or LAMP_REMINDER_SAID_FIXED or LAMP_CALLED_NAME_JOINS or LAMP_GOING_ON_MAY_DECLINE or LAMP_GOING_ON_CUT_IN_MAY_DECLINE\n' "$u" >"$d/$u"; echo "$AB_HEAD" >"$d/TREE"
  (cd "$d" && shasum -a 256 "$u" >SHA256SUMS && zip -q -X art.zip SHA256SUMS TREE "$u")
  ABSHA=$(shasum -a 256 "$d/$u" | cut -d' ' -f1); ZSHA=$(shasum -a 256 "$d/art.zip" | cut -d' ' -f1)
  cp "$d/art.zip" "$W/art.zip"; echo "$ABSHA" >"$W/ab-sha"
  printf 'completed\tsuccess\t%s\n' "$AB_HEAD" >"$W/gh-run"; printf 'lampos-arm64-%s\tfalse\tsha256:%s\n' "$AB_HEAD" "$ZSHA" >"$W/gh-art"; }
kab() { local l=$1; shift; kit "$l" AB=1 AB_ORDER="${ORDER-AB}" AB_ARM="${ARM:-9820}" DRY_AB_BUILD="${ABB-18407}" DRY_ART_PIN="${PIN:-$ZSHA}" DRY_AB_SHA="$ABSHA" DRY_RUNPY="$K/dry/run-stub.py" "$@"; }
outd() { sed -n 's/.*; out \(.*\)$/\1/p' <<<"$R" | tail -n 1; }

world ab lamp-0001; abart ab; kab lamp-0001; O=$(outd)
# B = #9820 alone (8 Dec 23:27): no skills, policy or voice line is read or staged (checked below, from the arms.txt line on)
check ab-pass-2-pairs 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'has "put-back OK (AB drop-ins + stage off, lamp-body exe/values as found"' \
  '[[ $(grep -o "arm [AB] readback" "$O/log.txt" | tr -d "\n") == "arm A readbackarm B readbackarm A readbackarm B readbackarm A readback" ]]' \
  '[[ $(ls "$O"/blocks/*-ab-*.json | grep -vc plays) == 4 ]]' 'grep -q "arm A blocks A1 A2" "$O/ab-report.txt"' \
  '[[ $(grep -c "perk-up (call start -> first body move, .gesture called.) p50 0.5 s, p90 0.5 s (n=6 of 6 wakes)" "$O/ab-report.txt") == 1 ]]' \
  'grep -q "perk-up (call start -> first body move, .gesture called.) p50 0.9 s, p90 0.9 s (n=6 of 6 wakes)" "$O/ab-report.txt"' \
  'grep -q "held for the line p50 400.0 ms, p90 400.0 ms (n=6)" "$O/ab-report.txt"' 'grep -q "held for the line p50 None ms, p90 None ms (n=0)" "$O/ab-report.txt"' \
  'grep -q "self-started skill runs: say dropped 2$" "$O/ab-report.txt"' 'grep -q "self-started skill runs: policy reminder wait 6, policy unprompted wait 2$" "$O/ab-report.txt"' \
  'grep -q "lamp-body exe 999999999999$" "$O/ab-report.txt"' 'grep -q "lamp-body exe ${ABSHA:0:12}$" "$O/ab-report.txt"' 'grep -q "installed: build 18407" "$O/ab-report.txt"' \
  '! grep -q "lamp-skills\|lamp-policy\|lamp-voice active" "$O/arms.txt"' \
  '! grep -q "LAMP_SKILLS_ASK\|LAMP_REMINDER_WAITS_FOR_POLICY" "$W/stage-body.txt"' \
  '! grep -q "STAGE-STOP lamp-skills starts\|STAGE-STOP lamp-voice starts" "$W/stage-body.txt"' 'grep -q "systemctl restart lamp-body; echo ARM-OK" "$W/ab-arm-A.sh"' \
  '! grep -q "GUARD ab-schedule-speak" "$O/log.txt"' \
  'grep -q "reason zero_events.*ratio_at_least" "$O/ab-report.txt"' 'grep -q "implicit: wakes 6, turns 6, stray_turns 0" "$O/ab-report.txt"' \
  'grep -q "first answer audio p50" "$O/ab-report.txt"' 'grep -q "scene A: answered 2/4" "$O/ab-report.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-body" | cut -d" " -f1) == "$ABSHA" ]]' \
  'grep -qx "{ echo .\[Service\].; if \[ -n \"\$b\" \]; then echo .ExecStart=.; echo \"ExecStart=\$b\${x#ExecStart=\$c}\"; fi; echo .Environment=LAMP_BODY_CALL_NEEDS_LINE=on.; } >/var/lib/ee9784-ab/dropins/lamp-body.conf" "$W/stage-body.txt"' \
  '! grep -q LAMP_HEARD_CALL "$W/stage-body.txt" "$O/log.txt"' 'grep -q "zzzz-ee9784-ab.conf" "$W/stage-body.txt"' \
  '! grep -v "zzzz-ee9784-ab.conf\|rm -rf /var/lib/ee9784-ab" "$W/back-body.txt" | grep -q "rm "' '! grep -q "systemctl revert" "$W/back-body.txt" "$W/stage-body.txt"' \
  'grep -q "case \$U in active|inactive)" "$W/back-body.txt"' 'grep -q "else systemctl stop lamp-update" "$W/back-body.txt"' \
  'grep -q "ActiveState --value lamp-update" "$W/stage-body.txt"' 'grep -q "STAGE-STOP updater is not active/inactive" "$W/stage-body.txt"' \
  '! grep -v "^gh api " "$W/gh.log" | grep -q .' 'logs lock.log "release seventh row-9784"' '[[ ! -e $W/lock ]]' \
  'grep -q " START lamp-0001: #9784 experience-eval A/B .* about 160 min" "$H/posts.txt"' 'grep -q " END lamp-0001: DONE: AB scored" "$H/posts.txt"' \
  '[[ $(cat $W/macvol) == 35 ]]'

dm=$(grep -n "systemd-run .*ee9784-ab-deadman" "$W/stage-body.txt" | cut -d: -f1); first=$(grep -n "install -d -m 0755 /run/systemd/system\|install -m 0755 /tmp/\|cp -as " "$W/stage-body.txt" | head -n 1 | cut -d: -f1)
check ab-dead-man-armed-first '[[ -n $dm && -n $first && $dm -lt $first ]]' 'grep -q "^test \"\$(systemctl is-active ee9784-ab-deadman.timer)\" = active" "$W/stage-body.txt"' \
  'grep -q "staging: .*dead-man: active" "$O/log.txt"'

check ab-lamp-scripts-parse '[[ $(ls "$W"/ab-*.sh | wc -l) -eq 6 ]]' 'for f in "$W"/ab-*.sh; do bash -n "$f" || exit 1; done' \
  'bash -c "$(grep "^install -d -m 0755 /var/lib/ee9784-ab /var/lib" "$W/ab-stage.sh" | sed "s#>/var/lib/ee9784-ab/back.sh.*# | sh -n#; s#^install[^;]*; ##")"'

world abstage lamp-0001; abart abstage; touch "$W/stage-fail"; kab lamp-0001; O=$(outd)
check ab-staging-fail-void 'has "RESULT: VOID: staging not confirmed (STAGE-STOP lamp-update has no --apply on (DRY))"' 'has "put-back OK (AB drop-ins"' \
  '[[ -s $W/back-body.txt ]]' '[[ ! -d $O/blocks ]]' 'logs lock.log "release seventh row-9784"' '[[ -z $(sed -n 1p "$T") ]]'

world abgen lamp-0001; abart abgen; touch "$W/no-timer-generation"; kab lamp-0001; O=$(outd)
check ab-missing-timer-generation-void 'has "RESULT: VOID: staging: timer generation unread"' 'has "put-back OK (AB drop-ins"' \
  '[[ ! -d $O/blocks ]]' '[[ -s $W/back-body.txt ]]'

world abmacmute lamp-0001; abart abmacmute; kab lamp-0001 DRY_MAC_MUTE=ab-B1; O=$(outd)
check mac-muted-mid-block-kept 'has "VOID: speaker Mac settings changed"' 'has "speaker-Mac preserved"' '[[ $(cat "$W/macmute") == true && $(cat "$W/macvol") == 70 ]]' 'grep -q "^KEPT 70 true$" "$O/speaker-mac-after.txt"'
world abmacmove lamp-b028; abart abmacmove; DRY_HOUR=23 kab lamp-b028 DRY_MAC_MOVE=ab-B1; O=$(outd)
check remote-mac-volume-moved-kept 'has "VOID: speaker Mac settings changed"' 'has "speaker-Mac preserved"' '[[ $(cat "$W/macvol-remote") == 24 && $(cat "$W/macmute-remote") == false ]]' 'grep -q "^KEPT 24 false$" "$O/speaker-mac-after.txt"'

world abmis lamp-0001; abart abmis; touch "$W/b-exe-mismatch"; kab lamp-0001; O=$(outd)
check ab-b-exe-mismatch-stopped 'has "RESULT: STOPPED: arm B is not running as its arm: readback .lamp-body active dddd"' \
  '[[ $(ls "$O"/blocks/*-ab-A1-*.json 2>/dev/null | grep -vc plays) == 1 && -z $(ls "$O"/blocks/*-ab-B1-* 2>/dev/null) ]]' \
  'has "put-back OK (AB drop-ins"' '[[ -s $W/back-body.txt ]]' 'grep -q " END lamp-0001: STOPPED: arm B" "$H/posts.txt"'

world abpb lamp-0001; abart abpb; touch "$W/ab-putback-fail"; : >"$TOP/abpb/keep"; kab lamp-0001 LAMP_LOCK_KEEP="$TOP/abpb/keep"
check ab-putback-miss-stopped-lock-kept 'has "RESULT: STOPPED: put-back not OK, look at the lamp before any other row, lock KEPT: AB units not as found: readback .lamp-body active 8888"' \
  '! logs lock.log release' '[[ -e $W/lock ]]' 'grep -q " END lamp-0001: STOPPED: put-back not OK" "$H/posts.txt"' \
  'grep -q "^row-9784 put-back STOP on lamp-0001: AB units not as found" "$TOP/abpb/keep"' '[[ $(sed -n 1p "$T") == "PUTBACK-STOP row-9784: look at the lamp" ]]'

world abss lamp-0001; abart abss; touch "$W/no-schedule-speak"; kab lamp-0001
# B = #9820 alone (8 Dec 23:27): no reminder policy, so the schedule-speak guard is not asked and a lamp without it runs.
check ab-no-schedule-speak-not-asked '! has "GUARD ab-schedule-speak"' 'has "RESULT: DONE: AB scored"'
world abspk lamp-0001; abart abspk; kab lamp-0001 DRY_SPK_MOVE=ab-B1; O=$(outd)
check ab-speaker-moved-void-putback-ok 'has "RESULT: VOID: the speaker moved in block B1 (speaker card0 \[80%\] \[on\] speaker card2  -> speaker card0 \[35%\]"' \
  'has "put-back OK (AB drop-ins"' 'grep -q "put-back: speaker left as moved in block B1" "$O/log.txt"' '[[ ! -s $O/state-diff.txt ]]' \
  '[[ $(ls "$O"/blocks/*-ab-*.json | grep -vc plays) == 2 ]]'

world abfinn lamp-b028; abart abfinn; DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-finn-night-remote-speaker 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'has "GUARD night: hour 23 .* -> pass"' 'has "GUARD mac-volume: finn.s Mac (macbookpro@finn-dry) at 45"' \
  'has "put-back OK"' 'logs lock.log "release seventh row-9784"'

world abfinnday lamp-b028; abart abfinnday; DRY_HOUR=19 kab lamp-b028 DAYTIME_OK=1
check ab-finn-daytime-ok 'has "GUARD night: hour 19, DAYTIME_OK=1: .* -> NOTE"' 'has "RESULT: DONE: AB scored"'

world abfinnnoon lamp-b028; abart abfinnnoon; DRY_HOUR=19 kab lamp-b028
check ab-finn-evening-without-daytime-ok-refused 'has "GUARD night: hour 19 .* -> REFUSE"' 'has "RESULT: REFUSED"' '! logs lock.log " try "'

world abkai lamp-52e6; abart abkai; kab lamp-52e6
check ab-kai-refused 'has "GUARD ab-lamp: lamp-52e6 (Kai) -> REFUSE"' 'has "RESULT: REFUSED"' '! logs lock.log " try "' '[[ ! -e $W/stage-body.txt ]]'

world abpin lamp-0001; abart abpin; PIN=0000000000000000000000000000000000000000000000000000000000000000 kab lamp-0001
check ab-artifact-digest-not-pinned-refused 'has "GUARD ab-art: artifact .* not a live lampos-arm64-.* of ART_PIN 000000000000 -> REFUSE"' 'has "RESULT: REFUSED"' \
  '! logs lock.log " try "' '[[ ! -e $W/upload-lamp-body ]]'

# #9861 alone (9 Dec, the Lead): lamp-voice's artifact binary + LAMP_RECALL_CHECKING_LINE=on, nothing else; scene F
# (facts told, asked back) added to every block; staged and put back like lamp-body.
world ab9861 lamp-b028; ARM=9861 abart ab9861 lamp-voice; ARM=9861 DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-9861-stages-lamp-voice-only 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'has "put-back OK (AB drop-ins + stage off, lamp-voice exe/values as found"' \
  'grep -q "Environment=LAMP_RECALL_CHECKING_LINE=on" "$W/stage-body.txt"' '! grep -q "lamp-body\|LAMP_BODY_CALL_NEEDS_LINE\|LAMP_REMINDER" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" && ! -e $W/upload-lamp-body ]]' \
  'grep -q "systemctl restart lamp-voice; echo ARM-OK" "$W/ab-arm-A.sh"' 'grep -q "^scenes F,A,B,C,D,E$" "$O/run.txt"' \
  'grep -q "scene F: answered 2/2" "$O/ab-report.txt"' 'grep -q "implicit: .*recall_lines 2, name_alone_looked 0, name_carried 0, name_joined 0, name_one_face_not_joined 0, reminder_fixed 0$" "$O/ab-report.txt"' \
  'grep -q "recall asks (F, answered 2, recall line on 0): first sound p50 3.5 s, p90 3.5 s (n=2); real answer p50 3.5 s" "$O/ab-report.txt"' \
  'grep -q "recall asks (F, answered 2, recall line on 2): first sound p50 1.6 s, p90 1.6 s (n=2); real answer p50 4.1 s, p90 4.1 s (n=2)" "$O/ab-report.txt"' \
  'grep -q " START lamp-b028: #9784 experience-eval A/B .* B = + #9861 0a3d0f91e7 (lamp-voice artifact binary LAMP_RECALL_CHECKING_LINE=on), scenes F,A,B,C,D,E" "$H/posts.txt"' \
  'logs lock.log "release seventh row-9784"' '[[ -z $(sed -n 1p "$T") ]]'

# #9941 alone (9 Dec, Leo's OK): lamp-voice's artifact + LAMP_NAME_ALONE_LOOKS=on, on stable 18765 only (ab-base).
WBUILD=18765 world ab9941 lamp-b028; ARM=9941 abart ab9941 lamp-voice; ARM=9941 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-9941-stages-lamp-voice-only 'has "GUARD ab-base: installed build 18765, arm B (#9941) is built on build 18765.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'has "put-back OK (AB drop-ins + stage off, lamp-voice exe/values as found"' \
  'grep -q "Environment=LAMP_NAME_ALONE_LOOKS=on" "$W/stage-body.txt"' '! grep -q "lamp-body\|LAMP_RECALL_CHECKING_LINE\|LAMP_BODY_CALL_NEEDS_LINE" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" && ! -e $W/upload-lamp-body ]]' '! grep -q "^scenes F" "$O/run.txt"'
WBUILD=18533 world ab9941b lamp-b028; ARM=9941 abart ab9941b lamp-voice; ARM=9941 ABB= DRY_HOUR=23 kab lamp-b028
check ab-9941-on-18533-refused 'has "GUARD ab-base: installed build 18533, arm B (#9941) is built on build 18765.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# goal2 (10 Dec): #9861 + #9992 + #9991 on 18765; B stages lamp-voice only, with both switches; scene F on.
WBUILD=18765 world abg2 lamp-b028; ARM=goal2 abart abg2 lamp-voice; ARM=goal2 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-goal2-stages-both-switches 'has "GUARD ab-base: installed build 18765, arm B (#9784) is built on build 18765.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_RECALL_CHECKING_LINE=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_REMINDER_SAID_FIXED=on" "$W/stage-body.txt"' '! grep -q "lamp-body\|LAMP_NAME_ALONE_LOOKS\|LAMP_BODY_CALL_NEEDS_LINE" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" && ! -e $W/upload-lamp-body ]]' 'grep -q "^scenes F" "$O/run.txt"' \
  'grep -q "reminder_fixed" "$O/ab-report.txt"'
WBUILD=18426 world abg2b lamp-b028; ARM=goal2 abart abg2b lamp-voice; ARM=goal2 ABB= DRY_HOUR=23 kab lamp-b028
check ab-goal2-on-18426-refused 'has "GUARD ab-base: installed build 18426, arm B (#9784) is built on build 18765.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# 9941b (10 Dec): #9941 + #10037 on 19145; B stages lamp-voice only, with both name switches; SCENES=B.
WBUILD=19145 world ab9941c lamp-b028; ARM=9941b abart ab9941c lamp-voice; ARM=9941b ABB= DRY_HOUR=23 kab lamp-b028 SCENES=B; O=$(outd)
check ab-9941b-scene-b-both-name-switches 'has "GUARD ab-base: installed build 19145, arm B (#9941) is built on build 19145.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_NAME_ALONE_LOOKS=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_NAME_ALONE_GREETED=on" "$W/stage-body.txt"' '! grep -q "LAMP_RECALL_CHECKING_LINE\|LAMP_REMINDER_SAID_FIXED" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes B$" "$O/run.txt"'
WBUILD=18765 world ab9941d lamp-b028; ARM=9941b abart ab9941d lamp-voice; ARM=9941b ABB= DRY_HOUR=23 kab lamp-b028
check ab-9941b-on-18765-refused 'has "GUARD ab-base: installed build 18765, arm B (#9941) is built on build 19145.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# 10108b (10 Dec, Builder 4): #10108 on 19326; B stages lamp-voice with LAMP_CALLED_NAME_JOINS=on alone; SCENES B,G by default.
WBUILD=19326 world ab10108 lamp-b028; ARM=10108b abart ab10108 lamp-voice; ARM=10108b ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-10108b-scenes-b-g-join-switch 'has "GUARD ab-base: installed build 19326, arm B (#10108) is built on build 19326.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_CALLED_NAME_JOINS=on" "$W/stage-body.txt"' \
  '! grep -q "LAMP_NAME_ALONE_LOOKS\|LAMP_NAME_ALONE_GREETED\|LAMP_RECALL_CHECKING_LINE\|LAMP_REMINDER_SAID_FIXED" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes B,G$" "$O/run.txt"'
WBUILD=19326 world ab10108u lamp-b028; ARM=10108b abart ab10108u lamp-voice; ARM=10108b ABB= DRY_HOUR=23 kab lamp-b028 LAMP_USER=lampuser
check ab-10108b-put-back-names-the-lamp-user 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "/home/lampuser/loans.txt" "$W/back-body.txt"' '! grep -q "/home/orangepi/" "$W/back-body.txt"'
WBUILD=19145 world ab10108c lamp-b028; ARM=10108b abart ab10108c lamp-voice; ARM=10108b ABB= DRY_HOUR=23 kab lamp-b028
check ab-10108b-on-19145-refused 'has "GUARD ab-base: installed build 19145, arm B (#10108) is built on build 19326.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# loopb (11 Dec, Core Loop, #10173): 10108b's artifact with the join and both going-on declines on; every scene by default.
WBUILD=19326 world abloop lamp-b028; ARM=loopb abart abloop lamp-voice; ARM=loopb ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-loopb-all-scenes-three-switches 'has "GUARD ab-base: installed build 19326, arm B (#10173) is built on build 19326.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_CALLED_NAME_JOINS=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_GOING_ON_MAY_DECLINE=on" "$W/stage-body.txt"' 'grep -q "Environment=LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on" "$W/stage-body.txt"' \
  '! grep -q "LAMP_NAME_ALONE_LOOKS\|LAMP_NAME_ALONE_GREETED\|LAMP_RECALL_CHECKING_LINE\|LAMP_REMINDER_SAID_FIXED" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes F,A,B,C,D,E,G$" "$O/run.txt"'
WBUILD=19145 world abloopc lamp-b028; ARM=loopb abart abloopc lamp-voice; ARM=loopb ABB= DRY_HOUR=23 kab lamp-b028
check ab-loopb-on-19145-refused 'has "GUARD ab-base: installed build 19145, arm B (#10173) is built on build 19326.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# nameb (11 Dec, Core Loop, #10173): 19590 + #10108; the look, the greeted name and the join on; SCENES B,G by default.
WBUILD=19590 world abname lamp-b028; ARM=nameb abart abname lamp-voice; ARM=nameb ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-nameb-scenes-b-g-look-and-join 'has "GUARD ab-base: installed build 19590, arm B (#10173) is built on build 19590.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_NAME_ALONE_LOOKS=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_NAME_ALONE_GREETED=on" "$W/stage-body.txt"' 'grep -q "Environment=LAMP_CALLED_NAME_JOINS=on" "$W/stage-body.txt"' \
  '! grep -q "LAMP_GOING_ON_MAY_DECLINE\|LAMP_RECALL_CHECKING_LINE\|LAMP_REMINDER_SAID_FIXED" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes B,G$" "$O/run.txt"'
WBUILD=19326 world abnamec lamp-b028; ARM=nameb abart abnamec lamp-voice; ARM=nameb ABB= DRY_HOUR=23 kab lamp-b028
check ab-nameb-on-19326-refused 'has "GUARD ab-base: installed build 19326, arm B (#10173) is built on build 19590.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# coreb (11 Dec, Core Loop, #10173): 19326 + the look + #10108; five switches on; every scene by default.
WBUILD=19326 world abcore lamp-b028; ARM=coreb abart abcore lamp-voice; ARM=coreb ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-coreb-all-scenes-five-switches 'has "GUARD ab-base: installed build 19326, arm B (#10173) is built on build 19326.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_NAME_ALONE_LOOKS=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_NAME_ALONE_GREETED=on" "$W/stage-body.txt"' 'grep -q "Environment=LAMP_CALLED_NAME_JOINS=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_GOING_ON_MAY_DECLINE=on" "$W/stage-body.txt"' 'grep -q "Environment=LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on" "$W/stage-body.txt"' \
  '! grep -q "LAMP_RECALL_CHECKING_LINE\|LAMP_REMINDER_SAID_FIXED" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes F,A,B,C,D,E,G$" "$O/run.txt"'
WBUILD=19590 world abcorec lamp-b028; ARM=coreb abart abcorec lamp-voice; ARM=coreb ABB= DRY_HOUR=23 kab lamp-b028
check ab-coreb-on-19590-refused 'has "GUARD ab-base: installed build 19590, arm B (#10173) is built on build 19326.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# core19817 (11 Dec, Core Loop, #10173): 19817 + #10230 alone; no switch staged (always on); every scene by default.
WBUILD=19817 world abc19 lamp-b028; ARM=core19817 abart abc19 lamp-voice; ARM=core19817 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-core19817-all-scenes-no-switch 'has "GUARD ab-base: installed build 19817, arm B (#10230) is built on build 19817.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' '! grep -q "Environment=LAMP_" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes F,A,B,C,D,E,G$" "$O/run.txt"'
WBUILD=19817 world abc19o lamp-b028; ARM=core19817 abart abc19o lamp-voice; ORDER=BA ARM=core19817 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-order-b-first 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'has "every pair drew BA: the order is not told apart from the arm"' 'grep -q "^pair 1 BA$" "$O/order.txt"' \
  '[[ $(grep -n "block B1" "$O/log.txt" | head -1 | cut -d: -f1) -lt $(grep -n "block A1" "$O/log.txt" | head -1 | cut -d: -f1) ]]' \
  'grep -q "^paired per line, lines meant for an answer, answered: both [0-9]" "$O/ab-report.txt"'
WBUILD=19817 world abc19r2 lamp-b028; ARM=core19817 abart abc19r2 lamp-voice; ORDER= ARM=core19817 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-order-drawn 'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' '[[ $(grep -cE "^pair [12] (AB|BA)$" "$O/order.txt") == 2 ]]' \
  '[[ $(cut -d" " -f3 "$O/order.txt" | sort -u | grep -c .) == 2 ]] || has "the order is not told apart from the arm"'
WBUILD=19326 world abc19r lamp-b028; ARM=core19817 abart abc19r lamp-voice; ARM=core19817 ABB= DRY_HOUR=23 kab lamp-b028
check ab-core19817-on-19326-refused 'has "GUARD ab-base: installed build 19326, arm B (#10230) is built on build 19817.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# core10285 (12 Dec, Core Loop, #10173): 19817 + #10230 + #10285; no switch staged (always on); every scene by default.
WBUILD=19817 world abc85 lamp-b028; ARM=core10285 abart abc85 lamp-voice; ARM=core10285 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-core10285-all-scenes-no-switch 'has "GUARD ab-base: installed build 19817, arm B (#10285) is built on build 19817.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' '! grep -q "Environment=LAMP_" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes F,A,B,C,D,E,G$" "$O/run.txt"'
WBUILD=19326 world abc85r lamp-b028; ARM=core10285 abart abc85r lamp-voice; ARM=core10285 ABB= DRY_HOUR=23 kab lamp-b028
check ab-core10285-on-19326-refused 'has "GUARD ab-base: installed build 19326, arm B (#10285) is built on build 19817.s source: the two must match -> REFUSE"' 'has "RESULT: REFUSED"'
# core10141 (12 Dec, Core Loop, #10173, the PM's c7649428148): core10285 + #10141 on 19817; no switch; every scene.
WBUILD=19817 world abc41 lamp-b028; ARM=core10141 abart abc41 lamp-voice; ARM=core10141 ABB= DRY_HOUR=23 kab lamp-b028; O=$(outd)
check ab-core10141-all-scenes-no-switch 'has "GUARD ab-base: installed build 19817, arm B (#10141) is built on build 19817.s source: the two must match -> pass"' \
  'grep -q "follows the runner: stale 600 s" "$W/stage-body.txt"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' '! grep -q "Environment=LAMP_" "$W/stage-body.txt"' \
  '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' 'grep -q "^scenes F,A,B,C,D,E,G$" "$O/run.txt"'
WBUILD=19817 world abd41 lamp-b028; ARM=core10141 abart abd41 lamp-voice; ARM=core10141 ABB= DRY_HOUR=23 AB_DRILL=1 DRILL_POLL_S=0 kab lamp-b028; O=$(outd)
check ab-core10141-drill-fires 'has "RESULT: DONE: DRILL the dead-man fired by itself"' 'has "put-back OK"'
# AB_DRILL=1 (the PM's c7640046044): the dead-man's own line at 2 min, no block; it fires (the stub) and the put-back checks.
WBUILD=19817 world abdr lamp-b028; ARM=core10285 abart abdr lamp-voice; ARM=core10285 ABB= DRY_HOUR=23 AB_DRILL=1 DRILL_POLL_S=0 kab lamp-b028; O=$(outd)
check ab-drill-fires 'has "RESULT: DONE: DRILL the dead-man fired by itself"' 'has "put-back OK"' 'grep -q -- "--on-unit-inactive=30s --timer-property=AccuracySec=1s --timer-property=RandomizedDelaySec=0 /bin/sh /var/lib/ee9784-ab/watch.sh" "$W/stage-body.txt"' \
  'grep -q "stale 120 s, hard 2 min" "$W/stage-body.txt"' 'grep -q "touch /var/lib/ee9784-ab/alive" "$W/stage-body.txt"' \
  '! grep -q "run.py --label" "$O/log.txt"' 'has "DRILL only (the dead-man fires at 2 min, no block)"' \
  'grep -q "^playing: " "$O/playing.txt"'
WBUILD=19817 world abdn lamp-b028; touch "$W/drill-nofire"; ARM=core10285 abart abdn lamp-voice; ARM=core10285 ABB= DRY_HOUR=23 AB_DRILL=1 DRILL_POLL_S=0 kab lamp-b028
check ab-drill-no-fire-void 'has "RESULT: VOID: DRILL the dead-man did not put the lamp back"' 'has "put-back OK"' \
  '[[ $(grep -c "^# ee9784-ab drill" "$W"/ab-drill.sh 2>/dev/null) -ge 1 ]]' '! has "division by"'
WBUILD=19817 world abdp lamp-b028; ARM=core10285 abart abdp lamp-voice; ARM=core10285 ABB= DRY_HOUR=23 AB_DRILL=1 DRILL_POLL_S=x kab lamp-b028
check ab-drill-bad-poll-refused 'has "REFUSED: DRILL_POLL_S is 0 to 99"' '[[ ! -e $W/stage-body.txt ]]'
# goal2b (10 Dec): goal2 + #10049 on 18765, the scene-D timer row; same switches, SCENES=D only.
WBUILD=18765 world abg2t lamp-b028; ARM=goal2b abart abg2t lamp-voice; ARM=goal2b ABB= DRY_HOUR=23 kab lamp-b028 SCENES=D; O=$(outd)
check ab-goal2b-scene-d-both-switches 'has "GUARD ab-base: installed build 18765, arm B (#9784) is built on build 18765.s source: the two must match -> pass"' \
  'has "RESULT: DONE: AB scored, 2 pairs, rc 0"' 'grep -q "Environment=LAMP_REMINDER_SAID_FIXED=on" "$W/stage-body.txt"' \
  'grep -q "Environment=LAMP_RECALL_CHECKING_LINE=on" "$W/stage-body.txt"' '[[ $(shasum -a 256 "$W/upload-lamp-voice" | cut -d" " -f1) == "$ABSHA" ]]' \
  'grep -q "^scenes D$" "$O/run.txt"' '! grep -qE "(^|[;&|({ ])(rm|rmdir|unlink)( |$)" "$W/back-body.txt" "$W/stage-body.txt" "$W/arm-A-body.txt" "$W/arm-B-body.txt"' 'grep -q "mv -n" "$W/back-body.txt"' 'grep -q "du -sh /var/lib/ee9784-aside" "$W/back-body.txt"' \
  'sh -n "$W/back-body.txt" && sh -n "$W/stage-body.txt" && sh -n "$W/arm-A-body.txt" && sh -n "$W/arm-B-body.txt"'
world abarm lamp-0001; kit lamp-0001 AB=1 AB_ARM=9999
check ab-unknown-arm-refused 'has "REFUSED: AB_ARM is 9820, 9861, 9941, 9941b, goal2, goal2b, 10108b, loopb, nameb, coreb, core19817, core10285 or core10141"' '[[ ! -e $W/ssh.log && ! -e $W/lock.log ]]'
world abbuild lamp-0001; ABB=18533 kab lamp-0001
check ab-other-build-refused 'has "GUARD ab-base: installed build 18407, arm B (#9820) is built on build 18533"' 'has "REFUSED row-9784"'

# #9941 capture: the look's NAME-WAIT line and the carry line survive journal_counts.sanitize as counts (1 and 1); words
# after the name or after the line are never kept verbatim (no kit, no lamp: python only).
R=$(cd "$K" && python3 - <<'PY' 2>&1
import json, evaluation as ev, journal_counts as jc, score
def raw(t, m): return json.dumps({"_SYSTEMD_UNIT": "lamp-voice.service", "_PID": "42", "_BOOT_ID": "a" * 32,
                                  "__REALTIME_TIMESTAMP": str(int(t * 1e6)), "MESSAGE": "lamp-voice second: " + m}) + "\n"
WAIT = ("request 12: only the lamp's name: its answer waits 1956 ms for the line after it (LAMP_SECOND_NAME_CARRIES, the "
        "stir's hold: the lamp only looks, LAMP_NAME_ALONE_LOOKS)")
CARRY = "request 13 is said by the name of request 12: no sign of a second person: PRIVATE_WHY (LAMP_SECOND_NAME_CARRIES)"
kept = [jc.sanitize(raw(1796000000.0, WAIT)), jc.sanitize(raw(1796000001.0, CARRY))]
events = ev.parse(kept)
imp = score.implicit(events, ev.requests(events), 1796000000.0 - 1, 1796000002.0)
print("counts looked", imp["name_alone_looked"]["count"], "carried", imp["name_carried"]["count"])
print("private kept" if any("PRIVATE" in k for k in kept) else "no private text")
for extra in (WAIT.replace("name:", "name PRIVATE_WORDS:", 1), WAIT + " PRIVATE_WORDS", CARRY + " PRIVATE_WORDS"):
    k = jc.sanitize(raw(1796000003.0, extra))
    print("extra kept verbatim" if "PRIVATE" in k or "only the lamp's name" in k or "said by" in k else "extra dropped")
PY
)
check capture-9941-name-wait-and-carry 'has "counts looked 1 carried 1"' 'has "no private text"' '! has "extra kept verbatim"' \
  '[[ $(grep -c "extra dropped" <<<"$R") == 3 ]]'

# #9992 capture: the fixed reminder line survives journal_counts.sanitize as a count; extra words are dropped.
R=$(cd "$K" && python3 - <<'PY' 2>&1
import json, evaluation as ev, journal_counts as jc, score
def raw(t, m): return json.dumps({"_SYSTEMD_UNIT": "lamp-voice.service", "_PID": "42", "_BOOT_ID": "a" * 32,
                                  "__REALTIME_TIMESTAMP": str(int(t * 1e6)), "MESSAGE": "lamp-voice second: " + m}) + "\n"
FIX = "request 21: a due reminder is said as the lamp's own line, no chat asked (LAMP_REMINDER_SAID_FIXED)"
kept = [jc.sanitize(raw(1796000000.0, FIX))]
events = ev.parse(kept)
imp = score.implicit(events, ev.requests(events), 1796000000.0 - 1, 1796000002.0)
print("counts fixed", imp["reminder_fixed"]["count"])
k = jc.sanitize(raw(1796000003.0, FIX + " PRIVATE_WORDS"))
print("extra kept verbatim" if "PRIVATE" in k or "due reminder" in k else "extra dropped")
PY
)
check capture-9992-reminder-fixed 'has "counts fixed 1"' 'has "extra dropped"' '! has "extra kept verbatim"'
# #10108 capture: the join's line survives sanitize as a count with its reason dropped, and is not counted as a carry.
R=$(cd "$K" && python3 - <<'PY' 2>&1
import json, evaluation as ev, journal_counts as jc, score
def raw(t, m): return json.dumps({"_SYSTEMD_UNIT": "lamp-voice.service", "_PID": "42", "_BOOT_ID": "a" * 32,
                                  "__REALTIME_TIMESTAMP": str(int(t * 1e6)), "MESSAGE": "lamp-voice second: " + m}) + "\n"
J = "request 5 is said by the name of request 4: its own line is a call and nothing tells the two apart (LAMP_CALLED_NAME_JOINS)"
k = jc.sanitize(raw(1796000000.0, J))
events = ev.parse([k])
imp = score.implicit(events, ev.requests(events), 1796000000.0 - 1, 1796000002.0)
print("counts joined", imp["name_joined"]["count"], "carried", imp["name_carried"]["count"])
print("reason kept" if "tells the two apart" in k else "reason dropped")
PY
)
check capture-10108-name-joined 'has "counts joined 1 carried 0"' 'has "reason dropped"' '! has "reason kept"'

# #10108 (Reviewer 3, 11 Dec 00:54): the one-face, room-not-quiet line the join leaves out by design is kept short and
# counted apart, for the ROW's report beside answered; it is never a join or a carry.
R=$(cd "$K" && python3 - <<'PY' 2>&1
import json, evaluation as ev, journal_counts as jc, score
def raw(t, m): return json.dumps({"_SYSTEMD_UNIT": "lamp-voice.service", "_PID": "42", "_BOOT_ID": "a" * 32,
                                  "__REALTIME_TIMESTAMP": str(int(t * 1e6)), "MESSAGE": "lamp-voice second: " + m}) + "\n"
J = ("request 5 is not said by the name of request 4: no sign of a second person: 1 face in view at request 4's end, "
     "1 face in view at request 5's, no other voice heard and no two faces seen speaking in the conversation, but not "
     "both in a quiet room; it is judged as its own (LAMP_SECOND_NAME_CARRIES)")
k = jc.sanitize(raw(1796000000.0, J))
events = ev.parse([k])
imp = score.implicit(events, ev.requests(events), 1796000000.0 - 1, 1796000002.0)
print("counts one-face", imp["name_one_face_not_joined"]["count"], "joined", imp["name_joined"]["count"],
      "carried", imp["name_carried"]["count"])
PY
)
check capture-10108-one-face-not-joined 'has "counts one-face 1 joined 0 carried 0"'

# Local owner mode uses a numeric helper fixture, never launchd or audio.
world owned lamp-0001; echo 70 >"$W/macvol"; abart owned
kab lamp-0001 SPEAKER_OWNER=1 DRY_OWNER_BLOCK_S=1
check owned-local-blocks 'has "RESULT: DONE: AB scored"' 'has "speaker-Mac unchanged"' \
  '[[ $(wc -l <"$W/owner-blocks") -eq 4 ]]' 'logs owner.log start' 'logs owner.log renew' 'logs owner.log finish' \
  '! logs osascript.log "set volume"' 'logs lock.log release'
world ownerlow lamp-0001; abart ownerlow
kab lamp-0001 SPEAKER_OWNER=1
check owned-volume-as-found 'has "GUARD speaker-owner: .*REFUSE"' '! logs lock.log " try "' '[[ ! -e $W/owner.log ]]'
world ownerremote lamp-361f; abart ownerremote
kab lamp-361f SPEAKER_OWNER=1
check owned-local-only 'has "REFUSED: SPEAKER_OWNER=1 needs local speaker"' '[[ ! -e $W/owner.log ]]'
world ownerstart lamp-0001; echo 70 >"$W/macvol"; abart ownerstart; touch "$W/owner-start-fail"
kab lamp-0001 SPEAKER_OWNER=1
check owned-start-incomplete 'has "lock KEPT"' 'has "speaker owner closure incomplete"' \
  '! logs lock.log release' 'logs owner.log finish' '[[ ! -e $W/owner-blocks ]]' '! logs osascript.log "set volume"'
world ownerclose lamp-0001; echo 70 >"$W/macvol"; abart ownerclose; touch "$W/owner-close-fail"
kab lamp-0001 SPEAKER_OWNER=1
check owned-close-incomplete 'has "lock KEPT"' '! logs lock.log release' 'grep -q "^PUTBACK-STOP" "$T"'
world ownerpreserved lamp-0001; echo 70 >"$W/macvol"; abart ownerpreserved; touch "$W/owner-preserved"
kab lamp-0001 SPEAKER_OWNER=1
check owned-settings-preserved 'has "VOID: speaker Mac settings changed"' 'has "speaker-Mac preserved"' \
  'logs lock.log release' '! logs osascript.log "set volume"'
world ownerinactive lamp-0001; echo 70 >"$W/macvol"; abart ownerinactive; touch "$W/owner-inactive"
kab lamp-0001 SPEAKER_OWNER=1
check owned-block-state 'has "VOID: speaker owner inactive in block"' '[[ $(wc -l <"$W/owner-blocks") -eq 1 ]]'
world ownerrenew lamp-0001; echo 70 >"$W/macvol"; abart ownerrenew; touch "$W/owner-renew-fail"
kab lamp-0001 SPEAKER_OWNER=1 DRY_OWNER_BLOCK_S=4
check owned-renewal-incomplete 'has "STOPPED: the lock was lost"' 'logs owner.log renew' 'logs owner.log finish'

echo "DRY $P/$N PASS" | tee -a "$OUTF"
[[ $P == "$N" ]]
