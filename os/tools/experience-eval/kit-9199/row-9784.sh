#!/bin/bash
# THIS COPY (Core Loop, 11 Dec, #10173): Builder 4's fourth/kit-10108 at 9a4cd7df53, plus the loopb arm only (below), on
# branch core-loop/kit-loopb; and the nameb, coreb, core19817, core10285 and core10141 arms (#10173).
# Builder 4's copy (10 Dec, for #10108's ROW, PM 18:27): Seventh's kit-9199 at 9778200e9c (Sixth's KIT READ-OK
# 17:53, 5f0625665d68), on branch fourth/kit-10108. The delta against 9778200e9c, and nothing else: the 10108b arm below,
# and scene G (scenes.CALL_THEN_ROOM: a bare call, then another voice's room line 2 s later, truth hold) in run.py,
# scenes.py, evaluation.py, bad_moments.py (G lines count as unprompted room answers, like D) and ab_report.py, with
# its tests in test_score.py and test_bad_moments.py.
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
# Or the repository's own os/tools/lamp-lock.sh as on lamp-voice (Core Loop, 11 Dec, #10173): the kit uses only its
# status/try/renew/release, which the two share (KEEP is only lamp-lock-keep.sh's run mode), for a Mac without Seventh's copy.
LOCK_SHA_REPO=a55b878c0665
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
  # 9941b (10 Dec, the Lead 13:4x; re-pinned 16:3x to #9941's 8d2d34ec3f, the called name's line carried): #9941 + #10037 (#9995, Builder 4: a greeted name alone waits for the line after it)
  # code on stable 19145's source (b202fbac8c), branch seventh/test-9941-10037-on-19145; B = LAMP_NAME_ALONE_LOOKS=on +
  # LAMP_NAME_ALONE_GREETED=on. #9941's re-ROW: scene B's window O1s; run with SCENES=B.
  9941b) AB_PR=9941 AB_HEAD=d58f09412b44275a9fb62788d5b1a4eb017bc636 AB_BUILD=19145
    AB_RUN=48513752575 AB_ART_ID=16388528784
    ART_PIN=b2a21db3067f0905a41c4a8a337f15921b4b38dbbae7f9e8181ba1116a88ad14
    AB_B=( "lamp-voice 0d828b276ad894c8720e1048e0694918816141d71bc72740c2ee346e98b8f56a LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on" ) ;;
  # 10108b (10 Dec, PM 18:26/18:27; Builder 4): #10108 (80d2ddf826 + its fix e96bae21a2, LAMP_CALLED_NAME_JOINS: a called name's line takes the
  # line after it that nothing tells apart, under the simple call) cherry-picked onto stable 19326's source (7e3298cebc),
  # branch fourth/test-10108-on-19326; B = LAMP_CALLED_NAME_JOINS=on (LAMP_SIMPLE_CALL and LAMP_SECOND_NAME_CARRIES are
  # already on in the product unit). Scene B: the question after a bare call; scene G: the risk, another voice's room
  # line after a call. Run with SCENES=B,G, PAIRS=2 (about 40 min).
  10108b) AB_PR=10108 AB_HEAD=e6eed50e315e9be0b3abde59f680c5f35c395e3d AB_BUILD=19326
    AB_RUN=48540427359 AB_ART_ID=16405180326
    ART_PIN=5cceceb4f900b42af7d2acabc95823b5b1e85f028e17cce528292a3181a9e163
    AB_B=( "lamp-voice 00dfc0100cd1406408140fe050f2515dce1948f9614e2a3a27a54d944dfe3969 LAMP_CALLED_NAME_JOINS=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-B,G} ;;
  # loopb (11 Dec, Core Loop, #10173): the voice lane's fixes on together, on 10108b's own artifact (the same build,
  # #10108 on stable 19326's source, which already holds #9922 and #9957): LAMP_CALLED_NAME_JOINS (calls not answered:
  # the question after a bare call), LAMP_GOING_ON_MAY_DECLINE (#9922, the 20 s window chain: room talk after an answer
  # may be declined) and LAMP_GOING_ON_CUT_IN_MAY_DECLINE (#9957, the same for talk begun over the answer). Every scene,
  # so every lane's rows are counted in both arms. Run with PAIRS=2 (about 2 h 45 min).
  loopb) AB_PR=10173 AB_HEAD=e6eed50e315e9be0b3abde59f680c5f35c395e3d AB_BUILD=19326
    AB_RUN=48540427359 AB_ART_ID=16405180326
    ART_PIN=5cceceb4f900b42af7d2acabc95823b5b1e85f028e17cce528292a3181a9e163
    AB_B=( "lamp-voice 00dfc0100cd1406408140fe050f2515dce1948f9614e2a3a27a54d944dfe3969 LAMP_CALLED_NAME_JOINS=on LAMP_GOING_ON_MAY_DECLINE=on LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E,G} ;;
  # nameb (11 Dec, Core Loop, #10173): Goal 2's name-alone row (the reply to a bare name lands on the question). Build
  # 19590's source (f26a4807b3, which holds #9941's look and #10037's greeted name) + #10108's join, rebased, + a test:
  # branch core-loop/name-look-joins. B = the look, the greeted name and the join on together: a bare call gets a look
  # and no "Yes?", and the question in its 5 s hold is the call's. Scene B: the question after a bare call; scene G:
  # the risk, another voice's room line after a call. Run with SCENES=B,G, PAIRS=2 (about 40 min).
  nameb) AB_PR=10173 AB_HEAD=1941b6090958cf5ac1fd79ad0d84a49f28a21e39 AB_BUILD=19590
    AB_RUN=48700419359 AB_ART_ID=16481542686
    ART_PIN=7dce1aede340eaead57aea8a8826219d473d42a264e4793d8252dd034ef99219
    AB_B=( "lamp-voice 7282f6fa1d65b45f6b44f8147ca755123ad42bb0e31210cbda6d978337007e15 LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on LAMP_CALLED_NAME_JOINS=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-B,G} ;;
  # coreb (11 Dec, Core Loop, #10173, the PM 11:17): the core loop's fixes on together, on build 19326's source
  # (7e3298cebc) + #9941's look and #10037's greeted name (16 commits from lamp-voice) + #10108's join + a test: branch
  # core-loop/name-look-joins-19326. B = the look, the greeted name, the join, and #9922's and #9957's going-on declines
  # (in 19326's source). Every scene, so the bare-name row and every lane's scene-hour total come from one run.
  # Run with PAIRS=2 (about 2 h 45 min).
  coreb) AB_PR=10173 AB_HEAD=52d29bd383bae08a4814741619321209cdbc0129 AB_BUILD=19326
    AB_RUN=48709285094 AB_ART_ID=16486466339
    ART_PIN=2dc06ca9a9da8e0e8d4452c89c4623e391187ea7e4eaad03cb33c5a2642987f8
    AB_B=( "lamp-voice 5e0a45ab0e977d6275b9d3b2c6922cab5ff88c286dd9e7ad522d2a644fda613a LAMP_NAME_ALONE_LOOKS=on LAMP_NAME_ALONE_GREETED=on LAMP_CALLED_NAME_JOINS=on LAMP_GOING_ON_MAY_DECLINE=on LAMP_GOING_ON_CUT_IN_MAY_DECLINE=on" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E,G} ;;
  # core19817 (11 Dec, Core Loop, #10173, the PM 22:21 and the helper c7625196473): #10230 alone, on build 19817's source
  # (9db582fbbf) + #10230's 6 commits: branch core-loop/look-joins-on-19817. The look and the called name's join are always
  # on there (no switch), so B sets none: it is what ships. Every scene. Run with PAIRS=2 (about 2 h 45 min).
  core19817) AB_PR=10230 AB_HEAD=f66cb4de1a81303585fa16f1076782039a2a8ba9 AB_BUILD=19817
    AB_RUN=48814221700 AB_ART_ID=16538287786
    ART_PIN=d784321f97286624ecdbbe98207fafd450d87e965455b84371789528699c23fe
    AB_B=( "lamp-voice 4051401024741b4feaa49b1a16fa49e0edc9130ab7479051ea71c9d76774e133" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E,G} ;;
  # core10285 (12 Dec, Core Loop, #10173; Reviewer 1's P3 on #10285, c7626693892): #10230 + #10285 on build 19817's source
  # (9db582fbbf + #10230's 6 commits + #10285's one): branch core-loop/one-face-19817. Both always on (no switch), so B sets
  # none. Every scene: G's room line after a call is the P3's case (a second voice in a room not known to be quiet).
  # It is core19817 plus #10285, so it stands in for it: run it in core19817's place. PAIRS=2 (about 2 h 45 min).
  core10285) AB_PR=10285 AB_HEAD=3f53f60ee47e6eaaf77669d78c489412c73503a8 AB_BUILD=19817
    AB_RUN=48845200270 AB_ART_ID=16556886435
    ART_PIN=dcdc41ec82bbbc584c709e9901581ed31b0883cb9d5d7af7014b38340464d801
    AB_B=( "lamp-voice 29dcd417014609f67385dfb33414f6ede87d9418ca1701f59e9687cd2ebce521" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E,G} ;;
  # core10141 (12 Dec, Core Loop, #10173; the PM's c7649428148): core10285 + #10141 (a called name held with the look
  # keeps the call's 15 s carry, its 6 commits) on build 19817's source: branch core-loop/one-face-19817-carry. All
  # always on (no switch), so B sets none. Every scene. It is core10285 plus the fix: run it in core10285's place when
  # its pin is read. PAIRS=2 (about 2 h 45 min).
  core10141) AB_PR=10141 AB_HEAD=8f500405dd736c36a7560d88a3147dd69ba50976 AB_BUILD=19817
    AB_RUN=48959825255 AB_ART_ID=16611111544
    ART_PIN=1831322e89eb9f3cb82aad8e2a3d972680bd0f08927ff9656b7fc5e7bff53b01
    AB_B=( "lamp-voice 59f8b5e8dbbb15d62bb6e51920641618e687bdfbddb1f7cb676e9c0866d1a9e5" )
    [[ -n ${AB:-} ]] && SCENES=${SCENES:-F,A,B,C,D,E,G} ;;
  *) echo "REFUSED: AB_ARM is 9820, 9861, 9941, 9941b, goal2, goal2b, 10108b, loopb, nameb, coreb, core19817, core10285 or core10141, not '${AB_ARM:-}'"; exit 64 ;;
esac
# Each arm's B binary is built on one stable's source (9820, 9861: 18533; 9941, goal2, goal2b: 18765; 9941b: 19145; 10108b, loopb, coreb: 19326; nameb: 19590; core19817, core10285, core10141: 19817), so a B arm on any other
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
[[ $MODE == dry ]] && PLAYING_COMMENTS=${PLAYING_COMMENTS:-/dev/null}   # a DRY never reads GitHub (the DRY passes its saved list)
. "$HERE/lamphost.sh"; lamp_from_table || exit 2
HEX=${LAMP#lamp-}
TURNF=${TURNF:-$HOME/lamp-rows/$HEX-next}
LOCK=${LOCK_CMD:-$HOME/seventh-watch/lamp-lock-keep.sh}
YESF=$KIT_HOME/KIT9784-YES-$HEX POSTS=$KIT_HOME/posts.txt
RENEW_S=${RENEW_S:-240} RUN_CAP_MIN=${RUN_CAP_MIN:-90}
PLAYAT=${PLAYAT_CMD:-$HOME/lamp-rows/v2/play-at.sh}
SPEAKER_OWNER=${SPEAKER_OWNER:-0}
unset EVAL_SPEAKER_ROOT EVAL_SPEAKER_GENERATION
[[ $SPEAKER_OWNER == 0 || $SPEAKER_OWNER == 1 ]] || { echo "REFUSED: SPEAKER_OWNER is 0 or 1"; exit 64; }
[[ $SPEAKER_OWNER == 0 || ( $LSPEAKER == - && ${AB:-} == 1 ) ]] || { echo "REFUSED: SPEAKER_OWNER=1 needs local speaker and AB=1"; exit 64; }
AB=${AB:-} PAIRS=${PAIRS:-2} RUNPY=$HERE/run.py AB_POLL_S=2
RECOVERY_UPLOAD=
unset EVAL_TIMER_GENERATION
if [[ -n ${RECOVERY_TIMER_ARTIFACT:-}${RECOVERY_VOICE_ARTIFACT:-} ]]; then
  [[ -n ${RECOVERY_TIMER_ARTIFACT:-} && -n ${RECOVERY_VOICE_ARTIFACT:-} && $AB == 1 && $SPEAKER_OWNER == 1 ]] ||
    { echo 'REFUSED: recovery artifacts require both pinned files, AB=1 and the local speaker owner'; exit 64; }
fi
[[ -n ${AB_DRILL:-} && -z $AB ]] && { echo "REFUSED: AB_DRILL=1 drills an A/B arm's dead-man: it needs AB=1 and AB_ARM"; exit 64; }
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
  DM_MIN=$((RUN_CAP_MIN + 15))   # hard fallback; the stale lease normally wins after runner end
  # The dead-man follows the runner (the PM's c7652336014, after core10141 on 12 Dec: a runner killed at 20:11 left the
  # lamp on arm B until a cap+15 timer at 23:00): it checks every 30 s, and puts the lamp back once the runner's
  # heartbeat ($SD/alive, touched by the renewer every RENEW_S) is DM_STALE_S old, or at the hard deadline.
  # Budget after runner death: 600 s stale + 30 s poll + 1 s timer accuracy +
  # 120 s restore + 5 s kill grace = 756 s (144 s margin).
  # A heartbeat uses lamp time sampled before a successful runner-existence check, never arrival time.
  DM_STALE_S=600 DM_RESTORE_S=120
  # Integrated restore includes lock wait, reconciliation, manager observation,
  # unit restoration, saved-state capture/comparison and fresh input readiness.
  [[ -z ${RECOVERY_TIMER_ARTIFACT:-} ]] || DM_RESTORE_S=200
  [[ $MODE == dry ]] || RENEW_S=60
  # AB_DRILL=1 (the PM's c7640046044: a safety timer counts only after its exact line has fired once on the lamp): stage
  # as a run would, with the dead-man's own line set DRILL_MIN (2) min ahead, run no block, and wait for it to put the
  # lamp back by itself. finish's put-back then runs as always (safe twice) and checks everything is as found.
  [[ -n ${AB_DRILL:-} ]] && { DM_MIN=${DRILL_MIN:-2}; [[ $DM_MIN =~ ^[1-5]$ ]] || { echo "REFUSED: DRILL_MIN is 1 to 5, not '$DM_MIN'"; exit 64; }
    DM_STALE_S=$((DM_MIN * 60))   # a drill touches no heartbeat: it is a runner that died at its start
    DRILL_POLL_S=${DRILL_POLL_S:-10}; [[ $DRILL_POLL_S =~ ^[0-9]{1,2}$ ]] || { echo "REFUSED: DRILL_POLL_S is 0 to 99, not '$DRILL_POLL_S'"; exit 64; }; }
fi
ownerctl() {
  if [[ $MODE == dry ]]; then python3 -B "$DRY_BIN/../speaker-owner-stub.py" "$@"
  else python3 -B -I "$HERE/speaker_client.py" "$@"; fi
}
if [[ $LSPEAKER == - ]]; then SPK="this Mac"
  macvol() { python3 -B -I "$HERE/speaker_state.py" "$@"; }
else
  SPKHOST=$(head -n 1 "${PLAYAT%/*}/$LSPEAKER-mac" 2>/dev/null); SPK="$LSPEAKER's Mac (${SPKHOST:-no ${PLAYAT%/*}/$LSPEAKER-mac})"
  macvol() { [[ -n $SPKHOST ]] && python3 -B -I "$HERE/speaker_state.py" --host "$SPKHOST" \
    --control-path "${PLAYAT%/*}/.cm-%C" "$@"; }
  export PLAY_AT=$PLAYAT LAMP_SPEAKER=$LSPEAKER
fi
if [[ $MODE == dry ]]; then   # a DRY never reaches a real lamp, lock, turn line, Mac volume or speaker Mac
  for c in ssh say osascript afconvert gh; do [[ $(command -v $c) == "${DRY_BIN:-/nonexistent}/$c" ]] ||
    { echo "REFUSED: DRY with the real $c ($(command -v $c)): put dry/ stubs first on PATH (DRY_BIN)"; exit 64; }; done
  [[ $PLAYAT == "$HOME/lamp-rows/v2/play-at.sh" ]] && { echo "REFUSED: DRY with the real play-at.sh (PLAYAT_CMD)"; exit 64; }
  [[ $LOCK == "$HOME/seventh-watch/"* || $TURNF == "$HOME/lamp-rows/"* || $KIT_HOME == "$HOME/lamp-rows/"* ]] &&
    { echo "REFUSED: DRY with a real lock, turn line or kit home"; exit 64; }
else
  lsha=$(shasum -a 256 "$LOCK" 2>/dev/null | cut -c1-12)
  [[ $lsha == "$LOCK_SHA" || $lsha == "$LOCK_SHA_REPO" ]] || { echo "PIN-FAIL $LOCK is not $LOCK_SHA or $LOCK_SHA_REPO"; exit 2; }
fi
OUT=$KIT_HOME/out-$HEX-$(date +%m%d-%H%M%S)-$MODE; mkdir -p "$OUT"
WHAT="#$ISSUE experience-eval BASELINE on $LAMP ($LNAME), installed build as is, scenes A-E from $SPK (say, Mac $MACVOL)${EMPTY_ROOM:+ + diagnostics}, kit $KSHA"
SESSION=$NAME-$(date +%H%M)
log() { echo "$(date +%H:%M:%S) $*" | tee -a "$OUT/log.txt"; }
FAILS=0
guard() { log "GUARD $1: $2 -> $3"; [[ $3 == pass || $3 == NOTE ]] || FAILS=$((FAILS + 1)); [[ $3 == pass || $3 == NOTE ]]; }
CM="-o ControlMaster=auto -o ControlPath=$HOME/.ssh/cm-ee9784-%C -o ControlPersist=10m"
# A responsive SSH server can still run a stuck command: keep a wall deadline as well as keepalives.
# Killing the client does not prove a remote command stopped; back.sh has its own device-side deadline.
q() { python3 -c '
import os, signal, subprocess, sys
p = subprocess.Popen(sys.argv[2:], start_new_session=True)
try:
    sys.exit(p.wait(timeout=float(sys.argv[1])))
except subprocess.TimeoutExpired:
    os.killpg(p.pid, signal.SIGKILL)
    p.wait()
    print("SSH-TIMEOUT: remote completion unknown", file=sys.stderr)
    sys.exit(124)
' "${Q_TIMEOUT_S:-150}" ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=5 -o ServerAliveCountMax=2 $CM $LAMP_SSH_OPTS "$LAMP_SSH_TARGET" "$@"; }
state() { q 'bash -s' <"$HERE/lamp/state.sh" 2>&1; }
spk() { state | grep '^speaker ' | tr '\n' ' '; }
hour() { echo $((10#${DRY_HOUR:-$(date +%H)})); }
post() { echo "$(date '+%Y-%m-%d %H:%M') seventh $NAME $1 $LAMP: $2" >>"$POSTS"; log "POST $1: $2"; }

# ---- AB=1: the artifact on this Mac, and the lamp side (scripts sent to `sudo -n bash -s`, each tagged on line 1)
[[ -n $AB ]] && WHAT="#$ISSUE experience-eval A/B on $LAMP ($LNAME), $PAIRS pairs A,B: A = installed build as is, B = + #$AB_PR ${AB_HEAD:0:10} ($(printf '%s; ' "${AB_B[@]}" | sed 's/ [0-9a-f]\{64\}/ artifact binary/g; s/; $//')), scenes ${SCENES:-A-E} from $SPK (say, Mac $MACVOL), kit $KSHA"
art() { local A=$KIT_HOME/art-${AB_HEAD:0:10} r st co hs nm ex dg l u w k s sums n
  r=$(gh api "repos/autonomous-ai/physical-ai/actions/runs/$AB_RUN" --jq '[.status, (.conclusion // "none"), .head_sha] | @tsv' 2>/dev/null)
  IFS=$'\t' read -r st co hs <<<"$r"
  [[ $st == completed && $co == success && $hs == "$AB_HEAD" ]] || { ART_WHY="run $AB_RUN: ${st:-unread}/${co:-unread} on ${hs:0:10}, needs completed/success on ${AB_HEAD:0:10}"; return 1; }
  r=$(gh api "repos/autonomous-ai/physical-ai/actions/artifacts/$AB_ART_ID" --jq '[.name, .expired, (.digest // "")] | @tsv' 2>/dev/null)
  IFS=$'\t' read -r nm ex dg <<<"$r"
  [[ $nm == "lampos-arm64-$AB_HEAD" && $ex == false && $dg == "sha256:$ART_PIN" ]] ||
    { ART_WHY="artifact $AB_ART_ID: '${nm:-unread}', expired ${ex:-?}, digest ${dg:0:19}: not a live lampos-arm64-${AB_HEAD:0:10} of ART_PIN ${ART_PIN:0:12}"; return 1; }
  if [[ ! -f $A/OK ]]; then
    [[ -e $A ]] && { ART_WHY="$A is there without OK: look, then move it aside by hand"; return 1; }
    mkdir -p "$A/dl" && gh api "repos/autonomous-ai/physical-ai/actions/artifacts/$AB_ART_ID/zip" >"$A/dl/art.zip" 2>/dev/null || { ART_WHY="artifact $AB_ART_ID not downloaded"; return 1; }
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
# ee9784-ab put-back (row-9784 AB=1 on $LAMP). Only our drop-ins; safe twice, serialized with heartbeats.
# One attempt includes lock wait, reload, restart, readback and moves. A timeout is NOT restoration success.
timeout -k 5s ${DM_RESTORE_S}s /bin/sh -s <<'PUTBACK_BODY'
set -eu
umask 077
exec 9>/run/ee9784-ab-putback.lock
flock -w 70 9 || { echo 'PUTBACK-INCOMPLETE: restore lock busy'; exit 1; }
if [ ! -e $SD ]; then
  for u in $AB_UNITS lamp-update; do
    [ ! -e /run/systemd/system/\$u.service.d/$CONF ] || { echo 'PUTBACK-INCOMPLETE: stage missing with drop-ins'; exit 1; }
  done
  echo UNSTAGED; exit 0
fi
# Close this generation while holding the shared lock, before any recovery work.
: >$SD/closing
[ ! -d $SD/receipts ] || : >$SD/receipts/closed
attempt_count=0
for kept in $SD/recovery-attempt.*; do
  [ ! -d "\$kept" ] || attempt_count=\$((attempt_count + 1))
done
[ "\$attempt_count" -lt 64 ] || { echo 'PUTBACK-INCOMPLETE: retained attempt limit'; exit 1; }
attempt=\$(mktemp -d $SD/recovery-attempt.XXXXXXXX) || exit 1
recovery_prepared=0
if [ -d $SD/recovery-assets ] && { [ -e $SD/receipts ] || [ -L $SD/receipts ]; }; then
  [ -d $SD/receipts ] && [ ! -L $SD/receipts ] || exit 1
  recovery_prepared=1
  generation=\$(cat $SD/receipts/generation) || exit 1
  [ "\${#generation}" = 32 ] || exit 1
  case \$generation in *[!0-9a-f]*) exit 1;; esac
  wrapper=$SD/recovery-assets/timer-generation.sh
  pin=\$(sha256sum <\$wrapper) || exit 1
  [ "\${pin%% *}" = 67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb ] || exit 1
  # Rust syncs closure and reconciles retained intent while sharing descriptor 9.
  # A timeout/missing reply retains both the ledger and this watchdog obligation.
  timeout --signal=KILL 40s /bin/sh \$wrapper restore-shared \\
    $SD/recovery-assets/recovery-timer \\
    fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0 \\
    \$generation <&9 >\$attempt/timer-restored.json
  timeout -k 1s 8s /bin/sh -s \$generation $AB_UNITS lamp-update >\$attempt/timer-jobs-idle.json <<'TIMER_IDLE'
$(cat "$HERE/lamp/timer-idle.sh")
TIMER_IDLE
elif [ -d $SD/recovery-assets ]; then
  # Preparation creates the ledger before a timer can be created. Only an
  # untouched pre-preparation stage may bypass reconciliation and readiness.
  [ ! -e $SD/units-restore-needed ] || exit 1
  for u in $AB_UNITS lamp-update; do
    f=/run/systemd/system/\$u.service.d/$CONF
    [ ! -e \$f ] && [ ! -L \$f ] || exit 1
  done
fi
U=\$(cat $SD/updater-was)
case \$U in active|inactive) ;; *) echo 'PUTBACK-INCOMPLETE: updater state unknown'; exit 1;; esac
[ -s $SD/expected ] && [ -s $SD/read.sh ] || { echo 'PUTBACK-INCOMPLETE: stage readback metadata missing'; exit 1; }
AS=/var/lib/ee9784-aside/\$(date +%s%N); install -d -m 0700 \$AS
for u in $AB_UNITS lamp-update; do
  f=/run/systemd/system/\$u.service.d/$CONF
  if [ -e \$f ]; then
    # Keep the obligation across a failed move, reload, restart or readback.
    : >$SD/units-restore-needed
    mv -n \$f \$AS/\$u.$CONF; test ! -e \$f
  fi
done
units_match() {
  /bin/sh $SD/read.sh >$SD/read-now || return 1
  sed '\$d' $SD/read-now >$SD/read-units || return 1
  [ "\$(tail -n 1 $SD/read-now)" = AB-READ ] && cmp -s $SD/expected $SD/read-units
}
# Receipt retries keep verified units running. A saved obligation or a changed
# readback still requires reload/restart, even when the drop-ins are already aside.
if [ -e $SD/units-restore-needed ] || ! units_match; then
  : >$SD/units-restore-needed
  systemctl daemon-reload
  systemctl restart $AB_UNITS
  # Active plus found exe/environment is kit evidence, not acoustic/product readiness.
  while ! units_match; do sleep 1; done
  mv -n $SD/units-restore-needed \$AS/units-restored; test ! -e $SD/units-restore-needed
fi
# The numeric timer receipts are also restored before the stage is moved aside.
$(cat "$HERE/lamp/call.sh")
receipt restore
# Restore exactly the supported stable ActiveState; never turn an originally stopped updater on.
if [ "\$U" = active ]; then systemctl restart lamp-update; else systemctl stop lamp-update; fi
[ "\$(systemctl show -p ActiveState --value lamp-update)" = "\$U" ]
if [ "\$recovery_prepared" = 1 ]; then
  # Compare validated saved state before releasing any recovery obligation.
  [ -s $SD/state-before.txt ] && [ -s $SD/state.sh ] && [ -s $SD/state-compare.sh ] || exit 1
  timeout -k 1s 8s /bin/bash $SD/state.sh >\$attempt/state-now.txt
  timeout -k 1s 3s /bin/sh $SD/state-compare.sh $SD/state-before.txt \$attempt/state-now.txt >\$attempt/state-equal.json
  ready=$SD/recovery-assets/voice-ready.sh
  pin=\$(sha256sum <\$ready) || exit 1
  [ "\${pin%% *}" = fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa ] || exit 1
  # Active/executable equality is separate from progressing current-invocation
  # input. Missing, stale or failed observation keeps the recovery obligation.
  timeout --signal=KILL 8s /bin/sh \$ready $SD/recovery-assets/recovery-voice \\
    f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991 >\$attempt/voice-ready.json
  units_match
fi
mv -n $SD \$AS/staged; test ! -e $SD
echo "\$(date +%H:%M) seventh row-9784 AB on $LAMP: put back (\${WHO:-dead-man}): $CONF drop-ins and $SD off" >>/home/$LAMP_USER/loans.txt
echo "ASIDE \$(du -sh /var/lib/ee9784-aside 2>/dev/null | cut -f1)"
echo UNSTAGED
PUTBACK_BODY
rc=\$?
[ \$rc = 0 ] || { echo "PUTBACK-INCOMPLETE: restore exit \$rc (timeout or failed operation); timer retained"; exit \$rc; }
EOF
}
# Timer remains armed after failure, with the saved state retained for another bounded attempt.
watch_sh() { cat <<EOF
#!/bin/sh
# ee9784-ab watch (row-9784 AB=1 on $LAMP): follows the runner.
if [ ! -e $SD ]; then
  for u in $AB_UNITS lamp-update; do
    [ ! -e /run/systemd/system/\$u.service.d/$CONF ] || { echo 'PUTBACK-INCOMPLETE: missing stage'; exit 1; }
  done
  timeout -k 1s 5s systemctl stop $DMU.timer; exit 0
fi
[ -f $SD/back.sh ] || { echo 'PUTBACK-INCOMPLETE: recovery script missing'; exit 1; }
now=\$(date +%s); alive=\$(stat -c %Y $SD/alive 2>/dev/null || echo 0); hard=\$(cat $SD/hard 2>/dev/null || echo 0)
if [ -e $SD/closing ] || [ \$((now - alive)) -ge $DM_STALE_S ] || [ "\$now" -ge "\$hard" ]; then
  WHO=dead-man /bin/sh $SD/back.sh || exit \$?
  timeout -k 1s 5s systemctl stop $DMU.timer
fi
EOF
}
# Apply the lamp timestamp sampled before the renewer checked that its runner still existed.
# Delayed/reordered delivery cannot grant time after that sample or move the lease backwards.
heartbeat_sh() { local sampled=$1
  [[ $sampled =~ ^[0-9]{1,12}$ ]] || return 1
  cat <<EOF
timeout -k 1s 5s /bin/sh -s <<'HEARTBEAT_BODY'
set -eu
exec 9>/run/ee9784-ab-putback.lock
flock -w 1 9
[ -f $SD/alive ] || exit 0
[ ! -e $SD/closing ] || exit 1
[ ! -e $SD/receipts/closed ] || exit 1
last=\$(stat -c %Y $SD/alive); now=\$(date +%s)
[ $sampled -le "\$now" ] || exit 1
[ $sampled -gt "\$last" ] || exit 0
touch -c -d "@$sampled" $SD/alive
HEARTBEAT_BODY
EOF
}
# pre (read only): nothing of ours left, lamp-update holdable, each unit started from /opt/lampOS/<part>/current/<unit>
pre_sh() { local u; echo '# ee9784-ab pre'
  echo "test -e $SD && echo 'PRE-BAD $SD is there'; ls /run/systemd/system/*.service.d/$CONF 2>/dev/null | sed 's/^/PRE-BAD left: /'"
  echo "command -v timeout >/dev/null && command -v flock >/dev/null || echo 'PRE-BAD timeout/flock missing'"
  echo "u=\$(systemctl show -p ActiveState --value lamp-update); case \$u in active|inactive) ;; *) echo 'PRE-BAD updater is not active/inactive';; esac"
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
# drill (read only): whether the dead-man has fired: $SD there or not, its timer's state, and the dead-man's put-back
# lines in loans.txt (counted before and after, so an older line is not taken for this one).
drill_sh() { echo '# ee9784-ab drill'; echo "test -e $SD && echo DRILL-SD-THERE"; echo "echo \"DRILL-TIMER \$(systemctl is-active $DMU.timer)\""
  echo "echo \"DRILL-LINES \$(grep -c 'put back (dead-man)' /home/$LAMP_USER/loans.txt 2>/dev/null)\""; echo 'echo DRILL-READ'; }
abread() { local x; x=$(read_sh | q 'sudo -n bash -s' 2>&1); [[ ${x##*$'\n'} == AB-READ ]] && sed '$d' <<<"$x"; }
# stage: the dead-man first, then lamp-update held (--apply off: the build stays for every block), then each unit's
# arm-B drop-in made in $SD/dropins (not yet in /run): a staged binary as cp -as of its current + the artifact's file
stage_sh() { local l u w k; echo '# ee9784-ab stage'
  echo "timeout -k 5s 120s /bin/bash -s <<'STAGE_BODY'"
  echo "set -e; umask 022; exec 9>/run/ee9784-ab-putback.lock; flock -w 5 9; test ! -e $SD; test ! -L $SD"
  cat "$HERE/lamp/call.sh"
  echo "receipt begin"
  echo "install -d -m 0755 $SD $SD/dropins; printf '%s\n' $(printf %q "$(back_sh)") >$SD/back.sh; chmod 0700 $SD/back.sh; sh -n $SD/back.sh"
  if [[ -n ${RECOVERY_UPLOAD:-} ]]; then cat "$RECOVERY_UPLOAD"; echo 'umask 022'
  else echo 'receipt stage "$RECEIPT_PY"'; fi
  # lamp-update as found, before anything touches it: the put-back restarts it only if it was running (#10173).
  echo "u=\$(systemctl show -p ActiveState --value lamp-update); case \$u in active|inactive) ;; *) echo 'STAGE-STOP updater is not active/inactive'; exit 3;; esac; echo \$u >$SD/updater-was"
  echo "printf '%s\\n' $(printf %q "$AB0") >$SD/expected; printf '%s\\n' $(printf %q "$(read_sh)") >$SD/read.sh"
  echo "printf '%s\n' $(printf %q "$(watch_sh)") >$SD/watch.sh; chmod 0700 $SD/watch.sh; sh -n $SD/watch.sh"
  echo "touch $SD/alive; echo \$((\$(date +%s) + $DM_MIN * 60)) >$SD/hard"
  echo "systemd-run -q --unit=$DMU --service-type=oneshot --property=TimeoutStartSec=${DM_RESTORE_S}s --property=TimeoutStopSec=5s --property=KillMode=control-group --on-active=30s --on-unit-inactive=30s --timer-property=AccuracySec=1s --timer-property=RandomizedDelaySec=0 /bin/sh $SD/watch.sh"
  echo "test \"\$(systemctl is-active $DMU.timer)\" = active || { echo 'STAGE-STOP the dead-man is not armed'; exit 3; }; echo 'dead-man: active, follows the runner: stale ${DM_STALE_S} s, hard $DM_MIN min'"
  if [[ -n ${RECOVERY_UPLOAD:-} ]]; then
    echo "timeout --signal=KILL 60s /bin/sh $SD/incoming/recovery-stage.sh $SD/incoming \$RECOVERY_GENERATION <&9"
    echo "timeout -k 1s 8s /bin/bash $SD/state.sh >$SD/state-staged.txt"
    echo "timeout -k 1s 3s /bin/sh $SD/state-compare.sh $SD/state-before.txt $SD/state-staged.txt >$SD/state-baseline.json"
    echo "timeout --signal=KILL 8s /bin/sh $SD/recovery-assets/voice-ready.sh $SD/recovery-assets/recovery-voice f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991 >$SD/voice-baseline.json"
  fi
  echo "x=\$(systemctl cat lamp-update.service | grep -E '^ExecStart=.' | tail -n 1); case \$x in *' --apply on'*) ;; *) echo 'STAGE-STOP lamp-update has no --apply on'; exit 3;; esac"
  echo "install -d -m 0755 /run/systemd/system/lamp-update.service.d; printf '[Service]\nExecStart=\n%s\n' \"\$(printf '%s' \"\$x\" | sed 's/ --apply on/ --apply off/')\" >/run/systemd/system/lamp-update.service.d/$CONF"
  echo "systemctl daemon-reload"
  # A stopped updater stays stopped: it can install nothing, so it needs no --apply off process (#10173).
  echo "if [ \"\$(cat $SD/updater-was)\" = active ]; then systemctl restart lamp-update"
  echo "for i in \$(seq 1 20); do um=\$(systemctl show -p MainPID --value lamp-update); [ \"\${um:-0}\" != 0 ] && tr '\\0' ' ' </proc/\$um/cmdline 2>/dev/null | grep -q -- ' --apply off' && break; sleep 0.5; done"
  echo "tr '\\0' ' ' </proc/\$(systemctl show -p MainPID --value lamp-update)/cmdline 2>/dev/null | grep -q -- ' --apply off' || { echo 'STAGE-STOP the running lamp-update has no --apply off'; exit 3; }"
  echo "else echo 'lamp-update: stopped as found, left stopped'; fi"
  for l in "${AB_B[@]}"; do set -- $l; u=$1 w=$2; shift 2
    echo "x=\$(systemctl cat $u.service | grep -E '^ExecStart=.' | tail -n 1); c=\${x#ExecStart=}; c=\${c%% *}; b="
    if [[ $w != - ]]; then
      echo "case \$c in /opt/lampOS/*/current/$u) ;; *) echo \"STAGE-STOP $u starts \$c\"; exit 3;; esac"
      echo "install -d -m 0755 $SD/$u; cp -as \"\$(readlink -f \${c%/*})/.\" $SD/$u/; b=$SD/$u/$u"
      echo "test -L \$b || { echo \"STAGE-STOP \$b is not a link\"; exit 3; }; AS=/var/lib/ee9784-aside/\$(date +%s%N)-$u; install -d -m 0700 \$AS; mv -n \$b \$AS/link; install -m 0755 /tmp/ee9784-$u \$b; mv -n /tmp/ee9784-$u \$AS/upload"
      echo "echo \"$w  \$b\" | sha256sum -c --quiet || { echo 'STAGE-STOP the staged $u is not ${w:0:12}'; exit 3; }"; fi
    echo "{ echo '[Service]'; if [ -n \"\$b\" ]; then echo 'ExecStart='; echo \"ExecStart=\$b\${x#ExecStart=\$c}\"; fi;$(for k in "$@"; do printf " echo 'Environment=%s';" "$k"; done) } >$SD/dropins/$u.conf"
  done
  echo 'echo STAGED-OK'; echo STAGE_BODY; }
# arm A|B: our drop-in out of / into each unit's /run dir, then the units restarted (both arms: the same restart)
arm_sh() { local a=$1 u d; echo "# ee9784-ab arm $a"
  echo "timeout -k 5s 60s /bin/sh -s <<'ARM_BODY'"
  echo "set -e; exec 9>/run/ee9784-ab-putback.lock; flock -w 5 9; test -f $SD/alive; test ! -e $SD/closing; test ! -e $SD/receipts/closed"
  for u in $AB_UNITS; do d=/run/systemd/system/$u.service.d
    if [[ $a == B ]]; then echo "install -d -m 0755 $d; install -m 0644 $SD/dropins/$u.conf $d/$CONF"
    else echo "if [ -e $d/$CONF ]; then AS=/var/lib/ee9784-aside/\$(date +%s%N)-$u; install -d -m 0700 \$AS; mv -n $d/$CONF \$AS/$CONF; fi"; fi; done
  echo "systemctl daemon-reload; systemctl restart $AB_UNITS; echo ARM-OK"; echo ARM_BODY; }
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
  export EVAL_RECEIPT_REQUIRED=1 EVAL_RECEIPT_GENERATION=
  unset EVAL_TIMER_GENERATION
  STAGED=1   # from here the put-back runs whatever happens
  for l in "${AB_B[@]}"; do set -- $l; [[ $2 == - ]] && continue; u=$1
    q "cat >/tmp/ee9784-$u" <"$ART/$u" || { RES="VOID: staging: $u not uploaded"; return 1; }; done
  x=$(stage_sh | q 'sudo -n bash -s' 2>&1); log "staging: $(tr '\n' ';' <<<"$x")"
  [[ $x == *STAGED-OK* ]] || { RES="VOID: staging not confirmed ($(grep -o 'STAGE-STOP.*' <<<"$x" | head -n 1 || echo "${x:0:120}"))"; return 1; }
  [[ $x == *"dead-man: active"* ]] || { RES="VOID: staging: the dead-man not reported armed"; return 1; }
  if [[ -n ${RECOVERY_UPLOAD:-} ]]; then
    EVAL_TIMER_GENERATION=$(sed -n 's/^RECOVERY-STAGED \([0-9a-f]\{32\}\)$/\1/p' <<<"$x")
    [[ $EVAL_TIMER_GENERATION =~ ^[0-9a-f]{32}$ ]] || { RES='VOID: staging: recovery generation unread'; unset EVAL_TIMER_GENERATION; return 1; }
    export EVAL_TIMER_GENERATION; unset EVAL_RECEIPT_REQUIRED EVAL_RECEIPT_GENERATION
    return 0
  fi
  EVAL_RECEIPT_GENERATION=$(sed -n 's/^RECEIPT-GENERATION \([0-9a-f]\{32\}\)$/\1/p' <<<"$x")
  [[ $EVAL_RECEIPT_GENERATION =~ ^[0-9a-f]{32}$ ]] || { RES="VOID: staging: timer generation unread"; return 1; }; }
# put-back of AB (finish, before restore.sh): back.sh inline (works even when the stage stopped half-way), the
# dead-man stopped, every unit back on its found binary and values. AB_PB: "; <miss>" for each miss.
ab_back() { local x; AB_PB=
  x=$( { echo '# ee9784-ab back'; echo 'WHO=mac; export WHO'; back_sh | sed 1d
    echo "timeout -k 1s 5s systemctl stop $DMU.timer 2>/dev/null; timeout -k 1s 5s systemctl reset-failed $DMU.timer $DMU.service 2>/dev/null; echo \"dead-man \$(systemctl is-active $DMU.timer)\""; } | q 'sudo -n bash -s' 2>&1)
  log "AB put-back: $(tr '\n' ';' <<<"$x")"
  [[ $x == *UNSTAGED* && $x != *PUTBACK-INCOMPLETE* && $x != *SSH-TIMEOUT* ]] || AB_PB="$AB_PB; AB put-back did not finish"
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
if [[ -n ${RECOVERY_TIMER_ARTIFACT:-}${RECOVERY_VOICE_ARTIFACT:-} ]]; then
  x=$(python3 -B "$HERE/recovery_assets.py" "$RECOVERY_TIMER_ARTIFACT" "$RECOVERY_VOICE_ARTIFACT" "$OUT/state-before.txt" "$OUT/recovery-upload.sh" 2>&1)
  if [[ $? == 0 && $x == RECOVERY-INPUTS-OK ]]; then
    RECOVERY_UPLOAD=$OUT/recovery-upload.sh; guard recovery-inputs 'pinned artifacts and complete baseline frozen' pass
  else guard recovery-inputs 'artifact or saved-state validation incomplete' REFUSE; fi
fi
if [[ -n ${AB:-} ]]; then ib=$(sed -n 's/^build //p' "$OUT/state-before.txt" | head -n 1)
  guard ab-base "installed build ${ib:-unread}, arm B (#$AB_PR) is built on build $AB_BUILD's source: the two must match" "$([[ $ib == "$AB_BUILD" ]] && echo pass || echo REFUSE)"; fi
M0=$(macvol get); V0=
[[ $M0 =~ ^STATE\ ([0-9]{1,3})\ (true|false)$ ]] && V0=${BASH_REMATCH[1]}
guard mac-volume "$SPK at ${V0:-unread (unreachable?)}, set to $MACVOL for the run, put back after" "$([[ -n $V0 ]] && echo pass || echo REFUSE)"
guard mac-mute "$SPK: $M0" "$([[ $M0 == "STATE $V0 false" ]] && echo pass || echo REFUSE)"
printf '%s\n' "$M0" >"$OUT/speaker-mac-before.txt"
if [[ $SPEAKER_OWNER == 1 ]]; then
  guard speaker-owner "local volume 70 as found, hard lifetime within six hours" \
    "$([[ $M0 == 'STATE 70 false' && -z ${PLAY_AT:-} && $RUN_CAP_MIN =~ ^[0-9]{1,3}$ && $RUN_CAP_MIN -ge 1 && $RUN_CAP_MIN -le 360 ]] && echo pass || echo REFUSE)"
fi
if [[ $LSPEAKER != - && $V0 =~ ^[0-9]+$ ]]; then   # a second read times one ssh round trip on the now-open master
  a=$(python3 -c 'import time; print(time.time())'); macvol get >/dev/null; b=$(python3 -c 'import time; print(time.time())')
  export PLAY_AT_RTT_S=$(python3 -c "print(round($b - $a, 3))")
  guard play-at "$PLAYAT, LAMP_SPEAKER=$LSPEAKER, ssh round trip ${PLAY_AT_RTT_S} s (added to the play clock uncertainty)" "$([[ -x $PLAYAT ]] && echo pass || echo REFUSE)"
fi
pyok=$(python3 -B -I -c "import sys; sys.path.insert(0, '$HERE'); import run, diagnostics; print('ok', sys.version.split()[0])" 2>&1 | tail -n 1)
guard python "$pyok" "$([[ $pyok == ok* ]] && echo pass || echo REFUSE)"
if [[ -n $AB ]]; then
  guard ab-lamp "$LAMP ($LNAME)" "$([[ $LAMP != lamp-52e6 ]] && echo pass || echo REFUSE)" || log "  Kai is refused for AB: its memory would keep the scenes between blocks"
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
RES= PY= RENEWER= STOPREQ= STAGED= AB_PB= PBSTOP= SROOT= SGEN= OINTENT= VINTENT= VUNCERTAIN= MREC=untouched
stop_py() { [[ -n $PY ]] && kill -0 "$PY" 2>/dev/null && { pkill -TERM -P "$PY"; kill -TERM "$PY"; }; return 0; }
finish() { local pb= x
  trap - EXIT INT TERM
  [[ -n $RENEWER ]] && kill "$RENEWER" 2>/dev/null; stop_py; wait 2>/dev/null
  if [[ -n $OINTENT ]]; then
    x=$(ownerctl finish "$SROOT" ${SGEN:+"$SGEN"}) || x=INCOMPLETE; printf '%s\n' "$x" >"$OUT/speaker-owner-finish.txt"
    case $x in
      UNCHANGED) MREC=unchanged ;;
      PRESERVED) MREC=preserved; RES="VOID: speaker Mac settings changed; ${RES:-ended}" ;;
      *) MREC=incomplete; pb="$pb; speaker owner closure incomplete" ;;
    esac
  fi
  [[ -n $STAGED ]] && { ab_back; pb="$pb$AB_PB"; }
  if [[ -n $VINTENT ]]; then
    x=$(macvol set "$MACVOL" "$V0"); printf '%s\n' "$x" >"$OUT/speaker-mac-after.txt"
    if [[ $x == "SET $V0 false" ]]; then MREC=restored; log "Mac volume back to $V0, mute unchanged"
    elif [[ $x =~ ^KEPT\ [0-9]{1,3}\ (true|false)$ ]]; then
      MREC=preserved; log "Mac settings left as observed: $x"; RES="VOID: speaker Mac settings changed; ${RES:-ended}"
    else MREC=incomplete; pb="$pb; speaker Mac restoration unread"; fi
    [[ -z $VUNCERTAIN ]] || pb="$pb; speaker Mac setup completion unknown"
  fi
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
  else RES="${RES:-VOID: ended with no verdict}; put-back OK (${STAGED:+AB drop-ins + stage off, $AB_UNITS exe/values as found, }restore, test-made 0, build/exe/run files/speaker/mute = as found, speaker-Mac $MREC)"
    "$LOCK" "$LAMP" release "$HOLDER" "$SESSION" >>"$OUT/log.txt" 2>&1 && log "lock released" || RES="$RES; lock release FAILED"; fi
  if [[ -n $PBSTOP ]]; then turn_stop; else turn_clear; fi
  # The PM's c7640257004: other lamps' PLAYING spans (#8309) beside each block, in playing.txt; it never fails the run.
  # A DRY reads a saved list, never GitHub.
  python3 -B -I "$HERE/playing_spans.py" "$OUT" --lamp "$LAMP" ${PLAYING_COMMENTS:+--comments "$PLAYING_COMMENTS"} >/dev/null 2>&1
  [[ -s $OUT/playing.txt ]] && log "$(head -n 1 "$OUT/playing.txt")"
  post END "$RES"; echo "RESULT: $RES; out $OUT" | tee -a "$OUT/log.txt"; }
trap finish EXIT; trap 'STOPREQ=1; RES="VOID: STOPPED by a signal"; stop_py' INT TERM
if [[ $SPEAKER_OWNER == 1 ]]; then
  OINTENT=1; SROOT=$OUT/speaker-owner
  SGEN=$(ownerctl start "$SROOT" "$((RUN_CAP_MIN * 60))") || SGEN=
  [[ $SGEN =~ ^[0-9a-f]{32}$ ]] || { SGEN=; RES="VOID: speaker owner startup incomplete"; exit 1; }
  export SPEAKER_OWNER EVAL_SPEAKER_ROOT=$SROOT EVAL_SPEAKER_GENERATION=$SGEN
else
VINTENT=1
printf '%s\n' "$V0 false -> $MACVOL false" >"$OUT/speaker-mac-intent.txt"
v=$(macvol set "$V0" "$MACVOL"); printf '%s\n' "$v" >"$OUT/speaker-mac-set.txt"
if [[ $v != "SET $MACVOL false" ]]; then
  if [[ $v =~ ^KEPT\ [0-9]{1,3}\ (true|false)$ ]]; then VINTENT=; else VUNCERTAIN=1; fi
  RES="VOID: speaker Mac setup not confirmed ($v)"; exit 1
fi
fi
post START "$WHAT, $([[ -n ${AB_DRILL:-} ]] && echo "DRILL only (the dead-man fires at $DM_MIN min, no block), about $((DM_MIN + 3))" || echo "about $([[ -n $AB ]] && echo $((PAIRS * 2 * 40)) || echo 50)") min$([[ ${DAYTIME_OK:-} == 1 ]] && echo ", DAYTIME_OK=1 (a day slot by V2's YES)")"
( t0=$SECONDS; while sleep "$RENEW_S"; do
    # The runner gone (killed without its finish): stop renewing, so the lock lapses and the heartbeat goes stale and
    # the dead-man puts the lamp back (Reviewer 3's P2 on #9697 c7652605419). $$ is the runner's own pid here too.
    kill -0 $$ 2>/dev/null || { echo "runner $$ gone $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    "$LOCK" "$LAMP" renew "$HOLDER" "$SESSION" >/dev/null 2>&1 || { echo "renew failed $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    # Renew may block while the runner dies; check again before sampling the lamp clock.
    kill -0 $$ 2>/dev/null || { echo "runner $$ gone after renew $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    if [[ ${SPEAKER_OWNER:-0} == 1 ]]; then
      sampled=$(ownerctl sample "$SROOT" "$SGEN") || { echo "speaker sample failed" >"$OUT/lock-lost"; break; }
      kill -0 $$ 2>/dev/null || { echo "runner $$ gone after speaker sample" >"$OUT/lock-lost"; break; }
      ownerctl renew "$SROOT" "$SGEN" "$sampled" >/dev/null || { echo "speaker renewal failed" >"$OUT/lock-lost"; break; }
    fi
    # Never heartbeat in a drill. A failure ends the run, leaving the device timer as fallback.
    if [[ -n $AB && -z ${AB_DRILL:-} ]]; then
      sampled=$(Q_TIMEOUT_S=30 q 'date +%s' 2>/dev/null) || { echo "heartbeat sample failed $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
      [[ $sampled =~ ^[0-9]{1,12}$ ]] || { echo "heartbeat sample invalid $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
      # Sampling can block too. Only a sample received while the runner exists may renew its lease.
      kill -0 $$ 2>/dev/null || { echo "runner $$ gone after sample $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
      heartbeat_sh "$sampled" | Q_TIMEOUT_S=30 q 'sudo -n sh -s' >/dev/null 2>&1 || { echo "heartbeat failed $(date +%H:%M:%S)" >"$OUT/lock-lost"; break; }
    fi
    (( SECONDS - t0 > RUN_CAP_MIN * 60 )) && { echo "RUN_CAP_MIN $RUN_CAP_MIN passed" >"$OUT/lock-lost"; break; }
  done; p=$(cat "$OUT/py.pid" 2>/dev/null); [[ -n $p ]] && { pkill -TERM -P "$p"; kill -TERM "$p"; } 2>/dev/null ) &
RENEWER=$!
rc_res() { case $1 in 2) echo "VOID: run.py rc 2 (EARSHOT-FAIL: the lamp did not hear this Mac)";; 3) echo "VOID: run.py rc 3 (a reminder or timer due within 60 min)";;
  5) echo "VOID: run.py rc 5 (PLAY-FAIL: a line did not play on the lamp's Mac)";; 4) echo "VOID: run.py rc 4 (not quiet for 40 min)";; *) echo "${RES:-VOID: run.py rc $1}";; esac; }
if [[ -n $AB && -n ${AB_DRILL:-} ]]; then   # ---- AB_DRILL=1: the dead-man fires for real, no block runs
  n0=$(drill_sh | q 'sudo -n bash -s' 2>&1 | sed -n 's/^DRILL-LINES \([0-9]*\)$/\1/p'); n0=${n0:-0}
  ab_stage || exit 1; t0=$(date +%T); log "drill: staged at $t0, the dead-man set $DM_MIN min ahead; no block runs"
  # (an if, not ?: : bash evaluates both arms, and an arithmetic error would leave this branch for the run below)
  dp=$DRILL_POLL_S; tries=3; if [[ $dp != 0 ]]; then tries=$(( (DM_MIN * 60 + 120) / dp )); fi
  x=; for ((i = 0; i < tries; i++)); do
    [[ -n $STOPREQ ]] && exit 1
    x=$(drill_sh | q 'sudo -n bash -s' 2>&1)
    [[ $x == *DRILL-READ* && $x != *DRILL-SD-THERE* && $x != *"DRILL-TIMER active"* && $x == *"DRILL-LINES $((n0 + 1))"* ]] && break
    x=; sleep "$dp"; done
  log "drill: $(tr '\n' ';' <<<"${x:-$(drill_sh | q 'sudo -n bash -s' 2>&1)}")"
  if [[ -n $x ]]; then ab_wait A drill && RES="DONE: DRILL the dead-man fired by itself (staged $t0, $DM_MIN min) and put the lamp back: $AB_UNITS as found" \
      || RES="VOID: DRILL the dead-man fired, but the units are not as found: $AB_MISS"
  else RES="VOID: DRILL the dead-man did not put the lamp back within $DM_MIN min + 2 min (staged $t0)"; fi
  exit 0
fi
# A drill never reaches a run, whatever went wrong above (an error inside the branch leaves it): finish puts back.
[[ -n ${AB_DRILL:-} ]] && { RES="${RES:-VOID: DRILL left its branch with no verdict}"; exit 1; }
if [[ -n $AB ]]; then   # ---- AB=1: stage once, then A, B, A, B ... each a run.py block; the put-back is finish's
  ab_stage || exit 1
  B_SW="+ #$AB_PR ${AB_HEAD:0:10}: $(printf '%s; ' "${AB_B[@]}" | sed 's/ [0-9a-f]\{64\}/ artifact binary/g; s/; $//')"
  # #10173 (the PM's c7627503646 point 4): each pair's arm order is drawn at random (AB_ORDER=AB or BA fixes it), so
  # a drift within the session (the room, the lamp's own state, the hour) is not always B's; each draw is logged.
  [[ -z ${AB_ORDER:-} || $AB_ORDER == AB || $AB_ORDER == BA ]] || { RES="REFUSED: AB_ORDER is AB or BA, not '$AB_ORDER'"; exit 64; }
  for ((p = 1; p <= PAIRS; p++)); do
    ord=${AB_ORDER:-$( (( $(od -An -N1 -tu1 /dev/urandom) % 2 )) && echo BA || echo AB)}
    log "pair $p: order ${ord:0:1} then ${ord:1:1}"; echo "pair $p $ord" >>"$OUT/order.txt"
    for a in ${ord:0:1} ${ord:1:1}; do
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
    if [[ $SPEAKER_OWNER == 1 ]]; then
      v=$(ownerctl check "$SROOT" "$SGEN") || v=INCOMPLETE
      [[ $v == ACTIVE ]] || { RES="VOID: speaker owner inactive in block $a$p"; exit 1; }
    fi
    v=$(macvol get)
    [[ $v == "STATE $MACVOL false" ]] || { RES="VOID: speaker Mac settings changed in block $a$p ($v)"; exit 1; }
    va=$(spk); [[ $va == "$vb" ]] || { echo "block $a$p: $vb-> $va" >"$OUT/speaker-moved"
      RES="VOID: the speaker moved in block $a$p ($vb-> $va): the bedtime cap or a person, this pair does not count"; exit 1; }; done; done
  python3 -B -I "$HERE/ab_report.py" "$OUT/blocks" >"$OUT/ab-report.txt" 2>&1; RC=$?
  # Reviewer 3's note (c7640407737): every pair drawn in one order cannot tell the order from the arm, so it is said.
  ONE_ORDER=; [[ $PAIRS -gt 1 && $(cut -d' ' -f3 "$OUT/order.txt" | sort -u | grep -c .) == 1 ]] && ONE_ORDER="; every pair drew $(cut -d' ' -f3 "$OUT/order.txt" | head -n 1): the order is not told apart from the arm"
  RES="$([[ $RC == 0 ]] && echo DONE || echo VOID): AB scored, $PAIRS pairs, rc $RC ($OUT/ab-report.txt: $(grep '^compare' "$OUT/ab-report.txt" | cut -c1-200))$ONE_ORDER"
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
