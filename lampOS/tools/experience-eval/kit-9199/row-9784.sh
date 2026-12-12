#!/bin/bash
# row-9784.sh (Seventh, 8 Dec, #9784): the first builder's experience eval (kit-9199) as a team kit. One BASELINE run
# on the build installed on a team lamp, nothing overridden: scenes A-E spoken with `say` (macOS voices, allowed by the
# lead for kits) at volume 70 on the lamp's speaker Mac, the lamp's journals followed, scored by run.py. Speaker "-"
# (Kai): `say` plays on THIS Mac. Any other speaker (e.g. Jade, "jade"): each line is rendered here with `say -o` (same
# voice and rate), converted to wav and played on that Mac by ~/lamp-rows/v2/play-at.sh (blocks until it ends); its
# volume is read/set/put back over play-at.sh's own ssh ControlPath. Then, only with EMPTY_ROOM=1 (the operator's word
# that nobody is in the room) and speaker "-", diagnostics.py's separate blocks (no-call room talk, repeats, an 8 s
# timer), which need no microphone (they play with `say` here, so a remote speaker skips them). No --judge-answers: the Mac's microphone is never opened, so answer
# correctness stays unknown. No day zone (--no-day-zone): nothing is bound or restarted on the lamp.
# AB=1 (the Lead, for Wed 9 Dec): the interleaved A/B instead, on one lamp in one session: blocks A, B, A, B ... (PAIRS,
# default 2, 1..4) of scenes A-E, each a run.py run. Arm A = the installed build as is; arm B = the same + the AB_B config
# below (a PR's ARM64 artifact binary staged, Environment= switches) in a /run drop-in. Scored by ab_report.py (per arm:
# bad moments, scenes, Implicit, first audio, perk-up; bad_moments.compare). Kai is refused (memory keeps the scenes).
#
#   LAMP=lamp-52e6 row-9784.sh                 the live run (needs V2's YES, the turn line, the lock, 22:00-07:00)
#   LAMP=lamp-52e6 PREFLIGHT_ONLY=1 row-9784.sh  every read and guard ("would PASS/REFUSE"), nothing changed
#   DRY=1 (or STUB=1) ...                      stubs on PATH (ssh, say, osascript) and a stub lock: no lamp, no ssh
#   row-9784.sh sha                            prints the kit's sha12 (what V2 writes on the YES file's line 1)
#   LAMP=lamp-361f AB=1 [PAIRS=2] row-9784.sh   the interleaved A/B (same YES, turn, lock, night or DAYTIME_OK)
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
LOCK_SHA=4595f83830aa   # lamp-lock-keep.sh (Sixth 8 Dec 17:53): lamp-lock.sh + KEEP in run mode
# ---- AB=1's arm B, pinned (this file is in the kit sha: an edit is a new kit and a new YES). One line a unit:
#   "<unit> <sha256 of the unit's binary in the artifact, or - for the installed one> [KEY=value ...]"
# each KEY=value an Environment= line in the unit's /run drop-in. From 8 Dec 23:27 (the Lead): B = #9820 alone, at its
# fix 0a5ecb456d (6.5 s line window). Pairs 1-2 that night also had the reminder policy (B-full) and are reported apart.
# No LAMP_HEARD_CALL_TAKES_NEXT_LINE: First's NO until #9697's run. A binary comes from AB_ART_ID (lampos-arm64-<AB_HEAD>, "lampOS on ARM64"
# run AB_RUN, completed/success), its zip digest ART_PIN, read with gh api (read only) and checked by sha.
# AB_ARM picks the arm (9 Dec, the Lead): 9861 (default) = #9861 alone at 0a3d0f91e7, LAMP_RECALL_CHECKING_LINE on its
# lamp-voice, with scene F (facts told, asked back) added so a recall turn can happen; 9820 = 8-9 Dec's B-9820 arm.
AB_BUILD=18533   # the arm's base build (9941 sets its own); never read from the environment
case ${AB_ARM:-9861} in
  9820) AB_PR=9820 AB_HEAD=0a5ecb456d03ba62da6cfe9052176ba27eb21313
    AB_RUN=48091592287 AB_ART_ID=16182828610
    ART_PIN=5d0c4a5f372bda893c9a41247fe4207439305fcd82ce83d2d85cc6ee8b9d6abe
    AB_B=( "lamp-body a26298a90a4e3f3ffe3ef4e605c81a8cbd32756906218c361234dcc87e993a65 LAMP_BODY_CALL_NEEDS_LINE=on" ) ;;
  9861) AB_PR=9861 AB_HEAD=0a3d0f91e7bdcad26c58ef2ed5f5eaff061123a9
    AB_RUN=48045781401 AB_ART_ID=16161499441
    ART_PIN=92c084f04e44fb2f9afe45ba91918009f5b012e60ce857f9af687969b4b4a59b
    AB_B=( "lamp-voice 2d1e5145ea051ab41ec3e417e4d2a0a089000dc0e391bc20e40596130168f2c5 LAMP_RECALL_CHECKING_LINE=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E} ;;
  # 9941 (9 Dec, Leo's OK 11:5x): #9941 alone, lamp-voice from its artifact (head ed7a2aa771, base d2b0bddbbc = stable
  # 18765's train), LAMP_NAME_ALONE_LOOKS=on: a bare name is looked at, not answered; a line within 5 s is the call's.
  # Its other switch, LAMP_SECOND_NAME_CARRIES=on, is already in the product unit (deploy/product/lamp-voice.service:151).
  9941) AB_PR=9941 AB_HEAD=ed7a2aa77137b06b325ec350dec21a0803d1a1d3 AB_BUILD=18765
    AB_RUN=48242661963 AB_ART_ID=16255459334
    ART_PIN=4107002aaa775730798dcb19781df3bf4d532bc20f327f003015fd6cd3c1ebde
    AB_B=( "lamp-voice 8662aa6dbb874e8f257e4be39449186ac18fab7798a08d6f8bf5f685145e1530 LAMP_NAME_ALONE_LOOKS=on" ) ;;
  # goal2 (10 Dec, the Lead 08:10): #9861 + #9992 + #9991 cherry-picked onto stable 18765's source (d2b0bddbbc), branch
  # seventh/test-goal2-on-18765, a manual "lampOS on ARM64" run; B = LAMP_RECALL_CHECKING_LINE=on (#10034's row: late
  # on E4/E5/F) + LAMP_REMINDER_SAID_FIXED=on (#10036's row: the scene-D reminder spoken over talk). Scene F as 9861.
  goal2) AB_PR=9784 AB_HEAD=575af310102f6e274b09d0f6f619ae9ad02c6ed4 AB_BUILD=18765
    AB_RUN=48446091497 AB_ART_ID=16354892352
    ART_PIN=f53986161dcadde090fbc33846ff4831dd6e067ea152af7e5ae4f3aa87365c57
    AB_B=( "lamp-voice 11fac62a53f135d2ea2ac831cb5e63c03febd2def10c379b4f107af57585ef15 LAMP_RECALL_CHECKING_LINE=on LAMP_REMINDER_SAID_FIXED=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E} ;;
  # goal2b (10 Dec, the Lead 13:22): goal2's tree + #10049 (an on-time timer alone is said as the fixed line too), branch
  # seventh/test-goal2b-on-18765; scene D's set_timer reaches LAMP_REMINDER_SAID_FIXED (goal2 had reminder_fixed 0 in 2 of
  # 2 B blocks). #10036's row: the scene-D timer spoken over talk; run with SCENES=D.
  goal2b) AB_PR=9784 AB_HEAD=f460ab7f2e95e2d4c9c66bf4214f3add01740577 AB_BUILD=18765
    AB_RUN=48486774937 AB_ART_ID=16373972310
    ART_PIN=6da14255d0d119dc89f83ac5af507439bf5c84277bb7cb408176976a8ffe8243
    AB_B=( "lamp-voice 8a1885e7541086a16d876a8d676526524f5b911f897443f25c8db6371a4ec67c LAMP_RECALL_CHECKING_LINE=on LAMP_REMINDER_SAID_FIXED=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E} ;;
  # 9941b (10 Dec, the Lead 13:4x; re-pinned 19:2x to #9941's 61ac8d8f50: the called name's line carried, a late Start kept 3 s): #9941 + #10037 (#9995, Builder 4: a greeted name alone waits for the line after it)
  # code on stable 19145's source (b202fbac8c), branch seventh/test-9941-10037-on-19145; B = LAMP_NAME_ALONE_LOOKS=on +
  # LAMP_NAME_ALONE_GREETED=on. #9941's re-ROW: scene B's window O1s; run with SCENES=B.
  9941b) AB_PR=9941 AB_HEAD=ef16dc593a1510f0b371818f56865f087f075ac8 AB_BUILD=19145
    AB_RUN=48536491169 AB_ART_ID=16402042298
    ART_PIN=d061a5e2e3140fa865349bb094f94e802ac5746f519042787159aee374b0a29d
    AB_B=( "lamp-voice d31e6f4300a4f4a907ae9b75ecb26dacdcbecb08e557749744d32a5ad6cca1a4 LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on" ) ;;
  # 10141 (11 Dec, the Lead 09:4x): #10141 (a called name held with the look keeps the call's 15 s carry by day) on 9941b's
  # tree, branch seventh/test-10141-on-19145; same switches as 9941b. #10141's ROW: scene B's O1s; run with SCENES=B.
  10141) AB_PR=10141 AB_HEAD=297cec38e833c0d52b4ac6b2067a12f9fbdcb4e7 AB_BUILD=19145
    AB_RUN=48704730181 AB_ART_ID=16483773363
    ART_PIN=7b8cfa6f713da1ca5f6c1405745ef0f26d132086dfed091d31dc7ad20f5e5559
    AB_B=( "lamp-voice 721fa1556f706b6c994099b47958a2b0f75992326fdd2275a5931a5eb31e31d1 LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on" ) ;;
  # 10141s (11 Dec, the Lead 12:2x: Nova can't reach 19145): #10141's two code commits on stable 19565's source
  # (7b772caa08, which holds #10141's base), branch seventh/test-10141-on-19565; same switches as 10141. Runs on an
  # installed 19565 with no drop. #10141's ROW: scene B's O1s; run with SCENES=B. Re-pinned 11 Dec 15:1x to #10141's
  # 5b851f5605 (05c3a89d63): the held call's carry set at the hold (Nova 13:05: a question begun in the wait found none).
  10141s) AB_PR=10141 AB_HEAD=05c3a89d63266ea666119a7f957bea3b956bb1ed AB_BUILD=19565
    AB_RUN=48735887392 AB_ART_ID=16497033165
    ART_PIN=32b1e7a9fedcf0596ba6186a064dd0f7c0a3d1c6f1c0e8d958c18dec3c5c886e
    AB_B=( "lamp-voice efc18c3b5a12dd6fb4e5e6bab11e76b354c29f0ef3f78c045e6a9681db9e23be LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on" ) ;;
  # surecall (11 Dec, the Lead 17:24, Nova Sat): 10141s's tree + #10258 (a sure call with the question's first words stands,
  # held with the look, its words beginning the line after it), branch seventh/test-surecall-on-19565; B = the two name
  # switches + LAMP_SURE_CALL_STANDS=on. Runs on an installed 19565 with no drop; SCENES=B.
  surecall) AB_PR=10258 AB_HEAD=5daf8963cd88426312eac23bf7ab553325dae916 AB_BUILD=19565
    AB_RUN=48763004453 AB_ART_ID=16513481035
    ART_PIN=496e15fbb4fc2b6f6fad5dc9bd5c5e70358a95f0d0e0813dc2922005ab7fef28
    AB_B=( "lamp-voice 6402131db53f7438bf7ffb93d3e4590dfc7a1365747cec57249aef2cb25c7e1d LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on LAMP_SURE_CALL_STANDS=on" ) ;;
  # 10141k (12 Dec, the Lead 09:04-09:06: measure #10141 before it merges, A = the product): #10141's head bd25d987a3 on
  # its own base d283ea1723 = build 19938's source, which has #10230's look and join always on under the product unit's
  # LAMP_SIMPLE_CALL. B = the artifact's lamp-voice only, no switch (#10141 adds none). Kai on 19938, SCENES=B only.
  10141k) AB_PR=10141 AB_HEAD=bd25d987a3a46d40409d0ec38da9b33bc3fc8503 AB_BUILD=19938
    AB_RUN=48913855665 AB_ART_ID=16589559364
    ART_PIN=75b2edc0bc60179803496b05049f1e71c85f48bee397b34403bbf9e4628d5995
    AB_B=( "lamp-voice 4d6e0a24de309830b1eb211c4bcdbf151c99213d61576eac6380869c8876d9b3" ) ;;
  # asis (12 Dec, the Lead 11:12: is 19938's scene B a regression against 19915, on the same lamp?): both arms as
  # installed (lamp-voice "-": its found binary, no switch, nothing staged), so every block is A. The artifact is
  # 10141k's, only for the kit's checks; AB_BUILD 19915. Kai, SCENES=B only.
  asis) AB_PR=10141 AB_HEAD=bd25d987a3a46d40409d0ec38da9b33bc3fc8503 AB_BUILD=19915
    AB_RUN=48913855665 AB_ART_ID=16589559364
    ART_PIN=75b2edc0bc60179803496b05049f1e71c85f48bee397b34403bbf9e4628d5995
    AB_B=( "lamp-voice -" ) ;;
  # plain (12 Dec, goal 2's Sunday measure, the Lead 20:43): as asis, both arms as installed, on the build that ships
  # Monday: 20165 (gate B, 17058a2d39, with #10141). Any lamp but Kai; all scenes.
  plain) AB_PR=10141 AB_HEAD=bd25d987a3a46d40409d0ec38da9b33bc3fc8503 AB_BUILD=20165
    AB_RUN=48913855665 AB_ART_ID=16589559364
    ART_PIN=75b2edc0bc60179803496b05049f1e71c85f48bee397b34403bbf9e4628d5995
    AB_B=( "lamp-voice -" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E} ;;
  *) echo "REFUSED: AB_ARM is 9820, 9861, 9941, 9941b, 10141, 10141s, 10141k, asis, plain, surecall, goal2 or goal2b, not '${AB_ARM:-}'"; exit 64 ;;
esac
# Each arm's B binary is built on one stable's source (9820, 9861: 18533; 9941, goal2, goal2b: 18765; 9941b, 10141: 19145; 10141s, surecall: 19565; 10141k: 19938), so a B arm on any other
# installed build would also roll back (or forward) every unit change since that build: refused (Sixth's HOLD, 9 Dec 09:29).
[[ ${DRY:-} == 1 && -n ${DRY_AB_BUILD:-} ]] && AB_BUILD=$DRY_AB_BUILD
# the lamp side: the stage dir, the drop-in name (sorts after Fifth's zzz-fifth-feedhold.conf), the dead-man unit
SD=/var/lib/ee9784-ab CONF=zzzz-ee9784-ab.conf DMU=ee9784-ab-deadman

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
LOCK=${LOCK_CMD:-$HOME/seventh-watch/lamp-lock-keep.sh}
YESF=$KIT_HOME/KIT9784-YES-$HEX POSTS=$KIT_HOME/posts.txt
RENEW_S=${RENEW_S:-240} RUN_CAP_MIN=${RUN_CAP_MIN:-90}
PLAYAT=${PLAYAT_CMD:-$HOME/lamp-rows/v2/play-at.sh}
AB=${AB:-} PAIRS=${PAIRS:-2} RUNPY=$HERE/run.py AB_POLL_S=2
[[ -z $AB || $AB == 1 ]] || { echo "REFUSED: AB=$AB: only 1 or unset"; exit 64; }
if [[ -n $AB ]]; then
  [[ $PAIRS =~ ^[1-4]$ ]] || { echo "REFUSED: PAIRS=$PAIRS: 1..4"; exit 64; }
  if [[ $MODE == dry ]]; then   # a DRY's stand-ins: a stub artifact's digest and binary sha, a stub run.py
    ART_PIN=${DRY_ART_PIN:-$ART_PIN} RUNPY=${DRY_RUNPY:-$RUNPY} AB_POLL_S=0
    export DRY_KIT=$HERE   # the stub run.py scores with this kit's bad_moments
    [[ -n ${DRY_AB_SHA:-} ]] && for i in "${!AB_B[@]}"; do set -- ${AB_B[$i]}; [[ $2 == - ]] || { u=$1; shift 2; AB_B[$i]="$u $DRY_AB_SHA${*:+ $*}"; }; done
  fi
  AB_UNITS= AB_BIN_UNITS=
  for l in "${AB_B[@]}"; do set -- $l; AB_UNITS="$AB_UNITS $1"; [[ $2 == - ]] || AB_BIN_UNITS="$AB_BIN_UNITS $1"
    [[ $1 =~ ^lamp-[a-z-]+$ && ( $2 == - || $2 =~ ^[0-9a-f]{64}$ ) ]] || { echo "REFUSED: AB_B line '$l': not '<unit> <sha256|-> [KEY=value ...]'"; exit 64; }
    shift 2; for k in "$@"; do [[ $k =~ ^[A-Z_][A-Z0-9_]*=[A-Za-z0-9._:/-]*$ ]] || { echo "REFUSED: AB_B '$l': '$k' is not KEY=value"; exit 64; }; done; done
  AB_UNITS=${AB_UNITS# }; [[ -n $AB_UNITS && ${#AB_B[@]} == $(tr ' ' '\n' <<<"$AB_UNITS" | sort -u | grep -c .) ]] || { echo "REFUSED: AB_B is empty or names a unit twice"; exit 64; }
  [[ $AB_HEAD =~ ^[0-9a-f]{40}$ && $ART_PIN =~ ^[0-9a-f]{64}$ && $AB_RUN =~ ^[0-9]+$ && $AB_ART_ID =~ ^[0-9]+$ ]] || { echo "REFUSED: AB_HEAD/ART_PIN/AB_RUN/AB_ART_ID not pinned"; exit 64; }
  RUN_CAP_MIN=${RUN_CAP_MIN_AB:-$((PAIRS * 2 * 42 + 15))}   # a block took 35 min on Jade (8 Dec 15:14-15:49)
  DM_MIN=$((RUN_CAP_MIN + 15))   # the dead-man: 15 min after the renewer's cap stops the run
fi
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
  for c in ssh say osascript afconvert gh; do [[ $(command -v $c) == "${DRY_BIN:-/nonexistent}/$c" ]] ||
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
spk() { state | grep '^speaker ' | tr '\n' ' '; }
hour() { echo $((10#${DRY_HOUR:-$(date +%H)})); }
post() { echo "$(date '+%Y-%m-%d %H:%M') seventh $NAME $1 $LAMP: $2" >>"$POSTS"; log "POST $1: $2"; }

# ---- AB=1: the artifact on this Mac, and the lamp side (scripts sent to `sudo -n bash -s`, each tagged on line 1)
[[ -n $AB ]] && WHAT="#$ISSUE experience-eval A/B on $LAMP ($LNAME), $PAIRS pairs A,B: A = installed build as is, B = + #$AB_PR ${AB_HEAD:0:10} ($(printf '%s; ' "${AB_B[@]}" | sed 's/ [0-9a-f]\{64\}/ artifact binary/g; s/; $//')), scenes ${SCENES:-A-E} from $SPK (say, Mac $MACVOL), kit $KSHA"
art() { local A=$KIT_HOME/art-${AB_HEAD:0:10} r st co hs nm ex dg l u w k s sums n
  r=$(gh api "repos/autonomous-ai/lampOS/actions/runs/$AB_RUN" --jq '[.status, (.conclusion // "none"), .head_sha] | @tsv' 2>/dev/null)
  IFS=$'\t' read -r st co hs <<<"$r"
  [[ $st == completed && $co == success && $hs == "$AB_HEAD" ]] || { ART_WHY="run $AB_RUN: ${st:-unread}/${co:-unread} on ${hs:0:10}, needs completed/success on ${AB_HEAD:0:10}"; return 1; }
  r=$(gh api "repos/autonomous-ai/lampOS/actions/artifacts/$AB_ART_ID" --jq '[.name, .expired, (.digest // "")] | @tsv' 2>/dev/null)
  IFS=$'\t' read -r nm ex dg <<<"$r"
  [[ $nm == "lampos-arm64-$AB_HEAD" && $ex == false && $dg == "sha256:$ART_PIN" ]] ||
    { ART_WHY="artifact $AB_ART_ID: '${nm:-unread}', expired ${ex:-?}, digest ${dg:0:19}: not a live lampos-arm64-${AB_HEAD:0:10} of ART_PIN ${ART_PIN:0:12}"; return 1; }
  if [[ ! -f $A/OK ]]; then
    [[ -e $A ]] && { ART_WHY="$A is there without OK: look, then move it aside by hand"; return 1; }
    mkdir -p "$A/dl" && gh api "repos/autonomous-ai/lampOS/actions/artifacts/$AB_ART_ID/zip" >"$A/dl/art.zip" 2>/dev/null || { ART_WHY="artifact $AB_ART_ID not downloaded"; return 1; }
    [[ $(shasum -a 256 "$A/dl/art.zip" | cut -d' ' -f1) == "$ART_PIN" ]] || { ART_WHY="the zip is not ART_PIN ${ART_PIN:0:12}"; return 1; }
    unzip -q -o "$A/dl/art.zip" SHA256SUMS TREE $(for l in "${AB_B[@]}"; do set -- $l; [[ $2 == - ]] || echo "$1"; done) -d "$A" && rm -rf "$A/dl" || { ART_WHY="unzip of $A/dl/art.zip"; return 1; }
    echo "$ART_PIN" >"$A/OK"; fi
  [[ $(cat "$A/OK") == "$ART_PIN" ]] || { ART_WHY="$A/OK names another zip than ART_PIN"; return 1; }
  for l in "${AB_B[@]}"; do set -- $l; u=$1 w=$2; shift 2; [[ $w == - ]] && continue
    s=$(shasum -a 256 "$A/$u" 2>/dev/null | cut -d' ' -f1); sums=$(awk -v b="$u" '$2 == b {print $1}' "$A/SHA256SUMS")
    [[ $s == "$w" && $s == "$sums" ]] || { ART_WHY="$u sha256 ${s:0:12}: pinned ${w:0:12}, SHA256SUMS ${sums:0:12}"; return 1; }
    [[ $MODE == dry || $(file "$A/$u") == *"ARM aarch64"* ]] || { ART_WHY="$u is not an aarch64 binary"; return 1; }
    for k in "$@"; do n=$(LC_ALL=C grep -c -a -F -- "${k%%=*}" "$A/$u"); (( n > 0 )) || { ART_WHY="$u does not read ${k%%=*}: not the PR"; return 1; }; done; done
  ART=$A ART_WHY="run $AB_RUN completed/success, artifact $AB_ART_ID zip ${ART_PIN:0:12}, $(for l in "${AB_B[@]}"; do set -- $l; [[ $2 == - ]] || printf '%s %s ' "$1" "${2:0:12}"; done)by sha"; }
back_sh() { cat <<EOF
#!/bin/sh
# ee9784-ab put-back (seventh, row-9784 AB=1 on $LAMP): only the kit's own $CONF drop-ins and $SD. Safe twice.
# Nothing is removed on the lamp (house rule): what goes is moved aside under /var/lib/ee9784-aside, never over a file: $SD
# moves there by rename (both under /var/lib); /run files are copied across. Its size is said at each put-back.
AS=/var/lib/ee9784-aside/\$(date +%s%N); install -d -m 0700 \$AS
for u in $AB_UNITS lamp-update; do f=/run/systemd/system/\$u.service.d/$CONF; [ -e \$f ] && mv -n \$f \$AS/\$u.$CONF; done
# An emptied /run/systemd/system/<unit>.service.d is left: systemd reads nothing from it, /run is gone at boot, and the state read
# counts files, not directories.
systemctl daemon-reload
systemctl restart $AB_UNITS lamp-update
[ -e $SD ] && mv -n $SD \$AS/staged
echo "\$(date +%H:%M) seventh row-9784 AB on $LAMP: put back (\${WHO:-dead-man}): $CONF drop-ins and $SD off" >>/home/orangepi/loans.txt
echo UNSTAGED
echo "ASIDE \$(du -sh /var/lib/ee9784-aside 2>/dev/null | cut -f1)"
EOF
}
# pre (read only): nothing of ours left, lamp-update holdable, each unit started from /opt/lampOS/<part>/current/<unit>
pre_sh() { local u; echo '# ee9784-ab pre'
  echo "test -e $SD && echo 'PRE-BAD $SD is there'; ls /run/systemd/system/*.service.d/$CONF 2>/dev/null | sed 's/^/PRE-BAD left: /'"
  echo "systemctl cat lamp-update.service | grep -E '^ExecStart=.' | tail -n 1 | grep -q -- ' --apply on' || echo 'PRE-BAD lamp-update has no --apply on'"
  for u in $AB_BIN_UNITS; do echo "c=\$(systemctl cat $u.service | grep -E '^ExecStart=.' | tail -n 1); c=\${c#ExecStart=}; c=\${c%% *}; case \$c in /opt/lampOS/*/current/$u) ;; *) echo \"PRE-BAD $u starts \$c\";; esac"; done
  echo 'echo AB-PRE-DONE'; }
# read (read only): one line a unit, "<unit> <active> <sha256 of /proc/<MainPID>/exe> KEY=value|KEY=unset ..."
read_sh() { local l u k; echo '# ee9784-ab read'
  for l in "${AB_B[@]}"; do set -- $l; u=$1; shift 2
    echo "p=\$(systemctl show -p MainPID --value $u); e=\$(sha256sum </proc/\$p/exe 2>/dev/null | cut -c1-64); l=\"$u \$(systemctl is-active $u) \${e:-none}\""
    for k in "$@"; do k=${k%%=*}; echo "v=\$(tr '\\0' '\\n' </proc/\$p/environ 2>/dev/null | grep '^$k=' | tail -n 1); l=\"\$l \${v:-$k=unset}\""; done
    echo 'echo "$l"'; done
  echo 'echo AB-READ'; }
abread() { local x; x=$(read_sh | q 'sudo -n bash -s' 2>&1); [[ ${x##*$'\n'} == AB-READ ]] && sed '$d' <<<"$x"; }
# stage: the dead-man first, then lamp-update held (--apply off: the build stays for every block), then each unit's
# arm-B drop-in made in $SD/dropins (not yet in /run): a staged binary as cp -as of its current + the artifact's file
stage_sh() { local l u w k; echo '# ee9784-ab stage'
  echo "set -e; umask 022; test ! -e $SD"
  echo "install -d -m 0755 $SD $SD/dropins; printf '%s\n' $(printf %q "$(back_sh)") >$SD/back.sh; chmod 0700 $SD/back.sh; sh -n $SD/back.sh"
  echo "systemd-run -q --unit=$DMU --on-active=${DM_MIN}min --setenv=WHO=dead-man /bin/sh $SD/back.sh"
  echo "test \"\$(systemctl is-active $DMU.timer)\" = active || { echo 'STAGE-STOP the dead-man is not armed'; exit 3; }; echo 'dead-man: active, $DM_MIN min'"
  echo "x=\$(systemctl cat lamp-update.service | grep -E '^ExecStart=.' | tail -n 1); case \$x in *' --apply on'*) ;; *) echo 'STAGE-STOP lamp-update has no --apply on'; exit 3;; esac"
  echo "install -d -m 0755 /run/systemd/system/lamp-update.service.d; printf '[Service]\nExecStart=\n%s\n' \"\$(printf '%s' \"\$x\" | sed 's/ --apply on/ --apply off/')\" >/run/systemd/system/lamp-update.service.d/$CONF"
  echo "systemctl daemon-reload; systemctl restart lamp-update"
  echo "for i in \$(seq 1 20); do um=\$(systemctl show -p MainPID --value lamp-update); [ \"\${um:-0}\" != 0 ] && tr '\\0' ' ' </proc/\$um/cmdline 2>/dev/null | grep -q -- ' --apply off' && break; sleep 0.5; done"
  echo "tr '\\0' ' ' </proc/\$(systemctl show -p MainPID --value lamp-update)/cmdline 2>/dev/null | grep -q -- ' --apply off' || { echo 'STAGE-STOP the running lamp-update has no --apply off'; exit 3; }"
  for l in "${AB_B[@]}"; do set -- $l; u=$1 w=$2; shift 2
    echo "x=\$(systemctl cat $u.service | grep -E '^ExecStart=.' | tail -n 1); c=\${x#ExecStart=}; c=\${c%% *}; b="
    if [[ $w != - ]]; then
      echo "case \$c in /opt/lampOS/*/current/$u) ;; *) echo \"STAGE-STOP $u starts \$c\"; exit 3;; esac"
      echo "install -d -m 0755 $SD/$u; cp -as \"\$(readlink -f \${c%/*})/.\" $SD/$u/; b=$SD/$u/$u"
      echo "test -L \$b || { echo \"STAGE-STOP \$b is not a link\"; exit 3; }; AS=/var/lib/ee9784-aside/\$(date +%s%N)-$u; install -d -m 0700 \$AS; mv -n \$b \$AS/link; install -m 0755 /tmp/ee9784-$u \$b; mv -n /tmp/ee9784-$u \$AS/upload"
      echo "echo \"$w  \$b\" | sha256sum -c --quiet || { echo 'STAGE-STOP the staged $u is not ${w:0:12}'; exit 3; }"; fi
    echo "{ echo '[Service]'; if [ -n \"\$b\" ]; then echo 'ExecStart='; echo \"ExecStart=\$b\${x#ExecStart=\$c}\"; fi;$(for k in "$@"; do printf " echo 'Environment=%s';" "$k"; done) } >$SD/dropins/$u.conf"
  done
  echo 'echo STAGED-OK'; }
# arm A|B: our drop-in out of / into each unit's /run dir, then the units restarted (both arms: the same restart)
arm_sh() { local a=$1 u d; echo "# ee9784-ab arm $a"; echo 'set -e'
  for u in $AB_UNITS; do d=/run/systemd/system/$u.service.d
    if [[ $a == B ]]; then echo "install -d -m 0755 $d; install -m 0644 $SD/dropins/$u.conf $d/$CONF"
    else echo "if [ -e $d/$CONF ]; then AS=/var/lib/ee9784-aside/\$(date +%s%N)-$u; install -d -m 0700 \$AS; mv -n $d/$CONF \$AS/$CONF; fi"; fi; done
  echo "systemctl daemon-reload; systemctl restart $AB_UNITS; echo ARM-OK"; }
# the readback an arm must give: A = as found (AB0); B = the pinned binary (or the found one for "-") and the values
ab_expect() { local a=$1 l u w f s; for l in "${AB_B[@]}"; do set -- $l; u=$1 w=$2; shift 2; f=$(grep "^$u " <<<"$AB0")
    if [[ $a == A ]]; then echo "$f"; else s=$(cut -d' ' -f3 <<<"$f"); [[ $w == - ]] || s=$w; echo "$u active $s${*:+ $*}"; fi; done; }
ab_wait() { local want got i; want=$(ab_expect "$1")
  for i in $(seq 1 20); do got=$(abread); [[ $got == "$want" ]] && break; sleep "$AB_POLL_S"; done
  printf '%s arm %s%s\n%s\n' "$(date +%T)" "$1" "${2:+ ($2)}" "${got:-unread}" >>"$OUT/arms.txt"
  [[ $got == "$want" ]] && { log "arm $1 readback: $(tr '\n' ';' <<<"$got")"; return 0; }
  AB_MISS="readback '$(tr '\n' ';' <<<"${got:-unread}")', want '$(tr '\n' ';' <<<"$want")'"; return 1; }
ab_arm() { local x; x=$(arm_sh "$1" | q 'sudo -n bash -s' 2>&1)
  [[ $x == *ARM-OK* ]] || { RES="STOPPED: arm $1 not set on the lamp ($(tr '\n' ' ' <<<"$x" | cut -c1-160))"; return 1; }
  ab_wait "$1" || { RES="STOPPED: arm $1 is not running as its arm: $AB_MISS"; return 1; }; }
ab_stage() { local l u x
  STAGED=1   # from here the put-back runs whatever happens
  for l in "${AB_B[@]}"; do set -- $l; [[ $2 == - ]] && continue; u=$1
    q "cat >/tmp/ee9784-$u" <"$ART/$u" || { RES="VOID: staging: $u not uploaded"; return 1; }; done
  x=$(stage_sh | q 'sudo -n bash -s' 2>&1); log "staging: $(tr '\n' ';' <<<"$x")"
  [[ $x == *STAGED-OK* ]] || { RES="VOID: staging not confirmed ($(grep -o 'STAGE-STOP.*' <<<"$x" | head -n 1 || echo "${x:0:120}"))"; return 1; }
  [[ $x == *"dead-man: active"* ]] || { RES="VOID: staging: the dead-man not reported armed"; return 1; }; }
# put-back of AB (finish, before restore.sh): back.sh inline (works even when the stage stopped half-way), the
# dead-man stopped, every unit back on its found binary and values. AB_PB: "; <miss>" for each miss.
ab_back() { local x; AB_PB=
  x=$( { echo '# ee9784-ab back'; echo 'WHO=mac; export WHO'; back_sh | sed 1d
    echo "systemctl stop $DMU.timer 2>/dev/null; systemctl reset-failed $DMU.timer $DMU.service 2>/dev/null; echo \"dead-man \$(systemctl is-active $DMU.timer)\""; } | q 'sudo -n bash -s' 2>&1)
  log "AB put-back: $(tr '\n' ';' <<<"$x")"
  [[ $x == *UNSTAGED* ]] || AB_PB="$AB_PB; AB put-back did not finish"
  [[ $x == *"dead-man active"* ]] && AB_PB="$AB_PB; the dead-man timer is still active"
  ab_wait A put-back || AB_PB="$AB_PB; AB units not as found: $AB_MISS"; }

log "$NAME kit $KSHA (frozen ${HERE}, from ${FROZEN_OF}), $LAMP ($LNAME, $LAMP_SSH_TARGET), mode $MODE${AB:+, AB=1 PAIRS=$PAIRS}"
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
if [[ -n ${AB:-} ]]; then ib=$(sed -n 's/^build //p' "$OUT/state-before.txt" | head -n 1)
  guard ab-base "installed build ${ib:-unread}, arm B (#$AB_PR) is built on build $AB_BUILD's source: the two must match" "$([[ $ib == "$AB_BUILD" ]] && echo pass || echo REFUSE)"; fi
V0=$(macvol get); guard mac-volume "$SPK at ${V0:-unread (unreachable?)}, set to $MACVOL for the run, put back after" "$([[ $V0 =~ ^[0-9]+$ ]] && echo pass || echo REFUSE)"
if [[ $LSPEAKER != - && $V0 =~ ^[0-9]+$ ]]; then   # a second read times one ssh round trip on the now-open master
  a=$(python3 -c 'import time; print(time.time())'); macvol get >/dev/null; b=$(python3 -c 'import time; print(time.time())')
  export PLAY_AT_RTT_S=$(python3 -c "print(round($b - $a, 3))")
  guard play-at "$PLAYAT, LAMP_SPEAKER=$LSPEAKER, ssh round trip ${PLAY_AT_RTT_S} s (added to the play clock uncertainty)" "$([[ -x $PLAYAT ]] && echo pass || echo REFUSE)"
fi
pyok=$(python3 -B -I -c "import sys; sys.path.insert(0, '$HERE'); import run, diagnostics; print('ok', sys.version.split()[0])" 2>&1 | tail -n 1)
guard python "$pyok" "$([[ $pyok == ok* ]] && echo pass || echo REFUSE)"
if [[ -n $AB ]]; then
  # Kai only for 10141k's scene B (the Lead 12 Dec 09:05): calls and questions, no recall or remember scene to carry.
  guard ab-lamp "$LAMP ($LNAME)" "$([[ $LAMP != lamp-52e6 || ( ( $AB_ARM == 10141k || $AB_ARM == asis ) && $SCENES == B ) ]] && echo pass || echo REFUSE)" || log "  Kai is refused for AB but 10141k's SCENES=B: its memory would keep the scenes between blocks"
  art; guard ab-art "${ART_WHY:-unread}" "$([[ -n ${ART:-} ]] && echo pass || echo REFUSE)"
  x=$(pre_sh | q 'sudo -n bash -s' 2>&1); guard ab-lamp-files "$(tr '\n' ';' <<<"$x" | cut -c1-200)" "$([[ $x == *AB-PRE-DONE* && $x != *PRE-BAD* ]] && echo pass || echo REFUSE)"
  AB0=$(abread); n=0; for u in $AB_UNITS; do grep -qE "^$u active [0-9a-f]{64}( [A-Z_][A-Z0-9_]*=[^ ]*)*$" <<<"$AB0" && n=$((n + 1)); done
  guard ab-units "as found: $(tr '\n' ';' <<<"${AB0:-unread}")" "$([[ $n == "${#AB_B[@]}" ]] && echo pass || echo REFUSE)"
  # only when B carries the reminder policy (it needs the product's LAMP_SCHEDULE_SPEAK=skill on lamp-voice)
  if [[ " ${AB_B[*]} " == *LAMP_REMINDER_WAITS_FOR_POLICY* ]]; then
    guard ab-schedule-speak "lamp-voice as found: $(grep -o 'LAMP_SCHEDULE_SPEAK=[^ ]*' <<<"$AB0" || echo unread)" \
      "$(grep -q '^lamp-voice .* LAMP_SCHEDULE_SPEAK=skill\( \|$\)' <<<"$AB0" && echo pass || echo REFUSE)"
  fi
fi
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
# A put-back STOP: line 1 says so (ours replaced; a builder's line kept below it), so no row starts before a look.
turn_stop() { local line; line=$(sed -n 1p "$TURNF" 2>/dev/null)
  { echo "PUTBACK-STOP $NAME: look at the lamp"; [[ ${line%%[ ;,]*} == "$NAME" ]] || printf '%s\n' "$line" | grep .; tail -n +2 "$TURNF" 2>/dev/null; } >"$TURNF.ee9784"
  mv "$TURNF.ee9784" "$TURNF"; log "turn: line 1 PUTBACK-STOP $NAME"; }
if [[ $TURN == write ]]; then
  { echo "$NAME (seventh) $LNAME: $WHAT"; tail -n +2 "$TURNF" 2>/dev/null; } >"$TURNF.ee9784" && mv "$TURNF.ee9784" "$TURNF"; log "turn: line 1 written"; fi
"$LOCK" "$LAMP" try "$HOLDER" "$SESSION" "$WHAT" >>"$OUT/log.txt" 2>&1 || { turn_clear; echo "RESULT: REFUSED $NAME on $LAMP: the lock was not taken; out $OUT"; exit 2; }
log "lock taken: $HOLDER $SESSION"
RES= PY= RENEWER= STOPREQ= STAGED= AB_PB= PBSTOP=
stop_py() { [[ -n $PY ]] && kill -0 "$PY" 2>/dev/null && { pkill -TERM -P "$PY"; kill -TERM "$PY"; }; return 0; }
finish() { local pb= x
  trap - EXIT INT TERM
  [[ -n $RENEWER ]] && kill "$RENEWER" 2>/dev/null; stop_py; wait 2>/dev/null
  [[ -n $STAGED ]] && { ab_back; pb="$pb$AB_PB"; }
  [[ -n $V0 ]] && macvol set "$V0" >/dev/null && log "Mac volume back to $V0"
  x=$(cat "$HERE/lamp/call.sh" "$HERE/lamp/restore.sh" | q 'bash -s' 2>&1); printf '%s\n' "$x" >"$OUT/restore.txt"
  [[ $x == *RESTORE-DONE* && $x != *RESTORE-INCOMPLETE* ]] || pb="$pb; restore.sh did not finish"
  grep -q '^TEST-MADE-LEFT 0' <<<"$x" || pb="$pb; test-made reminders left: $(grep TEST-MADE-LEFT <<<"$x" || echo unread)"
  state >"$OUT/state-after.txt"
  [[ $(tail -n 1 "$OUT/state-after.txt") == STATE-READ ]] || pb="$pb; state after unread"
  if [[ -e $OUT/speaker-moved ]]; then sp='^speaker '; log "put-back: speaker left as moved in $(cat "$OUT/speaker-moved")"; else sp='^$'; fi
  diff <(grep -v "$sp" "$OUT/state-before.txt") <(grep -v "$sp" "$OUT/state-after.txt") >"$OUT/state-diff.txt" || pb="$pb; not as found: $(grep '^[<>]' "$OUT/state-diff.txt" | head -n 4 | tr '\n' ' ')"
  [[ -e $OUT/lock-lost ]] && RES="STOPPED: the lock was lost mid-run ($(cat "$OUT/lock-lost")); ${RES:-}"
  if [[ -n $pb ]]; then RES="STOPPED: put-back not OK, look at the lamp before any other row, lock KEPT:${pb#;}; ${RES:-no verdict}"
    # lamp-lock-keep.sh's convention (Sixth 17:53): a reason in $LAMP_LOCK_KEEP when run under its run mode; the lease
    # lapses 600 s after the last renew either way, so the real hold is the -next line 1 (kept by turn_stop below).
    [[ -n ${LAMP_LOCK_KEEP:-} ]] && echo "$NAME put-back STOP on $LAMP:${pb#;}" | cut -c1-200 >"$LAMP_LOCK_KEEP"
    PBSTOP=1
  else RES="${RES:-VOID: ended with no verdict}; put-back OK (${STAGED:+AB drop-ins + stage off, $AB_UNITS exe/values as found, }restore, test-made 0, build/exe/run files/speaker/mute = as found)"
    "$LOCK" "$LAMP" release "$HOLDER" "$SESSION" >>"$OUT/log.txt" 2>&1 && log "lock released" || RES="$RES; lock release FAILED"; fi
  if [[ -n $PBSTOP ]]; then turn_stop; else turn_clear; fi
  post END "$RES"; echo "RESULT: $RES; out $OUT" | tee -a "$OUT/log.txt"; }
trap finish EXIT; trap 'STOPREQ=1; RES="VOID: STOPPED by a signal"; stop_py' INT TERM
macvol set "$MACVOL" >/dev/null; v=$(macvol get); [[ $v == "$MACVOL" ]] || { RES="VOID: the volume of $SPK is $v, not $MACVOL"; exit 1; }
post START "$WHAT, about $([[ -n $AB ]] && echo $((PAIRS * 2 * 40)) || echo 50) min$([[ ${DAYTIME_OK:-} == 1 ]] && echo ", DAYTIME_OK=1 (a day slot by V2's YES)")"
( t0=$SECONDS; while sleep "$RENEW_S"; do
    "$LOCK" "$LAMP" renew "$HOLDER" "$SESSION" >/dev/null 2>&1 || { echo "renew failed $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    (( SECONDS - t0 > RUN_CAP_MIN * 60 )) && { echo "RUN_CAP_MIN $RUN_CAP_MIN passed" >"$OUT/lock-lost"; break; }
  done; p=$(cat "$OUT/py.pid" 2>/dev/null); [[ -n $p ]] && { pkill -TERM -P "$p"; kill -TERM "$p"; } 2>/dev/null ) &
RENEWER=$!
rc_res() { case $1 in 2) echo "VOID: run.py rc 2 (EARSHOT-FAIL: the lamp did not hear this Mac)";; 3) echo "VOID: run.py rc 3 (a reminder or timer due within 60 min)";;
  5) echo "VOID: run.py rc 5 (PLAY-FAIL: a line did not play on the lamp's Mac)";; 4) echo "VOID: run.py rc 4 (not quiet for 40 min)";; *) echo "${RES:-VOID: run.py rc $1}";; esac; }
if [[ -n $AB ]]; then   # ---- AB=1: stage once, then A, B, A, B ... each a run.py block; the put-back is finish's
  ab_stage || exit 1
  B_SW="+ #$AB_PR ${AB_HEAD:0:10}: $(printf '%s; ' "${AB_B[@]}" | sed 's/ [0-9a-f]\{64\}/ artifact binary/g; s/; $//')"
  for ((p = 1; p <= PAIRS; p++)); do for a in A B; do
    [[ -n $STOPREQ ]] && exit 1
    [[ -e $OUT/lock-lost ]] && { RES="VOID: stopped before block $a$p ($(cat "$OUT/lock-lost"))"; exit 1; }
    ab_arm "$a" || exit 1
    sw="as installed"; [[ $a == B ]] && sw=$B_SW
    vb=$(spk); log "block $a$p: run.py --label ab-$a$p"
    EVAL_RESULTS=$OUT/blocks nice -n 5 python3 -B -I "$RUNPY" --label "ab-$a$p" --switches "$sw" --no-day-zone ${SCENES:+--scenes "$SCENES"} >>"$OUT/run.txt" 2>&1 &
    PY=$!; echo "$PY" >"$OUT/py.pid"; wait "$PY"; RC=$?
    while [[ -n $STOPREQ ]] && kill -0 "$PY" 2>/dev/null; do wait "$PY"; done
    [[ $RC == 0 ]] || { RES="$(rc_res $RC) in block $a$p"; exit 1; }
    # V2 9 Dec: the bedtime cap (skills/bedtime-morning, raw 35 from 21:00 to 06:00) moves the speaker with no log line;
    # a block it moved is not comparable, so the pair is VOID and the put-back leaves the speaker as the cap set it
    va=$(spk); [[ $va == "$vb" ]] || { echo "block $a$p: $vb-> $va" >"$OUT/speaker-moved"
      RES="VOID: the speaker moved in block $a$p ($vb-> $va): the bedtime cap or a person, this pair does not count"; exit 1; }; done; done
  python3 -B -I "$HERE/ab_report.py" "$OUT/blocks" >"$OUT/ab-report.txt" 2>&1; RC=$?
  RES="$([[ $RC == 0 ]] && echo DONE || echo VOID): AB scored, $PAIRS pairs, rc $RC ($OUT/ab-report.txt: $(grep '^compare' "$OUT/ab-report.txt" | cut -c1-200))"
  log "ab_report rc $RC"; exit 0
fi
EVAL_RESULTS=$OUT nice -n 5 python3 -B -I "$HERE/run.py" --label baseline --no-day-zone ${SCENES:+--scenes "$SCENES"} >>"$OUT/run.txt" 2>&1 &
PY=$!; echo "$PY" >"$OUT/py.pid"; wait "$PY"; RC=$?
while [[ -n $STOPREQ ]] && kill -0 "$PY" 2>/dev/null; do wait "$PY"; done
case $RC in 0) RES="DONE: baseline scored ($(ls "$OUT"/*-baseline-*.txt 2>/dev/null | head -n 1))";; *) RES=$(rc_res $RC);; esac
log "run.py rc $RC: $RES"
if [[ $RC == 0 && -n ${EMPTY_ROOM:-} && $LSPEAKER == - && -z $STOPREQ && ! -e $OUT/lock-lost ]]; then
  python3 -B -I "$HERE/diagnostics.py" --execute --empty-room --output "$OUT/diagnostics.json" >>"$OUT/run.txt" 2>&1 & PY=$!; echo "$PY" >"$OUT/py.pid"
  wait "$PY"; d=$?; RES="$RES; diagnostics rc $d ($(head -c 300 "$OUT/diagnostics.txt" 2>/dev/null | tr '\n' ' '))"
fi
exit 0
