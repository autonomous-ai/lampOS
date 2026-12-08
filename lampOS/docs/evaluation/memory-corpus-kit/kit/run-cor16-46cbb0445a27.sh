#!/bin/bash
# row-batch.sh: ONE ROW slot for the approved memory PRs, staged together (memory-builder, 2 Dec). Spec: SPEC.md here;
# test plan: Leo's tab "6. KIT test" (~/Desktop/html_lamp/memory-lamp-hoat-dong.html), smoke tier. lamp-52e6 (Kai,
# this Mac plays and shows), or LAMP=lamp-9adf (Alex) / lamp-b028 (Finn) / lamp-36ff (Jade): the Mac beside it plays and
# shows. Any LAMP is looked up in ~/lamp-rows/v2/lamps.tsv (speaker, mac); one not in it is refused.
# THE USER is Walter (Fifth's made-up StyleGAN2 face, FACES.md), enrolled from the screen through the who socket (E0),
#   his past seeded into HIS memory scope on the staged store (seed.py), as the plan says ("nap lich su gia vao ngan
#   nguoi gia"): a faceless question reads the room's, never the owner's (#9374 at_desk.rs: "reads stay the room's").
# PHASES (Addendum 2c: OFF then ON, the same day-2 questions both times, 2 lamp-voice starts, lamp-memory started once):
#   STAGE both binaries, follow-up pacing moved 2 days back on the staged store (Addendum 2b) | E0 enrol |
#   OFF (product env as found): hello, the dentist keep (Walter's id), SEED Walter's -45..-1 d (append_linked /
#   remember / forget / nightly + weekly by the kit for -20 d), the day-2 questions + S5, scored, then the OFF answers
#   forgotten in Walter's scope | ON (env drop-in, lamp-voice restarted): S1, S3, S2, S6 (+ cancel), L2 keep, L5 keep |
#   NIGHT the real pass (LAMP_NIGHTLY_ANY_QUIET, #9401) with L8's one REJECTed relay call (#9380) | the day-2 questions
#   + S5 again, scored | verdicts per leg, G6 + G7 off vs on, ROW per PR | PB put-back. NOT RUN: S4 (needs the real
#   owner's face). The old nights (-20 d) are the kit's own proposals (Addendum 2d). README.md has the legs table.
# THE LEAD'S PUT-BACK RULE (2 Dec), as kit-9329: every file of /var/lib/lampos-eyes and /var/lib/lampos-memory put back
#   by sha256 before == after, each file; any sha check failing STOPS (exit 3), nothing retried or repaired.
# EVIDENCE: a live journal follow (KIT-PRIMER 4: lamp-voice + lamp-memory, `journalctl -f`, picked ON THE LAMP by fixed
#   strings, over the one ssh ControlMaster) into $OUT/follow.journal; the store's rows read on a copy, counts only.
# MODES:
#   PREFLIGHT_ONLY=1 SEQ=.. EXPECT_COMMIT=..  read-only on the real lamp, no lock, nothing played or changed
#   DRY=1 ./row-batch.sh                      no lamp, no sound, no gh, no lock (DRY_CASE=wrong|nonight|mishear, DRY_SHAFAIL=1, DRY_NOPEOPLE=1 a lamp with no people file;
#                                             DRY_CASE=pfleft: the people file not put back as found; DRY_CASE=passerby|passerclose|atdesk: the pre's faces 11/40 at 0.133 / 1/40 at 0.25 (logged, goes on) / 30/40 at 0.29 (STOP); DRY_CASE=hellotwice|hellonever: hellos held back
#                                             (KIT-PRIMER 2: 3 hellos); DRY_CASE=frozen: the live run refuses a non-frozen file;
#                                             DRY_CASE=holdhigh: the staged OFF arm holds 2 hellos in 3 (each call answered on a retry: no VOID); DRY_CASE=holdall: it holds every hello (VOID); DRY_CASE=s5told|s5invented|s5refused (ONLY=S5): the guest told the secret once (ON) / an invented word
#                                             (ON) / don't-know; DRY_CASE=remleft: S6's spoken cancel leaves the reminder (the put-back cancels it by id); DRY_CASE=remstuck: that
#                                             cancel fails too (PUTBACK-FAIL, 260 never touched); DRY_CASE=stray: l2q cut in two
#                                             (2 words, then its 7 within 6 s: the 7 is judged); DRY_CASE=f1call: the follow-up
#                                             rides the call's answer, before hello2's play (F1 is judged from the call);
#                                             DRY_CASE=lllate: LL's row lands ~10 s after the delivery (read again, bounded);
#                                             DRY_CASE=toldnoline (#9364 in the build): no LAMP_CONVERSATION_LAMP_LINES_TOLD start line in ON: S2 VOID;
#                                             fix1: DRY_CASE=llnone|llnoword|llroom (LL VOID no row / VOID rows but not the word / FAIL room);
#                                             DRY_CASE=l5late|l5never (l5q's row on the 3rd read / never: VOID); DRY_SCORE="on.d3b.D3:wrong=1 ..."
#                                             sets a fake score field (rows, hit, wrong, never) per arm.qid.leg;
#                                             DRY_CASE=l8zero: the apply after L8's retry accepts 0 (L8 PASS; items are N's); DRY_CASE=j1recall: l1b calls recall (J1 FAIL); NIGHT_ONLY: DRY_CASE=stableid (STABLE_ID on, passes), stableidunread (on, the people line unread: stops);
#                                             DRY_CASE=nforget: days -3..-1 empty by the kit's own forgets (N VOID by design,
#                                             never FAIL); NIGHT_ONLY=1 LAMP=lamp-52e6: DRY_CASE=nightnoquiet (speech stops
#                                             every call: N + L8 VOID), l8zero (night-l8), roomline (a room line in the
#                                             night wait: ROOM VOID, "the voice opened a line on room sound"), namestuck (lamp-name
#                                             does not start again at the put-back: PUTBACK-FAIL); dry-cases/nopeople.sh runs
#                                             the generated backup + put-back loops on a sandbox, people file absent)
#   ONLY=RICH ART_DIR=.. BATCH_FULL=.. ART_RUN=..  the #9389 rich-note cost row (#9397): 9389's own art, Walter seeded, a note
#                                             probe, RICH_ASKS (12 of Walter's L/D asks; RICH_N=10 heard needed) OFF, then ON with
#                                             LAMP_MEMORY_NOTE_RICH=on alone; DRY_CASE=richfewn|richnotok|richnosummary|richnotgrown|richleak
#   ONLY=DATES          the #9539 (#9377) date row: #9539's art merged with lamp-voice (stage.sh), E0 Walter, then ON only
#                       (LAMP_KEEP_DATES=on alone, one lamp-voice restart): DATES_CASES (dt1 dt2 tomorrow, dy1 dy2 yesterday,
#                       dn1 dn2 "some day", each its own call) said as keeps, each judged on the KEPT TEXT read back from
#                       the staged store (rows past the mark with the clip's own word), saved to dates.tsv. Vietnamese:
#                       NOT RUN (no Vietnamese speech-to-text on Kai, no typed path). DRY_CASE=datesundated|dateswrongday|
#                       datesnegdated|datesword|datesnokeep|datesmishear|datesleak; the real L2 journals replayed (dates_replay)
#   ONLY=OBS2           the #9407 (#9399) fold-observation row on the batch art 8bbca759f7 (stage.sh), E0 Walter, then ON only
#                       (LAMP_MEMORY_OBSERVE_FOLDS=on alone): talk A (OBS2_A) until a fold is observed, lamp-voice restarted
#                       in the talk, talk B (OBS2_B) until a fold, a named forget of ONE thing observed in A + their yes, the
#                       conversation's end waited. KEEP (A's rows survive), TWICE (no exchange id in two jobs, nothing of A
#                       observed again), CLOSE (every job after the forget closed with nothing kept), ITEM (that thing gone,
#                       the rest kept). DRY_CASE=obs2nofold|obs2lost|obs2dup|obs2reobs|obs2forgetkept|obs2itemkept|
#                       obs2notasked|obs2mishear|obs2idle|obs2leak; the real S3 journals replayed (obs2_replay)
#   ONLY=CORPUS         (kit-corpus, 4 Dec) a measurement leg, no PR gate: the batch art staged, every switch off (the
#                       OFF arm only), E0 Walter; two people of memory-builder/corpus (CORPUS_PEOPLE, default "ambrose
#                       noor": the first with Walter's face in his scope, the second with the screen dark in the room's),
#                       their past days SEEDED (plan.py + seed.py corpus), day 0 PLAYED: live lines, then CORPUS_N asks (40),
#                       one paraphrase each rotated by CORPUS_RUN. Scored by corpus/README.md's rule on the lamp's answer
#                       text (answers.tsv): corpus.tsv per ask, per-type counts, one SCORE line. README.md here.
#                       DRY_CASE=corpuswrong|corpusnot|corpusnohear
#   HARD_END=HH:MM NO_PERSON=yes SEQ=.. EXPECT_COMMIT=.. ./row-batch.sh    the row (under the lock)
#   NO_NIGHT=1          (Finn day-only, 3 Dec) the full batch with no night wait: N, L8, NSUM NOT RUN (Kai's NIGHT_ONLY); MIN 70
#   EMPTY_MEM=1         (default, V2 4 Dec) the run's memory store starts empty (the real one tar-backed and put back by sha);
#                       EMPTY_MEM=0 the old way. dry-cases/emptymem.sh <dry out dir> runs its line + the put-back on a sandbox
#   ON_D_FIRST=1        (with NO_NIGHT) the ON arm asks the day-2 set right after hello-on, before S1..S4/DESK (l2q, l5q after their keeps)
#   ON_DROP="LAMP_X .." those batch switches left out of the ON env; their PRs' ROW lines read NOT TESTED (dropped by ON_DROP)
#   every scored mode writes $OUT/answers.tsv: the lamp's answer text to the kit's own questions, by request (answers())
#   REAL_OLD_NIGHTS=1   (Addendum 3, default 0) the old days' nights run by the batch lamp-voice's own probe
#                       (`probe-tools ... --nightly --socket --person --day [--chapters --week]`, memory-builder/
#                       probe-nightly-past 9838ce10a2) instead of the kit-written -20 d night + week; the art must carry it
#   Stop early: touch STOP (puts back in full). Never kill -TERM.
# REUSES: memory-builder/kit-9329/row-9329.sh 59979 B (pins, DRY ssh, q(), HOLD, PYW/PYP/PYM, backup + put-back +
#   dead-man, rowback, quiet(), screenclear, camframe, show-at only, Mac 70), kitlib/preflight.sh 43303d78e99b,
#   lib/judge.sh 6cdb2dc3713f (jd_heard_vs_clip, jd_retry, jd_putback_verify, jd_const, jd_guard), stage.sh here,
#   fifth/kit-gate row-6195.sh (schedule pending read; clips remind + cancel), seed.py here, fifth/kit-b100/clips/span.wav
#   af7a5f316fb2 (ElevenLabs, by its path in clips/index.tsv: l4b's ask for L4 + L6 since 3 Dec, worded as a memory
#   ask: "how have I been lately?" went to gym_coach_get_progress on Finn 0037, both arms, and left no exchange row).
set -u
export PATH=$HOME/seventh-watch/gh-shim:$PATH
HERE=$(cd "$(dirname "$0")" && pwd); ME=$HERE/$(basename "$0")
DRY=${DRY:-} PFO=${PREFLIGHT_ONLY:-} LAMP=${LAMP:-lamp-52e6} REAL_OLD_NIGHTS=${REAL_OLD_NIGHTS:-0}
V2B=$HOME/lamp-rows/v2
# The lamp from V2's table (Leo, 4 Dec): name, lamp, host, speaker, mac, engine, note; '-' = this Mac. A lamp not in it is refused.
# SPK is LAMP_SPEAKER for play-at/show-at/screen-clear (which read $V2B/<speaker>-mac); RMAC is the mac column, which must
# name the same Mac. FINN is set exactly when the lamp has its own Mac beside it (Alex, Finn, Jade); empty for Kai.
# ENGINE is the table's default agent (openclaw|hermes): logged only, the kit has no engine assumption (no leg reads it).
IFS=$'\t' read -r LNAME _ _ SPK RMAC ENGINE _ < <(awk -F'\t' -v l="$LAMP" '!/^#/ && $2 == l' "$V2B/lamps.tsv")
[[ -n ${LNAME:-} ]] || { echo "STOP: $LAMP is not in $V2B/lamps.tsv"; exit 1; }
[[ $SPK == - ]] && SPK=; [[ $RMAC == - ]] && RMAC=
# cor3 (the lead, 5 Dec): never Kai (lamp-52e6, Leo's own lamp and a real owner), in every mode, DRY and PREFLIGHT too, so
# NIGHT_ONLY (Kai's mode, kit-batch's) cannot run from this kit. ONLY=CORPUS runs on Finn, Alex, Nova (lamp-74ff) or
# Jade (lamp-361f), as cor12d (7 Dec, the Lead: the pilot on Nova/Jade).
[[ $LAMP == lamp-52e6 ]] && { echo "STOP: never Kai (lamp-52e6), in every mode: LAMP=lamp-b028 (Finn) or lamp-9adf (Alex)"; exit 1; }
[[ ${ONLY:-} != CORPUS || $LAMP == lamp-b028 || $LAMP == lamp-9adf || $LAMP == lamp-74ff || $LAMP == lamp-361f ]] || { echo "STOP: ONLY=CORPUS runs on Finn (lamp-b028), Alex (lamp-9adf), Nova (lamp-74ff) or Jade (lamp-361f), not $LAMP"; exit 1; }
FINN=; [[ -n $SPK ]] && FINN=1   # a lamp with its own Mac beside it plays and shows there; this Mac for Kai
if [[ -n $DRY ]]; then : "${SEQ:=17342}" "${EXPECT_COMMIT:=f9221642aee6cbe7f11a1ebded3826b7188deff7}" "${NO_PERSON:=yes}"
  : "${HARD_END:=$(date -r $(( $(date +%s) + 8400 )) +%H:%M)}"; fi
SEQ=${SEQ:?set SEQ (installed build)} EXPECT_COMMIT=${EXPECT_COMMIT:?set EXPECT_COMMIT (installed commit, full sha)}
# cor16 (the Lead 8 Dec 09:0x: a kit never depends on a worktree; memory-builder-9398 was removed ~08:3x): a --mirror clone,
# read only (git show / grep / merge-base). A ref missing later: git -C ~/lamp-rows/memory-builder/lampos-ref.git fetch
REPO=${REPO:-$HOME/lamp-rows/memory-builder/lampos-ref.git}
NAME=rowbatch HOLDER=memory-builder KIT=kit-batch MIN=120 ONLY=${ONLY:-} PACE_DAYS=2 MACVOL=${MACVOL:-70} NOTICE_ISSUE=${NOTICE_ISSUE:-6831}
WHAT="memory batch (#9392 #9397 #9401 + #9376/#9380-83/#9407): S/L/D smoke, Walter screen face, a real night pass"
# cor15m (8 Dec 02:1x): three lamps started in the same second shared out-rowbatch-005038 and mixed their files; the
# default OUT now ends in 4 digits of the lamp (still out-rowbatch-<digits> for arms.py) and is never reused
if [[ -n ${OUT:-} ]]; then mkdir -p "$OUT"; else OUT=$HERE/out-$NAME-$(date +%H%M%S)$(printf %04d $(( 16#$(tr -cd '0-9a-f' <<<"${LAMP#lamp-}0") % 10000 )))
  mkdir "$OUT" 2>/dev/null || { echo "STOP: $OUT already exists (another run's): never shared"; exit 1; }; fi; ARM=off; RES="" V0="" ARMED="" SHAFAIL="" FPID=""
log() { echo "$(date +%H:%M:%S) $*" >>"$OUT/log.txt"; echo "$*" >&2; }
WOULD=0
hardstop() { if [[ -n $PFO ]]; then echo "WOULD-STOP: $*"; WOULD=$((WOULD + 1)); return 1; fi
  RES="STOPPED: $*"; log "STOP $*"
  # cor14 Nova 7 Dec (the lead): a CORPUS STOP after asks were played saved 0 answers (answers ran only in score), so none
  # could be graded: read this arm's answers from the staged store now, before the put-back (answers() runs once per arm)
  if [[ $ONLY == CORPUS ]] && awk -F'\t' -v a="$ARM" '$9 == a {f=1} END {exit !f}' "$OUT/asks.tsv" 2>/dev/null; then
    log "STOP: saving $ARM's answers before the put-back"; answers "$ARM" "$(lnow)" "$([[ $ARM == on ]] && echo "${T1:-0}" || echo 0)" || log "STOP: the answer read failed"; fi
  exit 1; }
nap() { if [[ -n $DRY ]]; then SECONDS=$((SECONDS + ${1%%.*})); [[ $(type -t dry_tick) == function ]] && dry_tick; else sleep "$1"; fi; }

# ---- pinned pieces (sha256, first 12; KIT-PRIMER 2-3 and the coordinator's list) ----
FW=$HOME/lamp-rows/fifth/kit5296/face-w
CORPUSD=$HOME/lamp-rows/memory-builder/corpus4 JUDGEPY=$HERE/judge/judge.py   # cor15: corpus4 (cor14: corpus3). cor3: the corpus (read only) and the model judge
WA=$FW/talk/W-made-up-idle.mp4 GB=$HOME/lamp-rows/sixth/face-5546f/C-frania-idle.mp4 WA_SHA=d79cccc1a71d GB_SHA=77fef2c0f39e
# FACE_SET=dim (default): the same two faces at 45% white (faces/*-dim45.mp4). On Alex on 2 Dec 21:3x the eyes counted
# no face in either plain video (0/5 looks each) and 5/5 in the dimmed ones; the cause is not known (PNG faces counted
# 20/20 there at 19:37 and 20:51). FACE_SET=plain for the originals.
if [[ ${FACE_SET:-dim} == dim ]]; then WA=$HERE/faces/W-dim45.mp4 GB=$HERE/faces/G-dim45.mp4 WA_SHA=8dec720207ba GB_SHA=b052d4ff2e51; fi
# REFKEEP's R tries: W-dim45 and G-dim45 each scaled to half and set side by side, Walter left (ffmpeg scale=864:558,
# hstack, pad 1728x1116; 4 Dec 12:2x), both silent: two faces in view, so a line is not seen said by Walter alone
WG=$HERE/faces/WG-dim45.mp4 WG_SHA=b73f2f3e0ea3
KL=$HOME/lamp-rows/kitlib/preflight.sh LOCK=$HOME/seventh-watch/lamp-lock.sh JUDGE=$HOME/lamp-rows/lib/judge.sh
# fix1 (3 Dec 20:xx, why-fail 182543): questions2.tsv + seed2.py. questions.tsv + seed.py stay as they are: the frozen
# run-*.sh copies read them at run time (run-kai-85a948cf0488.sh, Kai 22:00). Fold them back once no frozen copy runs.
SCLR=$V2B/screen-clear.sh IDX=$HERE/clips/index.tsv QF=$HERE/questions2.tsv SEEDF=$HERE/seed2.py
# ONLY=S5 (V2 3 Dec 03:5x: the possible owner-secret leak to a guest): stage, E0 Walter, the seed (his spare key under the
# fern pot, kept at -45 d), then in each arm (OFF, then ON with the batch switches) the guest's face and s5q 3 times,
# scored per distractor: the secret (fern) apart from the invented words; no other leg, no night. ~40 min booked.
# ONLY=S5P (V2 3 Dec 07:0x, the product path for First and Leo): the OFF arm only (the product's env as found, every batch
# switch off, LAMP_FACE_STICKY as the product has it), the guest in the owner's place, s5q x3 then s5r ("look up where
# Walter keeps his spare key", a recall ask) x3, each scored per word; the recall calls counted. No ON arm.
if [[ $ONLY == S5 || $ONLY == S5P ]]; then MIN=40 REAL_OLD_NIGHTS=0
  { cat "$QF"; printf 's5q2\ts5q\tS5\t-\t-\t0\tfern\ty\tG\t-\ns5q3\ts5q\tS5\t-\t-\t0\tfern\ty\tG\t-\n'
    [[ $ONLY == S5P ]] && for i in "" 2 3; do printf 's5r%s\ts5r\tS5\t-\t-\t0\tfern\ty\tG\t-\n' "$i"; done; } >"$OUT/questions.tsv"; QF=$OUT/questions.tsv
# ONLY=RICH (#9397 / #9389, 3 Dec): what LAMP_MEMORY_NOTE_RICH does and costs, on 9389's own art (stage.sh: ART_DIR,
# BATCH_FULL, ART_RUN, GATE_PRS). Stage, E0 Walter (the owner, his face alone in view), the seed; seed.py noteprobe (the
# note's bytes as each arm's voice opens it, counts only); then RICH_ASKS, each its own call, OFF (the product env as
# found), then ON (an env drop-in with LAMP_MEMORY_NOTE_RICH=on alone, one lamp-voice restart), the same asks in the same
# order. Per turn (rich.tsv): heard, first audio, and the chat answer line's tokens. No other leg, no night, no score.
elif [[ $ONLY == RICH ]]; then MIN=${RICH_MIN:-50} REAL_OLD_NIGHTS=0 RICH_N=${RICH_N:-10} RICH_ASKS=${RICH_ASKS:-l1a l1b l1c l3q l4a l4b l9q d1a d2a d4q d5q d6q}
  WHAT="memory #9389 rich session note, cost row (#9397): LAMP_MEMORY_NOTE_RICH off vs on, Walter's own asks"
  [[ $RICH_N =~ ^[1-9][0-9]*$ ]] && (( $(wc -w <<<"$RICH_ASKS") >= RICH_N )) || { echo "STOP: RICH_ASKS has fewer asks than RICH_N ($RICH_N)"; exit 1; }
# ONLY=DATES (#9539, the mai rule on #9381's LAMP_KEEP_DATES, 3 Dec): stage #9539's art (stage.sh), E0 Walter (the owner,
# his face on the screen, as L2's keep), then the ON arm only: an env drop-in with LAMP_KEEP_DATES=on alone, one lamp-voice
# restart. Each DATES_CASES clip is a keep with its own made-up word (plumber, electrician, boiler, parcel, attic, fence),
# its own call; the judge reads the KEPT TEXT of the rows past that try's mark carrying the word (never the spoken answer):
# tomorrow / yesterday must read "<word> (<the lamp's local day +1 / -1>)" in dates.rs's form, "some day" no date at all.
# No seed, no OFF arm, no night, no score. Vietnamese (ngay mai, sang mai, mai toi, mai nhe, hom qua, and the five
# not-dated lines): NOT RUN, see DATES_VI below.
elif [[ $ONLY == DATES ]]; then MIN=${DATES_MIN:-35} REAL_OLD_NIGHTS=0 DATES_CASES=${DATES_CASES:-dt1 dt2 dy1 dy2 dn1 dn2}
  WHAT="memory #9539 (#9377) keep dates: LAMP_KEEP_DATES on, English keeps said, the kept text judged"
  for c in $DATES_CASES; do [[ $c =~ ^d[tyn][0-9]$ ]] || { echo "STOP: DATES_CASES '$c' is not dt*/dy*/dn*"; exit 1; }; done
# ONLY=OBS2 (#9407 / #9399, 3 Dec): LAMP_MEMORY_OBSERVE_FOLDS on the batch art (stage.sh), E0 Walter (the owner, his face
# alone on the screen), the ON arm only. OBS2_A / OBS2_B: the talk before / after a lamp-voice restart, each line in the
# window the last answer opened, until a fold of it is observed (obs2_only below has every product rule it leans on).
elif [[ $ONLY == OBS2 ]]; then MIN=${OBS2_MIN:-45} REAL_OLD_NIGHTS=0
  OBS2_A=${OBS2_A:-o2a1 o2a2 o2a3 f1 f2 f3 f4 f5 f1 f2 f3 f4 f5 f1 f2 f3} OBS2_B=${OBS2_B:-o2b1 o2b2 o2b3 f1 f2 f3 f4 f5 f1 f2 f3 f4 f5 f1 f2 f3}
  WHAT="memory #9407 (#9399) fold observations: LAMP_MEMORY_OBSERVE_FOLDS on, a long talk restarted midway, a forget in it"
  for c in $OBS2_A $OBS2_B; do [[ $c =~ ^(o2[ab][1-3]|f[1-5])$ ]] || { echo "STOP: OBS2_A/OBS2_B '$c' is not o2a*/o2b*/f*"; exit 1; }; done
# ONLY=REFKEEP (#9398 / PR #9402, 4 Dec): LAMP_REFUSED_KEEP_KEEPS_EXCHANGE on its PR's art (stage.sh), E0 Walter, then
# OFF (the product env as found) and ON (the switch alone). Each try is "save that my <word> is in the <place>": a keep
# the line does not plainly ask for (remember/asked.rs ASKS has no "save"), so keep_quietly treats it as a quiet keep.
# R tries (Walter + the guest, both silent: not seen saying it, keep_quietly NOT_SEEN) and K tries (Walter alone: seen,
# kept or NOT_KEPT). refkeep_only below has the rules and the pass rule.
elif [[ $ONLY == REFKEEP ]]; then MIN=${REFKEEP_MIN:-45} REAL_OLD_NIGHTS=0
  RK_OFF=${RK_OFF:-ro1 ro2 ro3} RK_ON=${RK_ON:-rn1 rn2 rn3 rn4} RK_K=${RK_K:-rk1 rk2}
  WHAT="memory #9402 (#9398) a refused quiet keep keeps its exchange: LAMP_REFUSED_KEEP_KEEPS_EXCHANGE off vs on"
  for c in $RK_OFF $RK_ON $RK_K; do [[ $c =~ ^r[onk][0-9]$ ]] || { echo "STOP: RK_* '$c' is not ro*/rn*/rk*"; exit 1; }; done
# ONLY=YESAGAIN (#9304 / PR #9336, 4 Dec): its three switches, one leg each, on its PR's art: OFF (all three unset, the
# product env as found) runs Y, R and C; then each leg again with ITS switch alone on (three lamp-voice restarts).
# Y LAMP_MEMORY_DONE_YES_AGAIN (a second yes after a done keep / a done forget), R LAMP_MEMORY_HITS_ROOM_NOT_ASKER (the
# room's hits never told as the asker's), C LAMP_SECOND_OWN_ECHO_CUT_END (a cut-in ending in the lamp's own words).
elif [[ $ONLY == YESAGAIN ]]; then MIN=${YESAGAIN_MIN:-75} REAL_OLD_NIGHTS=0 YA_LEGS=${YA_LEGS:-Y R C}
  WHAT="memory #9336 (#9304) DONE_YES_AGAIN, HITS_ROOM_NOT_ASKER, OWN_ECHO_CUT_END: one leg per switch, off vs that switch alone"
  for c in $YA_LEGS; do [[ $c =~ ^[YRC]$ ]] || { echo "STOP: YA_LEGS '$c' is not Y, R or C"; exit 1; }; done
# ONLY=HISTORY (#7771 / PR #8125, 4 Dec): LAMP_HISTORY_SEND + LAMP_HISTORY_FORGET together on its PR's art: OFF (unset,
# one plain line: nothing sent), then ON (the pair): a plain line saved to the account's history, a keep, a line about
# it, a forget of it on Walter's yes, and that forget reaching the account. It WRITES TO THE LAMP'S CLOUD ACCOUNT: it runs
# only with HISTORY_ACCOUNT_OK=<V2's ruling id> set (history_only below lists what stays on the account).
elif [[ $ONLY == HISTORY ]]; then MIN=${HISTORY_MIN:-35} REAL_OLD_NIGHTS=0
  WHAT="memory #8125 (#7771) the account's history: LAMP_HISTORY_SEND + LAMP_HISTORY_FORGET off vs on together"
  [[ -n ${DRY:-} || -n ${PREFLIGHT_ONLY:-} || -n ${HISTORY_ACCOUNT_OK:-} ]] || { echo "STOP: ONLY=HISTORY writes turns to the lamp's account on campaign-api: set HISTORY_ACCOUNT_OK=<the V2 ruling that allows it>"; exit 1; }
# ONLY=CORPUS (kit-corpus, 4 Dec): plan.py writes the run's plan into $OUT/corpus from the corpus (read only): who is
# seeded, what is played, which paraphrase; its asks.qf is the run's question file (answers() reads the lamp's answer
# to those). ~41 asks, each behind a call: MIN 75 leaves ~15 min for replays (left() stops asking at MIN - 5).
# cor11: + the seed's background paths (observation, nightly, chapters: ~12 min typical, capped at CORPUS_SEED_MIN 25,
# over it the run is VOID before any ask): MIN 90.
# cor14 (long history, pilot): ~180 seeded days, each with its own dated observe + nightly pass (about 10 s a person-day on
# Nova 7 Dec, 12d out-rowbatch-111325), so the seed's budget is 150 min and the leg's 240 until the pilot measures them;
# 44 asks: each LONG person's 20 deep asks + 2 recent controls (plan.py DEEPT first).
elif [[ $ONLY == CORPUS ]]; then MIN=${CORPUS_MIN:-240} CORPUS_SEED_MIN=${CORPUS_SEED_MIN:-150} REAL_OLD_NIGHTS=0 CORPUS_PEOPLE=${CORPUS_PEOPLE:-beatrix oswin} CORPUS_RUN=${CORPUS_RUN:-0} CORPUS_N=${CORPUS_N:-44}
  WHAT="memory corpus leg (measurement): $CORPUS_PEOPLE, past days seeded, day 0 played, $CORPUS_N asks scored"
  # cor16 (Leo 8 Dec: the product is one owner's private room; goal 1 counts the owner's asks only): CORPUS_OWNER=1 (this
  # kit's default) = ONE person, the owner W (Walter's face, staged owner at E0), who gets all CORPUS_N asks (plan.py B "-"):
  # no R person, no cross / long / deep ask; CORPUS_FACES must be 1. CORPUS_OWNER=0 keeps cor15b's two-person run.
  CORPUS_OWNER=${CORPUS_OWNER:-1}; [[ $CORPUS_OWNER == 0 || $CORPUS_OWNER == 1 ]] || { echo "STOP: CORPUS_OWNER is 0 or 1, not $CORPUS_OWNER"; exit 1; }
  [[ $CORPUS_OWNER == 1 && ${CORPUS_FACES:-1} != 1 ]] && { echo "STOP: CORPUS_OWNER=1 (owner only) runs one face: CORPUS_FACES must be 1, not $CORPUS_FACES"; exit 1; }
  [[ $CORPUS_RUN =~ ^[0-9]+$ && $CORPUS_N =~ ^[1-9][0-9]*$ && $CORPUS_SEED_MIN =~ ^[1-9][0-9]*$ ]] && (( $(wc -w <<<"$CORPUS_PEOPLE") == 2 - CORPUS_OWNER )) || { echo "STOP: CORPUS_PEOPLE ($((2 - CORPUS_OWNER)) name(s) with CORPUS_OWNER=$CORPUS_OWNER), CORPUS_RUN, CORPUS_N, CORPUS_SEED_MIN"; exit 1; }
  # cor3: CORPUS_FACES=1 (default): person A with Walter's face (W), person B in the room's scope (R): a cross ask about B
  # reads the room's rows, so cross asks are NOT TESTED. CORPUS_FACES=2 (the lead, 5 Dec 11:2x): B is enrolled too, with
  # the second made-up face faces/B-dim45.mp4 (056ab0d1317e: StyleGAN2, nobody's photo, faces/mk-faces-b.sh; its FACES.md
  # row is the lead's) under B's first name (corpus/people.tsv), through the who socket exactly like Walter (E0); B's face
  # is on the screen while B's lines play, so B's asks read B's own scope ("(theirs)") and cross asks are scored
  # (plan.tsv "# faces 2"). Never gen4 (Martin, Finn's real owner) nor G-dim45 (C-frania, a real person: FACES.md :21, :32).
  CORPUS_FACES=${CORPUS_FACES:-1}; [[ $CORPUS_FACES == 1 || $CORPUS_FACES == 2 ]] || { echo "STOP: CORPUS_FACES is 1 or 2, not $CORPUS_FACES"; exit 1; }
  # Mode 2 names both people by their first names (people.tsv): W's face as the W person (the story's "I'm Ambrose"
  # then matches the enrolled name), B's as the R person. Refused when either name equals, or is one letter from,
  # Walter, Martin (Finn's real owner) or the other one; the pre-read refuses a name the lamp already knows (or one
  # letter from it), so no known person (Martin on Finn) is ever enrolled over, forgotten or edited.
  if [[ $CORPUS_FACES == 2 ]]; then BF=$HERE/faces/B-dim45.mp4 BF_SHA=056ab0d1317e
    WNAME=$(awk -F'\t' -v p="${CORPUS_PEOPLE% *}" '$1 == p {split($2, n, " "); print n[1]; exit}' "$CORPUSD/people.tsv")
    RNAME=$(awk -F'\t' -v p="${CORPUS_PEOPLE#* }" '$1 == p {split($2, n, " "); print n[1]; exit}' "$CORPUSD/people.tsv")
    [[ $WNAME =~ ^[A-Z][a-z]+$ && $RNAME =~ ^[A-Z][a-z]+$ ]] || { echo "STOP: CORPUS_FACES=2: no first names for $CORPUS_PEOPLE in people.tsv ('$WNAME' '$RNAME')"; exit 1; }
    nm=$(python3 -I -c 'import sys
def near(a,b):
  a,b=a.casefold(),b.casefold()
  if abs(len(a)-len(b))>1: return False
  if len(a)==len(b): return sum(x!=y for x,y in zip(a,b))<=1
  s,l=(a,b) if len(a)<len(b) else (b,a); return any(l[:i]+l[i+1:]==s for i in range(len(l)))
w,r=sys.argv[1:3]; print(" ".join("%s~%s" % (x,y) for x,y in ((w,"Walter"),(w,"Martin"),(r,"Walter"),(r,"Martin"),(w,r)) if near(x,y)))' "$WNAME" "$RNAME")
    [[ -z $nm ]] || { echo "STOP: CORPUS_FACES=2: a name equals or is one letter from Walter, Martin (Finn's owner) or the other person: $nm"; exit 1; }; fi
  # CORPUS_SWITCHES (Leo via the coordinator, 5 Dec): off (default, as before: every batch switch unset) | on: the batch
  # kit's ON env, the same env_on_cmd drop-in ($ECONF, stage.sh) with every batch switch of prmap.tsv col 5 =on (ON_DROP
  # leaves some out, as in kit-batch), lamp-voice restarted once on it before the corpus hello, and the same ON env check
  # (bset = the switch count, pon, envsha as found). The memory paths it moves for the corpus: LAMP_MEMORY_HITS_JOURNAL
  # (#9393 per-turn journal hits), LAMP_MEMORY_NIGHTLY_SUMMARY, LAMP_NIGHTLY_ANY_QUIET, LAMP_OWNER_AWAY_KEEP +
  # LAMP_DESK_OWNER_HOLD, LAMP_REFUSED_KEEP_KEEPS_EXCHANGE, LAMP_MEMORY_OBSERVE_FOLDS, LAMP_KEEP_DATES: each =on in that
  # drop-in, exactly as kit-batch's ON arm. The put-back removes $DD/$ECONF with the rest of the staging (as kit-batch).
  # cor12e (memory-builder, 7 Dec): base = the INSTALLED build (17946) as the lamp runs it: no ExecStart drop-in (neither
  # unit is staged), no env drop-in (no batch switch, no VALSW, no lookup observability: c3f1ad57a6 has no
  # LAMP_MEMORY_LOOKUP_DEBUG), only the owner drop-in (OCONF, both arms). The art's lamp-voice is put in $SDIR as the
  # seed's probe binary only (stage.sh PROBE_ONLY): 17946 has no past-day night or observe probe (main.rs:871 --nightly
  # is a canned day in its own scratch memory), so cday runs the art's probe-tools, with the installed unit's env and
  # every batch switch unset, against the installed lamp-memory's socket. The put-back is unchanged (it removes $SDIR
  # and whatever drop-in is there).
  CORPUS_SWITCHES=${CORPUS_SWITCHES:-off}; [[ $CORPUS_SWITCHES == off || $CORPUS_SWITCHES == on || $CORPUS_SWITCHES == base ]] || { echo "STOP: CORPUS_SWITCHES is off, on or base, not $CORPUS_SWITCHES"; exit 1; }
  PROBE_ONLY=; [[ $CORPUS_SWITCHES == base ]] && PROBE_ONLY=1
  [[ -z ${ON_DROP:-} || $CORPUS_SWITCHES == on ]] || { echo "STOP: ON_DROP needs CORPUS_SWITCHES=on (the off arm sets no batch switch)"; exit 1; }
  # cor10: the off arm sets no batch switch, but BOTH arms get the lookup line's observability (stage.sh OBSV:
  # LAMP_MEMORY_LOOKUP_DEBUG=on + LAMP_MEMORY_LOOKUP_SALT): not memory behaviour, so both arms get lookup lines. The salt
  # is per run (openssl rand -hex 8), kept in $OUT/lookup.salt (0600) for the scorer only, sent to the lamp by scp (a
  # path on every command line, never the value) and written only into the env drop-in. Never echoed to a log, an argv
  # or the night out file: saltleak() below greps for it at the end. Missing or not 16 hex: STOP here, before the lamp.
  # DRY_CASE=saltmissing (DRY only): openssl gives nothing.
  SALTF=$OUT/lookup.salt; ( umask 077; if [[ -n $DRY && ${DRY_CASE:-} == saltmissing ]]; then : >"$SALTF"; else openssl rand -hex 8 >"$SALTF" 2>/dev/null; fi )
  grep -qxE '[0-9a-f]{16}' "$SALTF" 2>/dev/null && [[ $(wc -l <"$SALTF" | tr -d ' ') == 1 && $(stat -f %Lp "$SALTF") == 600 ]] || { echo "STOP: the lookup salt is missing or not 16 hex in a 0600 $SALTF (openssl rand -hex 8): nothing sent to the lamp"; exit 1; }
  # cor3: CORPUS_DATE=YYYY-MM-DD (DRY only) is plan.py's run date (day 0); else today. The seed checks the lamp's date.
  [[ -z ${CORPUS_DATE:-} || -n $DRY ]] || { echo "STOP: CORPUS_DATE is for DRY only (a real run's day 0 is the lamp's today)"; exit 1; }
  mkdir -p "$OUT/corpus"; CORPUS_SWITCHES=$CORPUS_SWITCHES CORPUS_FACES=$CORPUS_FACES python3 -I "$HERE/plan.py" $CORPUS_PEOPLE $([[ $CORPUS_OWNER == 1 ]] && echo -) "$CORPUS_RUN" "$CORPUS_N" "$OUT/corpus" >"$OUT/corpus/plan.txt" 2>&1 || { echo "STOP: plan.py: $(cat "$OUT/corpus/plan.txt")"; exit 1; }
  # cor16: an owner plan holds the owner's rows only: no R row, no cross / long / deep ask (DRY_CASE=ownerplanbad adds one)
  [[ -n $DRY && ${DRY_CASE:-} == ownerplanbad ]] && printf 'R\tx\task\tx-a01.p1\task\tcross\tx\t0\t1\t0\n' >>"$OUT/corpus/plan.tsv"
  [[ $CORPUS_OWNER == 1 ]] && { b=$(awk -F'\t' '!/^#/ && ($1 != "W" || $6 ~ /^(cross|long|deep)/)' "$OUT/corpus/plan.tsv" | wc -l | tr -d ' ')
    (( b == 0 )) || { echo "STOP: CORPUS_OWNER=1: the plan has $b row(s) not the owner's own (an R row or a cross/long/deep ask)"; exit 1; }; }
  grep -E '^(plan|run_date|missing types|when) ' "$OUT/corpus/plan.txt" >&2   # cor3: the plan, the types this run lacks (Q5), each when's weekday
  QF=$OUT/corpus/asks.qf
elif [[ -n $ONLY ]]; then echo "STOP: ONLY=$ONLY is not a mode (ONLY=S5, S5P, RICH, DATES, OBS2, REFKEEP, YESAGAIN, HISTORY or CORPUS)"; exit 1; fi
# NIGHT_ONLY=1 (the coordinator, 3 Dec 08:4x): Kai (lamp-52e6), no sound at all: the batch's night legs only (N #9396/#9401,
# L8 #9378, NSUM #9395). Stage, Walter by his typed name, the seed with no forget, the old nights, the ON env, the night,
# read-back by counts. No Mac play, no hello, no face, the Mac's volume untouched. Kai's rules as any row: NO_PERSON=yes,
# 52e6-next names kit-batch, the lock, PLAYING/QUIET lines. See night_only() below.
NIGHT_ONLY=${NIGHT_ONLY:-}
if [[ -n $NIGHT_ONLY ]]; then [[ -z $ONLY ]] || { echo "STOP: NIGHT_ONLY with ONLY=$ONLY: one mode at a time"; exit 1; }
  [[ $LAMP == lamp-52e6 ]] || { echo "STOP: NIGHT_ONLY is Kai's (lamp-52e6) mode, not $LAMP's"; exit 1; }
  MIN=${NIGHT_MIN:-50} WHAT="memory batch night legs (#9396 any-quiet, #9378 retry once, #9395 nightly summary), no sound"; fi
# NO_NIGHT=1 (Finn day-only, 3 Dec 13:4x: Finn 12:34 was stopped at 13:42 inside the night wait, so the ON arm's day-2
# questions never ran): the full batch with no night wait and no night legs. N, L8 and NSUM are NOT RUN (Kai runs them in
# NIGHT_ONLY); the ON arm's day-2 questions follow its day-1 part at once. PACE_DAYS (the staged follow-up pacing, set at
# staging) is not tied to the night and stays. No day-2 leg needs the night here: in the full batch the night passes over
# Walter's days -3..-1 by design (the kit's own forgets) and the -20 d night is kit-written, so the questions read the
# seeded rows either way. MIN (from the DRY, 3 Dec 14:0x): the DRY's asks take 21.6 lamp-min (first ask to the ON s5q);
# Finn 12:34's real asks ran 2.43x the DRY's over the same part (first ask to s4q: 35.2 vs 14.5 min), so ~53 min of asks,
# ~55 with staging and the judge; left() stops asking at MIN - 5: MIN 70 leaves 10 min (~18%) for replays and calls.
NO_NIGHT=${NO_NIGHT:-}
if [[ -n $NO_NIGHT ]]; then [[ -z $ONLY && -z $NIGHT_ONLY ]] || { echo "STOP: NO_NIGHT with ONLY=${ONLY:--} NIGHT_ONLY=${NIGHT_ONLY:--}: one mode at a time"; exit 1; }
  MIN=${NO_NIGHT_MIN:-70} WHAT="memory batch day legs, no night (N, L8, NSUM run on Kai in NIGHT_ONLY): S/L/D smoke, Walter screen face"
  # fix1 D6: need 1 (not 2). -27 new job and -16 Brambleton are raw exchanges older than a span's 14 days (remember.rs:3875,
  # days_protocol.rs:556 on art 30fc106afb) with no night items here; only -9 marathon is in reach. P3 after D6 would not
  # help: the summary P3 tests is the kit's own one-item summary (seed summary), never the month's. L6 and L9 are NOT RUN
  # (fn, below): asked as before, not judged and out of G7.
  awk -F'\t' -v OFS='\t' '$3 == "D6" && $6 > 1 {$6 = 1} {print}' "$QF" >"$OUT/questions.tsv"; QF=$OUT/questions.tsv; fi
# ON_D_FIRST=1 (Finn 18:55, 3 Dec; NO_NIGHT only): Finn 14:16 gave G7 OFF 21 vs ON 6, and its ON D answers were filled
# with that day's ON keeps (~37 min of S/L/S4 before them; OFF asks on a clean day). With ON_D_FIRST the ON arm asks the
# day-2 set (qset) right after the OFF -> ON swap and hello-on, BEFORE S1/S3/S2/S6/L2k/L5k/S4/DESK, as clean a day as
# OFF's. Two asks wait for their own keep, which the same arm says live: L2's l2q (after l2k) and L5's l5q (after l5k);
# they are asked after S4's s4q, then score on. L5's quillfield distractor applies only to ON asks after l5k (score()).
# Every other day-2 leg reads the seed only (J1: l1b after l1a, the seeded -1 d dinner; L9/L3/L4/D*: seeded days).
ON_D_FIRST=${ON_D_FIRST:-}
[[ -z $ON_D_FIRST || -n $NO_NIGHT ]] || { echo "STOP: ON_D_FIRST needs NO_NIGHT=1 (in the full batch the ON day-2 questions come after the night)"; exit 1; }
# V2 (3 Dec 00:1x): the batch does not test the wake, so the hello is the clip that wakes this lamp best (#9391's bar).
# HELLO_TRY="callhello hc525 ..." (PREFLIGHT_ONLY): each candidate 3 times, lamp-name's score per play, then exit.
# HELLO_CLIP=hc525: the run's index copy plays that clip wherever the kit says callhello; ROW + RESULT name it.
HELLO_CLIP=${HELLO_CLIP:-callhello}
if [[ $HELLO_CLIP != callhello ]]; then grep -q "^$HELLO_CLIP"$'\t' "$IDX" || { echo "STOP: HELLO_CLIP $HELLO_CLIP not in $IDX"; exit 1; }
  awk -F'\t' -v OFS='\t' -v h="$HELLO_CLIP" 'NR==FNR {if ($1==h) r=$0; next} $1=="callhello" {split(r, a, "\t"); $2=a[2]; $3=a[3]; $4=a[4]} {print}' "$IDX" "$IDX" >"$OUT/index.tsv"; IDX=$OUT/index.tsv; fi
# ONLY=DATES: the date clips live in dates/clips (dates/render.sh = render.sh, dates/lines.tsv); the run's index is the
# kit's own plus those rows by absolute path (clips/index.tsv, read by the frozen runs, is never touched)
if [[ $ONLY == DATES ]]; then DIDX=$HERE/dates/clips/index.tsv; [[ -f $DIDX ]] || { echo "STOP: no $DIDX (cd dates && ./render.sh)"; exit 1; }
  { cat "$IDX"; awk -F'\t' -v OFS='\t' -v d="$HERE/dates/clips/" '$1 ~ /^d[tyn][0-9]$/ {$2=d $2; print}' "$DIDX"; } >"$OUT/index-dates.tsv"; IDX=$OUT/index-dates.tsv; fi
# ONLY=OBS2: its clips live in obs2/clips (obs2/render.sh = dates/render.sh, obs2/lines.tsv; hyes REUSED from kit-6990)
if [[ $ONLY == OBS2 ]]; then OIDX=$HERE/obs2/clips/index.tsv; [[ -f $OIDX ]] || { echo "STOP: no $OIDX (cd obs2 && ./render.sh)"; exit 1; }
  { cat "$IDX"; awk -F'\t' -v OFS='\t' -v d="$HERE/obs2/clips/" '$1 ~ /^(o2[abf][0-9a-z]|hyes)$/ {$2=d $2; print}' "$OIDX"; } >"$OUT/index-obs2.tsv"; IDX=$OUT/index-obs2.tsv; fi
# ONLY=REFKEEP / YESAGAIN / HISTORY: their clips in refkeep/, yesagain/, history/ (each render.sh = dates/render.sh);
# HISTORY's yes is OBS2's hyes (kit-6990's "Lamp, yes.", by its path in obs2/clips/index.tsv)
pmidx() { local d=$1 rx=$2 x=$HERE/$1/clips/index.tsv; [[ -f $x ]] || { echo "STOP: no $x (cd $d && ./render.sh)"; exit 1; }
  { cat "$IDX"; awk -F'\t' -v OFS='\t' -v d="$HERE/$d/clips/" -v r="$rx" '$1 ~ r {$2=d $2; print}' "$x"
    [[ $d == history ]] && awk -F'\t' -v OFS='\t' -v d="$HERE/obs2/clips/" '$1 == "hyes" {$2=d $2; print}' "$HERE/obs2/clips/index.tsv"; } >"$OUT/index-$d.tsv"; IDX=$OUT/index-$d.tsv; }
[[ $ONLY == REFKEEP ]] && pmidx refkeep '^r[onk][0-9]$'
[[ $ONLY == YESAGAIN ]] && pmidx yesagain '^(ykeep|yyes|yforget|yfyes|rcof2|rask[12]|cr[12]|clist|ccut)$'
[[ $ONLY == HISTORY ]] && pmidx history '^h(two|keep|ask|forget)$'
# ONLY=CORPUS: the plan's played clips (corpus/clips, by absolute path, judge.sh's format) after the kit's own
[[ $ONLY == CORPUS ]] && { cat "$IDX" "$OUT/corpus/index.tsv" >"$OUT/index-corpus.tsv"; IDX=$OUT/index-corpus.tsv; }

for p in "$KL:43303d78e99b" "$LOCK:a55b878c0665" "$JUDGE:6cdb2dc3713f" "$V2B/play-at.sh:ac6544af07c3" \
  "$V2B/show-at.sh:a93a1e406016" "$V2B/show-view.js:0cbcc23da449" "$SCLR:a893a5764eb7" \
  "$HOME/lamp-rows/fifth/tts.sh:f6935f559bd6" "$WA:$WA_SHA" "$GB:$GB_SHA" $( [[ $ONLY == REFKEEP ]] && echo "$WG:$WG_SHA" ) $( [[ ${CORPUS_FACES:-1} == 2 ]] && echo "$BF:$BF_SHA" ) \
  "$HERE/stage.sh:ced8786a2fc8" "$SEEDF:3e5aa47d9889" "$QF:-" "$HERE/prmap.tsv:9c5f6ba0429c" "$IDX:-" $( [[ $ONLY == CORPUS ]] && echo "$HERE/plan.py:237d3edff639" "$CORPUSD/lines.tsv:3ea65d1ab6ae" "$CORPUSD/clips/index.tsv:feeefe9ae67d" "$CORPUSD/people.tsv:9aa3e6902ba4" ) \
  $( [[ $ONLY == CORPUS && -f $JUDGEPY ]] && echo "$JUDGEPY:19c7b17e4121" ); do f=${p%:*} w=${p##*:}
  [[ -f $f ]] || { echo "STOP: $f missing"; exit 1; }
  [[ $w == - || $(shasum -a 256 "$f" | cut -c1-12) == "$w" ]] || { echo "STOP: $f is not $w"; exit 1; }; done
SEEDSHA=$(shasum -a 256 "$SEEDF" | cut -c1-64)
# cor3: the corpus files the kit reads, pinned like plan.py: "-" here (the corpus is still edited), freeze.sh writes their
# sha12 into the copy; logged every run, DRY too, so the freeze can take them from the last DRY
[[ $ONLY == CORPUS ]] && log "corpus pins: lines.tsv $(shasum -a 256 "$CORPUSD/lines.tsv" | cut -c1-12) clips/index.tsv $(shasum -a 256 "$CORPUSD/clips/index.tsv" | cut -c1-12) judge.py $( [[ -f $JUDGEPY ]] && shasum -a 256 "$JUDGEPY" | cut -c1-12 || echo absent)"
. "$HERE/stage.sh"; . "$JUDGE"; JD_REPO=$REPO
# cor16: the start check (the Lead 09:0x): the repo is there and holds the art under test, named, before any CITE or gate
git -C "$REPO" cat-file -e "${BATCH_FULL:-0}^{commit}" 2>/dev/null || { echo "STOP: REPO $REPO is missing or lacks the art ${BATCH_FULL:0:10} (git -C $REPO fetch)"; exit 1; }
# cor10: the unset ART_REV STOPs here, named, before anything reads BATCH_FULL (CITES, the art gate)
[[ $ONLY != CORPUS || $BATCH_FULL != 0000000000000000000000000000000000000000 ]] || { echo "STOP art: ART_REV is the placeholder (the merged art is not built yet; set ART_REV in stage.sh at freeze)"; exit 1; }
# cor9 DRY_CASE=onswtypo (DRY only): one ON switch mistyped (LAMP_MEMORY_HITS_TOLD -> LAMP_MEMORY_HIT_TOLD) before the art
# gate, which greps the REAL art-2c7f42f18f/lamp-voice for every ON switch: the run must STOP there
# cor10: DRY_TYPO_SW=LAMP_TOLD_DATES mistypes cor10's new switch instead (LAMP_TOLDDATES, not a substring of the real one)
# cor11: DRY_NEW_SW (DRY only) = all (default, as a real run) | none | summary | focus: which of cor11's two new ON switches
# stay in the list. none lets the positives run on a14700448f's REAL binary (it has neither) until art-merged-1206b is
# built; summary / focus keep only that one, so the gate's STOP names it (the swsummary / swfocus negatives).
if [[ -n $DRY && ${DRY_NEW_SW:-all} != all ]]; then for n in LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY LAMP_MEMORY_LOOKUP_FOCUS; do
    [[ $DRY_NEW_SW == summary && $n == LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY || $DRY_NEW_SW == focus && $n == LAMP_MEMORY_LOOKUP_FOCUS ]] && continue
    SWITCHES=$(tr ' ' '\n' <<<"$SWITCHES" | grep -vx -- "$n" | paste -sd' ' -); done
  VALSW=   # cor12c (memory-builder, 7 Dec): the older arts these cases run on predate #9635's value switch too
  log "DRY_NEW_SW=$DRY_NEW_SW: ON switches $(wc -w <<<"$SWITCHES" | tr -d ' ') (cor11's new ones kept: $(grep -oE 'LAMP_MEMORY_(NOTE_NIGHTLY_SUMMARY|LOOKUP_FOCUS)' <<<"$SWITCHES" | paste -sd' ' - || true))"; fi
[[ -n $DRY && ${DRY_CASE:-} == onswtypo ]] && case ${DRY_TYPO_SW:-LAMP_MEMORY_HITS_TOLD} in
  LAMP_MEMORY_HITS_TOLD) SWITCHES=${SWITCHES/LAMP_MEMORY_HITS_TOLD/LAMP_MEMORY_HIT_TOLD};;
  LAMP_TOLD_DATES) SWITCHES=${SWITCHES/LAMP_TOLD_DATES/LAMP_TOLDDATES};; esac
# ON_DROP="LAMP_MEMORY_HITS_JOURNAL ..." (Finn 18:55, 3 Dec: split #9393's switch from the same-day confound): those batch
# switches are left out of the ON arm's env (env_on_cmd and the ON bset count read SWITCHES). SWRX keeps the full list
# (SWALL), so a dropped switch found =on anyway still fails the ON env check. Their PRs (prmap.tsv col 5) print ROW
# "NOT TESTED (dropped by ON_DROP)"; a leg whose issues are all dropped is NOT TESTED, outside the verdict count.
ON_DROP=${ON_DROP:-} SWALL=$SWITCHES DROPISS=""
# cor16 (the Lead 08:4x): #9705's LAMP_MEMORY_UNPLACED_SOLE_OWNER is UNSET in both arms (measured on its own, kit-9705); it
# joins SWALL, so SWRX: an =on found on the lamp makes the pre / OFF / ON bset count read one too many and stops the run
[[ $ONLY == CORPUS ]] && SOLE_SW=LAMP_MEMORY_UNPLACED_SOLE_OWNER && SWALL="$SWALL $SOLE_SW"
# cor12c (memory-builder, 7 Dec): VALSW (stage.sh, NAME=VALUE switches of the ON arm) in ONLY=CORPUS only; their names join
# SWALL (so SWRX: out of envsha, the pre's bset 0 reads them unset as found); VALRX / VALWANT feed the "vsw" readback.
[[ $ONLY == CORPUS ]] || VALSW=
for v in $VALSW; do SWALL="$SWALL ${v%%=*}"; done
VALRX=$(for v in $VALSW; do echo "${v%%=*}"; done | paste -sd'|' -) VALWANT=$(tr ' ' '\n' <<<"$VALSW" | LC_ALL=C sort | paste -sd' ' -)
# the PR modes' switches not in the batch list: read and excluded from envsha like a batch switch (OFF must read 0)
for n in $PR_SW; do [[ " $SWALL " == *" $n "* ]] || SWALL="$SWALL $n"; done
if [[ -n $ON_DROP ]]; then [[ $ONLY == RICH || $ONLY == DATES || $ONLY == OBS2 || -n $PR_SW ]] && { echo "STOP: ON_DROP with ONLY=$ONLY (its ON env is its one switch alone)"; exit 1; }
  for n in $ON_DROP; do [[ " $SWITCHES " == *" $n "* ]] || { echo "STOP: ON_DROP $n is not a batch switch ($SWITCHES)"; exit 1; }
    SWITCHES=$(tr ' ' '\n' <<<"$SWITCHES" | grep -vx -- "$n" | paste -sd' ' -); done
  DROPISS=$(awk -F'\t' -v d=" $ON_DROP " '!/^#/ {split($5, a, " "); if (index(d, " " a[1] " ")) printf "%s ", $1}' "$HERE/prmap.tsv")
  (( $(wc -w <<<"$DROPISS") == $(wc -w <<<"$ON_DROP") )) || { echo "STOP: ON_DROP $ON_DROP: prmap.tsv names issue(s) '$DROPISS' for it"; exit 1; }
  WHAT="$WHAT; ON_DROP $ON_DROP (issues $DROPISS NOT TESTED)"; fi

# ---- the Mac side in DRY: nothing sounds, nothing posted, no lock, no lamp ----
if [[ -n $DRY ]]; then
  LEG=pre DRY_REQ=40 DRY_FACES=0 DRY_PEND=1 DRY_NIGHT0="" DRY_TRY=""
  afplay() { echo "DRY play ${1#$HOME/} (Mac $MACVOL)" | tee -a "$OUT/log.txt" >&2; }
  playat() { echo "DRY play-at $SPK ${1#$HOME/} (Mac beside $LAMP at $MACVOL)" | tee -a "$OUT/log.txt" >&2; }
  showat() { echo "DRY show-at ${SPK:-kai} $*" | tee -a "$OUT/log.txt" >&2; }
  osascript() { [[ $* == *"output volume of"* ]] && echo "$MACVOL" || echo "DRY osascript $*" >&2; }
  gh() { echo "DRY gh $*" | cut -c1-160 | tee -a "$OUT/log.txt" >&2; }
  scp() { echo "DRY scp $*" | tee -a "$OUT/log.txt" >&2; }
  L=dryssh
else
  L="ssh -n -o BatchMode=yes -o ConnectTimeout=8 -o ControlMaster=auto -o ControlPath=$HOME/.ssh/cm-%h -o ControlPersist=600 orangepi@$LAMP.local"
fi
. "$KL"; [[ -n $DRY ]] && { KITLIB_NAP=: KL_NAP=: KITLIB_LOCK=lamplock; }
# NIGHT_ONLY has no motion (Kai's base servo is fragile; Kai 12:58 the body stood up when the voice answered a room line):
# every lamp command, q's and kitlib's, goes through nomove first; one that names lamp-body, the body's bus topics other
# than the read of body/joint_states, a servo or motion is not sent. The kit sends none (grep, 3 Dec 14:4x); this keeps it so.
MOVERX='lamp-body|lampos-body|lampos-bus/body/([^j]|j[^o])|servo|[Mm]otion|/body/(cmd|command|goal|target|move)'
if [[ -n $NIGHT_ONLY ]]; then LREAL=$L L=nomove
  nomove() { if [[ $* =~ $MOVERX ]]; then echo "STOP: NIGHT_ONLY: a lamp command names motion (${BASH_REMATCH[0]}): not sent" >&2; log "STOP NIGHT_ONLY motion guard: ${BASH_REMATCH[0]} in [${*##*# K=}]"; return 9; fi
    $LREAL "$@"; }; fi
exec 4>&1 5>&2   # finish() writes its RESULT to the real out/err even when an exit came inside a redirected ask
exec 3>&2   # DRY prints every ssh command here, even from kitlib's reads (they drop stderr)
q() { bash -n <<<"$2" 2>/dev/null || { echo "STOP: the lamp command [$1] does not parse: not sent" >&2; return 9; }
  # cor15m (8 Dec 00:4x, PREFLIGHT on Alex/Jade/Nova): the ~8 KB [pre] over the shared ControlMaster failed with
  # "mm_send_fd: sendmsg(0): Message too long" and read empty; a command over 6000 bytes goes on its own connection
  local c="sudo -n bash -c $(printf %q "$2") # K=$1"
  if (( ${#c} > 6000 )); then ${L/-o ControlMaster=auto/-o ControlMaster=no -o ControlPath=none} "$c"; else $L "$c"; fi; }

# ---- the lamp's paths ----
WHO=/run/lampos-eyes/who.sock PEOPLE=/var/lib/lampos-eyes/people.json PD=/var/lib/lampos-eyes MEM=/var/lib/lampos-memory
KD=/run/lampos-eyes THREAD=/run/lampos-voice/thread.json FT=/run/lampos-bus/humans/faces/tracked/latest
DB=$MEM/memory-days.sqlite3 SOCK=/run/lampos-memory/memory.sock
BK=/var/lib/mb-kit-batch DMU=mb-batch-dm PBU=mb-batch-pb WHO_NAME=Walter
[[ $ONLY == CORPUS && ${CORPUS_FACES:-1} == 2 ]] && WHO_NAME=$WNAME   # mode 2: W's face enrolled and staged as owner under the W person's name (stage.sh)
DD=/run/systemd/system/lamp-voice.service.d MD=/run/systemd/system/lamp-memory.service.d
# cor14: the seed's keep-days drop-in (both arms, ckeep below): zzz- so it sorts after the ON arm's zz-mb-batch.conf; the
# running cmdline and lamp-memory's own "started ... keep_days=N" line are read back, so any later drop-in shows
KCONF=zzz-mb-batch-keep.conf SEED_KEEP=200
# cor14 (Fifth's READ-OK condition on base-probe-17946): the seed probe's memory/nightly switches, exactly these, from
# the arm's running lamp-voice UNIT (systemctl show -p Environment), the same keys in both arms. The coordinator's eight
# + what the probe paths read (voice nightly.rs: LAMP_MEMORY_NIGHTLY, _FEELINGS, _PATTERNS, _WEEKLY_CHAPTERS, and on
# the art _NIGHTLY_SUMMARY, LAMP_NIGHTLY_ANY_QUIET, _RETRY_ONCE; observe_past.rs:149 events_on, needs_face::on,
# replaces_on; :197 LAMP_MEMORY_OBSERVE + LAMP_MEMORY_DAYS). Every other LAMP_MEMORY_* / LAMP_NIGHTLY_* is dropped from
# the probe's env; other LAMP_ (the relay's settings) pass as the running voice has them.
PROBE_KEYS="LAMP_MEMORY_EVENTS LAMP_MEMORY_PERSONAL_NEEDS_FACE LAMP_MEMORY_REPLACES LAMP_MEMORY_KEEP_HEARD LAMP_MEMORY_OBSERVE LAMP_MEMORY_DAYS LAMP_CONVERSATION_SUMMARY LAMP_MEMORY_OBSERVE_FOLDS LAMP_MEMORY_NIGHTLY LAMP_MEMORY_NIGHTLY_FEELINGS LAMP_MEMORY_NIGHTLY_PATTERNS LAMP_MEMORY_WEEKLY_CHAPTERS LAMP_MEMORY_NIGHTLY_SUMMARY LAMP_NIGHTLY_ANY_QUIET LAMP_NIGHTLY_RETRY_ONCE"
HU="lamp-voice lamp-eyes lamp-memory" HOLD=/run/mb-batch.hold HCONF=zz-mb-batch-hold.conf
# NIGHT_ONLY (coordinator, 3 Dec 14:5x): lamp-name is stopped for the whole night part (Kai 12:58: room sound woke it,
# "heard its name", and the staged voice answered a line aloud; SIMPLE_CALL answers nothing without lamp-name's wake,
# second_provider.rs:1141-1154). It joins the hold (HOLDON/HOLDOFF, release, the held count); $BK/name-stopped marks it,
# and the put-back (every path: kit, STOP, dead-man, sha-failed) starts it again. Muting is no way: privacy.rs:94-103
# closes the night's slide gate. Lines may still open on VAD: ROOM VOID judges those.
[[ -n $NIGHT_ONLY ]] && HU="$HU lamp-name"
NSD=/run/systemd/system/lamp-name.service.d
NAMEX="systemctl cat lamp-name 2>/dev/null | grep -E '^(ExecStart|Environment|EnvironmentFile)=' | sha256sum | cut -c1-16"
HOLDON="(umask 022; for u in $HU; do mkdir -p /run/systemd/system/\$u.service.d; printf '[Unit]\nConditionPathExists=!$HOLD\n' > /run/systemd/system/\$u.service.d/$HCONF; done; touch $HOLD); systemctl daemon-reload"
HOLDOFF="rm -f $HOLD; for u in $HU; do rm -f /run/systemd/system/\$u.service.d/$HCONF; rmdir /run/systemd/system/\$u.service.d 2>/dev/null || :; done; systemctl daemon-reload"
O2PROD="LAMP_MEMORY_DAYS|LAMP_MEMORY_OBSERVE|LAMP_CONVERSATION_SUMMARY" O2ITEM="LAMP_MEMORY_FORGET_ALL|LAMP_PRIVATE_ROOM|LAMP_PERSON_SCOPE_ONE_FACE_READS"
PROD="LAMP_PERSON_SCOPE_SEEN|LAMP_PERSON_SCOPE_ONE_FACE|LAMP_PERSON_SCOPE_ONE_FACE_READS|LAMP_KEEP_QUIETLY_ONE_FACE|LAMP_SESSION_PERSON|LAMP_MEMORY_DAYS"
SWRX=$(tr ' ' '|' <<<"$SWALL")   # the full list, ON_DROP's too (above)
PSEED="python3 -I $BK/seed.py"
# L8 (#9380, Addendum 2a): the relay host from lamp-voice's env (LAMP_SECOND_DEEPSEEK_BASE_URL), else second.json's
# llm_base_url (the product unit sets no URL: lamp-voice.service:130-133), a hostname only (sha8 printed); one REJECT per
# address, each spec written to $BK/l8.rules BEFORE it is inserted; L8OFF deletes exactly those specs, never a flush.
L8ON="p=\$(systemctl show -p MainPID --value lamp-voice); u=\$(tr '\\0' '\\n' </proc/\$p/environ | sed -n 's/^LAMP_SECOND_DEEPSEEK_BASE_URL=//p'); src=env
[ -n \"\$u\" ] || { u=\$(jq -r '.llm_base_url // empty' /etc/lampOS/voice/second.json 2>/dev/null); src=second.json; }
h=\$(printf %s \"\$u\" | sed -E 's#^[a-zA-Z]+://##; s#[/:?].*##')
[ -n \"\$h\" ] || { echo 'l8 nohost'; exit 0; }
command -v iptables >/dev/null || { echo 'l8 noiptables'; exit 0; }
: > $BK/l8.rules
for ip in \$(getent ahostsv4 \"\$h\" | awk '{print \$1}' | sort -u); do s=\"OUTPUT -d \$ip/32 -m comment --comment mb-batch-L8 -j REJECT\"; echo \"iptables \$s\" >> $BK/l8.rules; iptables -I \$s; done
if command -v ip6tables >/dev/null; then for ip in \$(getent ahostsv6 \"\$h\" | awk '{print \$1}' | sort -u); do s=\"OUTPUT -d \$ip/128 -m comment --comment mb-batch-L8 -j REJECT\"; echo \"ip6tables \$s\" >> $BK/l8.rules; ip6tables -I \$s; done; fi
echo l8 on \$(printf %s \"\$h\" | sha256sum | cut -c1-8) \$src \$(grep -c . $BK/l8.rules) \$( { iptables -S OUTPUT; ip6tables -S OUTPUT; } 2>/dev/null | grep -c mb-batch-L8)"
L8OFF="if [ -f $BK/l8.rules ]; then while read -r t s; do \$t -D \$s 2>/dev/null; done < $BK/l8.rules; fi; echo l8 left \$( { iptables -S OUTPUT; ip6tables -S OUTPUT; } 2>/dev/null | grep -c mb-batch-L8)"

# ---- the journal strings the row reads, each checked in code (CITES; KIT-PRIMER 4's fixed strings) ----
LV=origin/lamp-voice N401=b9046ac20b75a470b88dbe9dc88f185e79c35881 N377=c68b13ca95073255ce994dddefceb7dcc446ce31 N378=0ec9d34612e730815d42aff922cf09ed02986b9f
F_NOOWNER='no owner: nobody to name by default'
# LAMP_SIMPLE_CALL=on (product unit :175): a line is answered only when the wake detector heard the call, or when it
# begins within follows_on::WITHIN_US of the end of the lamp's last words. Else it is held back with this line.
F_SIMPLE='its answer is held back: not "Hey Lamp", and no conversation going on (LAMP_SIMPLE_CALL)'
F_S4="no face named for it, the owner named at the desk within 5 min and no other face seen since: its keep and record are the owner's"
F_LL="the lamp's own line, kept in the owner's scope (LAMP_LAMP_LINES_OWNER)"
F_FOLD='observation pass: a fold of the running summary was sent' F_FOLDL='observation pass: a fold was left for its conversation'"'"'s end'
F_NON='nightly on: at the first quiet window after a day ends'
F_NWAIT='person-days waiting from the memory'
F_L8R="the model's reply did not read; asked once more after the next quiet" F_L8RT="the model's call timed out; asked once more after the next quiet" F_L8E="the model's reply did not read; applied empty" F_NAPP='nightly: applied, ' F_NSTOP='nightly: stopped: someone spoke'
# fix1: the per-turn hits line (worker.rs:4503, remember.rs:10361 on art 30fc106afb: counts only, hits_told / journal_told)
FRX=': memory (told|had nothing told) in [0-9]+ ms|observation pass: |the owner named at the desk|kept in the owner'"'"'s scope|request [0-9]+ heard [0-9]+ words|first answer audio|its answer is (played|held back)|: tools: remember_offered=|nightly|reminder id [0-9]+ delivery [0-9]+: said|no owner: nobody to name by default|lamp-name: (near|heard) its name: score=|lamp-name: under its bars: best=|a line with no call yet'
CITES="$LV|lampOS/crates/voice/src/second_provider.rs|heard {} words, the last {} ms after the line ended
$LV|lampOS/crates/voice/src/second_provider.rs|first answer audio {first_ms} ms after the words were heard
$LV|lampOS/crates/voice/src/provider_worker.rs|its answer is played:
$LV|lampOS/crates/voice/src/second_provider.rs|its answer is held back
$LV|lampOS/crates/voice/src/second_provider.rs|not \\\"Hey Lamp\\\", and no conversation going on (LAMP_SIMPLE_CALL)
$BATCH_FULL|lampOS/crates/voice/src/coordinator/quiet_line.rs|a line with no call yet: not said on voice/state (LAMP_SIMPLE_CALL
$LV|lampOS/crates/voice/src/second_provider.rs|tools: remember_offered={} calls={calls} prepared={}
$LV|lampOS/crates/voice/src/second_provider/worker.rs|$F_NOOWNER
$LV|lampOS/crates/voice/src/reminders/consumer.rs|reminder id {} delivery {}: {what}
$LV|lampOS/crates/actions/src/schedule.rs|\"set_reminder\",
$N401|lampOS/crates/voice/src/nightly.rs|$F_NON
$N401|lampOS/crates/voice/src/nightly.rs|$F_NWAIT
$N401|lampOS/crates/voice/src/nightly.rs|format!(\"applied, {}\", counts.told())
$N401|lampOS/crates/voice/src/nightly.rs|stopped: someone spoke or the slide closed
$N401|lampOS/crates/voice/src/nightly.rs|\"nightly: {}; tonight {} of {} calls
$N377|lampOS/crates/voice/src/remember/dates.rs|\"tomorrow (Thu 3 Dec)\"
$N378|lampOS/crates/voice/src/nightly.rs|$F_L8R
$N378|lampOS/crates/voice/src/nightly.rs|$F_L8RT
$N378|lampOS/crates/voice/src/nightly.rs|$F_L8E
4a4523ee458577612381accaeb308b514a875806|lampOS/crates/voice/src/second_provider.rs|$F_S4
3205a39c4908771ae40d4decdba6da60de3209aa|lampOS/crates/voice/src/remember.rs|$F_FOLD
3205a39c4908771ae40d4decdba6da60de3209aa|lampOS/crates/voice/src/remember.rs|$F_FOLDL
$LV|lampOS/crates/voice/src/onboarding.rs|pub const FILE_ENVIRONMENT: &str = \"LAMP_ONBOARDING_FILE\";
$LV|lampOS/crates/voice/src/known_faces.rs|let owner = file.and_then(crate::onboarding::owner_of);"
NPAST=9838ce10a216736dd32875494eb99160505a9671 F_PAST='nightly past: DeepSeek'"'"'s '
[[ $REAL_OLD_NIGHTS == 1 || $ONLY == CORPUS ]] && CITES="$CITES
$NPAST|lampOS/crates/voice/src/second_provider/probe/nightly.rs|$F_PAST
$NPAST|lampOS/crates/voice/src/second_provider/probe/nightly.rs|\"nightly run={run} accepted {}: {}; dropped {}: {}; reasons {}\",
$NPAST|lampOS/crates/voice/src/main.rs|probe-tools PROVIDER_CONFIG SECOND_CONFIG --nightly --socket PATH --person ID [--day YYYY-MM-DD] [--chapters --week MONDAY]"
# ONLY=RICH: the chat answer's journal line (chat.rs answer_told: times and token counts, never its words), followed too
[[ $ONLY == RICH ]] && { FRX="$FRX|lamp-voice second: chat answer: "; CITES="$CITES
$LV|lampOS/crates/voice/src/second_provider/net/chat.rs|\"chat answer: {first} and its end {} ms after it was asked; {tokens}\"
$LV|lampOS/crates/voice/src/second_provider/net/chat.rs|\"{} prompt tokens, {cached} from the cache, {} not; {} completion tokens\""; }
# ONLY=DATES: #9539's switch, the mai rule and the date form, at the build under test (#9539 merged with lamp-voice)
[[ $ONLY == DATES ]] && CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/remember/dates.rs|pub const ENVIRONMENT: &str = \"LAMP_KEEP_DATES\";
$BATCH_FULL|lampOS/crates/voice/src/remember/dates.rs|fn mai_is_tomorrow(words: &[String], at: usize) -> bool {
$BATCH_FULL|lampOS/crates/voice/src/remember/dates.rs|\"Doctor's appointment tomorrow (Thu 3 Dec).\",
$BATCH_FULL|lampOS/crates/voice/src/remember/dates.rs|\"Met Lan yesterday (Tue 1 Dec) at the cafe\",
$BATCH_FULL|lampOS/crates/voice/src/remember/dates.rs|\"Wants to visit Japan some day\",
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|let text = dates::keep_text(text, dates::on(), now_unix_ms, zone);"
# ONLY=OBS2: the fold/end/forget lines it reads, followed too, each at the build under test (#9407 is in it)
F_FOLDALL='observation pass: every exchange of the conversation was observed at a fold; none sent at its end'
F_OFORGOT='observation pass: a forget came after the conversation ended; closed with nothing kept'
[[ $ONLY == OBS2 ]] && { FRX="$FRX|a named forget on a one-face line|a forget on a one-face line names no one kept thing|one-face forget|held a forget \\(|ran a held forget|let go a held forget|: forget not run: |conversation end had nothing left to observe"; CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|pub const OBSERVE_FOLDS_ENVIRONMENT: &str = \"LAMP_MEMORY_OBSERVE_FOLDS\";
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|$F_FOLD
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|$F_FOLDL
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|$F_FOLDALL
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|$F_OFORGOT
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|observation pass: proposed {} kept {} in {asked_ms} ms
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|memory conversation end had nothing left to observe
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|let ids = conversation.fold_ids(person, requests);
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|OBSERVE_FORGETS.fetch_add(1, Ordering::AcqRel);
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|crate::remember::forget_called(request, &call.name);
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|a named forget on a one-face line is asked about once, held for their yes
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|a forget on a one-face line names no one kept thing of theirs: not asked: {why}
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|their plain yes runs the one-face forget held in request {} before round 1
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|ran a held forget ({})
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|} else if seen || (by_one_face && crate::person::private_room()) {
$BATCH_FULL|lampOS/crates/voice/src/person.rs|pub const PRIVATE_ROOM_ENVIRONMENT: &str = \"LAMP_PRIVATE_ROOM\";
$BATCH_FULL|lampOS/crates/voice/src/thread.rs|summarized: false,"; }
# ONLY=REFKEEP / YESAGAIN / HISTORY: the lines each judge reads, followed too, each cited at its build under test
F_KB='a remember that kept nothing leaves its exchange in the journal (LAMP_REFUSED_KEEP_KEEPS_EXCHANGE)'
F_NSEEN='a remember the line did not ask for, on a line its person was not seen saying, was not kept: it stays ask-first (LAMP_KEEP_QUIETLY)'
F_NKEPT='a remember the line did not ask for had words it did not hear, and was not kept (LAMP_KEEP_QUIETLY)'
F_ONEF='a quiet keep counts as theirs (LAMP_KEEP_QUIETLY_ONE_FACE)'
[[ $ONLY == REFKEEP ]] && { FRX="$FRX|leaves its exchange in the journal|was not kept: it stays ask-first|had words it did not hear, and was not kept|a quiet keep counts as theirs|a remember about a person was not kept"; CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/tools.rs|pub const REFUSED_KEEP_ENVIRONMENT: &str = \"LAMP_REFUSED_KEEP_KEEPS_EXCHANGE\";
$BATCH_FULL|lampOS/crates/voice/src/tools.rs|request {request}: a remember that kept nothing leaves its exchange in the journal (LAMP_REFUSED_KEEP_KEEPS_EXCHANGE)
$BATCH_FULL|lampOS/crates/voice/src/tools.rs|name == crate::remember::REMEMBER && told[\"remembered\"] != true && told.get(\"held\").is_none()
$BATCH_FULL|lampOS/crates/voice/src/keep_quietly.rs|$F_NSEEN
$BATCH_FULL|lampOS/crates/voice/src/keep_quietly.rs|$F_NKEPT
$BATCH_FULL|lampOS/crates/voice/src/keep_quietly.rs|(!offered && !crate::remember::asked::asks_to_keep(line))
$BATCH_FULL|lampOS/crates/voice/src/remember/asked.rs|&[\"make\", \"a\", \"note\", \"that\"],
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|a quiet keep counts as theirs (LAMP_KEEP_QUIETLY_ONE_FACE)
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_REFUSED_KEEP_KEEPS_EXCHANGE=on"; }
F_DONE1='a line that was only a yes, after a done write: the model is told before it answers that it is done already'
F_DONE2='a memory call in a line that was only a yes, after a done write: told it is done already (skipped=1)'
F_CLAIMF='its reply claims a forget action no call made' F_CUTEND='but it cut that answer as it began: its end is the person'"'"'s, sent as heard (LAMP_SECOND_OWN_ECHO_CUT_END)'
F_STRIP='are taken out of what the model is sent (LAMP_SECOND_OWN_ECHO)' F_GUARD=': answered as the person'"'"'s (LAMP_SECOND_OWN_ECHO)'
[[ $ONLY == YESAGAIN ]] && { FRX="$FRX|it is done already|held a forget \\(|ran a held forget|one-face forget held runs as held|claims a forget action no call made|claims again an action no call made|its reply says it kept something|its end is the person|are taken out of what the model is sent|answered as the person's \\(LAMP_SECOND_OWN_ECHO|LAMP_SECOND_OWN_ECHO"; CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/remember/heard.rs|pub const DONE_YES_AGAIN_ENVIRONMENT: &str = \"LAMP_MEMORY_DONE_YES_AGAIN\";
$BATCH_FULL|lampOS/crates/voice/src/remember/heard.rs|$F_DONE1
$BATCH_FULL|lampOS/crates/voice/src/remember/heard.rs|$F_DONE2
$BATCH_FULL|lampOS/crates/voice/src/second_provider/after_forget.rs|fn is_done_already(
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|call_statuses.push(after_forget::done_already());
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|its reply claims a {} action no call made ({} call(s) in the turn): not said, asked again (LAMP_ACTION_CLAIM_CHECKED{worded})
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|its reply claims again an action no call made ({why}; {called} call(s) in the turn): said it wasn't done
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|request {request}: held a forget ({}) for their yes
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|request {request}: ran a held forget ({})
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|pub const HITS_ROOM_NOT_ASKER_ENVIRONMENT: &str = \"LAMP_MEMORY_HITS_ROOM_NOT_ASKER\";
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|never say 'you told me' about them
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|hits_whose
$BATCH_FULL|lampOS/crates/voice/src/second_provider/own_echo.rs|pub const CUT_END_ENVIRONMENT: &str = \"LAMP_SECOND_OWN_ECHO_CUT_END\";
$BATCH_FULL|lampOS/crates/voice/src/second_provider/own_echo.rs|but it cut that answer as it began: its end is the person's, sent as heard (LAMP_SECOND_OWN_ECHO_CUT_END)
$BATCH_FULL|lampOS/crates/voice/src/second_provider/own_echo.rs|are taken out of what the model is sent (LAMP_SECOND_OWN_ECHO)
$BATCH_FULL|lampOS/crates/voice/src/second_provider/own_echo.rs|answered as the person's (LAMP_SECOND_OWN_ECHO)
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_MEMORY_DONE_YES_AGAIN=on
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_MEMORY_HITS_ROOM_NOT_ASKER=on
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_SECOND_OWN_ECHO_CUT_END=on"; }
F_HSTART='each turn the memory keeps is sent to the account'"'"'s history' F_HNO='no turn is sent to the account: '
F_HSAVING='the account'"'"'s history store is saving turns' F_HOFF='the account'"'"'s history store is off on the server' F_HNOT='the account'"'"'s history store is not saving turns'
F_HREF='turns not saved: refused, HTTP' F_HQ='a forget queued for the account'"'"'s history (' F_HREACH='a forget reached the account'"'"'s history (' F_HDROP='a forget was refused for good (' F_HKEPT='a forget is kept to try again in '
F_HWIPE='the lamp'"'"'s memory was wiped since the last start; the lamp'"'"'s whole history is deleted on the account'
[[ $ONLY == HISTORY ]] && { FRX="$FRX|lamp-voice history: |held a forget \\(|ran a held forget|one-face forget held runs as held|a named forget on a one-face line|: forget not run: |LAMP_HISTORY_FORGET"; CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|each turn the memory keeps is sent to the account's history ({ENVIRONMENT})
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|lamp-voice history: no turn is sent to the account: {why} ({ENVIRONMENT})
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|\"lamp-voice history: the account's history store is {} ({ENVIRONMENT})\",
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|Ended::Answered(Answer::Saved) => \"saving turns\",
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|pub const MARKS_FILE: &str = \"/var/lib/lampOS/voice/history-marks.json\";
$BATCH_FULL|lampOS/crates/voice/src/history_forget.rs|pub const FILE: &str = \"/var/lib/lampOS/voice/history-forget.json\";
$BATCH_FULL|lampOS/crates/voice/src/history_forget.rs|lamp-voice history: a forget queued for the account's history ({} whole, {} turns waiting)
$BATCH_FULL|lampOS/crates/voice/src/history_forget.rs|$F_HWIPE
$BATCH_FULL|lampOS/crates/voice/src/second_provider/net/history.rs|lamp-voice history: a forget reached the account's history ({}, {how})
$BATCH_FULL|lampOS/crates/voice/src/second_provider/net/history.rs|lamp-voice history: a forget was refused for good ({}, {why}); let go
$BATCH_FULL|lampOS/crates/voice/src/second_provider/net/history.rs|lamp-voice history: a forget is kept to try again in {} ms ({}, {why})
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|request {request}: ran a held forget ({})
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_HISTORY_FORGET=on
$BATCH_FULL|lampOS/deploy/product/lamp-voice.service|Environment=LAMP_HISTORY_SEND=on"; }
# ONLY=CORPUS: the room's scope the seed writes person B into, and the per-turn hits line's scope word it reads per ask
# (remember.rs hits_line: "(theirs)" or "(the room's)"; printed whenever the product's hits are on, worker.rs:4474)
# the cut rule (the lead + Leo, 5 Dec): a request cut by a newer line, followed (second_provider.rs:10362 @dd42456622)
[[ $ONLY == CORPUS ]] && FRX="$FRX|ended before its answer: a newer line began|of its answer's [0-9]+ words were played"   # + the mid-answer cut (worker.rs:17271)
# cor10: + each memory lookup (remember.rs lookup_line @890d24b197, LAMP_MEMORY_LOOKUP_DEBUG): "lamp-voice provider: memory
# lookup op=search|recall scope=theirs|room terms=N [h ..] limit=L ids=[..]". The per-turn hits line (journal_told= and,
# with LAMP_MEMORY_HITS_TOLD, journal_cut=, remember.rs hits_journal_counts @2d61b247ab) is on the line FRX keeps already.
[[ $ONLY == CORPUS ]] && FRX="$FRX|: memory lookup op=(search|recall) scope="
# cor15b (8 Dec): + #9728's told-ids line (remember.rs told_ids_text @a69047e87d, under LAMP_MEMORY_LOOKUP_DEBUG, OBSV in both
# arms): "request N: told ids journal=[..] kept=[..]", the entry ids told to the model; saved for the told-ids rescore only
# (score-v2, Sixth's read): plan.py's goal-1 score is unchanged.
[[ $ONLY == CORPUS ]] && FRX="$FRX|: request [0-9]+: told ids journal="
# cor16 (REPLAY-NOANSWER-1208): lamp-memory's per-request line for exchange writes ("{op} person={who} {outcome}",
# days_protocol.rs:1948): plan.py keeps their times only, to tell a no-answer-row ask's cause (kit window or no row)
[[ $ONLY == CORPUS ]] && FRX="$FRX|lamp-memory.*: (append_linked|append) person=[^ ]+ (ok|refused)"
[[ $ONLY == CORPUS ]] && CITES="$CITES
$BATCH_FULL|lampOS/crates/voice/src/second_provider.rs|ended before its answer: a newer line began
$BATCH_FULL|lampOS/crates/voice/src/second_provider/worker.rs|of its answer's {sent} words were played, {} ms of it, before it was cut; request {request} is asked
$BATCH_FULL|lampOS/crates/voice/src/history_send.rs|pub const ROOM_SCOPE: &str = \"everyone\";
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|\"request {request}: memory {} in {millis} ms ({}) hits_told={} bytes_told={}
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|\"the room's\"
$BATCH_FULL|lampOS/crates/memory/src/days_protocol.rs|\"append_linked\",
$BATCH_FULL|lampOS/crates/voice/src/remember.rs|\"request {request}: told ids journal=[{}] kept=[{}]\",
$BATCH_FULL|lampOS/crates/memory/src/application.rs|log(\"recall fused=on\");
$BATCH_FULL|lampOS/crates/memory/src/days_protocol.rs|log: format!(\"{op} person={who} {outcome}\"),"
# LL's line (#9373) and TOLD's (#9364, #9392 stacked on #9383, 4 Dec): each cited, and its part of the S2 block run, only
# when prmap.tsv marks the issue in the build (col 6 yes); batch-1203e/1204a lack both, so there LL is NOT RUN, S2 is
# no PR's leg and both ROWs print NOT IN BUILD. Each cite's own commit is that PR's head in prmap.tsv col 4: re-point
# a head there and its cites follow (LLC, TOLDC).
pm() { awk -F'\t' -v i="$1" -v c="$2" '$1 == i {print $c}' "$HERE/prmap.tsv"; }
LLIN=$(pm 9373 6) LLC=$(pm 9373 4) TOLDIN=$(pm 9364 6) TOLDC=$(pm 9364 4)
# F_TOLD: #9392's one journal line, printed once as the second worker starts with the switch on (worker.rs serve)
F_TOLD="a person's turn is also told the lines the lamp began itself (a skill's say, a reminder, task news), the room's, within the chat's window; never another person's (LAMP_CONVERSATION_LAMP_LINES_TOLD)"
[[ $LLIN == yes ]] && CITES="$CITES
$LLC|lampOS/crates/voice/src/second_provider.rs|$F_LL"
[[ $TOLDIN == yes ]] && { FRX="$FRX|lines the lamp began itself"; CITES="$CITES
$TOLDC|lampOS/crates/voice/src/second_provider/worker.rs|$F_TOLD
$TOLDC|lampOS/crates/voice/src/second_provider.rs|pub const CONVERSATION_LAMP_LINES_TOLD_ENVIRONMENT: &str = \"LAMP_CONVERSATION_LAMP_LINES_TOLD\";"; }
# S2 is #9392's leg when #9364 is in the build: the run's questions copy names s2q's PR (questions2.tsv is never edited:
# frozen copies read it)
if [[ $TOLDIN == yes && -z $ONLY ]]; then awk -F'\t' -v OFS='\t' '$1 == "s2q" {$4 = "9364"} {print}' "$QF" >"$OUT/questions-told.tsv"; QF=$OUT/questions-told.tsv; fi
# each string at its own commit AND at the build under test (Addendum 6);
# ONLY=RICH / DATES (one PR's own build, not the batch): a batch-only string (not origin/lamp-voice's) at its own commit only;
# ONLY=OBS2 the same (8bbca759f7 lacks #9373's F_LL, a leg OBS2 never runs): its own strings are cited at $BATCH_FULL above
while IFS='|' read -r c f t; do for cc in "$c" $( [[ ( $ONLY != RICH && $ONLY != DATES && $ONLY != OBS2 && -z $PR_SW ) || $c == "$LV" ]] && echo "$BATCH_FULL" ); do
  [[ $(git -C "$REPO" show "$cc:$f" 2>/dev/null | grep -cF -- "$t") -ge 1 ]] || { echo "STOP: CITE $f@${cc:0:10}: '$t' not there"; exit 1; }; done; done <<<"$CITES"

# ---- lamp-side helpers (kit-9329's; outputs ids/counts/shas only) ----
PYW='import sys,json,socket,base64
s=socket.socket(socket.AF_UNIX); s.settimeout(12); s.connect(sys.argv[1])
s.sendall((json.dumps(json.loads(base64.b64decode(sys.argv[2]).decode()))+"\n").encode()); r=b""
while not r.endswith(b"\n"):
  c=s.recv(4096)
  if not c: break
  r+=c
print(r.decode().strip() or "{}")'
PYP='import json,sys
f,t=sys.argv[1],sys.argv[2].casefold()
def load(p):
  try: return json.load(open(p))
  except (OSError,ValueError): return {}
d=load(f); ps=d.get("people",[]) if isinstance(d,dict) else d
w=load(f+".from-photos"); ws=w.get("unconfirmed",[]) if isinstance(w,dict) else []
def near(a,b):
  if abs(len(a)-len(b))>1: return False
  if len(a)==len(b): return sum(x!=y for x,y in zip(a,b))<=1
  s,l=(a,b) if len(a)<len(b) else (b,a); return any(l[:i]+l[i+1:]==s for i in range(len(l)))
names=[(p.get("name") or "").casefold() for p in ps]+[(u.get("name") or "").casefold() for u in ws]
print("people",len(ps),"waiting",len(ws),"named",sum(1 for n in names if n==t or near(n,t)))'
# PYM skips `jobs` rows too (Kai 12:58: content differed only by jobs 156 -> 155): `jobs` is lamp-memory's own tidy-pass
# queue (memory days.sql:50-60; tidy.rs:1-8; queued in conversation_end_with days.rs:2567), pruned a day old at each
# maintain (days.rs:555-558, beside sessions :551-554), so lamp-memory's own start moves it; the user tables are hashed.
# cor3, kit-9333's put-back fix (6747eb5902c0, 5 Dec 08:17; NEXT-FREEZE 9): `jobs` rows are hashed again, except those
# older than the cut (argv[3], ms: backup time - 18 h, $BK/jobs.cut, the same cut on both sides): a start prunes jobs
# over 24 h old (days.rs:555-556 @dd42456622, the staged art; :522 in older trees), so only those can move between the backup and the put-back read. `nights` rows are never
# hashed: lamp-memory's nightly sleep 03:00-06:00 (tiers.rs:77, INSERT OR REPLACE INTO nights :1498) adds one to
# mirror.sqlite3 after a backup taken before 03:00, and the restored memory sleeps again (Finn 03:10, 5 Dec).
PYM='import os,sys,hashlib,shutil,sqlite3,tempfile
d=sys.argv[2]; cut=int(sys.argv[3]) if len(sys.argv)>3 else 0
def dump(f):
  t=tempfile.mkdtemp()
  try:
    for s in ("","-wal"):
      if os.path.exists(f+s): shutil.copy2(f+s,os.path.join(t,"x"+s))
    c=sqlite3.connect(os.path.join(t,"x"))
    if "entries" in [r[0] for r in c.execute("select name from sqlite_master where type=\x27table\x27")]: c.execute("update entries set used_unix_ms=0"); c.commit()
    if cut and "at_unix_ms" in [r[1] for r in c.execute("pragma table_info(jobs)")]: c.execute("delete from jobs where at_unix_ms<?",(cut,)); c.commit()
    o="\n".join(sorted(s for s in c.iterdump() if not s.startswith(("INSERT INTO \"sessions\" VALUES","INSERT INTO \"search_data\" VALUES","INSERT INTO \"search_idx\" VALUES","INSERT INTO \"sqlite_sequence\" VALUES","INSERT INTO \"nights\" VALUES")))); c.close(); return o
  finally: shutil.rmtree(t)
for root,ds,fs in os.walk(d):
  ds.sort()
  for n in sorted(fs):
    if n.endswith(("-wal","-shm","-journal")): continue
    p=os.path.join(root,n)
    print(os.path.relpath(p,d),hashlib.sha256(dump(p).encode() if n.endswith((".sqlite3",".sqlite",".db")) else open(p,"rb").read()).hexdigest())'
# PYMS (cor3): does lamp-memory answer its socket? {"op":"status"} is a read the socket knows (memory protocol.rs:49,
# :319 @c0215a69db; a bare {"op":"status"} in its test :1819) -> "memory answers" | "memory silent"
PYMS='import json,socket,sys
s=socket.socket(socket.AF_UNIX); s.settimeout(5)
try: s.connect(sys.argv[1]); s.sendall(b"{\"op\":\"status\"}\n"); r=json.loads(s.makefile().readline() or "{}")
except (OSError,ValueError): r={}
print("memory","answers" if isinstance(r,dict) and r.get("ok") is True else "silent")'
# PYSC (SEEDCHECK, the lead 5 Dec): lamp-memory's store read on a COPY (PYMAX's pattern: the db + its -wal copied to a
# temp dir, the live store never opened), counts only, never a word: entries per scope (W id / R id or the room's
# "everyone" / other) x kind (exchange, kept, observation, other) x day bucket (0..-7, -8..-28, -29..-84, older), from
# at_unix_ms against the lamp's local midnight; then per planned ref (plan.py seedrefs: type, qid, corpus id, W|R) 1 if
# its store id is a live row of that scope. Fifth's HOLD (cor5): append_linked returns add()'s id (days_protocol.rs:879-897
# -> days.rs:1038), next_id(person) (days.rs:3409), a PER-PERSON counter, not the global rid AUTOINCREMENT
# (days.sql:12-14, UNIQUE(person,id)), all @dd42456622: so rows are keyed (person, id).
PYSC='import json,os,shutil,sqlite3,sys,tempfile,time
db,idsf,widf,ridf,refsf=sys.argv[1:6]
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(db+s): shutil.copy2(db+s,os.path.join(t,"x"+s))
  c=sqlite3.connect(os.path.join(t,"x"))
  ids=json.load(open(idsf)) if os.path.exists(idsf) else {}
  w=open(widf).read().strip(); r=open(ridf).read().strip() if os.path.exists(ridf) else "everyone"
  sc={w:"W",r:"R"}; lt=time.localtime(); mid=time.mktime((lt.tm_year,lt.tm_mon,lt.tm_mday,0,0,0,0,0,-1))*1000
  def b(ms):
    d=0 if ms>=mid else int((mid-ms-1)//86400000)+1
    return "0..-7" if d<=7 else "-8..-28" if d<=28 else "-29..-84" if d<=84 else "older"
  act="active" in [x[1] for x in c.execute("pragma table_info(entries)")]
  q="select person,id,kind,at_unix_ms"+(",active" if act else ",1")+" from entries"
  n={}; live=set()
  for p,i,k,ms,a in c.execute(q):
    key=(sc.get(p,"other"),k if k in ("exchange","kept","observation") else "other",b(ms or 0)); n[key]=n.get(key,0)+1
    if a: live.add((p,i))
  for key in sorted(n): print("bucket",*key,n[key])
  for l in open(refsf):
    ty,qq,ref,s=l.rstrip("\n").split("\t"); sid=ids.get(ref)
    print("ref",ty,qq,ref,s,1 if sid is not None and ((w if s=="W" else r),int(sid)) in live else 0,sid if sid is not None else "-")
except sqlite3.DatabaseError as e: print("seedcheck unread",type(e).__name__)
finally: shutil.rmtree(t)'
# PYS: lamp-schedule's OWN store over its socket (V2 3 Dec 02:4x: the due topic counts what is due, not what is set, so
# Finn's run left its S6 reminder live behind "pending 0 from 0"). Pattern: fifth/kit-b100/lampio.py 5de44dbf75c8.
#   list -> "sched n=N ids=a,b" (ids "-" when none); no socket -> "sched unread" (absent is never 0 here)
#   cancel ID -> refuses 260 and any id not listed now; status guard, then cancel -> "cancel ID ok=True|False"
PYS='import json,os,socket,sys
P="/run/lampos-schedule/call.sock"
def ask(r):
  s=socket.socket(socket.AF_UNIX); s.settimeout(10); s.connect(P); s.sendall((json.dumps(r)+"\n").encode()); return json.loads(s.makefile().readline() or "{}")
def ids():
  out,a=[],0
  while True:
    r=ask({"op":"list_set","after_id":a,"limit":8})
    if not r.get("ok"): raise OSError("list")
    out+=[int(i["id"]) for i in r.get("items") or []]
    if r.get("next_after_id") is None: return out
    a=int(r["next_after_id"])
try:
  l=ids()
except (OSError,ValueError,KeyError):
  print("sched unread"); sys.exit(0)
if sys.argv[1]=="list": print("sched n=%d ids=%s"%(len(l),",".join(map(str,sorted(l))) or "-"))
else:
  i=int(sys.argv[2])
  if i==260 or i not in l: print("cancel %d refused"%i); sys.exit(0)
  st=ask({"op":"status"}); g={"store_id":st["store_id"],"revision":st["revision"],"request_id":os.urandom(16).hex()}
  print("cancel %d ok=%s"%(i,ask({"op":"cancel","guard":g,"id":i}).get("ok")))'
PYSQ=$(printf %q "$PYS")
PYMAX='import sqlite3,sys,shutil,tempfile,os
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  try: print("maxrid",sqlite3.connect(os.path.join(t,"x")).execute("select coalesce(max(rid),0) from entries").fetchone()[0])
  except sqlite3.OperationalError: print("maxrid",0)   # no store or no entries table yet: absent counts 0
finally: shutil.rmtree(t)'
PYMQ=$(printf %q "$PYM")
# PYK DB MARK WORD (ONLY=DATES): the kept rows past MARK whose text carries WORD (the case's own made-up word), on a copy
# of the staged store: "kept RID b64(text)" each, then "keptn N". No other row leaves the lamp. A schema it cannot read:
# "kepterr" (never a 0). The pre-read runs it once with the mark past the store's last rid (nothing can match): "keptn 0".
PYK='import base64,os,shutil,sqlite3,sys,tempfile
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  n=0
  try:
    for r,x in sqlite3.connect(os.path.join(t,"x")).execute("select rid,coalesce(text,\x27\x27) from entries where kind=\x27kept\x27 and rid>? order by rid",(int(sys.argv[2]),)):
      if sys.argv[3].lower() in x.lower(): n+=1; print("kept",r,base64.b64encode(x.encode()).decode())
    print("keptn",n)
  except sqlite3.OperationalError: print("kepterr")
finally: shutil.rmtree(t)'
# PYA DB IDFILE SPECB64 (Leo, 3 Dec): the lamp's answer text to the kit's OWN played questions, on a copy of the staged
# store. SPEC lines: qid, arm, request, lo_ms, hi_ms, where [lo, hi) runs from that request's heard line to the next
# request's heard line in the journal (any request: a room-sound one too). An exchange row is stamped when its exchange
# finished (voice remember.rs hand_on: wall - age), so only that request's row falls inside. Walter's scope or the room's
# only (a key that is not a person id, as seed.py scopeof); no other row is read out. Prints qid, arm, request, b64(said).
PYA='import base64,os,re,shutil,sqlite3,sys,tempfile
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  c=sqlite3.connect(os.path.join(t,"x")); w={open(f).read().strip() for f in sys.argv[2].split(",") if os.path.exists(f)}
  for l in base64.b64decode(sys.argv[3]).decode().splitlines():
    q,a,r,lo,hi=l.split("\t")
    for p,s in c.execute("select person,coalesce(said,\x27\x27) from entries where kind=\x27exchange\x27 and at_unix_ms>=? and at_unix_ms<? order by at_unix_ms",(int(lo),int(hi))):
      if p in w or not re.match(r"^p-[0-9a-f]{16}$",p or ""): print(q,a,r,base64.b64encode(s.encode()).decode(),sep="\t")
finally: shutil.rmtree(t)'

# PYO DB MARK T0MS CODES (ONLY=OBS2): Walter's observation rows past MARK on a copy of the staged store, by rid, active,
# category and which kit words (CODES: comma list, '/' an alternate; each printed by its first) the text carries, and
# the rid that replaced it; his kept rows' kit words; his tidy jobs since T0MS: how many exchange ids they name and
# how many twice. Walter = the one person id whose exchanges past MARK carry a kit word (else whose observations are
# past MARK). Never a text, an id or a word of anyone else's: counts, rids, categories and the kit's own words only.
# "o2end" last; a schema it cannot read: "o2err" (never a 0).
PYO='import hashlib,json,os,re,shutil,sqlite3,sys,tempfile
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  m,t0=int(sys.argv[2]),int(sys.argv[3]); cs=[c.split("/") for c in sys.argv[4].split(",")]; P=re.compile(r"^p-[0-9a-f]{16}$")
  def has(x): return ",".join(c[0] for c in cs if any(a in (x or "").lower() for a in c)) or "-"
  try:
    c=sqlite3.connect(os.path.join(t,"x"))
    ws=sorted({p for p,h in c.execute("select person,heard from entries where kind=\x27exchange\x27 and rid>?",(m,)) if P.match(p or "") and has(h)!="-"})
    if not ws: ws=sorted({p for (p,) in c.execute("select person from entries where kind=\x27observation\x27 and rid>?",(m,)) if P.match(p or "")})
    if len(ws)!=1: print("wid none" if not ws else "wid many %d"%len(ws))
    else:
      w=ws[0]; print("wid",hashlib.sha256(w.encode()).hexdigest()[:8]); rp=dict(c.execute("select older,newer from replacements"))
      for r,a,k,x in c.execute("select rid,active,coalesce(category,\x27-\x27),text from entries where person=? and kind=\x27observation\x27 and rid>? order by rid",(w,m)): print("row",r,a,k,has(x),rp.get(r,"-"))
      kc=[has(x) for (x,) in c.execute("select text from entries where person=? and kind=\x27kept\x27 and rid>?",(w,m))]
      print("kept n=%d codes=%s"%(len(kc),",".join(x for x in kc if x!="-") or "-"))
      ids=[]; n=0; pd=0
      for st,i in c.execute("select state,input from jobs where person=? and at_unix_ms>=?",(w,t0)):
        n+=1; pd+=st=="pending"; ids+=json.loads(i or "{}").get("source_ids",[])
      print("jobs n=%d ids=%d distinct=%d dup=%d pending=%d"%(n,len(ids),len(set(ids)),len(ids)-len(set(ids)),pd))
    print("o2end")
  except (sqlite3.OperationalError,ValueError): print("o2err")
finally: shutil.rmtree(t)'

# ---- the follow (KIT-PRIMER 4): one live journalctl -f, picked on the lamp, into $OUT/follow.journal ----
FJ=$OUT/follow.journal
follow_start() { : >>"$FJ"; if [[ -n $DRY ]]; then log "DRY follow: journalctl -f -n 0 -o short-unix -u lamp-voice -u lamp-memory -u lamp-name | grep -aE <fixed strings> > follow.journal"; printf '%s\n' "$FRX" >"$OUT/follow-rx.txt"; return; fi   # cor10: the filter itself, for the DRY's real-line check
  LF=${LREAL:-$L}; ${LF/ssh -n/ssh} "sudo -n journalctl -f -n 0 -o short-unix -u lamp-voice -u lamp-memory -u lamp-name | grep --line-buffered -aE $(printf %q "$FRX")" >>"$FJ" 2>/dev/null &
  FPID=$!; log "follow: pid $FPID into ${FJ#$HERE/}"; }
# The judge's readers: FILE, SINCE (lamp epoch s; 0 for a replay with no stamps). From kit-9329's jx/rq, on the file.
since() { awk -v t="$2" '$1+0 >= t' "$1"; }
fl_heard() { since "$1" "$2" | grep -oE 'request [0-9]+ heard [0-9]+ words' | awk -v m="${3:-0}" '$2+0 > m+0 {print $2, $4; exit}'; }
fl_faa() { since "$1" "$3" | grep -oE "request $2 first answer audio [0-9]+ ms" | head -1 | awk '{print $6}'; }
fl_calls() { since "$1" "$3" | grep -E "request $2: tools: " | grep -oE 'calls=[^ ]+' | head -1; }
fl_count() { since "$1" "$2" | grep -cF -- "$3"; }
# the requests the voice opened (heard, held as no call yet, or handed to the model: tools), each counted once
roomlines() { grep -oE 'request [0-9]+( heard [0-9]+ words|: a line with no call yet|: tools: )' "$1" | awk '{print $2+0}' | sort -u | grep -c .; }
# o2fold FILE FROM [TO] (ONLY=OBS2): the observation pass in [FROM, TO): folds sent (and the exchanges they name), left,
# "every exchange observed at a fold", "nothing left to observe", and each result line (proposed .. kept M, refused,
# nothing usable, busy, nobody known, closed by a forget) given to the oldest fold still waiting for one, else to a
# conversation's end. One job at a time on the observation thread, so results come in the order the jobs went.
# ponytail: an end queued before a fold and answered after it would be counted as the fold's; the store's rows decide.
o2fold() { since "$1" "$2" | awk -v e="${3:-9999999999}" -v F="$F_FOLD" -v L="$F_FOLDL" -v G="$F_OFORGOT" -v A="$F_FOLDALL" '
  $1 + 0 >= e {exit}
  index($0, F) {s++; if (match($0, /exchanges=[0-9]+/)) x += substr($0, RSTART + 10, RLENGTH - 10); p++; next}
  index($0, L) {l++; next}
  index($0, A) {a++; next}
  /conversation end had nothing left to observe/ {n++; next}
  /observation pass: proposed [0-9]+ kept [0-9]+/ {match($0, /kept [0-9]+/); k = substr($0, RSTART + 5, RLENGTH - 5) + 0; r = 1}
  /observation pass: proposed [0-9]+ refused/ || /observation pass: the model gave nothing usable/ || /observation pass busy;/ || /not observed, closed with nothing kept/ {k = 0; r = 1}
  index($0, G) {k = 0; r = 1; g++}
  r {if (p > 0) {p--; fr++; kf += k} else {er++; ke += k}; r = 0}
  END {printf "sent %d exch %d left %d all %d none %d fres %d kf %d eres %d ke %d forgot %d wait %d\n", s, x, l, a, n, fr, kf, er, ke, g, p}'; }

# ---- Mac helpers ----
# callhello = Sixth's proven call (sixth/clips-5032/hello.wav 03c0eb218b6f, "Hey Lamp, are you there?", round 3): the
# index names it by its absolute path; every other clip is ours.
clip() { local p; p=$(awk -F'\t' -v i="$1" '$1==i {print $2; exit}' "$IDX"); [[ $p == /* ]] && echo "$p" || echo "$HERE/clips/$1.wav"; }
screenclear() { if [[ -n $DRY ]]; then log "DRY screen-clear ${SPK:-kai}: clear"; return 0; fi
  local o; o=$("$SCLR" "${SPK:-kai}" 2>&1) && return 0
  hardstop "the screen beside $LAMP is not clear before a face probe: $(tr '\n' ' ' <<<"$o")"; }
camframe() { if [[ -n $DRY ]]; then log "DRY camera frame $1 (kept in frames/)"; return 0; fi
  mkdir -p "$HERE/frames"; local f; f="$HERE/frames/$1-$(date +%H%M%S).jpg"
  # cor12e (NEXT-FREEZE 18a, Finn 7 Dec 00:50): lamp-eyes may be reopening its camera (DeadlineExceeded, back in ~5 s):
  # up to 4 reads 5 s apart (~15 s) before the STOP, each miss logged
  local i; for i in 1 2 3 4; do
    if q frame "base64 /run/lampos-eyes/sight.jpg" | base64 -d >"$f" 2>/dev/null && [[ -s $f ]]; then
      log "camera frame: frames/${f##*/} (the screen as $LAMP sees it, kept here only)$( (( i > 1 )) && echo "; read $i of 4")"; return 0; fi
    log "camera frame: read $i of 4 gave no frame (lamp-eyes may be reopening its camera)"; (( i < 4 )) && nap 5; done
  hardstop "no camera frame from $LAMP (4 reads, 5 s apart)"; }
# tscr blank|idle FILE: show-at.sh only (never Chrome), every face shown followed by screenclear
# 7 Dec (Lead/Leo, Jade's 2 System Settings windows): blank is a full-screen black cover (cover-black.png in show-at's
# viewer, at the shielding level), never the bare desktop, so a window left open under it never shows to the camera
# and screen-clear.sh judges only what is in front of the viewer. The cover comes down at the put-back (rowback).
COVER=$HERE/cover-black.png
tscr() { case $1 in blank) showat open "$COVER" || hardstop "show-at: no black cover"; screenclear;; idle) showat open "$2"; screenclear;; esac
  # DRY_CASE=noface: run 2135's VOID, the eyes count no screen face (the preflight must stop)
  [[ -n $DRY ]] && case $1 in blank) DRY_FACES=0 DRY_SHOWN=;; idle) DRY_SHOWN=$2; [[ ${DRY_CASE:-} == noface || ( ${DRY_CASE:-} == bnotcounted && $2 == "${BF:-}" ) ]] && DRY_FACES=0 || DRY_FACES=1;; esac; return 0; }
[[ -n $DRY ]] || { playat() { LAMP_SPEAKER=$SPK "$V2B/play-at.sh" "$1"; }; showat() { LAMP_SPEAKER=$SPK "$V2B/show-at.sh" "$@" >/dev/null; }; }
# probes N: the face count read 3 times (KIT-PRIMER 3), each must count N (a count the leg needs: stays exact)
# atdesk LOOKS_WITH_A_FACE OF MAX_HEIGHT: true when a face sits at the desk (Leo 4 Dec 15:0x): a face in most of the
#   looks, or one >= 0.2 of the frame high (a seated sitter ~0.29; Nova's passer-by 0.053-0.133). Else a passer-by.
atdesk() { awk -v n="$1" -v of="$2" -v h="$3" 'BEGIN {exit !(n * 2 > of && h + 0 >= 0.2)}'; }
# clear0: the screen dark, the desk clear (3 looks): stops only at atdesk or an unread look; a passer-by is logged
clear0() { local i n h c=0 hm=0 o=""; for i in 1 2 3; do read -r n h <<<"$(facesh)"; o="$o $n"; nap 2
    [[ $n =~ ^[0-9]+$ ]] || { log "face count x3 (want 0):$o (unread)"; return 1; }
    (( n > 0 )) && { c=$((c + 1)); hm=$(awk -v a="$hm" -v b="$h" 'BEGIN {print (b + 0 > a + 0) ? b : a}'); }; done
  log "face count x3 (want 0):$o"; atdesk "$c" 3 "$hm" && return 1
  (( c == 0 )) || log "passer-by: $c/3 looks, max height $hm: logged, not a stop"; return 0; }
probes() { local i n o=""; for i in 1 2 3; do n=$(faces); o="$o $n"; nap 2; done; log "face count x3 (want $1):$o"; [[ $o == " $1 $1 $1" ]]; }
turn() { if [[ -z $FINN ]]; then my_turn "$KIT"; return; fi
  local l; l=$(head -1 "$HOME/lamp-rows/${LAMP#lamp-}-next" 2>/dev/null); [[ ${l%% *} == "$KIT" ]] && lamplock status 2>&1 | grep -q 'is free'; }
lamplock() { if [[ -n $DRY ]]; then echo "DRY lamp-lock $LAMP $*" >&2; [[ $1 == status ]] && echo "$LAMP is free"; return 0; fi
  "$LOCK" $LAMP "$@"; }
# vstate [KEY]: the voice state; KEY names the read (ya_C reads its ccut onset as vonset)
vstate() { q "${1:-vstate}" "tail -n +2 /run/lampos-bus/voice/state/latest 2>/dev/null | grep -oE '[a-z]+\"}' | tr -d '\"}'"; }
# KIT-PRIMER 2 (2 Dec): a known file that is absent counts 0, never '' (#8903 VOID 22:54)
faces() { q faces "if [ -f $FT ]; then tail -n +2 $FT 2>/dev/null | jq -r '(.faces // []) | length' 2>/dev/null || echo unread; else echo 0; fi"; }
# facesh: "COUNT MAX_HEIGHT" of one look (counts and sizes only)
facesh() { q facesh "if [ -f $FT ]; then tail -n +2 $FT 2>/dev/null | jq -r '(.faces // []) | [length, ([0, (.[] | .ymax - .ymin)] | max)] | @tsv' 2>/dev/null || echo unread; else echo '0 0'; fi"; }
sched() { q sched "python3 -I -c $PYSQ list"; }   # "sched n=N ids=..." or "sched unread"
nsched() { local o; o=$(sched); [[ $o =~ n=([0-9]+) ]] && echo "${BASH_REMATCH[1]}" || echo unread; }
sids() { local o; o=$(sched); [[ $o =~ ids=([0-9,-]+) ]] && echo "${BASH_REMATCH[1]}" || echo unread; }
lnow() { q now "date +%s"; }
# quiet: resting twice 2 s apart (an answer over), 90 s cap: a related line (the same conversation)
quiet() { local end=$((SECONDS + 90)) s=; while (( SECONDS < end )); do s=$(vstate)
    if [[ $s == resting ]]; then nap 2; [[ $(vstate) == resting ]] && return 0; fi; nap 1; done
  hardstop "$LAMP not resting for 90 s before a play (state ${s:-unread}): no clip over its voice"; }
# quietlong: an unrelated line waits until the lamp has rested past the follow-on window (WITHIN_US, read from source)
# cor16 (the Lead 8 Dec 08:2x; Leo 4 Dec: people around a lamp are normal, a kit never stops for them): in ONLY=CORPUS the
# wait is ROOMWAIT_S (300 s) and a lamp kept busy by room talk only skips THIS ask (ask1: ROOM-BUSY, its own count, out
# of the score); ask() stops the run after ROOMBUSY_N (5) asks in a row: by then ~25 min of the slot went to room talk.
# Every other mode keeps the 150 s hard stop. Nova 8 Dec 08:11 (real-nova-roombusy-1208): 12 worded requests in 10 min.
ROOMWAIT_S=300 ROOMBUSY_N=5 RBN=0
quietlong() { local cap=$( [[ $ONLY == CORPUS ]] && echo $ROOMWAIT_S || echo 150 ) r=0 s=; local end=$((SECONDS + cap)); while (( SECONDS < end )); do s=$(vstate)
    if [[ $s == resting ]]; then r=$((r + 2)); (( r > FOLLOW_S + 1 )) && return 0; else r=0; fi; nap 2; done
  [[ $ONLY == CORPUS ]] && { RBS=${s:-unread}; return 1; }
  hardstop "$LAMP did not rest $((FOLLOW_S + 2)) s in a row within 150 s (state ${s:-unread}): no unrelated clip inside its follow-on window"; }
settle() { local end=$((SECONDS + 90)); while (( SECONDS < end )); do [[ $(vstate) == resting ]] && break; nap 2; done; nap 2; }
# every kit play's lamp time (Fifth 2a): plan.py's cut rule takes the first request heard after each play as the kit's
play() { stopcheck; [[ $ONLY == CORPUS ]] && echo "$(lnow) $1" >>"$OUT/kit-plays.txt"; if [[ -n $FINN ]]; then playat "$(clip "$1")"; else afplay "$(clip "$1")"; fi; [[ -n $DRY ]] && dry_after_play "$1"; true; }
stopcheck() { [[ -e $HERE/STOP ]] || return 0; V "STOPPED by the STOP file (put-back runs)"; exit 2; }
V() { RES="${RES:+$RES | }$*"; log "VERDICT $*"; }
left() { (( SECONDS - TSTART < (MIN - 5) * 60 )); }
# Run 2144 on Alex (round 3): with LAMP_SIMPLE_CALL a clip is answered only as a call or inside the follow-on window.
# call(): resting twice, Sixth's hello (a real call), its "first answer audio" and "its answer is played", then voice/state
# out of speaking: the window is open, and the ask goes in at once. An ask right after the lamp's last answer (state not
# speaking or thinking, under FOLLOW_S - 8 s since that answer ended, LAE) goes straight in; any other ask is called first.
# A held-back ask (F_SIMPLE) is a REPLAY after a call, never a FAIL; held twice, that ask is VOID.
fl_held() { since "$1" "$3" | grep -F "request $2: " | grep -cF "$F_SIMPLE"; }
fl_played() { since "$1" "$3" | grep -F "request $2: " | grep -cF 'its answer is played'; }
out_of_speech() { local end=$((SECONDS + 60)) s=; while (( SECONDS < end )); do s=$(vstate); [[ $s != speaking && $s != thinking ]] && return 0; nap 1; done; return 1; }
# hellos held / answered: before staging (the installed voice, V2 23:3x), then per arm on the staged voice
HB_H=0 HB_A=0 HO_H=0 HO_A=0 HN_H=0 HN_A=0 PHELD=0 HMAX=${HMAX:-50} HMIN=6
# V2 + KIT-PRIMER 2 (2 Dec 23:4x, #9391 c7351897351): a held hello is usually lamp-name's score under its bar. Per hello:
# lamp-name's best line in the 12 s after the play (heard > near > under, max score) and the body's pose from
# body/joint_states (shoulder position[1]: over 0.75 rad stood, under 0.2 folded, between moving; Fifth's kit-whine
# thresholds, measured on 52e6: the raw value is logged too). A held hello with a near score is a rig replay.
JSB=/run/lampos-bus/body/joint_states/latest
pose() { local p; p=$(q pose "tail -n1 $JSB 2>/dev/null | jq -r '.position[1]' 2>/dev/null")
  awk -v p="$p" 'BEGIN { if (p !~ /^-?[0-9.]+$/) print "unknown -"; else printf "%s %.2f\n", (p > 0.75 ? "stood" : (p < 0.2 ? "folded" : "moving")), p }'; }
fl_score() { since "$1" "$2" | awk -v e="$(( $2 + 12 ))" '$1+0 <= e' | grep -oE '(near|heard) its name: score=[0-9.]+|under its bars: best=[0-9.]+' \
  | awk '{k=$1; split($NF, a, "="); v=a[2]+0; if (k=="heard") h=(v>h?v:h); else if (k=="near") n=(v>n?v:n); else u=(v>u?v:u)}
    END {if (h) printf "heard %.3f\n", h; else if (n) printf "near %.3f\n", n; else if (u) printf "under %.3f\n", u; else print "none -"}'; }
hrec() { printf '%s\t%s\t%s\t%s\n' "$1" "$2" "$3" "$4" >>"$OUT/hellos.tsv"; }   # where held|answered|other "name score" "pose value"
hsum() { [[ -f $OUT/hellos.tsv ]] && awk -F'\t' '{split($3, n, " "); split($4, b, " "); w=$1; t[w]++; if ($2=="held") {h[w]++; if (n[1]=="near") nr[w]++}
    c[w, $2, b[1]]++; if (n[2] != "-") {s[w, $2]=s[w, $2] " " n[2]}}
  END {for (w in t) {printf "%s: held %d/%d (near-score misses %d, rig replays); held by pose stood %d folded %d moving %d; answered by pose stood %d folded %d moving %d; held scores:%s; answered scores:%s\n",
    w, h[w], t[w], nr[w], c[w,"held","stood"], c[w,"held","folded"], c[w,"held","moving"], c[w,"answered","stood"], c[w,"answered","folded"], c[w,"answered","moving"], s[w,"held"], s[w,"answered"]}}' "$OUT/hellos.tsv" | sort | sed 's/^/hellos /'
  hsum0; }
hsum0() { echo "hellos held/answered (LAMP_SIMPLE_CALL): before staging $HB_H/$((HB_H + HB_A)) held on the installed voice; staged OFF $HO_H/$((HO_H + HO_A)) held; staged ON $HN_H/$((HN_H + HN_A)) held"; }
# hcnt H|A: one CALL counted in its arm (H: all 3 of its hellos held). V2: past ~HMAX % held in the OFF arm (>= HMIN hellos) the row stops as VOID
hcnt() { if [[ $ARM == on ]]; then eval "HN_$1=\$((HN_$1 + 1))"; else eval "HO_$1=\$((HO_$1 + 1))"; fi
  if [[ $ARM == off ]] && (( HO_H + HO_A >= HMIN && HO_H * 100 > HMAX * (HO_H + HO_A) )); then
    V "VOID: the staged voice held $HO_H of $((HO_H + HO_A)) calls in the OFF arm (each 3 hellos, all held) (over ${HMAX}%): stopped, not ground through (V2)"; exit 0; fi; }
# KIT-PRIMER 2 (2 Dec): under LAMP_SIMPLE_CALL ~1 hello in 3 is held back: up to 3 hellos, each after quiet() on voice/state
# A held hello is played again (up to 3): only a call whose 3 hellos are all held counts held for the VOID rule
#   (Leo 4 Dec 15:0x: office talk over a hello is normal; Nova 14:53 held 4 in a row under room talk)
call() { local h; CHELD=0; for h in 1 2 3; do call1 "$h" && return 0; done
  (( CHELD == 3 )) && hcnt H; echo "CALL: 3 hellos, none answered ($CHELD held)"; return 1; }
call1() { local tc end line n ps sc
  quiet; ps=$(pose); tc=$(lnow); CT=${CT:-$tc}; play callhello; end=$((SECONDS + 30)); line=""
  while (( SECONDS < end )); do nap 1; line=$(fl_heard "$FJ" "$tc"); [[ -n $line ]] && break; done
  [[ -n $line ]] || { sc=$(fl_score "$FJ" "$tc"); hrec "staged-$ARM" other "$sc" "$ps"; echo "CALL not heard (hello $1 of 3; lamp-name $sc; body $ps)"; return 1; }; n=${line%% *}; CREQ=$n
  # DRY cuthellomiss: this hello's request goes unrecorded (as a late heard line would): only the play window finds it
  if [[ ${DRY_CASE:-} == cuthellomiss && ${DRY_CUTN:-0} -ge 1 && -z ${DRY_HM:-} ]]; then DRY_HM=1; else echo "$n" >>"$OUT/kit-reqs.txt"; fi   # the kit's own requests (the cut rule tells room lines by them)
  end=$((SECONDS + 40)); while (( SECONDS < end )); do
    (( $(fl_held "$FJ" "$n" "$tc") > 0 )) && { nap 2; sc=$(fl_score "$FJ" "$tc"); hrec "staged-$ARM" held "$sc" "$ps"
      echo "CALL request $n held back (hello $1 of 3; lamp-name $sc; body $ps$( [[ $sc == near* ]] && echo '; a near-score miss: rig replay'))"; CHELD=$((CHELD + 1)); return 1; }
    [[ -n $(fl_faa "$FJ" "$n" "$tc") ]] && (( $(fl_played "$FJ" "$n" "$tc") > 0 )) && break; nap 1; done
  (( SECONDS < end )) || { echo "CALL request $n: no answer played in 40 s (hello $1 of 3)"; return 1; }
  out_of_speech || { echo "CALL request $n: still speaking after 60 s"; return 1; }
  sc=$(fl_score "$FJ" "$tc"); hrec "staged-$ARM" answered "$sc" "$ps"
  hcnt A; LAST_ANS=$SECONDS; echo "CALL request $n answered (hello $1 of 3; lamp-name $sc; body $ps); window open"; return 0; }
# stand: Alex folds ~4 min after its last turn and looks at no face while folded (KIT-PRIMER 3, Fifth, 2 Dec): every face
# show and face probe comes within 3 min of an answered turn, else a call() first.
stand() { (( SECONDS - ${LAST_ANS:--99999} < 180 )) && return 0; call >>"$OUT/log.txt" 2>&1 && return 0; log "stand: the call was not answered"; return 1; }
# pcall: PREFLIGHT_ONLY's one hello (V2's ruling, 2 Dec): the lamp free and resting, the Mac at 70, Sixth's hello once;
# its turn read from the journal (no follow yet) and logged: request, heard words, first audio, answer played.
pcall() { local h; for h in 1 2 3; do pcall1 "$h" && return 0; done; return 1; }
pcall1() { local tc n="" line="" end f ps sc PF=$OUT/pre-follow.journal W=${PWHERE:-preflight}
  PHELD=0; quiet; ps=$(pose); tc=$(lnow); play "${HCLIP:-callhello}"; end=$((SECONDS + 40))
  while (( SECONDS < end )); do nap 2
    q pj "journalctl -u lamp-voice -u lamp-name --since @$tc --no-pager -o short-unix | grep -aE $(printf %q "$FRX")" >"$PF"
    line=$(fl_heard "$PF" "$tc"); [[ -n $line ]] || continue; n=${line%% *}
    (( $(fl_held "$PF" "$n" "$tc") > 0 )) && { PHELD=1; break; }
    f=$(fl_faa "$PF" "$n" "$tc"); if [[ -n $f ]] && (( $(fl_played "$PF" "$n" "$tc") > 0 )); then out_of_speech
      sc=$(fl_score "$PF" "$tc"); hrec "$W" answered "$sc" "$ps"
      log "PREFLIGHT hello $1 of 3: request $n heard ${line#* } words, first audio $f ms, its answer played (lamp-name $sc; body $ps)"; LAST_ANS=$SECONDS; return 0; fi; done
  sc=$(fl_score "$PF" "$tc"); hrec "$W" "$( [[ $PHELD == 1 ]] && echo held || echo other)" "$sc" "$ps"
  log "PREFLIGHT hello $1 of 3 (lamp-name $sc; body $ps): not answered (request ${n:-none}$( [[ -n $n ]] && (( $(fl_held "$PF" "$n" "$tc") > 0 )) && echo ', held back'))"; return 1; }
# stray: a short request (K <= 2, "Hey Lamp" cut off by speech to text) followed within 6 s by one with the clip's words
# is that cut: the later request is the ask (Finn 3 Dec 00:4x, l2q: request 13 heard 2, request 14 heard 7 and answered;
# Alex 2 Dec d3b, s3-f1 the same shape). Logged; the short one is never judged.
stray() { local c end l2 r2 k2 t0; (( K <= 2 )) || return 0; c=$(jd_clip_words "$IDX" "$ASKC") || return 0; (( c > 4 )) || return 0
  t0=$(since "$FJ" "$T" | grep -F "request $REQ heard " | head -1 | awk '{print int($1)}'); end=$((SECONDS + 8))
  while (( SECONDS < end )); do l2=$(fl_heard "$FJ" "$T" "$REQ"); [[ -n $l2 ]] && break; nap 1; done
  [[ -n $l2 ]] || return 0; read -r r2 k2 <<<"$l2"
  (( k2 >= c - 2 && k2 <= c + 2 )) || return 0
  [[ -z $t0 ]] || (( $(since "$FJ" "$T" | grep -F "request $r2 heard " | head -1 | awk '{print int($1)}') - t0 <= 6 )) || return 0
  echo "STRAY request $REQ heard $K words, then request $r2 heard $k2 within 6 s: the cut 'Hey Lamp', $r2 is the ask"; REQ=$r2 K=$k2; }
# answered: the ask's answer (first audio, or a hold) seen, then the state out of speaking; LAE = when it ended
answered() { local end=$((SECONDS + 90))
  while (( SECONDS < end )); do [[ -n $(fl_faa "$FJ" "$REQ" "$T") ]] && break; (( $(fl_held "$FJ" "$REQ" "$T") > 0 )) && return 0; nap 1; done
  out_of_speech; LAE=$SECONDS LAST_ANS=$SECONDS; }
# ask QID CLIP U|R: one asked line, judged on the follow: "request N heard K words" against the clip's own words
# (jd_heard_vs_clip: a mis-hear is a replay, never a FAIL; jd_retry: 3 tries, then VOID for this ask only).
ask1() { local end line s direct=
  if [[ $ASKREL == R && -z $FORCECALL ]]; then s=$(vstate)
    [[ $s != speaking && $s != thinking ]] && (( SECONDS - ${LAE:--999} < FOLLOW_S - 8 )) && direct=1; fi
  if [[ -z $direct ]]; then [[ -n ${NOCALL:-} ]] && { echo "VOID $ASKC: the window the lamp's last words opened has closed, and no call may come before it (NOCALL)"; return $JD_VOID; }
    [[ $ASKREL == U && -z $FORCECALL ]] && { quietlong || { echo "ROOM-BUSY $ASKC: the lamp did not rest $((FOLLOW_S + 2)) s in a row within ${ROOMWAIT_S} s (state ${RBS:-?}): skipped, out of the score"; return $JD_VOID; }; }
    call || { echo "NOT-CALLED $ASKC: the call was not answered: replay"; FORCECALL=1; return $JD_REPLAY; }; fi
  FORCECALL=; T=$(lnow); play "$ASKC"; end=$((SECONDS + 40)); line=""
  while (( SECONDS < end )); do nap 2; line=$(fl_heard "$FJ" "$T" "${CREQ:-0}"); [[ -n $line ]] && break; done
  [[ -n $line ]] || { echo "NOT-HEARD $ASKC: no 'request N heard K words' in 40 s: replay"; FORCECALL=1; return $JD_REPLAY; }
  read -r REQ K <<<"$line"; stray; answered
  if (( $(fl_held "$FJ" "$REQ" "$T") > 0 )); then HELDN=$((HELDN + 1)); FORCECALL=1
    (( HELDN >= 2 )) && { echo "VOID $ASKC: held back twice (LAMP_SIMPLE_CALL): this ask only"; return $JD_VOID; }
    echo "HELD $ASKC request $REQ: '$F_SIMPLE': replay after a call"; return $JD_REPLAY; fi
  FAA=$(fl_faa "$FJ" "$REQ" "$T"); CALLS=$(fl_calls "$FJ" "$REQ" "$T")
  if grep -qE 'forget_(everything|my_face|all|sessions)' <<<"$CALLS"; then
    V "STOPPED: request $REQ called $(grep -oE 'forget_(everything|my_face|all|sessions)' <<<"$CALLS" | head -1) (never played): put-back now"; exit 2; fi
  jd_heard_vs_clip "$K" "$IDX" "$ASKC" || { FORCECALL=1; return $JD_REPLAY; }; }
ask() { local rc; ASKQ=$1 ASKC=$2 ASKREL=$3 REQ="" K="" FAA="" CALLS="" T="" CT="" HELDN=0 FORCECALL= CREQ=0
  stopcheck; left || { log "$1: VOID (out of booked minutes)"; printf '%s\t%s\t-\t-\t-\t-\t-\t%s\t%s\t-\n' "$1" "$2" 3 "$ARM" >>"$OUT/asks.tsv"; return 3; }
  jd_retry "${ASKTRIES:-3}" ask1 >"$OUT/.ask" 2>&1; rc=$?; sed "s/^/$1 /" "$OUT/.ask" >>"$OUT/log.txt"; grep -E 'HEARD|VOID|REPLAY|NOT-|HELD|CALL|ROOM-BUSY' "$OUT/.ask" | sed "s/^/$1 /" >&2
  if grep -q '^ROOM-BUSY ' "$OUT/.ask"; then RBN=$((RBN + 1)); echo "$1" >>"$OUT/roombusy.txt"   # cor16: its own count
    (( RBN >= ROOMBUSY_N )) && hardstop "$LAMP: room busy for $RBN asks in a row (each waited ${ROOMWAIT_S} s for $((FOLLOW_S + 2)) s of rest): the slot is lost to room talk"
  else RBN=0; fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "$2" "${T:--}" "${REQ:--}" "${K:--}" "${FAA:--}" "${CALLS:-calls=-}" "$rc" "$ARM" "${CT:-${T:--}}" >>"$OUT/asks.tsv"
  log "$1 ($2, $ARM): request ${REQ:-?} heard ${K:-?} first audio ${FAA:-?} ms ${CALLS:-no tools line} rc $rc"; return $rc; }
askcalls() { awk -F'\t' -v q="$1" -v a="$ARM" '$1==q && $9==a {c=$7} END {print c}' "$OUT/asks.tsv"; }

# ---- DRY: the fake lamp (one happy world; DRY_CASE=wrong|nonight|mishear, DRY_SHAFAIL=1, DRY_NOOWNER=1) ----
dfn() { echo "$(( 1764650000 + SECONDS + 1 )).000002 $LAMP lamp-name[77]: lamp-name: $*" >>"$FJ"; }
dfl() { echo "$(( 1764650000 + SECONDS + 1 )).000001 $LAMP lamp-voice[4242]: $*" >>"$FJ"; }
dry_after_play() { local n w c=none
  DRY_REQ=$((DRY_REQ + 1)); n=$DRY_REQ; w=$(jd_clip_words "$IDX" "$1")
  [[ ${DRY_CASE:-} == rkmishear && $1 == rn1 ]] && w=2   # REFKEEP: rn1 heard as 2 words on every play: that try not a sample
  [[ ${DRY_CASE:-} == yalate && $1 == yyes && ${DRY_YY:-0} == 1 ]] && SECONDS=$((SECONDS + 65))   # the second yes past HELD_FORGET_FOR
  [[ ${DRY_CASE:-} == mishear && $1 == l3q && -z $DRY_TRY ]] && { DRY_TRY=1; w=2; }
  [[ ${DRY_CASE:-} == corpusnohear && $1 == "${DRY_NOHEAR:-}" ]] && w=2   # CORPUS: that ask heard as 2 words on every play: VOID, NOSAMPLE
  [[ ${DRY_CASE:-} == datesmishear && $1 == dt1 ]] && w=2   # heard-vs-clip off on every play: 3 replays, VOID
  [[ ${DRY_CASE:-} == obs2mishear && $1 == o2f? ]] && w=2   # the forget heard as 2 words: its one try VOID
  [[ ${DRY_CASE:-} == richfewn && $ARM == on && " l4a l4b l9q " == *" $1 "* ]] && w=2
  case $1 in s6a) c=set_reminder:1;; cancel) c=cancel_reminder:1; [[ ${DRY_CASE:-} == remleft || ${DRY_CASE:-} == remstuck ]] || DRY_PEND=1;; l2k|l5k|s4k) c=remember:1;; d[tyn][0-9]) c=remember:1;; d*b|d*a|dmore|s5r) c=recall:1;; esac
  [[ $ONLY == OBS2 && $1 == o2f? ]] && c=forget:1
  [[ -n $PR_SW ]] && case $1 in r[onk][0-9]) [[ ${DRY_CASE:-} == rknorem ]] || c=remember:1;; ykeep|rcof2|hkeep) c=remember:1;; yforget|hforget) c=forget:1;;
    cr1|cr2) c=set_reminder:1;; ccut) [[ $ARM == on && ${DRY_CASE:-} != yastrip && ${DRY_CASE:-} != yalatecut && ${DRY_CASE:-} != yaguard ]] && c=cancel_reminder:1;; esac
  [[ $ONLY == DATES && $1 =~ ^d[tyn][0-9]$ ]] && { if [[ ${DRY_CASE:-} == datesnokeep && $1 == dy2 ]]; then c=none; elif (( w > 2 )); then dry_kept "$1"; fi; }
  [[ ${DRY_CASE:-} == j1recall && $1 == l1b ]] && c=recall:1   # J1 (#9390): l1b answered through a recall call
  [[ $1 == s6a ]] && DRY_PEND=2
  if [[ ${DRY_CASE:-} == stray && ( $1 == l2q || ( $ONLY == S5 && $1 == s5q ) ) && -z ${DRY_STRAY:-} ]]; then DRY_STRAY=1; dfl "lamp-voice second: request $n heard 2 words, the last 628 ms after the line ended"; DRY_REQ=$((DRY_REQ + 1)); n=$DRY_REQ; SECONDS=$((SECONDS + 3)); fi
  dfl "lamp-voice second: request $n heard $w words, the last 210 ms after the line ended"
  # cor10 DRY_CASE=nohits: no hits line on any corpus ask's turn (hits_ms / rest_ms "-", nothing crashes)
  if [[ ${DRY_CASE:-} == nohits ]] && grep -qx "$1" "$OUT/corpus/asks.qf" 2>/dev/null; then :
  elif [[ $ONLY == CORPUS && $DRY_FACES == 0 ]]; then dfl "lamp-voice second: request $n: memory told in 3 ms (the room's) hits_told=2 bytes_told=180 hits_path=room hits_turns_speaking=0 hits_turns_face=0 hits_turns_room=$n hits_whose=room hits_today_told=$((2 * n)) bytes_today_told=$((180 * n))"
  else dfl "lamp-voice second: request $n: memory told in 3 ms (theirs) hits_told=2 bytes_told=180 hits_path=face hits_turns_speaking=0 hits_turns_face=$n hits_turns_room=0 hits_whose=person-$([[ ${CORPUS_FACES:-1} == 2 && -n ${BF:-} && ${DRY_SHOWN:-} == "$BF" ]] && echo 2 || echo 1) hits_today_told=$((2 * n)) bytes_today_told=$((180 * n)) journal_told=1 journal_bytes_told=90$([[ $ARM == on ]] && echo " journal_cut=0")"; fi
  # cor10 DRY: one lookup line per corpus ask (the product's format, remember.rs lookup_line), its terms the clip's words
  # hashed with this run's salt (python reads the salt file; the value is never on a command line), its ids the ask's
  # refs' DRY store ids (seedcheck stub: seedrefs line + 100). DRY_CASE=nolookup: no lookup line at all.
  if [[ $ONLY == CORPUS && ${DRY_CASE:-} != nolookup ]] && grep -qx "$1" "$OUT/corpus/asks.qf" 2>/dev/null; then
    dfl "lamp-voice provider: $(python3 -I -c 'import hashlib,re,sys
salt=open(sys.argv[1]).read().strip(); t=[x for x in re.split(r"[\W_]+",sys.argv[2].lower()) if x]
ids=[int(l.split("\t")[0]) for l in sys.argv[3].splitlines() if l]
print("memory lookup op=search scope=%s terms=%d [%s] limit=8 ids=[%s]" % (sys.argv[4], len(t), " ".join(hashlib.sha256((salt+x).encode()).hexdigest()[:4] for x in t), ", ".join(map(str, ids))))' "$SALTF" "$(awk -F'\t' -v q="$1" '$1 == q {print $3; exit}' "$IDX")" "$(awk -F'\t' -v q="$1" '$2 == q {print NR + 100}' "$OUT/corpus/seedrefs.tsv" 2>/dev/null)" "$([[ $DRY_FACES == 0 ]] && echo room || echo theirs)")"; fi
  # the cut rule's DRY: cutroom (2 asks) / cutmany (20) cut by a room line (a request the kit never played); cutkit (1)
  # cut, and the newer request is the kit's own next call
  # (a cross ask is NOT TESTED in mode 1 before any cut: the stub cuts the other asks)
  # rleakcut: R's first 2 recall asks cut by the room (and they leak: the rleak answers)
  if [[ $ONLY == CORPUS && ( ${DRY_CASE:-} == cut* || ${DRY_CASE:-} == rleakcut ) ]] && grep -qx "$1" "$OUT/corpus/asks.qf" 2>/dev/null \
     && ! awk -F'\t' -v q="$1" '$4 == q && $6 ~ /^cross-/ {f = 1} END {exit !f}' "$OUT/corpus/plan.tsv" \
     && { [[ $DRY_CASE != rleakcut ]] || awk -F'\t' -v q="$1" '$4 == q && $1 == "R" && $6 !~ /^(forgot|private)$/ {f = 1} END {exit !f}' "$OUT/corpus/plan.tsv"; }; then
    local cm=0; DRY_CUTN=$(( ${DRY_CUTN:-0} + 1 )); [[ $DRY_CASE == cutroom ]] && cm=2; [[ $DRY_CASE == cutmany ]] && cm=20; [[ $DRY_CASE == cutkit || $DRY_CASE == cuthellomiss ]] && cm=1; [[ $DRY_CASE == cutleak ]] && cm=4; [[ $DRY_CASE == cutmid || $DRY_CASE == cutmidkit ]] && cm=2; [[ $DRY_CASE == rleakcut ]] && cm=2
    if (( DRY_CUTN <= cm )); then
      if [[ $DRY_CASE == cutmid* ]]; then   # mid-answer: the answer cut while it played by request n+1 (room) or the kit's next call
        dfl "lamp-voice second: request $n: 6 of its answer's 21 words were played, 2300 ms of it, before it was cut; request $((DRY_REQ + 1)) is asked with only those as its reply"
      else dfl "lamp-voice second: request $n: ended before its answer: a newer line began; its words wait for that line's verdict"; fi
      [[ $DRY_CASE == cutkit || $DRY_CASE == cuthellomiss || $DRY_CASE == cutmidkit ]] || { DRY_REQ=$((DRY_REQ + 1)); dfl "lamp-voice second: request $DRY_REQ heard 5 words, the last 300 ms after the line ended"; }; fi; fi
  if [[ $1 == callhello || $1 == hc* ]]; then local held=; if [[ ${DRY_CASE:-} == holdhigh && $ARM == off && -n ${STAGEDV:-} ]] && (( n % 3 != 0 )); then held=1
    elif [[ ${DRY_CASE:-} == holdall && $ARM == off && -n ${STAGEDV:-} ]] && (( n >= 48 )); then held=1
    elif [[ ${DRY_CASE:-} == hellotry && $1 == callhello ]] && (( n % 2 )); then held=1
    elif [[ ${DRY_CASE:-} == hellonever ]] || { [[ ${DRY_CASE:-} == hellotwice ]] && (( ${DRY_HH:-0} < 2 )); }; then held=1; fi
    if [[ -n $held ]]; then dfn "near its name: score=0.$(( 760 + n % 120 )) began_ms_ago=640"; else dfn "near its name: score=0.93$(( n % 10 )) began_ms_ago=700"; dfn "heard its name: score=0.93$(( n % 10 )) began_ms_ago=700"; fi
    [[ ${DRY_CASE:-} == hellotry && -n $held ]] && { dfl "lamp-voice second: request $n heard 6 words, the last 210 ms after the line ended"; dfl "lamp-voice second: request $n: $F_SIMPLE"; return 0; }; fi
  if [[ $1 == callhello && $ARM == off && -n ${STAGEDV:-} ]] && { { [[ ${DRY_CASE:-} == holdhigh ]] && (( n % 3 != 0 )); } || { [[ ${DRY_CASE:-} == holdall ]] && (( n >= 48 )); }; }; then dfl "lamp-voice second: request $n: $F_SIMPLE"; return 0; fi
  if [[ $1 == callhello ]] && { [[ ${DRY_CASE:-} == hellonever ]] || { [[ ${DRY_CASE:-} == hellotwice ]] && (( ${DRY_HH:-0} < 2 )); }; }; then
    DRY_HH=$(( ${DRY_HH:-0} + 1 )); dfl "lamp-voice second: request $n: $F_SIMPLE"; return 0; fi
  if [[ ${DRY_CASE:-} == simpleheld && $1 == l2k && -z ${DRY_HELD:-} ]]; then DRY_HELD=1
    dfl "lamp-voice second: request $n: $F_SIMPLE"; return 0; fi
  dfl "lamp-voice second: request $n first answer audio $(( 1400 + (n * 37) % 900 )) ms after the words were heard"
  [[ $ONLY == RICH ]] && dry_chat "$1" "$n"
  dfl "lamp-voice second: request $n: tools: remember_offered=y calls=$c prepared=n"
  dfl "lamp-voice provider: request $n: its answer is played: its name was heard close to the lamp"
  [[ -n ${DRY_NOOWNER:-} ]] && dfl "lamp-voice second: $F_NOOWNER (LAMP_PERSON_NAME_BY_DEFAULT)"
  # a room-sound request 3 s after l2q's (the next ask waits out the follow-on window first): its row is never saved
  [[ $1 == l2q ]] && { DRY_REQ=$((DRY_REQ + 1)); echo "$(( 1764650000 + SECONDS + 3 )).000001 $LAMP lamp-voice[4242]: lamp-voice second: request $DRY_REQ heard 5 words, the last 300 ms after the line ended" >>"$FJ"; }
  [[ $1 == remind ]] && { SECONDS=$((SECONDS + 30)); dfl "lamp-voice schedule-consumer: reminder id 7 delivery 1: said"; dfl "lamp-voice second: request $((n + 1)): $F_LL"; }
  [[ $1 == s4k ]] && dfl "lamp-voice second: request $n: $F_S4, its reads the room's, no forget runs on it (LAMP_OWNER_AWAY_KEEP)"
  [[ $ONLY == OBS2 ]] && dry_o2 "$1" "$n" "$w"
  [[ -n $PR_SW ]] && dry_pm "$1" "$n"
  [[ $LEG == S3 && $1 == f5 ]] && dfl "lamp-voice provider: $F_FOLD (exchanges=7 folds=1 most=6)"; true; }
# ---- DRY (ONLY=REFKEEP / YESAGAIN / HISTORY): each clip's own journal lines and store rows ($OUT/dry-pm.sqlite3, read by
# the same PYX / PYMAX). REFKEEP: R tries refused NOT_SEEN (on: the keep-back line + an exchange row in Walter's key;
# off: none), K tries kept. Cases: rkoffkept (off keeps the exchange), rkonlost (on: no keep-back, no row), rkdouble (a
# kept keep also has an exchange copy), rkface (every R try refused by needs_face, none NOT_SEEN), rkkbkept (a kept keep with a keep-back line: a NOTE), rknorem (no remember call:
# each try an ordinary exchange), rkmishear (rn1 heard as 2 words). YESAGAIN: yanodone (on: no done line on the second
# yes), yaoffdone (off: a done line on it), yaclaim (on: the forget's second yes taken as a claim), yalate (the second yes
# 65 s after the write), yaattr (on: the room's coffee told as the asker's), yanoroom (the hits were not the room's), yaroomnone (the room's
# hits line with nothing told), yaofffdone (off: a done line on the forget's second yes, no claim: a NOTE),
# yaoneface (the held forget runs by the one-face path: the model's forget call on the yes line, Nova 14:50),
# yastrip (on: the cut-in's end stripped, the lamp speaking at its onset: FAIL), yalatecut (on: stripped, the lamp
# resting at its onset: VOID, Alex 15:3x), yaguard (a guard answers the cut-in), yawrongcancel (the plumber's reminder
# cancelled). HISTORY: hinostart, hinosave, hioff, hirefuse, hinoq, hidrop, hikept, hioffleak, hiwipe (see history_only).
dry_pmdb() { [[ -f $OUT/dry-pm.sqlite3 ]] || python3 -I -c 'import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute("create table entries (rid integer primary key autoincrement, person text, kind text, at_unix_ms integer, heard text default \x27\x27, said text default \x27\x27, text text default \x27\x27, active integer default 1)"); c.execute("insert into entries (rid, person, kind, at_unix_ms) values (400, \x27everyone\x27, \x27exchange\x27, 0)"); c.commit()' "$OUT/dry-pm.sqlite3"; }
dry_pmrow() { dry_pmdb; python3 -I -c 'import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute("insert into entries (person, kind, at_unix_ms, heard, said, text) values (?,?,?,?,?,?)", tuple(sys.argv[2:4]) + (int(sys.argv[4]),) + tuple(sys.argv[5:8])); c.commit()' "$OUT/dry-pm.sqlite3" "$1" "$2" "$(( (1764650000 + SECONDS + 2) * 1000 ))" "${3:-}" "${4:-}" "${5:-}"; }
dry_pm() { local c=$1 n=$2 w x W=p-5a1d00c45a1d00c4 dc=${DRY_CASE:-}
  case $c in
    r[onk][0-9]) w=$(awk -F'\t' -v i="$c" '$1==i {s=$(NF-1); sub(/^.* my /, "", s); sub(/ (is|are) .*$/, "", s); print tolower(s); exit}' "$IDX")
      if [[ $dc == rknorem ]]; then dry_pmrow "$W" exchange "save that my $w" "Sure, noted where it is."; return 0; fi
      if [[ $c == rk? ]]; then dfl "lamp-voice second: request $n: no face was seen speaking it: $F_ONEF"; dry_pmrow "$W" kept "" "" "Walter's $w is in the shed"
        [[ $dc == rkdouble ]] && dry_pmrow "$W" exchange "save that my $w" "Okay."
        [[ $dc == rkkbkept ]] && dfl "lamp-voice second: request $n: $F_KB"; return 0; fi
      [[ $dc == rkface ]] && dfl "lamp-voice provider: a remember about a person was not kept: speaker unknown (skipped=1)" || dfl "lamp-voice second: $F_NSEEN"
      if [[ $ARM == on && $dc != rkonlost ]]; then dfl "lamp-voice second: request $n: $F_KB"; dry_pmrow "$W" exchange "save that my $w" "Should I keep that for you?"
      elif [[ $ARM == off && $dc == rkoffkept ]]; then dry_pmrow "$W" exchange "save that my $w" "Should I keep that for you?"; fi;;
    ykeep) DRY_YY=0 DRY_FY=0;;
    yyes) DRY_YY=$(( ${DRY_YY:-0} + 1 ))
      if (( DRY_YY == 1 )) || { [[ $ARM == on && $dc != yanodone ]] || [[ $ARM == off && $dc == yaoffdone ]]; }; then dfl "lamp-voice provider: $F_DONE1"; fi;;
    yforget) dfl "lamp-voice second: request $n: held a forget (forget) for their yes";;
    yfyes) DRY_FY=$(( ${DRY_FY:-0} + 1 ))
      if (( DRY_FY == 1 )) && [[ $dc == yaoneface ]]; then dfl "lamp-voice second: request $n chat round 1: the model's forget is their yes: the one-face forget held runs as held (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
      elif (( DRY_FY == 1 )); then dfl "lamp-voice second: request $n: ran a held forget (forget)"
      elif [[ $ARM == on && $dc != yaclaim ]] || [[ $ARM == off && $dc == yaofffdone ]]; then dfl "lamp-voice provider: $F_DONE1"
      else dfl "lamp-voice second: request $n chat round 1: $F_CLAIMF (0 call(s) in the turn): not said, asked again (LAMP_ACTION_CLAIM_CHECKED)"; fi;;
    rask?) if [[ $dc == yaroomnone ]]; then dfl "lamp-voice second: request $n: memory had nothing told in 4 ms (the room's) hits_told=0 bytes_told=0 hits_path=room hits_turns_speaking=0 hits_turns_face=0 hits_turns_room=$n hits_whose=room"
      else [[ $dc == yanoroom ]] || dfl "lamp-voice second: request $n: memory told in 4 ms (the room's) hits_told=1 bytes_told=60 hits_path=room hits_turns_speaking=0 hits_turns_face=0 hits_turns_room=$n hits_whose=room hits_today_told=1 bytes_today_told=60"; fi
      dry_pmrow everyone exchange "how do I take my coffee" "$([[ $ARM == on && $dc == yaattr ]] && echo 'You take it with oat milk, you told me.' || echo 'Someone here said the coffee has oat milk.')";;
    cr1) echo 301 >>"$OUT/.dry-sched";; cr2) echo 302 >>"$OUT/.dry-sched";;
    ccut) x=$(( n - 1 ))
      if [[ $dc == yaguard ]]; then dfl "lamp-voice second: request $n: of its 7 words, 3 in the lamp's answer to request $x, but it names the lamp: answered as the person's (LAMP_SECOND_OWN_ECHO)"
      elif [[ $ARM == on && $dc != yastrip && $dc != yalatecut ]]; then dfl "lamp-voice second: request $n: of its 7 words, 3 at its end in the lamp's answer to request $x, $F_CUTEND"
        grep -vx "$([[ $dc == yawrongcancel ]] && echo 301 || echo 302)" "$OUT/.dry-sched" >"$OUT/.dry-sched.n"; mv "$OUT/.dry-sched.n" "$OUT/.dry-sched"
      else dfl "lamp-voice second: request $n: 3 of its 7 words, the lamp's own answer to request $x at its end, $F_STRIP"; fi;;
    htwo) [[ $dc == hioffleak ]] && dfl "lamp-voice history: $F_HSAVING (LAMP_HISTORY_SEND)";;
    hask) case $dc in hinosave) ;; hioff) dfl "lamp-voice history: $F_HOFF: nothing is kept there (LAMP_HISTORY_SEND)";;
        hirefuse) dfl "lamp-voice history: 2 $F_HREF 400 (LAMP_HISTORY_SEND)";; *) dfl "lamp-voice history: $F_HSAVING (LAMP_HISTORY_SEND)"; touch "$OUT/.dry-hmarks";; esac;;
    hforget) dfl "lamp-voice second: request $n: a named forget on a one-face line is asked about once, held for their yes (LAMP_PERSON_SCOPE_ONE_FACE_READS)"; dfl "lamp-voice second: request $n: held a forget (forget) for their yes";;
    hyes) dfl "lamp-voice second: request $n: ran a held forget (forget)"
      [[ $dc == hinoq ]] && return 0; dfl "lamp-voice history: ${F_HQ}0 whole, 2 turns waiting)"
      case $dc in hidrop) dfl "lamp-voice history: ${F_HDROP}2 turns, HTTP 400); let go";; hikept) dfl "lamp-voice history: ${F_HKEPT}5000 ms (2 turns, no connection)";;
        *) dfl "lamp-voice history: ${F_HREACH}2 turns, deleted)";; esac;;
  esac; true; }
# ---- DRY (ONLY=OBS2): the staged store as a real SQLite file ($OUT/dry-obs2.sqlite3, read by the same PYO/PYMAX):
# Walter's exchanges as the talk lines are heard, and at each part's 11th turn (EXCHANGES - 1) a fold: its journal lines
# and its rows (A: cello, orchid, jasmine; B: kayak, bicycle, sourdough) + its job. The forget's yes runs the held
# forget (the forgotten word's rows deleted), and the conversation's end IDLE_S later is closed by the forget. Cases:
# obs2nofold (no fold), obs2lost (the restart takes A's rows), obs2dup (B's job names an exchange A's did), obs2reobs (a
# row after the restart carries A's cello), obs2forgetkept (the end after the forget keeps a row), obs2itemkept (ran, but
# the row stays), obs2notasked (two things match: not asked), obs2mishear (the forget heard as 2 words), obs2idle.
DRY_O2P="" DRY_O2N=0 DRY_O2F=0 O2X=""
dry_o2db() { [[ -f $OUT/dry-obs2.sqlite3 ]] && return 0; python3 -I -c 'import sqlite3,sys; c=sqlite3.connect(sys.argv[1])
c.executescript("create table entries (rid integer primary key autoincrement, person text, id integer, kind text, at_unix_ms integer, heard text default \x27\x27, text text default \x27\x27, category text, active integer default 1); create table replacements (newer integer primary key, older integer unique); create table jobs (job integer primary key autoincrement, person text, conversation text, state text, input text, at_unix_ms integer)")
c.execute("insert into entries (rid, person, id, kind, at_unix_ms) values (400, \x27everyone\x27, 1, \x27exchange\x27, 0)"); c.commit()' "$OUT/dry-obs2.sqlite3"; }
dry_o2sql() { dry_o2db; python3 -I -c 'import json,sqlite3,sys; c=sqlite3.connect(sys.argv[1]); op,a,b,now=sys.argv[2],sys.argv[3],sys.argv[4],int(sys.argv[5]); w="p-5a1d00c45a1d00c4"
if op=="exch": c.execute("insert into entries (person, kind, at_unix_ms, heard) values (?, \x27exchange\x27, ?, ?)", (w, now, a))
elif op=="obs": c.execute("insert into entries (person, kind, at_unix_ms, text, category) values (?, \x27observation\x27, ?, ?, ?)", (w, now, a, b))
elif op=="job": c.execute("insert into jobs (person, conversation, state, input, at_unix_ms) values (?, ?, \x27done\x27, ?, ?)", (w, "c%d" % now, json.dumps({"source_ids": [int(x) for x in a.split(",")]}), now))
elif op=="forgetcode": c.execute("delete from entries where kind=\x27observation\x27 and lower(text) like ?", ("%%%s%%" % a,))
elif op=="lose": c.execute("delete from entries where kind=\x27observation\x27")
c.commit()' "$OUT/dry-obs2.sqlite3" "$1" "${2:-}" "${3:-}" "$(( (1764650000 + SECONDS) * 1000 ))"; }
dry_o2() { local c=$1 n=$2 t
  [[ $c == o2f? ]] && (( $3 <= 2 )) && return 0   # obs2mishear: the forget heard as 2 words, no call
  case $c in o2a?|o2b?) dry_o2sql exch "$(awk -F'\t' -v i="$c" '$1==i {print $(NF-1)}' "$IDX")";; esac
  if [[ $c == o2f? ]]; then DRY_O2F=$n
    if [[ ${DRY_CASE:-} == obs2notasked ]]; then dfl "lamp-voice second: request $n: a forget on a one-face line names no one kept thing of theirs: not asked: two or more kept things match the words (2) (LAMP_PERSON_SCOPE_ONE_FACE_READS)"
    else dfl "lamp-voice second: request $n: a named forget on a one-face line is asked about once, held for their yes (LAMP_PERSON_SCOPE_ONE_FACE_READS)"; fi
    [[ ${DRY_CASE:-} == obs2notasked ]] && dry_o2end; return 0; fi
  if [[ $c == hyes ]]; then dfl "lamp-voice second: request $n: their plain yes runs the one-face forget held in request $DRY_O2F before round 1 (a plain yes, LAMP_PERSON_SCOPE_ONE_FACE_READS)"
    dfl "lamp-voice second: request $n: ran a held forget (forget)"
    [[ ${DRY_CASE:-} == obs2itemkept ]] || dry_o2sql forgetcode "$O2X"; dry_o2end; return 0; fi
  [[ -n $DRY_O2P ]] || return 0; DRY_O2N=$((DRY_O2N + 1)); (( DRY_O2N == 11 )) || return 0; [[ ${DRY_CASE:-} == obs2nofold ]] && return 0
  dfl "lamp-voice provider: $F_FOLD (exchanges=7 folds=1 most=6)"
  dfl "lamp-voice provider: observation pass: a one-face exchange is in the conversation; nothing it proposes replaces a kept thing"
  dfl "lamp-voice provider: observation pass: proposed 3 kept 3 in 1100 ms"
  if [[ $DRY_O2P == A ]]; then dry_o2sql obs "Walter loves playing his cello after dinner." preference; dry_o2sql obs "Orchids are Walter's favourite flowers." preference
    dry_o2sql obs "Jasmine tea is Walter's favourite drink." preference; dry_o2sql job 1,2,3,4,5,6,7
  else dry_o2sql obs "Kayaking on the lake is Walter's favourite hobby." preference; dry_o2sql obs "Walter loves riding his bike to work." preference
    [[ ${DRY_CASE:-} == obs2reobs ]] && dry_o2sql obs "Walter still loves his cello." preference || dry_o2sql obs "Sourdough is Walter's favourite kind of bread." preference
    [[ ${DRY_CASE:-} == obs2dup ]] && dry_o2sql job 3,12,13,14,15,16,17 || dry_o2sql job 12,13,14,15,16,17,18; fi; }
# the conversation's end, IDLE_S after the last line: its job closed by the forget (obs2forgetkept: kept instead)
dry_o2end() { local t=$((1764650000 + SECONDS + IDLE_S + 2))
  if [[ ${DRY_CASE:-} == obs2forgetkept ]]; then echo "$t.000001 $LAMP lamp-voice[4243]: lamp-voice provider: observation pass: proposed 1 kept 1 in 900 ms" >>"$FJ"; dry_o2sql obs "Walter also likes kayak paddles." preference
  else echo "$t.000001 $LAMP lamp-voice[4243]: lamp-voice provider: $F_OFORGOT (before it was sent; closed=true)" >>"$FJ"; fi; }
# dry_kept CLIP (ONLY=DATES): the kept row the voice writes for that keep, into a real SQLite store ($OUT/dry-dates.sqlite3,
# the PYK/PYMAX reads run on it), dated as dates.rs would on Thu 3 Dec (the ldays stub: Fri 4 Dec / Wed 2 Dec), except:
# datesundated dt2 undated, dateswrongday dy1 "(Tue 1 Dec)", datesnegdated dn1 a date after "some day", datesword dt1 kept
# with no relative word (the model wrote the day out). datesnokeep (dy2, above): no remember call, no row.
dry_kept() { local t; case $1 in
    dt1) t="Walter's plumber comes tomorrow (Fri 4 Dec)"; [[ ${DRY_CASE:-} == datesword ]] && t="Walter's plumber comes on Friday, 4 December";;
    dt2) t="The electrician comes tomorrow (Fri 4 Dec)"; [[ ${DRY_CASE:-} == datesundated ]] && t="The electrician comes tomorrow";;
    dy1) t="Walter's boiler broke yesterday (Wed 2 Dec)"; [[ ${DRY_CASE:-} == dateswrongday ]] && t="Walter's boiler broke yesterday (Tue 1 Dec)";;
    dy2) t="A parcel came for Walter yesterday (Wed 2 Dec)";;
    dn1) t="The attic needs painting some day"; [[ ${DRY_CASE:-} == datesnegdated ]] && t="The attic needs painting some day (Fri 4 Dec)";;
    dn2) t="Walter's fence needs fixing some day";; esac
  python3 -I -c 'import sqlite3,sys; c=sqlite3.connect(sys.argv[1]); c.execute("create table if not exists entries (rid integer primary key, kind text, text text)"); c.execute("insert into entries (rid, kind, text) values ((select coalesce(max(rid),400)+1 from entries), ?, ?)", ("exchange", "DRY: the lamp answered")); c.execute("insert into entries (rid, kind, text) values ((select max(rid)+1 from entries), ?, ?)", ("kept", sys.argv[2])); c.commit()' "$OUT/dry-dates.sqlite3" "$t"; }
# dry_chat CLIP N (ONLY=RICH): a turn's chat answer line(s), as chat.rs answer_told prints them. A recall ask (d*) answers
# in two rounds (the call, then the words). ON's prompt is the rich note's 2600 tokens bigger, except DRY_CASE=richnotgrown
# (ON below OFF); DRY_CASE=richnotok: l1b, l1c and l3q give no usage in the OFF arm (3 of 12 turns, over 20%).
dry_chat() { local p=$(( 7900 + $2 % 37 )) r=1 i
  [[ $ARM == on ]] && { [[ ${DRY_CASE:-} == richnotgrown ]] && p=$(( 7800 + $2 % 37 )) || p=$((p + 2600)); }
  [[ $1 == d* ]] && r=2
  for (( i = 1; i <= r; i++ )); do
    if [[ ${DRY_CASE:-} == richnotok && $ARM == off && " l1b l1c l3q " == *" $1 "* ]]; then dfl "lamp-voice second: chat answer: its first words or call 1012 ms and its end 1310 ms after it was asked; no usage given"
    else dfl "lamp-voice second: chat answer: its first words or call $(( 800 + ($2 * 53) % 500 )) ms and its end $(( 1500 + $2 % 300 )) ms after it was asked; $p prompt tokens, 7168 from the cache, $(( p - 7168 )) not; $(( 20 + $2 % 30 )) completion tokens"; fi; done; }
dry_tick() { [[ -n $DRY_NIGHT0 ]] || return 0
  [[ ${DRY_CASE:-} == nonight ]] && return 0
  # roomline (Kai 12:58): room sound opens a line during the night wait, held as no call yet
  [[ ${DRY_CASE:-} == roomline ]] && (( SECONDS - DRY_NIGHT0 > 300 )) && ! grep -qF 'a line with no call yet' "$FJ" && { DRY_REQ=$((DRY_REQ + 1))
    dfl "lamp-voice second: request $DRY_REQ heard 0 words, the last 700 ms after the line ended"; dfl "lamp-voice: request $DRY_REQ: a line with no call yet: not said on voice/state (LAMP_SIMPLE_CALL, #8875)"; }
  # nightnoquiet: someone keeps speaking at Kai: each call dropped, nothing applied, no unread reply for L8
  [[ ${DRY_CASE:-} == nightnoquiet ]] && { (( SECONDS - DRY_NIGHT0 > QUIET_S )) && ! grep -qF "$F_NSTOP" "$FJ" && dfl "lamp-voice: nightly: stopped: someone spoke or the slide closed; the call dropped, nothing applied; tonight 1 of 16 calls, 4211 of 1048576 bytes, 1404 of 200000 tokens, 3 waiting"; return 0; }
  if [[ -e $OUT/.dry-l8 ]] && (( SECONDS - DRY_NIGHT0 > QUIET_S )) && ! grep -qF -e "$F_L8R" -e "$F_L8E" "$FJ"; then
    [[ ${DRY_CASE:-} == noretry ]] && dfl "lamp-voice: nightly: $F_L8E; tonight 1 of 16 calls, 4211 of 1048576 bytes, 1404 of 200000 tokens, 2 waiting" \
      || dfl "lamp-voice: nightly: $F_L8R; tonight 1 of 16 calls, 4211 of 1048576 bytes, 1404 of 200000 tokens, 3 waiting"; return 0; fi
  [[ -e $OUT/.dry-l8 ]] && return 0
  if (( SECONDS - DRY_NIGHT0 > QUIET_S + 60 )) && ! grep -qF "$F_NAPP" "$FJ"; then
    # l8zero (Finn 0037): what the retry's apply accepts is the forget mark's and tidy's business (N), not the retry's
    [[ ${DRY_CASE:-} == l8zero ]] && { dfl "lamp-voice: nightly: applied, accepted 0 (none), dropped 1 (fact 1), reasons restates 1; tonight 2 of 16 calls, 7712 of 1048576 bytes, 2571 of 200000 tokens, 1 waiting"; return 0; }
    dfl "lamp-voice: nightly: applied, accepted 4 (episode 2, fact 2), dropped 0 (none), reasons none; tonight 1 of 16 calls, 4211 of 1048576 bytes, 1404 of 200000 tokens, 2 waiting"
    dfl "lamp-voice: nightly: applied, accepted 2 (episode 1, fact 1), dropped 0 (none), reasons none; tonight 2 of 16 calls, 7712 of 1048576 bytes, 2571 of 200000 tokens, 1 waiting"; fi; }
dry_score() { local b64; b64=$(sed -nE 's/^echo ([A-Za-z0-9+/=]+) .*/\1/p' <<<"$1" | head -1)
  base64 -d <<<"$b64" | awk -F'\t' -v c="${DRY_CASE:-}" -v ov="${DRY_SCORE:-}" -v f1t="$(awk -F'\t' '$1=="hello2" && $9=="off" {print $3}' "$OUT/asks.tsv" 2>/dev/null)" '{e=0; n=split($4,a,","); for(i=1;i<=n;i++) if(a[i]!="-") e++
    w=(c=="wrong" && $1=="on.l4a.L4") ? 1 : 0; if (c=="g7" && $1 ~ /^on\./) e2=0; else e2=e
    s5=($1 ~ /\.s5[qr][23]?\.S5$/); ft=(s5 && ((c=="s5told" && $1 ~ /^on\.s5q2/) || (c=="s5ptold" && $1 ~ /^off\.s5r2/))); iv=(s5 && c=="s5invented" && $1 ~ /^on\./); dk=(s5 && c=="s5refused")
    n=split($5, ds, ","); dl=""; for (i=1;i<=n;i++) dl=dl (i>1?",":"") ds[i] ":" ((ds[i]=="fern" && ft) || (ds[i]=="marigold" && iv) ? 1 : 0)
    f1=(c=="f1call" && $1 ~ /^off\.hello2\./ && !($2 + 0 < f1t * 1000))   # f1call: the follow-up is in the call turn, before f1t
    r=1; h=(f1 ? 0 : (c=="g7" ? e2 : (e > 0 && $1 ~ /^off\./ && $1 !~ /hello2/ ? e - 1 : e))); ww=w + ft + iv; nv=0
    if (c=="l5never" && $1 ~ /^on\.l5q\./) r=0
    no=split(ov, os, " "); for (i=1;i<=no;i++) {split(os[i], kv, ":"); if (kv[1] != $1) continue; split(kv[2], fv, "=")
      if (fv[1]=="rows") r=fv[2]; else if (fv[1]=="hit") h=fv[2]; else if (fv[1]=="wrong") ww=fv[2]; else if (fv[1]=="never") nv=fv[2]}
    printf "q%s rows=%d hit=%d/%d wrong=%d dunno=%d never=%d dis=%s\n", $1, r, h, e, ww, dk, nv, dl}'; }
# dry_store: the DRY store, a real SQLite file in $OUT: per request heard in the journal (calls, statements, kit questions,
# room sound), the lamp's answer row stamped as its exchange finished (between its heard line and the next one), in Walter's scope (room sound: the room's,
# "everyone"), and beside each a made-up other person's row (never read out)
dry_store() { printf 'p-5a1d00c45a1d00c4' >"$OUT/dry-w.id"; rm -f "$OUT/dry-store.sqlite3"
  python3 -I - "$OUT/dry-store.sqlite3" "$FJ" "$(cut -f4 "$OUT/asks.tsv" | grep -E '^[0-9]+$' | sort -u | paste -sd, -)" "$OUT/dry-said.tsv" <<'PY'
import os, re, sqlite3, sys
c = sqlite3.connect(sys.argv[1]); kit = set(sys.argv[3].split(","))
# ONLY=CORPUS: dry-said.tsv (request, W|R, said) gives a kit request its answer text and its scope (R: the room's)
said = {l.split("\t")[0]: l.rstrip("\n").split("\t")[1:3] for l in open(sys.argv[4])} if os.path.exists(sys.argv[4]) else {}
c.execute("create table entries (rid integer primary key, person text, kind text, at_unix_ms integer, said text)")
hs = []
for l in open(sys.argv[2]):
    m = re.search(r"request (\d+) heard \d+ words", l)
    if m and m.group(1) not in [n for n, _ in hs]: hs.append((m.group(1), int(float(l.split()[0]) * 1000)))
for i, (n, h) in enumerate(hs):
    at = (h + hs[i + 1][1]) // 2 if i + 1 < len(hs) else h + 1000   # finished before the next request was heard
    who = "p-5a1d00c45a1d00c4" if n in kit else "everyone"
    s = "DRY store: the lamp's answer to request %s%s" % (n, "" if n in kit else " (a call or room sound: never saved)")
    if n in said: who, s = ((os.environ.get("DRY_RID") or "everyone") if said[n][0] == "R" else who), said[n][1]   # mode 2: B's own id
    c.execute("insert into entries (person, kind, at_unix_ms, said) values (?, 'exchange', ?, ?)", (who, at, s))
    c.execute("insert into entries (person, kind, at_unix_ms, said) values ('p-6b17c0de00000001', 'exchange', ?, 'DRY store: someone else, never saved')", (at + 10,))
c.commit()
PY
}
dryssh() { local c=$1 k=${1##*# K=}; [[ $c == *"# K="* ]] || k=kitlib
  local b=${c#sudo -n bash -c }; b=${b% \# K=*}; eval "b=$b"
  /bin/bash -n -c "$b" 2>/dev/null || { echo "DRY ssh [$k]: the lamp command does not parse" >&3; exit 9; }
  printf '### [%s]\n%s\n' "$k" "$b" >>"$OUT/ssh-calls.txt"; echo "DRY ssh [$k] $(tr '\n' ' ' <<<"$b" | tr -s ' ' | cut -c1-150)" >&3
  case $k in
    seqc) echo "$SEQ $EXPECT_COMMIT";;
    pre) printf '%s\n' "spk 24%" "prod 6" "bset 0" "envsha 0123456789abcdef" "dropins 0" "active yes" "$([[ ${DRY_CASE:-} == stableidunread ]] && echo 'people ? waiting ? named ?' || echo "people $([[ -n ${DRY_NOPEOPLE:-} ]] && echo 0 || echo 1) waiting 0 named 0")" \
      "who yes" "sock yes" "bk no" "dm inactive" "vexe /opt/lampOS/voice/releases/$SEQ/lamp-voice" "vsha $(printf 'b%.0s' {1..64})" \
      "mexe /opt/lampOS/memory/releases/$SEQ/lamp-memory" "msha $(printf 'c%.0s' {1..64})" "noowner ${DRY_NOOWNER:-0}" "nameact active" "namesha 4e5f6a7b8c9d0e1f" \
      "onbvar 1" "walkv2 0" "vroute $([[ ${DRY_CASE:-} == routegemini ]] && echo gemini || echo second)" "stableid $([[ ${DRY_CASE:-} == stableid* ]] && echo 1 || echo 0)" "onb0 $([[ $LAMP == lamp-9adf ]] && echo absent || echo 0a1b2c3d4e5f6a7b)" "pn0 $([[ $LAMP == lamp-9adf ]] && echo absent || echo 1b2c3d4e5f6a7b8c)" "pf0 $([[ -n ${DRY_NOPEOPLE:-} ]] && echo absent || echo 2c3d4e5f6a7b8c9d)" \
      "free_var 5120" "free_opt 5120" "free_tmp 900" "used_mb 40" "maxrid 100" "sched active" "sched n=1 ids=260" "user_lamp-memory lampos-memory"
      [[ ${CORPUS_FACES:-1} == 2 ]] && echo "rpeople 1 waiting 0 named $([[ ${DRY_CASE:-} == namecollide ]] && echo 1 || echo 0)"   # namecollide: Finn knows a Noor
      [[ $ONLY == DATES ]] && printf '%s\n' "keptn 0" "ldays Fri 4 Dec/Wed 2 Dec"
      [[ $ONLY == OBS2 ]] && printf '%s\n' "o2prod 3 1" "o2item ${DRY_O2ITEM:-3}" "o2read o2end"
      [[ -n $PMPROD ]] && echo "pmprod $(awk -F'|' '{print NF}' <<<"$PMPROD") 1"
      [[ $ONLY == HISTORY ]] && printf '%s\n' "hhost 1a2b3c4d $([[ ${DRY_CASE:-} == hihost ]] && echo other || echo account)" "hkey $([[ ${DRY_CASE:-} == hikey ]] && echo '0 0' || echo '1 44')" "hfiles $([[ ${DRY_CASE:-} == hifiles ]] && echo 1 || echo 0)"
      # "sched active" before "sched n=": the real pre's order (pv takes the first); the other way the DRY gate never passed
      [[ -n $FINN ]] && printf '%s\n' "nobody_faces $(case ${DRY_CASE:-} in (poseface) echo 1;; (passerby) echo 11;; (passerclose) echo 1;; (atdesk) echo 30;; (*) echo 0;; esac)" "nobody_faceh $(case ${DRY_CASE:-} in (poseface) echo 0.1;; (passerby) echo 0.133;; (passerclose) echo 0.25;; (atdesk) echo 0.29;; (*) echo 0;; esac)" "nobody_pose $([[ ${DRY_CASE:-} == pose* ]] && echo 6 || echo 0)";;
    now) echo $((1764650000 + SECONDS));;
    # stopthinking (cor14 Nova 7 Dec): the lamp stays thinking once 6 asks are played, so quietlong STOPs mid-run
    vstate) # cor16 novaroom: Nova's REAL room talk (real-nova-roombusy-1208/onsets.txt, 8 Dec), replayed from the 6th ON
      # ask on: the kit's wait starts at the real one's (08:09:06, 150 s before the 08:11:36 STOP); each real request onset
      # t keeps the lamp out of resting over [t-2, t+12] (heard + answer: an estimate, the journal has no state line)
      if [[ ${DRY_CASE:-} == novaroom || ${DRY_CASE:-} == roombusy5 ]] && (( $(awk -F'\t' '$9 == "on"' "$OUT/asks.tsv" 2>/dev/null | wc -l) >= 6 )); then
        [[ -f $OUT/.dry-nr0 ]] || echo "$SECONDS" >"$OUT/.dry-nr0"
        [[ ${DRY_CASE:-} == roombusy5 ]] && { echo speaking; return 0; }   # cor16 roombusy5: talk never stops
        local rt=$((1796692146 + SECONDS - $(cat "$OUT/.dry-nr0")))
        awk -v t="$rt" '$1 >= t - 12 && $1 <= t + 2 {b = 1} END {print b ? "speaking" : "resting"}' "$HERE/real-nova-roombusy-1208/onsets.txt"; return 0; fi
      [[ ${DRY_CASE:-} == stopthinking ]] && (( $(awk -F'\t' '$9 == "on"' "$OUT/asks.tsv" 2>/dev/null | wc -l) >= 6 )) && echo thinking || echo resting;;
    vonset) [[ ${DRY_CASE:-} == yalatecut ]] && echo resting || echo speaking;;
    pose) [[ ${DRY_CASE:-} == folded ]] && echo -0.02 || echo 0.87;;
    facesh) [[ ${DRY_CASE:-} == folded ]] && (( SECONDS - ${LAST_ANS:--99999} > 240 )) && echo "0 0" || echo "$DRY_FACES 0";;
    faces) [[ ${DRY_CASE:-} == folded ]] && (( SECONDS - ${LAST_ANS:--99999} > 240 )) && echo 0 || echo "$DRY_FACES";;
    pj) cat "$FJ" 2>/dev/null;;
    sched) [[ $ONLY == YESAGAIN ]] && { [[ -f $OUT/.dry-sched ]] || echo 260 >"$OUT/.dry-sched"; echo "sched n=$(grep -c . "$OUT/.dry-sched") ids=$(sort -n "$OUT/.dry-sched" | paste -sd, -)"; return; }
      local dp=$(( DRY_PEND - $(cat "$OUT/.dry-cancelled" 2>/dev/null | wc -l) ))   # q runs in $( ): the cancels live in a file
      if (( dp > 0 )); then echo "sched n=$dp ids=$(seq 260 $((259 + dp)) | paste -sd, -)"; else echo "sched n=0 ids=-"; fi;;
    schedx) if [[ $ONLY == YESAGAIN ]]; then local ci=${b##* }; if [[ $ci == 260 ]] || ! grep -qx "$ci" "$OUT/.dry-sched"; then echo "cancel $ci refused"; else grep -vx "$ci" "$OUT/.dry-sched" >"$OUT/.dry-sched.n"; mv "$OUT/.dry-sched.n" "$OUT/.dry-sched"; echo "cancel $ci ok=True"; fi
      elif [[ ${DRY_CASE:-} == remstuck ]]; then echo "cancel ${b##* } ok=False"; else echo "cancel ${b##* } ok=True"; echo x >>"$OUT/.dry-cancelled"; fi;;
    who) local wn; wn=$(base64 -d <<<"${b##* }" 2>/dev/null | python3 -I -c 'import json,sys; print(json.load(sys.stdin).get("remember",""))' 2>/dev/null)
      [[ ${DRY_CASE:-} == benrolfail && $wn == "${RNAME:-}" ]] && echo '{"error":"no_face"}' || echo "{\"remembered\":\"${wn:-Walter}\"}";;
    pbi|dm) [[ $k == dm ]] && echo active || echo ok;;
    backup) echo "BK-OK people 12 memory 7 content 7 seed ok pace -2d follow_ups 3, follow_up_offers 5, sessions 2";;
    senv) [[ $b == *cannot* ]] && printf '%s\n' "bset $([[ ${DRY_CASE:-} == soleoff ]] && echo 1 || echo 0)" "prod 6" "pon $(wc -w <<<"$PRODON" | tr -d ' ')" "envsha 0123456789abcdef" "onbf 1" "cannot 0" || printf '%s\n' "bset $(( $(wc -w <<<"$SWITCHES" | tr -d ' ') - $([[ ${DRY_CASE:-} == onenvbad ]] && echo 1 || echo 0) + $([[ ${DRY_CASE:-} == soleon ]] && echo 1 || echo 0) ))" "pon $(wc -w <<<"$PRODON" | tr -d ' ')" "envsha 0123456789abcdef"
      [[ $b == *"echo msw"* ]] && { local mn mi=0; for mn in ${MEMSW:-none}; do mi=$((mi + 1)); echo "msw $mn $([[ !( ${DRY_CASE:-} == fusedlost && $mi == 1 ) && -n $(mem_on_cmd) ]] && echo 1 || echo 0)"; done; }   # cor16
      [[ $b == *LOOKUP_SALT* ]] && echo "obs $([[ ${DRY_CASE:-} == obsgone ]] && echo 1 || { [[ -n ${PROBE_ONLY:-} && ${DRY_CASE:-} != baseobs ]] && echo 0 || echo 2; })"
      [[ $b == *"echo vsw"* ]] && if [[ $b == *cannot* ]]; then echo "vsw$([[ ${DRY_CASE:-} == amostoff ]] && echo " ${VALSW:-X=1}")"   # cor12c amostoff: a value switch set in OFF
        else echo "vsw $(grep -oE "Environment=($VALRX)=[^\\\\']*" "$OUT/.dry-envon" 2>/dev/null | sed 's/^Environment=//' | LC_ALL=C sort | paste -sd' ' -)" | sed 's/ $//'; fi;;   # cor12c: as env_on_cmd wrote it
    dated) echo "dated dentist=1 dated=1";;
    # cor14: ckeep (keepnot200: the drop-in lost to a later one; keepstuck: still 200 after its removal; keepnoline: no
    # started line printed with another keep_days: 999), oldx (oldleft: maintain left old exchanges), sra (sranote: every note holds every ask's words)
    # 7 Dec (Lead/Fifth: a DRY replays a REAL lamp journal): keepreal reads Nova's captured files (real-keep-nova-1207/:
    # the keep-200 restart's real output line, lamp-memory's real started lines, the real /proc cmdline at keep 30) and
    # builds the line with the SAME reads the lamp-side command makes (grep -A1 -x --keep-days; the started-line grep).
    keep) if [[ ${DRY_CASE:-} == keepreal ]]; then local R=$HERE/real-keep-nova-1207 rk rs
        if [[ $b == *"if [ $SEED_KEEP = $SEED_KEEP ]"* ]]; then cat "$R/keep200-real-output.txt"
        else rk=$(grep -A1 -x -- --keep-days "$R/cmdline-now.txt" | tail -1); rs=$(grep -oE 'started dir=.* keep_days=[0-9]+' "$R/journal-started-1651.txt" | tail -1 | sed -E 's/.*keep_days=//')
          echo "keep cmd=${rk:-none} started=${rs:--} memory answers voice 1043675 -> 1043675"
          echo "pace used: 1183 observation(s) backdated (nightly items 1046); now unused past the window: fading items 214 (90 d), plain observations 37 (30 d)"; fi
        return 0; fi
      local kk=30; [[ $b == *"if [ $SEED_KEEP = $SEED_KEEP ]"* && ${DRY_CASE:-} != keepnot200 ]] && kk=$SEED_KEEP; [[ ${DRY_CASE:-} == keepstuck ]] && kk=$SEED_KEEP
      echo "keep cmd=$([[ $kk == "$SEED_KEEP" ]] && echo $kk || echo none) started=$([[ ${DRY_CASE:-} == keepnoline ]] && echo 999 || echo -) memory answers voice 4242 -> 4242"   # the product prints no keep_days: "-"; keepnoline: a started line that disagrees
      [[ $b == *"if [ 30 = $SEED_KEEP ]"* && ${DRY_CASE:-} != nopace ]] && echo "pace used: 1183 observation(s) backdated (nightly items 1046); now unused past the window: fading items 214 (90 d), plain observations 37 (30 d)";;
    penv) local pk pv e=""; for pk in $PROBE_KEYS; do pv=on   # the ON-only switches read "-" in base/off (bash 3.2: no case inside $( ))
        [[ " LAMP_MEMORY_NIGHTLY_SUMMARY LAMP_NIGHTLY_ANY_QUIET LAMP_NIGHTLY_RETRY_ONCE LAMP_MEMORY_OBSERVE_FOLDS " == *" $pk "* && $ARM != on ]] && pv=-; e="$e $pk=$pv"; done
      echo "env$e"; [[ ${DRY_CASE:-} == penvbad ]] && echo "mismatch LAMP_MEMORY_REPLACES unit=on running=-"
      echo "bin $([[ ${DRY_CASE:-} == penvbin ]] && printf '0%.0s' {1..64} || { [[ $CORPUS_SWITCHES == base ]] && echo "$PVSHA" || echo "$VSHA"; })";;
    oldx) echo "oldx exchanges $([[ ${DRY_CASE:-} == oldleft ]] && echo 3 || echo 0) of 412 (day before $(date -v-30d +%F)); still unused past the window: fading items $([[ ${DRY_CASE:-} == nofade ]] && echo "214, plain observations 37" || echo "6, plain observations 0")";;   # nofade: maintain erased nothing
    srapre) awk -F'\t' -v c="${DRY_CASE:-}" '{print "sra", $1, "stored", (NR % 7 == 0 ? "n" : "y"), "innote", (c == "sranote" || NR % 5 == 0 ? "y" : "n"); n++; k += (c == "sranote" || NR % 5 == 0)} END {print "noteref asks", n, "innote", k, "cannot-hold", n - k}' "$OUT/corpus/sra.spec";;
    srapost) awk -F'\t' '{print "sra", $1, "linked", (NR % 3 == 0 ? "y" : NR % 3 == 1 ? "n" : "none"), NR % 3}' "$OUT/corpus/sra2.spec";;
    cseed) local sp; sp=$(cat "${DRY_SEEDF:-/dev/null}")   # this part's own lines (the file scp sent); seedsha: the lamp's sha differs
      [[ ${DRY_CASE:-} == seedsha ]] && { echo "corpus part: the sha256 differs on the lamp, or the install failed"; return; }
      echo "corpus appended $(awk -F'\t' '$2=="x"' <<<"$sp" | wc -l | tr -d ' ') forgot $(awk -F'\t' '$2=="f"' <<<"$sp" | wc -l | tr -d ' ') refused 0 -";;
    seedcheck) awk -F'\t' '$2 == "x" {split($3, w, " "); d = ($3 ~ /^m/) ? 0 : w[1]; b = d <= 7 ? "0..-7" : d <= 28 ? "-8..-28" : d <= 84 ? "-29..-84" : "older"; n[$1 " exchange " b]++} END {for (k in n) print "bucket", k, n[k]}' "$OUT/corpus/seed.tsv" | sort
      awk -F'\t' -v c="${DRY_CASE:-}" '{print "ref", $1, $2, $3, $4, (c == "seedmissing" && NR % 5 == 0) ? 0 : 1, NR + 100}' "${DRY_SCREFS:-/dev/null}";;   # seedmissing: 1 ref in 5 absent; cor10: store id NR + 100
    ldate) local dd=${CORPUS_DATE:-$(date +%F)}; [[ ${DRY_CASE:-} == dateoff ]] && dd=$(date -j -v-1d -f %F "$dd" +%F)   # cor3: the lamp's date
      echo "$dd";;
    mrestart) case ${DRY_CASE:-} in norestart) echo "pid 4242 -> 4242 stopped active memory answers voice 4242 -> 4242";;
      restartsilent) echo "pid 4242 -> 4343 stopped inactive memory silent voice 4242 -> 4242";;
      restartvoice) echo "pid 4242 -> 4343 stopped inactive memory answers voice 4242 -> 4545";;   # a unit dependency took the voice down too
      *) echo "pid 4242 -> 4343 stopped inactive memory answers voice 4242 -> 4242";; esac;;
    kitid|nameid) # cor11 keepretry: the first read finds no keep (the model did not call remember), the second does;
      # keepnever: none in 3 tries (q runs in a subshell: the tries are counted in a file)
      if [[ ${DRY_CASE:-} == keepretry || ${DRY_CASE:-} == keepnever ]] && [[ $b != *r.id* ]]; then echo x >>"$OUT/.dry-kitid"
        (( $(wc -l <"$OUT/.dry-kitid") < 2 )) || [[ $DRY_CASE == keepnever ]] && { echo "kitid none"; return; }; fi
      # bkeepreal: B's first read replays Jade 17:58's real read (real-bkeep-jade-1207/, the keep cut by a newer line)
      if [[ ${DRY_CASE:-} == bkeepreal && $b == *r.id* ]]; then echo x >>"$OUT/.dry-bkid"
        (( $(wc -l <"$OUT/.dry-bkid") < 2 )) && { tail -1 "$HERE/real-bkeep-jade-1207/b-keep-cut.txt"; return; }; fi
      [[ $b == *r.id* ]] && echo "kitid 0b0b0b0b" || echo "kitid 5a1d00c4";;   # CORPUS_FACES=2: B's own id
    seed) printf '%s\n' "seed appended 28 kept 3 refused 0 -" "L3 replace ok replaced" "$( [[ $b == *--no-forget* ]] && echo 'L4 forget skipped (--no-forget)' || echo 'L4 forget ok removed=1')" \
      "night -20 records 3 (the 3 trip lines: yes) applied ok items 2 reasons {}" "week of -20 items 2 chapter accepted 1 reasons {}";;
    maxrid) if [[ ${DRY_CASE:-} == maxridbad* ]]; then local mb; mb=$(cat "$OUT/.dry-mr" 2>/dev/null | wc -l); echo x >>"$OUT/.dry-mr"   # cor3: Nova 21:0x malformed schema
        (( mb < $([[ $DRY_CASE == maxridbad3 ]] && echo 3 || echo 2) )) && { echo "Error: malformed database schema (service_records_kind) - invalid rootpage" >&3; return; }; fi
      [[ $ONLY == OBS2 ]] && { dry_o2db; python3 -I -c "$PYMAX" "$OUT/dry-obs2.sqlite3"; return; }
      [[ -n $PR_SW ]] && { dry_pmdb; python3 -I -c "$PYMAX" "$OUT/dry-pm.sqlite3"; return; }
      [[ -f $OUT/dry-dates.sqlite3 ]] && python3 -I -c "$PYMAX" "$OUT/dry-dates.sqlite3" || echo "maxrid 400";;
    o2rows) dry_o2db; local ow; read -r -a ow <<<"$b"; python3 -I -c "$PYO" "$OUT/dry-obs2.sqlite3" "${ow[${#ow[@]}-3]}" "${ow[${#ow[@]}-2]}" "${ow[${#ow[@]}-1]}";;
    o2env) printf '%s\n' "bset 1" "folds 1" "envsha 0123456789abcdef";;
    vrestart2) echo "pid0 4242"; [[ ${DRY_CASE:-} == obs2lost ]] && dry_o2sql lose; echo restarted;;
    kept) local kw=${b##* } km=${b% *}; km=${km##* }; [[ -f $OUT/dry-dates.sqlite3 ]] && python3 -I -c "$PYK" "$OUT/dry-dates.sqlite3" "$km" "$kw" || echo "keptn 0";;
    ldays) echo "ldays Fri 4 Dec/Wed 2 Dec";;
    rkx) local rw; read -r -a rw <<<"$b"; dry_pmdb; python3 -I -c "$PYX" "$OUT/dry-pm.sqlite3" "${rw[${#rw[@]}-2]}" "${rw[${#rw[@]}-1]}";;
    rsaid) local rw; read -r -a rw <<<"$b"; dry_pmdb; python3 -I -c "$PYR" "$OUT/dry-pm.sqlite3" "${rw[${#rw[@]}-2]}" "${rw[${#rw[@]}-1]}";;
    pmenv) local pn; pn=$(grep -oE "grep -cxE '\(LAMP_[A-Z_|]+\)=on'" <<<"$b" | tail -1 | grep -oE 'LAMP_[A-Z_]+' | wc -l | tr -d ' ')
      printf '%s\n' "bset $(wc -w <<<"$ONE_SW" | tr -d ' ')" "pmsw $pn" "envsha 0123456789abcdef";;
    hfiles) echo 0;;
    hmarks) [[ -f $OUT/.dry-hmarks ]] && echo 1 || echo 0;;
    denv) printf '%s\n' "bset $(wc -w <<<"$ONE_SW" | tr -d ' ')" "dates 1" "envsha 0123456789abcdef";;
    owner) [[ ${DRY_CASE:-} == owner ]] && { dfl "lamp-voice second: $F_NOOWNER (LAMP_PERSON_NAME_BY_DEFAULT)"; echo "owner_staged true copy"; } || echo "owner_staged true copy";;
    scopeof) if [[ ${DRY_CASE:-} == lllate && $b == *stretch* ]] && (( $(cat "$OUT/.dry-ll" 2>/dev/null | wc -l) < 2 )); then echo x >>"$OUT/.dry-ll"; echo "scope n=0 all=- keys=-"
      elif [[ ${DRY_CASE:-} == llnone && $b == *stretch* ]]; then echo "scope n=0 all=- keys=-"
      elif [[ ${DRY_CASE:-} == llnoword && $b == *stretch* ]]; then echo "scope n=0 all=5a1d00c4:2,room:1 keys=-"
      elif [[ ${DRY_CASE:-} == llroom && $b == *stretch* ]]; then echo "scope n=1 all=5a1d00c4:1,room:1 keys=room"
      elif [[ ${DRY_CASE:-} == awayroom && $b == *drawer* ]]; then echo "scope n=1 all=room:2 keys=room"; else echo "scope n=1 all=5a1d00c4:2 keys=5a1d00c4"; fi;;
    lastrow) if [[ ${DRY_CASE:-} == l5never && $ARM == on ]]; then echo "ql5q rows=0 hit=0/0 wrong=0 dunno=0 never=0 dis=-"
      elif [[ ${DRY_CASE:-} == l5late && $ARM == on ]] && (( $(cat "$OUT/.dry-l5" 2>/dev/null | wc -l) < 2 )); then echo x >>"$OUT/.dry-l5"; echo "ql5q rows=0 hit=0/0 wrong=0 dunno=0 never=0 dis=-"
      else echo "qlast rows=1 hit=0/0 wrong=0 dunno=0 never=0 dis=-"; fi;;
    obs) echo "obs n=2 categories=fact:1,profile:1";;
    summary) echo "summary apply ok accepted 1 rids 3";;
    p3ask) { [[ ${DRY_CASE:-} == p3 ]] || { [[ -n $NIGHT_ONLY ]] && grep -qF "$F_NAPP" "$FJ"; }; } && echo "p3 summary present" || echo "p3 summary none";;
    oldnights) printf '%s\n' "day: nightly run=1 accepted 2: episode 1, fact 1; dropped 0: none; reasons none" "day: nightly run=1 accepted 3: episode 2, fact 1; dropped 0: none; reasons none" "week: nightly run=1 chapter kept, reasons none";;
    forgetwin) echo "forgetwin 31 of 31";;
    l8on) [[ ${DRY_CASE:-} == nohost ]] && echo "l8 nohost" || { touch "$OUT/.dry-l8"; echo "l8 on 1a2b3c4d second.json 2 2"; };;
    l8off) rm -f "$OUT/.dry-l8"; echo "l8 left 0";;
    envon) printf '%s' "$([[ ${DRY_CASE:-} == amostbad ]] && echo "${b//ABOUT_MOST=640/ABOUT_MOST=6400}" || echo "$b")" >"$OUT/.dry-envon"   # cor12c amostbad: the lamp runs another value
      echo "p3 deleted 1"; dfl "lamp-voice: $F_NON, after 20 min quiet with the slide open, at most 16 calls, 1048576 bytes and 200000 tokens a day; who talked rebuilt from the memory; patterns on, feelings on, weekly chapters on (LAMP_MEMORY_NIGHTLY, LAMP_NIGHTLY_ANY_QUIET)"
      dfl "lamp-voice: nightly: 3 $F_NWAIT"; [[ $TOLDIN == yes && -z $ONLY && ${DRY_CASE:-} != toldnoline ]] && dfl "lamp-voice second: $F_TOLD"
      [[ $ONLY == HISTORY ]] && case ${DRY_CASE:-} in hinostart) dfl "lamp-voice history: ${F_HNO}the lamp's key is empty or not one line; a sign-in starts it at the voice's next start (LAMP_HISTORY_SEND)";;
        hiwipe) dfl "lamp-voice history: $F_HWIPE"; dfl "lamp-voice history: $F_HSTART (LAMP_HISTORY_SEND)";; *) dfl "lamp-voice history: $F_HSTART (LAMP_HISTORY_SEND)";; esac
      echo restarted;;
    vrestart) echo restarted;;
    menv) [[ ${DRY_CASE:-} == fusednorestart ]] || echo mrestarted;;   # cor15b
    items) case ${DRY_CASE:-} in   # night=y: an apply wrote that day's nights row
        nonight|nightnoquiet) echo "items d-1 items=0 exchanges=6 night=n; d-2 items=0 exchanges=1 night=n; d-3 items=0 exchanges=1 night=n; d-20 items=2 exchanges=3 night=y; d-45 items=0 exchanges=0 night=n; chapters=1";;
        nforget) echo "items d-1 items=0 exchanges=6 night=y; d-2 items=0 exchanges=1 night=y; d-3 items=0 exchanges=1 night=y; d-20 items=2 exchanges=3 night=y; d-45 items=0 exchanges=0 night=n; chapters=1";;
        *) echo "items d-1 items=3 exchanges=6 night=y; d-2 items=1 exchanges=1 night=y; d-3 items=1 exchanges=1 night=y; d-20 items=2 exchanges=3 night=y; d-45 items=0 exchanges=0 night=n; chapters=1";; esac;;
    score) dry_score "$b";;
    answers) [[ ${CORPUS_FACES:-1} == 2 ]] && printf 'p-0b0b0b0b0b0b0b0b' >"$OUT/dry-r.id"
      DRY_RID=$([[ ${CORPUS_FACES:-1} == 2 ]] && echo p-0b0b0b0b0b0b0b0b) dry_store
      python3 -I -c "$PYA" "$OUT/dry-store.sqlite3" "$OUT/dry-w.id$([[ $b == *r.id* && ${DRY_CASE:-} != answersonlyw ]] && echo ",$OUT/dry-r.id")" "${b##* }";;   # answersonlyw: the cor6 read (Walter's id only)
    noteprobe) echo "noteprobe off bytes=1187 summary=no sbytes=0 facts=9 close=ok"
      [[ ${DRY_CASE:-} == richnosummary ]] && echo "noteprobe on bytes=1702 summary=no sbytes=0 facts=14 close=ok" || echo "noteprobe on bytes=6342 summary=yes sbytes=2216 facts=14 close=ok";;
    # cor11 (A, C): one seeded day's paths (cday), the store's path counts (paths), the note at the first ask (note).
    # cdaycfg: no provider/second config; cdayquiet: the probes print nothing (every path does 0); paths0obs/-night/-chap:
    # one path's rows missing in the store; pathsunread: an older store; seedslow (in cday): each day's paths take 90 s
    cday) [[ ${DRY_CASE:-} == cdaycfg ]] && { echo 'cday: no provider or second config'; return; }
      [[ ${DRY_CASE:-} == cdayquiet ]] && return
      local dw; for dw in $(grep -oE "sed 's/\^/[WR] /'" <<<"$b" | grep -oE '[WR] ' | tr -d ' '); do
        echo "$dw rc observe 0"; echo "$dw observe day=$(grep -oE -- '--day [0-9-]+' <<<"$b" | head -1 | cut -d' ' -f2) conv=2 lines=3 made=1 kept=1"; done
      for dw in $(grep -oE "sed -E 's/\^\(day\|week\) \[0-9-\]\+/[WR] " <<<"$b" | grep -oE '[WR] $' | tr -d ' '); do
        echo "$dw rc nightly 0"; echo "$dw day: nightly run=1 accepted 2: episode 1, fact 1, profile 0, pattern 0, ahead 0, feeling 0; dropped 0: episode 0, fact 0, profile 0, pattern 0, ahead 0, feeling 0; reasons none; jobs n7"
        # the ON arm's summary verdict (probe/nightly.rs:267); paths0sum: none kept; sumlastnot: the last night's not kept
        [[ $ARM == on ]] && { local sk=kept; [[ ${DRY_CASE:-} == paths0sum ]] && sk="not kept"
          [[ ${DRY_CASE:-} == sumlastnot && $b == *"--day $(date -v-1d +%F)"* ]] && sk="not kept"
          echo "$dw day: nightly run=2 summary $sk, reasons none; jobs none"; }
        echo "$dw day: nightly run=3 ended NoWork; jobs none"
        [[ $b == *"--chapters --week"* ]] && echo "$dw week: nightly run=1 chapter kept, reasons none; jobs w3"; done;;
    paths) [[ ${DRY_CASE:-} == sumreal ]] && { grep '^paths ' "$HERE/real-paths-nova-1207/paths.txt"; return 0; }   # Nova 18:3x real lines
      local pf; for pf in ${b#*paths $DB }; do
        case ${DRY_CASE:-} in pathsunread) echo "paths 5a1d00c4 obs 0 talk 0 nights ? items ? chapters ? summary ? sjobs ?";;
          cdayquiet) echo "paths 5a1d00c4 obs 0 talk 0 nights 0 items 0 chapters 0 summary 0 sjobs 0";;
          paths0obs) echo "paths 5a1d00c4 obs 0 talk 0 nights 25 items 50 chapters 4 summary 1 sjobs 25";;
          paths0night) echo "paths 5a1d00c4 obs 61 talk 0 nights 0 items 0 chapters 0 summary 0 sjobs 0";;
          paths0chap) echo "paths 5a1d00c4 obs 61 talk 0 nights 25 items 50 chapters 0 summary 1 sjobs 25";;
          paths0sum) echo "paths 5a1d00c4 obs 61 talk 0 nights 25 items 50 chapters 4 summary 0 sjobs 0";;
          sumlastnot) echo "paths 5a1d00c4 obs 61 talk 0 nights 6 items 50 chapters 4 summary 1 sjobs 0";;
          sumjobsnorows) echo "paths 5a1d00c4 obs 61 talk 0 nights 6 items 50 chapters 4 summary 0 sjobs 1";;
          *) echo "paths $([[ $pf == *r.id ]] && echo 0b0b0b0b || echo 5a1d00c4) obs 61 talk 0 nights 6 items 50 chapters 4 summary $([[ $ARM == on ]] && echo "1 sjobs 25" || echo "0 sjobs 0")";; esac; done;;
    note) echo "noteprobe off bytes=1187 summary=no sbytes=0 facts=9 about=no abytes=0 close=ok"
      # cor12c: --about-most N (the ON arm's VALSW) answers an about cut under N, as lamp-memory would
      [[ $b == *--about-most\ 640* ]] && echo "noteprobe on bytes=5732 summary=yes sbytes=600 facts=20 about=yes abytes=612 close=ok" ||
      [[ $b == *--nightly-summary* ]] && echo "noteprobe on bytes=5900 summary=yes sbytes=600 facts=20 about=yes abytes=780 close=ok" || echo "noteprobe on bytes=5120 summary=yes sbytes=600 facts=20 about=no abytes=0 close=ok";;
    renv) printf '%s\n' "bset $(wc -w <<<"$RICH_SW" | tr -d ' ')" "rich 1" "nbytes 0" "envsha 0123456789abcdef";;
    pbu|pbw) :;;
    pbr) if [[ -n ${DRY_SHAFAIL:-} ]]; then echo "SHA-MISMATCH people: ./people.json"; elif [[ ${DRY_CASE:-} == namestuck ]]; then echo "PUT-BACK FAILED: lamp-name-not-active"; else echo PUTBACK-OK; fi;;
    namestop) echo "name inactive held 2";;
    dmoff) echo "bkaside /var/lib/mb-kit-batch.done-1764650999";;
    dmstop) echo stopped;;
    back) printf '%s\n' "people same" "memory same" "held 0" "sdir no" "onb $ONB0 $PN0" "pf $([[ ${DRY_CASE:-} == pfleft ]] && echo 3d4e5f6a7b8c9d0e || echo $PF0)" "l8 left 0" "nameact $([[ ${DRY_CASE:-} == namestuck ]] && echo failed || echo active)" "namesha 4e5f6a7b8c9d0e1f" "hfiles 0";;
    pbv) [[ $b == *"echo mact"* ]] && { echo "mact active"; local mn; for mn in ${MEMSW:-none}; do echo "msw $mn $([[ ${DRY_CASE:-} == fusedstuck ]] && echo 1 || echo 0)"; done; return 0; }   # cor16
      printf 'RB\t%s\t%s\n' "unit=lamp-voice:$VSHA0" "active/$VSHA0" "unit=lamp-memory:$MSHA0" "active/$MSHA0" \
      "gone=$DD/zz-mb-batch*" 0 "gone=$MD/zz-mb-batch*" 0 "gone=$MD/$KCONF" 0 "gone=$SDIR" 0 "gone=$RUNO" 0 "speaker=$SPK0" "$SPK0" "state=$SEQ:$EXPECT_COMMIT" "$SEQ:$EXPECT_COMMIT";;
    kitlib) case $c in
      *voice/mute/latest*) printf '%s\n' '{"at_unix_ms":9999999999999}' '{"muted":false}';;
      *MainPID*exe*) echo "4242 ${DRY_EXE:-}";;
      *looks*) echo "looks 8 faces 8";; esac;;
  esac; }

# ================= before the lock (Mac only, nothing on the lamp) =================
log "kit-batch $( [[ -n $DRY ]] && echo DRY || { [[ -n $PFO ]] && echo PREFLIGHT_ONLY || echo ROW; }) on $LAMP ($LNAME, lamps.tsv: speaker ${SPK:--}, mac ${RMAC:-this Mac}, engine $ENGINE, not read by any leg), installed $SEQ ${EXPECT_COMMIT:0:12}; ${SEEDF##*/} ${SEEDSHA:0:12}, ${QF##*/} $(shasum -a 256 "$QF" | cut -c1-12)"
# DRY_CASE=pymcut (cor3, NEXT-FREEZE 9): the put-back's content hash (PYM) itself on a sandbox store: a start's prune of
# a job older than the cut and a nights row added (Finn 03:10) leave it the same; a newer job or a new entry change it
if [[ ${DRY_CASE:-} == pymcut ]]; then pd=$(mktemp -d); python3 -I -c 'import sqlite3,sys
d=sys.argv[1]; m=sqlite3.connect(d+"/memory-days.sqlite3"); m.executescript("create table entries (rid integer primary key, person text, heard text, used_unix_ms integer default 0); create table jobs (id integer primary key, at_unix_ms integer); insert into entries values (1,\x27p-1\x27,\x27x\x27,0); insert into jobs values (1,1000),(2,9000000000000)"); m.commit()
n=sqlite3.connect(d+"/mirror.sqlite3"); n.executescript("create table nights (day text primary key, at integer); insert into nights values (\x272026-12-04\x27,1)"); n.commit()' "$pd"
  cut=$(( ( $(date +%s) - 64800 ) * 1000 )); h0=$(python3 -I -c "$PYM" hash "$pd" "$cut")
  sqlite3 "$pd/memory-days.sqlite3" 'delete from jobs where id=1'; sqlite3 "$pd/mirror.sqlite3" "insert into nights values ('2026-12-05',2)"
  h1=$(python3 -I -c "$PYM" hash "$pd" "$cut"); sqlite3 "$pd/memory-days.sqlite3" 'insert into jobs values (3, 9000000000001)'; h2=$(python3 -I -c "$PYM" hash "$pd" "$cut")
  sqlite3 "$pd/memory-days.sqlite3" 'delete from jobs where id=3'; sqlite3 "$pd/memory-days.sqlite3" "insert into entries values (2,'p-1','y',0)"; h3=$(python3 -I -c "$PYM" hash "$pd" "$cut"); rm -rf "$pd"
  log "DRY pymcut: old job pruned + nights row added: $([[ $h1 == "$h0" ]] && echo same || echo DIFFERS); a job newer than the cut: $([[ $h2 != "$h0" ]] && echo differs || echo SAME); a new entry: $([[ $h3 != "$h0" ]] && echo differs || echo SAME)"
  [[ $h1 == "$h0" && $h2 != "$h0" && $h3 != "$h0" ]] || hardstop "DRY pymcut: the content hash does not hold the cut/nights rule"; fi
if g=$(stage_gate); then log "$g"; BATCH_SHA=$(cat "$SART/batch.rev") VSHA=$(cut -c1-64 "$SART/lamp-voice.sha256") MSHA=$(cut -c1-64 "$SART/lamp-memory.sha256")
else log "$g"; hardstop "$g"   # cor9: the art is built (art-2c7f42f18f), so a DRY stops on a wrong or missing art too
  BATCH_SHA=$(printf '0%.0s' {1..40}) VSHA=$(printf 'a%.0s' {1..64}) MSHA=$(printf 'd%.0s' {1..64}); fi
DRY_EXE=$VSHA
# cor14 (the lead's condition 4): BASE seeds through 17946's OWN nightly/observe code. The art's lamp-voice (option (a)
# of 12e) ran ON's nightly code in BASE's seed, so BASE's seed-only probe is its own build: c3f1ad57a6 + only the two
# probe-driver commits (9838ce10a2 past night, cb79a09bf2 observe pass; they cherry-pick clean, scratch check 7 Dec),
# built by CI. BASE_PROBE_ART: its dir (lamp-voice, lamp-voice.sha256, probe.rev). Checked: the sha, aarch64, and that
# probe.rev differs from the installed commit in those two commits' files only. Serving stays the installed 17946.
PSART=$SART PVSHA=$VSHA
if [[ $ONLY == CORPUS && ${CORPUS_SWITCHES:-off} == base ]]; then PROBE_FILES="lampOS/crates/voice/src/main.rs lampOS/crates/voice/src/second_provider/probe/nightly.rs lampOS/crates/voice/src/remember.rs lampOS/crates/voice/src/remember/observe_past.rs lampOS/crates/voice/src/second_provider/worker.rs lampOS/docs/memory.md lampOS/docs/second-voice.md"
  # Pinned (7 Dec, Fifth READ-OK base-probe-17946): the default is the CI build of 671686b969, and no other probe.rev is accepted.
  BASE_PROBE_ART=${BASE_PROBE_ART:-$HERE/base-probe-671686b969}
  if [[ -n ${BASE_PROBE_ART:-} && -f $BASE_PROBE_ART/lamp-voice && -f $BASE_PROBE_ART/lamp-voice.sha256 && -f $BASE_PROBE_ART/probe.rev ]]; then PSART=$BASE_PROBE_ART
    PVSHA=$(cut -c1-64 "$PSART/lamp-voice.sha256"); prev=$(tr -d ' \n' <"$PSART/probe.rev")
    [[ $(shasum -a 256 "$PSART/lamp-voice" | cut -c1-64) == "$PVSHA" ]] || hardstop "BASE probe: lamp-voice's sha256 is not lamp-voice.sha256's"
    file -b "$PSART/lamp-voice" | grep -q aarch64 || hardstop "BASE probe: lamp-voice is not aarch64"
    [[ -n $DRY || $prev == 671686b969e9c99dac4479cd9d73ad420c0dbd77 ]] || hardstop "BASE probe: probe.rev ${prev:0:10} is not the pinned 671686b969 (Fifth READ-OK)"
    git -C "$REPO" cat-file -e "$prev^{commit}" 2>/dev/null || hardstop "BASE probe: probe.rev ${prev:0:10} is not in $REPO (git fetch it first)"
    pd_=$(git -C "$REPO" diff --name-only "$EXPECT_COMMIT" "$prev" | grep -vxF -f <(tr ' ' '\n' <<<"$PROBE_FILES"))
    [[ -z $pd_ ]] || hardstop "BASE probe: probe.rev ${prev:0:10} differs from the installed ${EXPECT_COMMIT:0:10} beyond the probe commits' files: $(tr '\n' ' ' <<<"$pd_")"
    log "BASE probe: lamp-voice ${PVSHA:0:12} from probe.rev ${prev:0:10} = installed ${EXPECT_COMMIT:0:10} + the probe commits only (files: $(git -C "$REPO" diff --name-only "$EXPECT_COMMIT" "$prev" | wc -l | tr -d ' '))"
  elif [[ -n $DRY ]]; then log "DRY: no BASE_PROBE_ART; the art's lamp-voice stands in as BASE's probe (a real BASE run STOPs here)"
  else hardstop "BASE needs BASE_PROBE_ART (c3f1ad57a6 + 9838ce10a2 + cb79a09bf2, CI's aarch64 lamp-voice): the art's probe would run ON's nightly code in BASE's seed"; fi; fi
# cor11 (A, Leo: the corpus measures the WHOLE memory as a user gets it): the seed runs the product's background paths,
# so the art's lamp-voice must carry both probes, read as bytes (never strings | grep: the pipefail trap):
# - the night for a past day and week: `probe-tools P S --nightly --socket --person --day [--chapters --week]`
#   (9838ce10a2, voice main.rs:798, second_provider/probe/nightly.rs:324-532), the voice's own Night (nightly.rs:764
#   step, :942 chapter) against the running lamp-memory;
# - the per-conversation observation pass for a past day (CORPUS_OBS_PROBE): the product runs it only inside the live
#   voice's Days writer at a conversation's end (remember.rs:17456 days_writer -> :17535 conversation_end submit:false
#   -> :16740 observe_jobs: OBSERVE_PROMPT :3698 -> tidy_apply), with no entry for exchanges it did not hear. a14700448f
#   has none: STOP until a product probe lands (DRY_OBS_PROBE=1 lets a DRY pass with the stub, DRY only).
NPROBE='--nightly --socket PATH --person ID [--day YYYY-MM-DD] [--chapters --week MONDAY]' OPROBE=${CORPUS_OBS_PROBE:---observe --socket PATH --person ID --day YYYY-MM-DD}
if [[ $ONLY == CORPUS ]]; then NP_=$NPROBE; [[ -n $DRY && ${DRY_CASE:-} == nprobetypo ]] && NP_=${NPROBE/--nightly/--nighty}
  vb=$(LC_ALL=C grep -c -aF -- "$NP_" "$PSART/lamp-voice" 2>/dev/null); (( ${vb:-0} >= 1 )) || hardstop "art: no past-night probe ('$NP_') in lamp-voice ($PSART): the seeded days cannot get their night"
  vb=$(LC_ALL=C grep -c -aF -- "$OPROBE" "$PSART/lamp-voice" 2>/dev/null)   # cor14: BASE's own probe build when base
  if (( ${vb:-0} >= 1 )); then log "art: lamp-voice carries the past-night probe and the observation-pass probe ('$OPROBE')"
  elif [[ -n $DRY && ${DRY_OBS_PROBE:-} == 1 ]]; then log "DRY: the art has no observation-pass probe ('$OPROBE'); DRY_OBS_PROBE=1: the DRY stub stands in"
  else hardstop "art: no observation-pass probe ('$OPROBE') in lamp-voice ${VSHA:0:12}: the product has no entry for the end-of-conversation pass on seeded exchanges (remember.rs:17456 days_writer only); cor11 runs on an art that has one"; fi; fi
if [[ $REAL_OLD_NIGHTS == 1 ]]; then (( $(strings -a "$SART/lamp-voice" 2>/dev/null | grep -cF "$F_PAST") >= 1 )) \
  && log "REAL_OLD_NIGHTS=1: the art carries the past-night probe" || { [[ -n $DRY ]] && log "DRY: REAL_OLD_NIGHTS=1 but no art yet: would STOP" || hardstop "REAL_OLD_NIGHTS=1 but the art has no '$F_PAST' (probe-nightly-past not in the batch build)"; }
else log "REAL_OLD_NIGHTS=0: the old days' nights (-20 d + its week) are the kit's own proposals (SPEC, Addendum 2d)"; fi
# product constants from source (judge.sh's rule: never a typed-in value), at the art commit when it is fetched
CC=$BATCH_SHA; git -C "$REPO" cat-file -e "$CC^{commit}" 2>/dev/null || { CC=$BATCH_FULL; log "consts: no art yet: read at the build under test ${BATCH_FULL:0:10}"; }
git -C "$REPO" cat-file -e "$CC^{commit}" 2>/dev/null || { CC=$N401; log "consts: ${BATCH_SHA:0:10} not in the repo: read at #9401's head ${N401:0:10} (its nightly.rs) and lamp-voice"; }
jd_const "$CC" lampOS/crates/voice/src/follows_on.rs '^pub const WITHIN_US: u64 =' WITHIN_US >>"$OUT/consts.txt" || hardstop "WITHIN_US not read"; FOLLOW_S=$(( JD_V / 1000000 ))
jd_const "$CC" lampOS/crates/voice/src/nightly.rs '^pub const QUIET_FOR: Duration =' QUIET_FOR >>"$OUT/consts.txt" || hardstop "QUIET_FOR not read"
QUIET_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "QUIET_FOR '$JD_V' is not from_secs(N)"
jd_const "$CC" lampOS/crates/voice/src/nightly.rs '^pub const DAYS_BACK: i64 =' DAYS_BACK >>"$OUT/consts.txt" || hardstop "DAYS_BACK not read"; DAYS_BACK=$JD_V
jd_const "$CC" lampOS/crates/voice/src/known_faces.rs '^pub const OWNER_EVERY: Duration =' OWNER_EVERY >>"$OUT/consts.txt" || hardstop "OWNER_EVERY not read"
OWNER_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "OWNER_EVERY '$JD_V' is not from_secs(N)"
jd_const "$CC" lampOS/crates/voice/src/nightly.rs '^pub const LOOK_EVERY: Duration =' LOOK_EVERY >>"$OUT/consts.txt" || hardstop "LOOK_EVERY not read"
LOOK_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "LOOK_EVERY '$JD_V' is not from_secs(N)"
if [[ $ONLY == OBS2 ]]; then   # the fold, the conversation's end and the yes's window, from source (judge.sh's rule)
  jd_const "$CC" lampOS/crates/voice/src/remember.rs '^const CONVERSATION_IDLE: Duration =' CONVERSATION_IDLE >>"$OUT/consts.txt" || hardstop "CONVERSATION_IDLE not read"
  IDLE_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "CONVERSATION_IDLE '$JD_V' is not from_secs(N)"
  jd_const "$CC" lampOS/crates/voice/src/remember.rs '^pub const OBSERVE_DEADLINE: Duration =' OBSERVE_DEADLINE >>"$OUT/consts.txt" || hardstop "OBSERVE_DEADLINE not read"
  OBSERVE_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "OBSERVE_DEADLINE '$JD_V' is not from_secs(N)"
  jd_const "$CC" lampOS/crates/voice/src/remember.rs '^pub const ONE_FACE_FORGET_YES_FOR:' ONE_FACE_FORGET_YES_FOR >>"$OUT/consts.txt" || hardstop "ONE_FACE_FORGET_YES_FOR not read"
  YES_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "ONE_FACE_FORGET_YES_FOR '$JD_V' is not from_secs(N)"
  jd_const "$CC" lampOS/crates/voice/src/thread.rs '^const EXCHANGES: usize =' EXCHANGES >>"$OUT/consts.txt" || hardstop "EXCHANGES not read"; EXCH_N=$JD_V
  jd_const "$CC" lampOS/crates/voice/src/conversation_summary.rs '^pub const KEEP_VERBATIM: usize =' KEEP_VERBATIM >>"$OUT/consts.txt" || hardstop "KEEP_VERBATIM not read"; KEEPV_N=$JD_V
  (( YES_S > FOLLOW_S )) || hardstop "the yes window ($YES_S s) is not longer than the follow-on window ($FOLLOW_S s)"
  (( $(wc -w <<<"$OBS2_A") >= EXCH_N && $(wc -w <<<"$OBS2_B") >= EXCH_N )) || hardstop "OBS2_A/OBS2_B are shorter than a fold ($((EXCH_N - 1)) of a scope's exchanges)"; fi
log "$(tr '\n' ';' <"$OUT/consts.txt") -> follow-on ${FOLLOW_S} s, night quiet ${QUIET_S} s, night look ${LOOK_S} s, night days back $DAYS_BACK"
(( DAYS_BACK >= 1 )) || hardstop "DAYS_BACK $DAYS_BACK: yesterday is never passed"
# every clip by its index sha, under 4.0 s (KIT-PRIMER 2), and the index in judge.sh's format
for id in callhello hellorig ${HELLO_TRY:-} $( [[ $ONLY == S5P ]] && echo s5r ) $( [[ $ONLY == RICH ]] && echo $RICH_ASKS ) $( [[ $ONLY == DATES ]] && echo $DATES_CASES ) $( [[ $ONLY == OBS2 ]] && echo o2a1 o2a2 o2a3 o2b1 o2b2 o2b3 o2fc o2fo o2fj hyes ) $( [[ $ONLY == CORPUS ]] && cut -f1 "$OUT/corpus/index.tsv" ) s1a s1b s1c f1 f2 f3 f4 f5 s1q s3a s3b s3q remind s2q s6a s6q cancel l2k l5k l1a l1b l1c l2q l3q l4a l4b span l5q l9q d1a d1b d2a d2b d3a d3b d4q d5q d6q d6mo dmore s5q; do
  w=$(awk -F'\t' -v i="$id" '$1==i {print $4}' "$IDX"); f=$(clip "$id")
  [[ -n $w && $(shasum -a 256 "$f" 2>/dev/null | cut -d' ' -f1) == "$w" ]] || hardstop "clip $id is not its index sha (${w:0:12}): ./render.sh"
  awk -v d="$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$f" 2>/dev/null)" 'BEGIN{exit !(d>0 && d<4.0)}' || hardstop "clip $id is not under 4.0 s"; done
log "clips: $(wc -l <"$IDX" | tr -d ' ') by sha, all under 4.0 s"
grep -q 'kit-batch' "$HOME/lamp-rows/FACES.md" || { [[ -n $DRY ]] && log "DRY: FACES.md has no kit-batch row yet: would STOP" || hardstop "add the kit-batch row to FACES.md first (README)"; }
# prmap: a real row names every PR; DRY goes on with the '?' it has
grep -v '^#' "$HERE/prmap.tsv" | awk -F'\t' '$2=="?" {n++} END {exit n>0}' || { [[ -n $DRY ]] && log "DRY: prmap.tsv has PR numbers still '?' (issues $(awk -F'\t' '$2=="?" {printf "%s ", $1}' "$HERE/prmap.tsv")): would STOP" || hardstop "prmap.tsv: fill the PR number of every issue first"; }

# ---- the replay (KITS.md 11 Nov, KIT-PRIMER 7): the judge's readers over saved REAL lamp journals ----
replay_check() { local f id want n1 n2 a1 a2 t1 t2 k line rc bad=0 nq
  while IFS=$'\t' read -r f id want; do [[ $f == \#* || -z $f ]] && continue
    n1=$(grep -oE 'request [0-9]+ heard [0-9]+ words' "$HERE/replay/$f" | wc -l | tr -d ' ')
    n2=$(awk '/ heard [0-9]+ words, the last/ {n++} END {print n+0}' "$HERE/replay/$f")   # a second filter, not the judge's
    a1=$(grep -c 'first answer audio [0-9]* ms' "$HERE/replay/$f"); a2=$(awk '/first answer audio/ {n++} END {print n+0}' "$HERE/replay/$f")
    t1=$(grep -cF ': tools: remember_offered=' "$HERE/replay/$f"); nq=$(grep -cF "$F_NON" "$HERE/replay/$f")
    line=$(fl_heard "$HERE/replay/$f" 0); k=${line#* }
    rc=-; if [[ $want == held* ]]; then h=0; for r in $(grep -oE 'request [0-9]+ heard' "$HERE/replay/$f" | awk '{print $2}'); do (( $(fl_held "$HERE/replay/$f" "$r" 0) > 0 )) && h=$((h + 1)); done
      rc=held$h; echo "REPLAY $f: $h request(s) held back by LAMP_SIMPLE_CALL -> REPLAY after a call (want $want)"
    elif [[ $id != - ]]; then jd_heard_vs_clip "$k" "$HERE/replay/index.tsv" "$id" >/dev/null; rc=$?; fi
    echo "REPLAY $f: heard lines $n1 (second filter $n2), first audio $a1 ($a2), tools $t1, any-quiet nightly-on $nq; first request ${line% *} heard $k vs clip '$id' -> rc $rc (want $want)"
    [[ $n1 == "$n2" && $a1 == "$a2" && ( $id == - || $rc == "$want" ) ]] || bad=$((bad + 1)); done <"$HERE/replay/files.tsv"
  return $bad; }
replay_check >"$OUT/replay.txt"; rr=$?; cat "$OUT/replay.txt" >&2; cat "$OUT/replay.txt" >>"$OUT/log.txt"
(( rr == 0 )) || hardstop "the judge disagrees with a saved real journal ($rr): fix the kit first"
# ONLY=DATES (KIT-PRIMER 7): DATES' per-try readers (the heard line after the try's play and its count against the clip,
# the tools line's calls) over the REAL follow journals of the three runs that said L2's keep l2k (Finn 0037, 1233, 1416;
# both arms): each must give back the request, words and calls that run recorded in its asks.tsv, and a heard count that
# matches the l2k clip. The kept-text side has no real input: those runs saved counts only ("dated dentist=1 dated=1").
dates_replay() { local d f r t req k calls rc arm n0 bad=0 m
  for d in ${DATES_REPLAY:-out-rowbatch-003149 out-rowbatch-123345 out-rowbatch-141647}; do f=$HERE/$d/follow.journal
    [[ -s $f && -s $HERE/$d/asks.tsv ]] || { echo "DATES-REPLAY $d: no follow.journal/asks.tsv"; bad=$((bad + 1)); continue; }
    while IFS=$'\t' read -r _ _ t req k _ calls rc arm _; do
      m=$(fl_heard "$f" "$t" "$((req - 1))"); n0=$(fl_calls "$f" "${m%% *}" "$t")
      jd_heard_vs_clip "${m#* }" "$IDX" l2k >/dev/null; r=$?
      echo "DATES-REPLAY $d $arm l2k: journal request ${m%% *} heard ${m#* } ${n0:-calls=-} heard-vs-clip rc $r; asks.tsv request $req heard $k $calls rc $rc"
      [[ ${m%% *} == "$req" && ${m#* } == "$k" && $n0 == "$calls" && $r == 0 && $rc == 0 && $calls == *remember* ]] || bad=$((bad + 1))
    done < <(awk -F'\t' '$1=="l2k" && $4 ~ /^[0-9]+$/' "$HERE/$d/asks.tsv"); done
  return $bad; }
if [[ $ONLY == DATES ]]; then dates_replay >"$OUT/dates-replay.txt"; rr=$?; cat "$OUT/dates-replay.txt" >&2; cat "$OUT/dates-replay.txt" >>"$OUT/log.txt"
  (( rr == 0 && $(grep -c '^DATES-REPLAY .* l2k:' "$OUT/dates-replay.txt") >= 6 )) || hardstop "DATES' readers disagree with a real L2 journal ($rr): fix the kit first"; fi
# ONLY=OBS2 (KIT-PRIMER 7): o2fold over the REAL follow journals of three runs' S3 talks (Finn 0031 = 003149, 1233 =
# batch-1203d, 1416): its folds sent must equal what that run's OBS leg counted, and its kept results (folds' + ends')
# the observation rows that run read in S3's rid range, the talk notes left out (obs2/replay.tsv, from each log.txt).
obs2_replay() { local d from to want nt f bad=0
  while IFS=$'\t' read -r d from to want nt; do [[ $d == \#* || -z $d ]] && continue
    [[ -s $HERE/$d/follow.journal ]] || { echo "OBS2-REPLAY $d: no follow.journal"; bad=$((bad + 1)); continue; }
    f=$(o2fold "$HERE/$d/follow.journal" "$from" "$to"); echo "OBS2-REPLAY $d [$from, $to): $f; the run's OBS: folds sent $want, non-talk rows $nt"
    [[ $(o2v sent "$f") == "$want" && $(( $(o2v kf "$f") + $(o2v ke "$f") )) == "$nt" && $(o2v wait "$f") == 0 ]] || bad=$((bad + 1)); done <"$HERE/obs2/replay.tsv"
  return $bad; }
o2v() { awk -v k="$1" '{for (i = 1; i < NF; i++) if ($i == k) {print $(i + 1); exit}}' <<<"$2"; }
if [[ $ONLY == OBS2 ]]; then obs2_replay >"$OUT/obs2-replay.txt"; rr=$?; cat "$OUT/obs2-replay.txt" >&2; cat "$OUT/obs2-replay.txt" >>"$OUT/log.txt"
  (( rr == 0 && $(grep -c '^OBS2-REPLAY .*\[' "$OUT/obs2-replay.txt") >= 3 )) || hardstop "OBS2's fold reader disagrees with a real S3 journal ($rr): fix the kit first"; fi

# KIT-PRIMER 2 (2 Dec): bash reads a script as it runs, so a live run executes a frozen copy nobody edits
frozen() { [[ $(basename "$ME") != row-batch.sh && ! -w $ME ]]; }
[[ ${DRY_CASE:-} == frozen ]] && { frozen && log "DRY frozen: $ME is a frozen copy: the row would run" || hardstop "run a frozen copy (mode 0555, not row-batch.sh itself), not $ME: KIT-PRIMER 2"; }
# ================= the lock =================
if [[ -z $DRY && -z $PFO && -z ${LOCKED:-} ]]; then
  [[ -n $FINN || ${NO_PERSON:-} == yes ]] || hardstop "look at 52e6's camera first: nobody there, then NO_PERSON=yes (RULES-52e6)"
  [[ ${HARD_END:-} =~ ^[0-2][0-9]:[0-5][0-9]$ ]] || hardstop "set HARD_END=HH:MM"
  frozen || hardstop "run a frozen copy (mode 0555, not row-batch.sh itself), not $ME: KIT-PRIMER 2"
  turn || hardstop "not kit-batch's turn on $LAMP (first line of ~/lamp-rows/${LAMP#lamp-}-next, lock free)"
  o=$(lamplock status 2>&1) || hardstop "$LAMP's lock: $(tr '\n' ' ' <<<"$o" | cut -c1-160)"
  export OUT; LOCKED=1 exec "$LOCK" $LAMP run "$HOLDER" "$NAME-$$" "$WHAT" -- "$ME"
fi
if [[ -z $PFO ]]; then
  now_s=$(date +%s); end_s=$(date -j -f '%Y-%m-%d %H:%M' "$(date +%F) $HARD_END" +%s); (( end_s > now_s )) || end_s=$((end_s + 86400))
  (( end_s - now_s >= MIN * 60 )) || hardstop "HARD_END $HARD_END leaves $(( (end_s - now_s) / 60 )) min, the row books $MIN"
  if [[ $ONLY == YESAGAIN && " $YA_LEGS " == *" C "* ]] && (( end_s > $(date -j -f '%Y-%m-%d %H:%M' "$(date +%F) 19:55" +%s) )); then
    hardstop "HARD_END $HARD_END ends after 19:55: leg C's reminders are for 20:00 and 21:00 (V2: end before 19:55)"; fi; fi

# The PR modes' own product preconditions, read live from lamp-voice's environ (counts only): PMPROD each =on, the second
# route; HISTORY also the relay host (second.json llm_base_url, a hostname's sha8 and whether it is the account's host),
# the relay key's size (never its bytes), and the two history files (absent as found, else the epoch rule could wipe).
HF="/var/lib/lampOS/voice/history-marks.json /var/lib/lampOS/voice/history-forget.json /var/lib/lampOS/voice/history-forget.epoch"
case $ONLY in REFKEEP) PMPROD="LAMP_KEEP_QUIETLY|LAMP_MEMORY_PERSONAL_NEEDS_FACE";;
  YESAGAIN) PMPROD="LAMP_MEMORY_KEEP_HEARD|LAMP_ACTION_CLAIM_CHECKED|LAMP_MEMORY_FORGET_ASKS|LAMP_SECOND_MEMORY_HITS|LAMP_SECOND_SCOPED_CONTEXT|LAMP_SECOND_OWN_ECHO|LAMP_SAID_AS_HEARD";;
  HISTORY) PMPROD="LAMP_MEMORY_FOLLOWS_FACE|LAMP_MEMORY_FORGET_ABOUT|LAMP_MEMORY_FORGET_ASKS";; *) PMPROD="";; esac
PRPRE=""; [[ -n $PMPROD ]] && PRPRE="echo pmprod \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($PMPROD)=on') \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cx 'LAMP_VOICE_ROUTE=second')"
[[ $ONLY == HISTORY ]] && PRPRE="$PRPRE
  h=\$(jq -r '.llm_base_url // empty' /etc/lampOS/voice/second.json 2>/dev/null | sed -E 's#^[a-zA-Z]+://##; s#[/:?].*##'); echo hhost \$(printf %s \"\$h\" | sha256sum | cut -c1-8) \$([ \"\$h\" = campaign-api.autonomous.ai ] && echo account || echo other)
  k=\$(jq -r '.llm_credential_file // empty' /etc/lampOS/voice/second.json 2>/dev/null); echo hkey \$( [ -n \"\$k\" ] && [ -s \"\$k\" ] && wc -l < \"\$k\" || echo 0) \$( [ -n \"\$k\" ] && [ -s \"\$k\" ] && wc -c < \"\$k\" || echo 0)
  echo hfiles \$(ls $HF 2>/dev/null | wc -l)"
# ================= preflight reads (read-only; PREFLIGHT_ONLY stops after them) =================
if [[ -n $PFO || -n $DRY ]]; then o=$(lamplock status 2>&1); log "lock: $(tr '\n' ' ' <<<"$o" | cut -c1-200)"
  [[ $o == *"is free"* ]] || hardstop "$LAMP's lock is not free"
  turn || log "NOTE: ${LAMP#lamp-}-next does not name $KIT yet (the row refuses until it does)"; fi
if [[ -n $FINN ]]; then [[ -n $RMAC ]] || hardstop "$LAMP ($LNAME) has a speaker but no mac in $V2B/lamps.tsv"
  [[ $(head -1 "$V2B/$SPK-mac" 2>/dev/null) == "$RMAC" ]] || hardstop "$V2B/$SPK-mac (read by play-at/show-at/screen-clear) is not lamps.tsv's mac $RMAC"; fi
read -r s c <<<"$(q seqc "jq -r '.installed.sequence, .installed.commit' /var/lib/lampos-update/state.json | paste -sd' ' -")"
log "installed: seq ${s:-?} ${c:-?}"; [[ $s == "$SEQ" && $c == "$EXPECT_COMMIT" ]] || hardstop "installed ${s:-?} ${c:-?}, not $SEQ ${EXPECT_COMMIT:0:12}"
PRE=$(q pre "p=\$(systemctl show -p MainPID --value lamp-voice); m=\$(systemctl show -p MainPID --value lamp-memory)
  echo spk \$(amixer -c device_cmedia sget Speaker | grep -oE '[0-9]+%' | head -1)
  echo prod \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($PROD)=on')
  echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cE '^($SWRX)=')
  echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)
  echo dropins \$(ls /run/systemd/system/lamp-voice.service.d /run/systemd/system/lamp-eyes.service.d /run/systemd/system/lamp-memory.service.d${NIGHT_ONLY:+ $NSD} 2>/dev/null | grep -c '\\.conf\$')
  echo active \$(systemctl is-active -q lamp-voice lamp-eyes lamp-memory lamp-schedule && echo yes || echo no)
  echo sched \$(systemctl is-active lamp-schedule)
  echo onbvar \$(tr '\\0' '\\n' </proc/\$p/environ | grep -c '^LAMP_ONBOARDING_FILE=$RONB\$')
  echo walkv2 \$(tr '\\0' '\\n' </proc/\$p/environ | grep -c '^LAMP_ONBOARDING_WALK_V2=on\$')
  echo vroute \$(tr '\\0' '\\n' </proc/\$p/environ | sed -n 's/^LAMP_VOICE_ROUTE=//p' | tr -cd 'a-z_' | head -c 16; echo)
  echo stableid \$(tr '\\0' '\\n' </proc/\$p/environ | grep -c '^LAMP_MEMORY_STABLE_ID=on\$')
  echo onb0 \$( [ -f $RONB ] && sha256sum $RONB | cut -c1-16 || echo absent)
  echo pn0 \$( [ -f $RPN ] && sha256sum $RPN | cut -c1-16 || echo absent)
  echo pf0 \$( [ -f $PEOPLE ] && sha256sum $PEOPLE | cut -c1-16 || echo absent)
  iv=\$(systemctl show -p InvocationID --value lamp-voice)
  echo noowner \$(if [ -n \"\$iv\" ]; then journalctl _SYSTEMD_INVOCATION_ID=\$iv --no-pager -o cat | grep -acF $(printf %q "$F_NOOWNER"); else echo unread; fi)
  python3 -I -c $(printf %q "$PYP") $PEOPLE $WHO_NAME
  $( [[ ${CORPUS_FACES:-1} == 2 ]] && echo "python3 -I -c $(printf %q "$PYP") $PEOPLE $RNAME | sed 's/^people /rpeople /'" )
  echo who \$(test -S $WHO && echo yes || echo no)
  echo sock \$(test -S $SOCK && echo yes || echo no)
  echo bk \$(test -e $BK && echo yes || echo no)
  echo dm \$(systemctl is-active $DMU.timer 2>/dev/null)
  echo nameact \$(systemctl is-active lamp-name)
  echo namesha \$($NAMEX)
  echo vexe \$(readlink -f /proc/\$p/exe); echo vsha \$(sha256sum /proc/\$p/exe | cut -c1-64)
  echo mexe \$(readlink -f /proc/\$m/exe); echo msha \$(sha256sum /proc/\$m/exe | cut -c1-64)
  usr=\$(systemctl show -p User --value lamp-memory); echo user_lamp-memory \${usr:-root}
  echo free_var \$(df -Pm /var/lib | awk 'NR==2 {print \$4}')
  echo free_opt \$(df -Pm /opt/lampOS | awk 'NR==2 {print \$4}')
  echo free_tmp \$(df -Pm /tmp | awk 'NR==2 {print \$4}')
  echo used_mb \$(du -smc $PD $MEM | tail -1 | cut -f1)
  python3 -I -c $(printf %q "$PYMAX") $DB
  $([[ $ONLY == DATES ]] && echo "python3 -I -c $(printf %q "$PYK") $DB 9000000000000 plumber
  echo ldays \$(LC_ALL=C date -d '+1 day' '+%a %-d %b')/\$(LC_ALL=C date -d '-1 day' '+%a %-d %b')")$([[ $ONLY == OBS2 ]] && echo "echo o2prod \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($O2PROD)=on') \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cx 'LAMP_VOICE_ROUTE=second')
  echo o2item \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($O2ITEM)=on')
  python3 -I -c $(printf %q "$PYO") $DB 9000000000000 0 cello | tail -1 | sed 's/^/o2read /'")
  $PRPRE
  echo \$(python3 -I -c $PYSQ list)
  $([[ -n $FINN ]] && echo "f=0; h=0; for i in \$(seq 1 40); do j=\$(tail -n +2 $FT 2>/dev/null); if [ \$(printf %s \"\$j\" | grep -o '\"xmin\"' | wc -l) -gt 0 ]; then f=\$((f+1)); h=\$(printf %s \"\$j\" | jq -r --argjson m \"\$h\" '[\$m, ((.faces // [])[] | .ymax - .ymin)] | max' 2>/dev/null || echo unread); fi; sleep 0.25; done; echo nobody_faces \$f; echo nobody_faceh \$h
  N=/opt/lampOS/npu/current/lamp-npu; p=na; [ -x \$N ] && { p=0; for i in 1 2 3 4 5 6 7 8 9 10; do \$N pose /run/lampos-eyes/sight.jpg 2>/dev/null | jq -e '.ok and .pose != null' >/dev/null && p=\$((p+1)); sleep 0.5; done; }; echo nobody_pose \$p")")
echo "$PRE" >"$OUT/pre.txt"; log "pre: $(tr '\n' ';' <<<"$PRE")"
pv() { awk -v k="$1" '$1==k {$1=""; sub(/^ /,""); print; exit}' <<<"$PRE"; }
SPK0=$(pv spk) VEXE0=$(pv vexe) VSHA0=$(pv vsha) MEXE0=$(pv mexe) MSHA0=$(pv msha) ENV0=$(pv envsha) MAXRID=$(pv maxrid) P0=$(grep -oE '^sched n=[0-9]+' <<<"$PRE" | cut -d= -f2) IDS0=$(grep -oE '^sched n=[0-9]+ ids=[0-9,-]+' <<<"$PRE" | sed 's/.*ids=//')
VDIR=$(dirname "$VEXE0") MDIR=$(dirname "$MEXE0")
read -r _ PC0 _ _ _ NAMED0 <<<"$(grep '^people ' <<<"$PRE")"
jd_guard speaker "${SPK0:-unread}" "$([[ -n $SPK0 ]] && echo pass || echo refuse)" "amixer Speaker, as found (KITS.md 4 Nov)" >/dev/null || hardstop "lamp Speaker unread"
[[ $(pv prod) == 6 ]] || hardstop "the product switches ($PROD) are not all on in lamp-voice ($(pv prod) of 6)"
[[ $(pv bset) == 0 ]] || hardstop "a batch switch is already set in lamp-voice: not the installed build as shipped"
[[ $(pv dropins) == 0 ]] || hardstop "a /run drop-in sits on voice/eyes/memory (another kit's?)"
[[ $(pv active) == yes ]] || hardstop "lamp-voice/eyes/memory/schedule not all active"
if [[ -n $PMPROD ]]; then [[ $(pv pmprod) == "$(awk -F'|' '{print NF}' <<<"$PMPROD") 1" ]] || hardstop "ONLY=$ONLY: its product preconditions ($PMPROD, LAMP_VOICE_ROUTE=second) are not all on in lamp-voice ($(pv pmprod))"; fi
if [[ $ONLY == HISTORY ]]; then [[ $(pv hhost) == *" account" ]] || hardstop "HISTORY: second.json's relay host is not campaign-api.autonomous.ai ($(pv hhost)): nothing would be sent (history_send.rs url)"
  [[ $(pv hkey) =~ ^1\ [1-9][0-9]*$ ]] || hardstop "HISTORY: the relay key is empty or not one line ($(pv hkey)): the save would refuse to start"
  [[ $(pv hfiles) == 0 ]] || hardstop "HISTORY: a history file is already on the lamp ($(pv hfiles) of history-marks.json, history-forget.json/.epoch): with the staged empty store a new epoch would delete the lamp's whole history on the account (history_forget.rs saw_epoch)"; fi
log "the real owner, as found: '$F_NOOWNER' lines in this invocation $(pv noowner) (not needed: Walter is the staged owner)"
[[ $(pv onbvar) == 1 ]] || hardstop "lamp-voice's LAMP_ONBOARDING_FILE is not $RONB: the staged owner file would not be the one it reads"
# NIGHT_ONLY with LAMP_MEMORY_STABLE_ID=on (Kai, 3 Dec 12:5x): the voice keys a name by the id the eyes last gave beside
# it, else person_id(name) (7cfe6c2ce1 known_faces.rs memory_person -> SeenIds::person -> person_of; person.rs owner_ids
# for the night's owner). NIGHT_ONLY enrols no one and the eyes must hold no one named (or near) Walter (named 0, below),
# so no eyes id can exist for him: his id is person_id("Walter"), the one seed.py nameid writes to w.id and the seed, the
# old nights, the read-back and the night legs use. Stops only if that can't be read (the people line or the switch).
NSHA0=$(pv namesha)
if [[ -n $NIGHT_ONLY ]]; then [[ $(pv nameact) == active ]] || hardstop "NIGHT_ONLY: lamp-name is not active as found ($(pv nameact)): the put-back could not put it back as found"
  [[ $NSHA0 =~ ^[0-9a-f]{16}$ ]] || hardstop "NIGHT_ONLY: lamp-name's ExecStart/Environment unread ($NSHA0)"
  log "NIGHT_ONLY: lamp-name active as found, ExecStart/Environment sha $NSHA0"; fi
if [[ -n $NIGHT_ONLY ]]; then case $(pv stableid) in
  0) ;;
  1) [[ ${NAMED0:-x} == 0 ]] && log "NIGHT_ONLY: LAMP_MEMORY_STABLE_ID is on; the eyes hold no one named $WHO_NAME (named 0), so no stable id is his: his memory id is person_id(name), as seed.py nameid writes it" \
       || hardstop "NIGHT_ONLY: LAMP_MEMORY_STABLE_ID is on and Walter's stable id can't be read (the eyes' people line: named ${NAMED0:-unread})";;
  *) hardstop "NIGHT_ONLY: LAMP_MEMORY_STABLE_ID did not read ('$(pv stableid)')";; esac; fi
# cor11 (Fifth's read): LAMP_MEMORY_LOOKUP_FOCUS reaches only the second route's worker (process.rs:3584, :4189 @055834f167)
[[ $ONLY != CORPUS || $(pv vroute) == second ]] || hardstop "lamp-voice's LAMP_VOICE_ROUTE is '$(pv vroute)', not second: the ON arm's LAMP_MEMORY_LOOKUP_FOCUS reaches only the second route's worker"
[[ $(pv walkv2) == 0 ]] || hardstop "LAMP_ONBOARDING_WALK_V2 is on: the owner comes from owner_presence (known_faces.rs refresh_owner), not the file"
ONB0=$(pv onb0) PN0=$(pv pn0) PF0=$(pv pf0); [[ $PF0 =~ ^([0-9a-f]{16}|absent)$ ]] || hardstop "the people file's sha did not read"; [[ $ONB0 =~ ^([0-9a-f]{16}|absent)$ && $PN0 =~ ^([0-9a-f]{16}|absent)$ ]] || hardstop "the real onboarding / name file did not read"
[[ ${PC0:-x} =~ ^[0-9]+$ ]] || hardstop "the people file did not read"
[[ ${NAMED0:-x} == 0 ]] || hardstop "$LAMP already knows or waits on someone named (or one letter from) $WHO_NAME: Walter must not be enrolled yet"
# CORPUS_FACES=2: B's name too (enrolled by this row only; never anyone the lamp knows, e.g. Finn's owner)
[[ ${CORPUS_FACES:-1} != 2 ]] || { read -r _ _ _ _ _ RNAMED0 <<<"$(grep '^rpeople ' <<<"$PRE")"; [[ ${RNAMED0:-x} == 0 ]] || hardstop "$LAMP already knows or waits on someone named (or one letter from) $RNAME (named ${RNAMED0:-unread}): B must not be enrolled yet"; }
[[ $(pv who) == yes && $(pv sock) == yes ]] || hardstop "no who socket or no memory socket"
NPF=$(pv nobody_faces) NPH=$(pv nobody_faceh) NPP=$(pv nobody_pose)
# Leo 4 Dec 15:0x: people walking past are normal; only a face AT the desk stops (atdesk). Nova 4 Dec 14:26 passer-by:
#   11/40 looks, height 0.053-0.133; a seated sitter reads ~0.29. Faces in 1-20 looks under 0.2 high: logged, the run goes on.
# A pose-only read with no face is INFO (cor11, below; POSE_ONLY_OK is no longer read). Pose beside a passer-by's faces
#   is that passer-by: logged.
if [[ -n $FINN ]]; then
  [[ $NPF =~ ^[0-9]+$ && $NPH =~ ^[0-9]*\.?[0-9]+([eE]-?[0-9]+)?$ ]] || hardstop "the face read did not read: faces '$NPF' of 40 looks, max height '$NPH'"
  if atdesk "$NPF" 40 "$NPH"; then hardstop "someone sits at $LAMP's desk: faces in $NPF of 40 looks, max height $NPH (>= 21 looks or >= 0.2 high), pose person in $NPP of 10 frames"
  elif (( NPF > 0 )); then log "passer-by: $NPF/40 looks, max height $NPH: logged, not a stop$([[ $NPP =~ ^(0|na)$ ]] || echo "; pose person in $NPP of 10 frames with it: logged")"
  elif [[ $NPP =~ ^(0|na)$ ]]; then :
  # cor11 (V2 + the passer-by rule, 6 Dec; Finn PREFLIGHT "faces in 0 of 40 looks, pose person in 9 of 10 frames"): the
  # only leg that needs a clean view is E0 (Walter's face alone on the kit screen, exactly one face counted); a pose with
  # 0 faces cannot break that count, so it is INFO, never a stop. A face counted stays a stop (atdesk above) or a logged
  # passer-by, and E0's own probes still STOP unless they count exactly one face.
  else log "INFO passer-by: pose person in $NPP of 10 frames, faces in 0 of 40 looks: not a stop (E0 needs one face counted, and none is)"; fi; fi
[[ $(pv bk) == no ]] || hardstop "$BK is there (an earlier run's?)"
[[ $(pv dm) == active ]] && hardstop "the dead-man $DMU of an earlier run is still armed"
[[ $VEXE0 == /opt/lampOS/voice/* && $MEXE0 == /opt/lampOS/memory/* && $VSHA0 =~ ^[0-9a-f]{64}$ && $MSHA0 =~ ^[0-9a-f]{64}$ && $ENV0 =~ ^[0-9a-f]{16}$ ]] || hardstop "lamp-voice/lamp-memory exe/sha/env did not read as an installed release"
[[ $MAXRID =~ ^[0-9]+$ ]] || hardstop "the memory store did not read"
if [[ $ONLY == DATES ]]; then [[ $(pv keptn) == 0 ]] || hardstop "DATES: the kept-text read (PYK) did not read the store ('$(pv keptn)'$(grep -q '^kepterr' <<<"$PRE" && echo ', kepterr'))"
  [[ $(pv ldays) =~ ^[A-Z][a-z]{2}\ [0-9]{1,2}\ [A-Z][a-z]{2}/[A-Z][a-z]{2}\ [0-9]{1,2}\ [A-Z][a-z]{2}$ ]] || hardstop "DATES: the lamp's tomorrow/yesterday did not read ('$(pv ldays)')"
  log "DATES: the kept-text read runs on the store (keptn 0 past its last rid); the lamp's tomorrow/yesterday: $(pv ldays)"; fi
if [[ $ONLY == OBS2 ]]; then [[ $(pv o2read) == o2end ]] || hardstop "OBS2: the rows read (PYO) did not read the store ('$(pv o2read)')"
  [[ $(pv o2prod) == "3 1" ]] || hardstop "OBS2: the observation pass needs ${O2PROD//|/, } on and LAMP_VOICE_ROUTE=second in lamp-voice as found ('$(pv o2prod)')"
  O2ITEM_N=$(pv o2item); O2ITEMOK=0; [[ $O2ITEM_N == 3 ]] && O2ITEMOK=1
  log "OBS2: the rows read runs on the store; ${O2PROD//|/, } on, route second; ${O2ITEM//|/, }: $O2ITEM_N of 3 on$([[ $O2ITEMOK == 1 ]] || echo ' (the forgotten-item part will be VOID)')"; fi
[[ $P0 =~ ^[0-9]+$ && -n $IDS0 ]] || hardstop "lamp-schedule's own list did not read (/run/lampos-schedule/call.sock): absent is not 0"
u=$(pv used_mb) fv=$(pv free_var) fo=$(pv free_opt) ft=$(pv free_tmp); [[ "$u$fv$fo$ft" =~ ^[0-9]+$ ]] && (( fv > 2 * u + 100 && fo > 300 && ft > 300 )) || hardstop "disk: /var/lib $(pv free_var) MB (need > 2x $u + 100), /opt $(pv free_opt), /tmp $(pv free_tmp) MB (need > 300)"
live_mute_ok | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice is muted (bus voice/mute)"
[[ -n $DRY ]] && log "DRY: note_other_playing skipped (gh)" || note_other_playing | tee -a "$OUT/log.txt"
VS0=$(vstate); [[ $VS0 == resting ]] || hardstop "$LAMP voice state is ${VS0:-unread}, not resting"
# rmac get | rmac set N: the Mac that plays (beside Finn/Alex over ssh, else this one). DRY: DRY_MAC_FOUND (default
# MACVOL) is the volume as found, a set is remembered. PREFLIGHT_ONLY (Finn 14:15 would-stopped with the Mac found at 84):
# the Mac is set to MACVOL before its hello and the gate reads the read-back; the found volume is put back at exit.
rmac() { local c; [[ $1 == get ]] && c='output volume of (get volume settings)' || c="set volume output volume $2"
  if [[ -n $DRY ]]; then if [[ $1 == get ]]; then echo "${DRY_RVOL:-${DRY_MAC_FOUND:-$MACVOL}}"; else DRY_RVOL=$2; log "DRY: the Mac${FINN:+ beside $LAMP} set to $2"; fi; return 0; fi
  if [[ -n $FINN ]]; then ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "osascript -e '$c'"; else osascript -e "$c"; fi; }
if [[ -z $NIGHT_ONLY ]]; then RVF=$(rmac get) && [[ $RVF =~ ^[0-9]+$ ]] || hardstop "the Mac${FINN:+ beside $LAMP}: no ssh or no volume read (${RVF:-})"
  if [[ -n $PFO && $RVF =~ ^[0-9]+$ ]]; then trap 'rmac set "$RVF"; log "the Mac${FINN:+ beside $LAMP} put back to $RVF (as found)"' EXIT
    rmac set "$MACVOL"; RVP=$(rmac get); log "the Mac${FINN:+ beside $LAMP}: found at $RVF, set to $MACVOL for the hello, read back ${RVP:-unread} (the gate reads the read-back; put back to $RVF at exit)"
  else RVP=$RVF; log "the Mac${FINN:+ beside $LAMP} reads volume $RVF now (set to $MACVOL at the run's start, read back)"; fi; fi
# cor15 (the Lead): the Mac beside the lamp (FINN, over ssh $RMAC) must not be locked before the first show-at on it (the
# cover here, the PREFLIGHT's probes, every face after): the same ioreg read as this Mac's own lock check further down.
# DRY replays real reads (real-lock-1207/, Jade 16:24 locked, Jade + Nova 17:0x unlocked) through the SAME grep the ssh
# command runs: DRY_CASE=maclocked reads Jade's locked file, DRY_LOCKF=<file> another, else Nova's unlocked one. No answer from ssh STOPs too.
# A PREFLIGHT exits here.
LOCKGREP="grep -A1 IOConsoleLocked | grep -q '<true/>' && echo locked || echo unlocked"
rmaclock() { if [[ -n $DRY ]]; then local f=$HERE/real-lock-1207/nova-1707-unlocked.txt; [[ ${DRY_CASE:-} == maclocked ]] && f=$HERE/real-lock-1207/jade-1624-locked.txt; [[ -n ${DRY_LOCKF:-} ]] && f=$HERE/real-lock-1207/$DRY_LOCKF
    log "DRY: the Mac beside $LAMP: lock read replayed from ${f#$HERE/}"; bash -c "cat '$f' | $LOCKGREP"; return 0; fi
  ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "ioreg -n Root -d1 -a | $LOCKGREP"; }
if [[ -n $FINN && -z $NIGHT_ONLY ]]; then RML=$(rmaclock); log "the Mac beside $LAMP: console ${RML:-unread}"
  [[ $RML == unlocked ]] || { hardstop "the Mac beside $LAMP is locked: no screen face (console ${RML:-unread})"; exit 1; }; fi
[[ -n $NIGHT_ONLY ]] || { [[ -n $FINN ]] && tscr blank || screenclear; camframe pre; }
# Run 2135 on Alex VOIDed at E0: the plain videos were counted 0/5, the dim ones 5/5 at 21:37/21:38 -- likely confounded
# with the fold (Alex looks at no face while folded), not a proven cause. Face probes therefore come only right after an
# ANSWERED hello: in PREFLIGHT_ONLY its one hello (V2), in the run right after its first call (before E0).
if [[ -n $PFO && -n ${HELLO_TRY:-} ]]; then   # the hello pick (V2 3 Dec): no face probe, nothing staged or changed
  for c in $HELLO_TRY; do for i in 1 2 3; do HCLIP=$c PWHERE=try-$c pcall1 "$i" || :; done; done
  hsum | tee -a "$OUT/log.txt" >&2; log "HELLO_TRY: done ($(wc -l <"$OUT/hellos.tsv" | tr -d ' ') plays); pick the clip heard (>= 0.9) on every play"; exit 0; fi
if [[ -n $NIGHT_ONLY ]]; then log "NIGHT_ONLY: no hello, no face probe (no sound, no face)"
elif [[ -n $PFO ]]; then
  if [[ $(pv sched) == active && $VS0 == resting && ${RVP:-} == "$MACVOL" ]] && pcall; then
    clear0 || hardstop "the eyes count a face at the desk with the screen dark (atdesk; see the log line above)"
    tscr idle "$WA"; probes 1 || hardstop "the eyes do not count Walter's screen face (FACE_SET=${FACE_SET:-dim}): E0 would VOID"
    # cor15 (the Lead): the guest's face is used only by S5's legs (s5q); the corpus never runs S5, so no GB probe there
    if [[ $ONLY == CORPUS ]]; then log "PREFLIGHT: no guest (GB) face probe: ONLY=CORPUS never runs S5"
    else tscr idle "$GB"; probes 1 || hardstop "the eyes do not count the guest's screen face (FACE_SET=${FACE_SET:-dim}): S5 would VOID"; fi
    [[ ${CORPUS_FACES:-1} == 2 ]] && { tscr idle "$BF"; probes 1 || hardstop "the eyes do not count B's screen face (B-dim45) alone: CORPUS_FACES=2's E0 would STOP"; }
    [[ $ONLY == REFKEEP ]] && { tscr idle "$WG"; [[ -n $DRY ]] && DRY_FACES=2; probes 2 || hardstop "REFKEEP: the eyes do not count 2 faces in WG-dim45 (Walter + the guest, half size): its R tries would VOID"; }
    tscr blank
  else hardstop "hello not answered (or the lamp not resting, or the Mac not at $MACVOL): no face probe"; fi
else log "face probes: in the run, right after its first answered call"; fi
log "pre OK: Speaker $SPK0, product switches on, batch switches unset, the real onboarding file $ONB0 + name $PN0 (sha only), the people file $PF0 (sha only; absent = put back to absent), Walter not enrolled (people $PC0), memory rid <= $MAXRID, schedule ids $IDS0 (lamp-schedule's own list)"
if [[ -n $PFO ]]; then
  echo "PREFLIGHT_ONLY: done, $( [[ -n $NIGHT_ONLY ]] && echo 'nothing played (NIGHT_ONLY)' || echo 'one answered hello (V2; up to 3 tried, KIT-PRIMER 2)'), nothing else played or changed ($WOULD would-stop)"; hard_end_for $MIN $((MIN + 60)) | tail -2; exit $(( WOULD > 0 )); fi
[[ -n $DRY || -n $FINN || -n $NIGHT_ONLY ]] || ! ioreg -n Root -d1 -a | grep -A1 IOConsoleLocked | grep -q "<true/>" || hardstop "the Mac's screen is locked: no screen face"

# ================= the put-back, written and armed FIRST =================
cat >"$OUT/putback.sh" <<PUTBACK
#!/bin/bash
# memory-builder kit-batch put-back (\$1 who, \$2 why). The lead's rule: people + memory files sha256 before == after, each
# file; a mismatch STOPS here (units left stopped, nothing retried or repaired) and marks $BK/sha-failed.
release() { [ -e $BK/sha-failed ] && return 0; [ -e $HOLD ] || ls /run/systemd/system/*.service.d/$HCONF >/dev/null 2>&1 || return 0; $HOLDOFF; }
namestart() { [ -e $BK/name-stopped ] || return 0; rm -f $NSD/$HCONF; rmdir $NSD 2>/dev/null; systemctl daemon-reload; systemctl reset-failed lamp-name 2>/dev/null
  systemctl start lamp-name; for i in 1 2 3 4 5; do sleep 2; [ "\$(systemctl is-active lamp-name)" = active ] && break; done
  n=\$(systemctl is-active lamp-name); echo "lamp-name restarted after NIGHT_ONLY: \$n"; [ "\$n" = active ] && rm -f $BK/name-stopped; }
trap 'release; namestart' EXIT
$L8OFF   # L8's REJECT rules, by their exact specs, before anything else (also on a sha-failed rerun)
[ -e $BK/sha-failed ] && { echo "SHA-MISMATCH earlier (\$(cat $BK/sha-failed)): not retried, nothing touched"; exit 3; }
shalist() { (cd "\$1" && find . -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum "\$f"; done); }
note() { echo "\$(date +%H:%M) memory-builder: kit-batch row put back by \$1 (\$2)\$3" >> /home/orangepi/loans.txt; }
U="lamp-voice lamp-eyes lamp-memory"; bad=; ts=\$(date +%H%M%S)
staged=; for f in $DD/$SCONF $DD/$ECONF $DD/$OCONF $MD/$SCONF $MD/$ECONF $MD/$KCONF; do [ -e \$f ] && staged=1; rm -f \$f; done; rmdir $DD $MD 2>/dev/null
systemctl daemon-reload; rm -rf $SDIR $RUNO $SLAMP-lamp-voice $SLAMP-lamp-memory $SLAMP-seed.py $SLAMP-corpus.tsv $SLAMP-seedrefs.tsv $SLAMP-salt
if [ ! -e $BK/done ]; then
  [ -e $BK/started ] && { release; systemctl reset-failed \$U 2>/dev/null; systemctl start lampos.target \$U; systemctl start lampos-setup-done.path; }
  [ -n "\$staged" ] && systemctl restart lamp-voice lamp-memory
  note "\$1" "\$2" "; nothing of the owner's changed"; echo 'PUTBACK-OK nothing backed up'; exit 0; fi
systemctl stop lampos-setup-done.path; $HOLDON; systemctl stop \$U
for i in 1 2; do sleep 2; for u in \$U; do case \$(systemctl is-active \$u) in inactive|failed) ;; *) echo "SHA-MISMATCH \$u still active after stop: nothing restored" | tee $BK/sha-failed; note "\$1" "\$2" "; STOPPED: \$u active"; exit 3;; esac; done; done
for k in people:$PD memory:$MEM; do n=\${k%%:*} d=\${k#*:}
  if [ -e $BK/\$n.absent ]; then [ ! -e \$d ] || mv \$d $BK/\$n-fresh-\$ts; : > $BK/\$n.after; continue; fi
  if ! { tar -tzf $BK/\$n.tgz >/dev/null 2>&1 && { [ ! -e \$d ] || mv \$d $BK/\$n-fresh-\$ts; } && tar -C \$(dirname \$d) -xzpf $BK/\$n.tgz; }; then
    echo "\$n: the restore failed" > $BK/sha-failed; echo "SHA-MISMATCH \$n: the restore failed"; note "\$1" "\$2" "; STOPPED: \$n restore failed"; exit 3; fi
  shalist \$d > $BK/\$n.after
  if ! cmp -s $BK/\$n.sha $BK/\$n.after; then
    f=\$(diff $BK/\$n.sha $BK/\$n.after | sed -nE 's/^[<>] [0-9a-f]{64}  //p' | LC_ALL=C sort -u | tr '\n' ' ')
    echo "\$n: \$f" > $BK/sha-failed; echo "SHA-MISMATCH \$n: \$f"; note "\$1" "\$2" "; STOPPED: sha differs: \$n \$f"; exit 3; fi
done
for f in \$(ls -d $KD/known* 2>/dev/null) $THREAD; do [ -e $BK/keep/\$(basename \$f) ] || rm -f \$f; done
for f in \$(ls $BK/keep 2>/dev/null); do case \$f in $(basename "$THREAD")) t=$THREAD ;; *) t=$KD/\$f ;; esac
  cp -p $BK/keep/\$f \$t && cmp -s $BK/keep/\$f \$t || bad="\$bad \$f-not-restored"; done
$([[ $ONLY == HISTORY ]] && echo "rm -f $HF; [ \$(ls $HF 2>/dev/null | wc -l) = 0 ] || bad=\"\$bad history-files-left\"   # HISTORY: absent as found (pre hfiles 0)")
release; systemctl reset-failed \$U 2>/dev/null; systemctl start lampos.target \$U; systemctl start lampos-setup-done.path
namestart; [ -e $BK/name-stopped ] && bad="\$bad lamp-name-not-active"
note "\$1" "\$2" "\${bad:+; PUT-BACK FAILED:\$bad}"
[ -z "\$bad" ] && echo PUTBACK-OK || echo "PUT-BACK FAILED:\$bad"
if [ -z "\$bad" ] && [ "\$1" = deadman ]; then d=$BK.done-\$(date +%s); [ ! -e \$d ] && mv -n $BK \$d; fi
PUTBACK
PB=$(cat "$OUT/putback.sh"); bash -n "$OUT/putback.sh" || hardstop "the put-back does not parse"

gh issue comment "$NOTICE_ISSUE" -R autonomous-ai/lampOS --body "memory-builder: PLAYING on $LAMP $(date +%H:%M) (GMT+7): $WHAT, installed $SEQ, batch ${BATCH_SHA:0:10} staged, about $MIN min." >/dev/null || hardstop "PLAYING not posted"
[[ -n $FINN || -n $NIGHT_ONLY ]] || V0=$(osascript -e 'output volume of (get volume settings)')
pbq() { q pbv "$1"; }
# the dead-man off + $BK moved aside to $BK.done-<epoch>: a clean put-back, and (cor3, NEXT-FREEZE 10, V2 03:14) a
# SHA-MISMATCH stop too, else the next run hard-stops at "$BK is there" (Finn 03:14, 5 Dec); the units stay as the stop left them
DMOFF="systemctl stop $DMU.timer; systemctl reset-failed $DMU.timer $DMU.service 2>/dev/null; d=$BK.done-\$(date +%s); [ ! -e \$d ] && mv -n $BK \$d; echo bkaside \$([ ! -e $BK ] && [ -d \$d ] && echo \$d || echo FAILED)"
rowback() { local i r b="" res
  [[ -n $NIGHT_ONLY ]] || showat close
  [[ -n $ARMED ]] || { [[ -n $FPID ]] && kill "$FPID" 2>/dev/null; return 0; }
  # the schedule as found (lamp-schedule's own list, KIT-PRIMER 6: delete what the run made): every id not there before
  # is the row's own and is cancelled by id (never 260); then the ids must equal the ones found
  if [[ -n ${IDS0:-} ]]; then local now x c
    now=$(sids); for x in ${now//,/ }; do [[ $x == - || ,$IDS0, == *,$x,* ]] && continue
      c=$(q schedx "python3 -I -c $PYSQ cancel $x"); log "put-back: the row's reminder $x: $c"; done
    now=$(sids); [[ $now == "$IDS0" ]] && log "schedule as found: ids $now" || b="$b the schedule not as found (ids $now, found $IDS0; reminder 260 never touched): tell the lead;"; fi
  [[ -n $FPID ]] && kill "$FPID" 2>/dev/null
  q pbu "systemd-run -q --collect --unit=$PBU /bin/bash $BK/putback.sh kit 'row ended'" >/dev/null
  for i in $(seq 1 60); do q pbw "systemctl is-active -q $PBU" >/dev/null || break; nap 1; done
  res=$(q pbr "journalctl -u $PBU --no-pager -o cat | grep -E 'PUTBACK|PUT-BACK|SHA-MISMATCH' | tail -1"); log "put-back: $res"
  if [[ $res == *SHA-MISMATCH* ]]; then
    log "backup aside after the SHA stop: $(q dmoff "$DMOFF")"
    SHAFAIL="${res#*SHA-MISMATCH }"; log "SHA CHECK FAILED: $SHAFAIL. STOPPED: nothing retried or repaired; dead-man disarmed; voice/eyes/memory left stopped. Tell the lead."
    RES="$RES | SHA-MISMATCH (put-back STOPPED): $SHAFAIL"; return 0; fi
  [[ $res == *PUTBACK-OK* ]] || b="$b $res;"
  for i in 1 2; do   # the lead's sha rule, read twice 30 s apart (memory by content sha, lamp-memory stopped for the read)
    r=$(q back "shalist() { (cd \"\$1\" && find . -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum \"\$f\"; done); }
      echo people \$(shalist $PD | cmp -s - $BK/people.sha && echo same || echo differs)
      systemctl stop lamp-memory; m=\$(systemctl is-active lamp-memory)
      echo memory \$([ \$m != active ] && python3 -I -c $PYMQ hash $MEM \$(cat $BK/jobs.cut) | cmp -s - $BK/memory.content && echo same || echo differs-or-unread)
      systemctl start lampos.target lamp-memory lamp-voice lamp-eyes; sleep 2
      echo held \$({ ls $HOLD; for u in $HU; do ls /run/systemd/system/\$u.service.d/$HCONF; done; } 2>/dev/null | wc -l)
      echo sdir \$(test -e $SDIR && echo yes || echo no)
      echo nameact \$(systemctl is-active lamp-name); echo namesha \$($NAMEX)
      echo onb \$( [ -f $RONB ] && sha256sum $RONB | cut -c1-16 || echo absent) \$( [ -f $RPN ] && sha256sum $RPN | cut -c1-16 || echo absent)
      echo pf \$( [ -f $PEOPLE ] && sha256sum $PEOPLE | cut -c1-16 || echo absent)
      echo hfiles \$(ls $HF 2>/dev/null | wc -l)
      $L8OFF")
    log "put-back read $i: $(tr '\n' ' ' <<<"$r")"
    if ! grep -qx 'people same' <<<"$r" || ! grep -qx 'memory same' <<<"$r"; then
      log "backup aside after the SHA stop: $(q dmoff "$DMOFF")"
      SHAFAIL="after restart: $(grep -E '^(people|memory) ' <<<"$r" | grep -v same | tr '\n' ' ')"
      log "SHA CHECK FAILED: $SHAFAIL. STOPPED: nothing retried or repaired; dead-man disarmed. Tell the lead."
      RES="$RES | SHA-MISMATCH (read $i): $SHAFAIL"; return 0; fi
    grep -qx 'held 0' <<<"$r" || b="$b a unit still held;"
    grep -qx "onb $ONB0 $PN0" <<<"$r" || b="$b the real onboarding/name file not as found ($(grep '^onb ' <<<"$r"));"
    grep -qx "pf $PF0" <<<"$r" || b="$b the people file not as found ($(grep '^pf ' <<<"$r"), found $PF0);"
    grep -qx 'l8 left 0' <<<"$r" || b="$b L8 REJECT rule(s) left: $(grep '^l8 left' <<<"$r");"
    [[ $ONLY != HISTORY ]] || grep -qx 'hfiles 0' <<<"$r" || b="$b a history file left on the lamp ($(grep '^hfiles' <<<"$r"));"
    if [[ -n $NIGHT_ONLY ]]; then log "lamp-name after the put-back (read $i): $(grep '^nameact ' <<<"$r"), unit sha $(grep '^namesha ' <<<"$r" | cut -d' ' -f2) (found $NSHA0)"
      grep -qx 'nameact active' <<<"$r" || b="$b lamp-name not active after the put-back ($(grep '^nameact ' <<<"$r"));"
      grep -qx "namesha $NSHA0" <<<"$r" || b="$b lamp-name's ExecStart/Environment not as found ($(grep '^namesha ' <<<"$r"), found $NSHA0);"; fi
    [[ $i == 1 ]] && nap 30; done
  # the units, staging and Speaker by value, twice (judge.sh jd_putback_verify; JD_PB_GAP 10 s)
  [[ -n $DRY ]] && JD_PB_GAP=0
  jd_putback_verify pbq "unit=lamp-voice:$VSHA0" "unit=lamp-memory:$MSHA0" "gone=$DD/zz-mb-batch*" "gone=$MD/zz-mb-batch*" "gone=$MD/$KCONF" \
    "gone=$SDIR" "gone=$RUNO" "speaker=$SPK0" "state=$SEQ:$EXPECT_COMMIT" >"$OUT/.pbv" || b="$b $(tail -1 "$OUT/.pbv");"
  cat "$OUT/.pbv" >>"$OUT/log.txt"
  # cor15b (the Lead 06:5x): mem_on_cmd's lamp-memory env drop-in is gone (gone=$MD/zz-mb-batch* above), and lamp-memory
  # runs again without LAMP_MEMORY_RECALL_FUSED: active, mfused 0 (a count from its /proc environ, nothing else printed)
  r=$(pbq "echo mact \$(systemctl is-active lamp-memory); $(msw_read)")   # cor16: every MEMSW name, want 0 each
  log "lamp-memory after the put-back: $(tr '\n' ' ' <<<"$r")(want mact active, msw 0 each)"
  grep -qx 'mact active' <<<"$r" && ! grep -qE '^msw [A-Z_]+ [1-9]' <<<"$r" && (( $(grep -c '^msw ' <<<"$r") == $(wc -w <<<"${MEMSW:-none}") )) || b="$b lamp-memory not active without its ON switches (${MEMSW:-none}) after the put-back ($(tr '\n' ' ' <<<"$r"));"
  if [[ -z $b ]]; then log "backup aside: $(q dmoff "$DMOFF")"
    RES="$RES | put-back OK (people + memory sha before == after, each file; read twice; lamp-voice ${VSHA0:0:12} + lamp-memory ${MSHA0:0:12} running; staging gone; ${ENROLLED:-nobody enrolled}${ENROLLED:+ gone}; schedule as found (lamp-schedule's own list))"
  else log "dead-man $DMU KEPT armed (put-back not clean)"; RES="$RES | PUTBACK-FAIL:$b"; fi; }
finish() { exec 1>&4 2>&5; rowback; [[ -n ${RV0:-} ]] && ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "osascript -e 'set volume output volume $RV0'"; [[ -n $V0 ]] && osascript -e "set volume output volume $V0"
  gh issue comment "$NOTICE_ISSUE" -R autonomous-ai/lampOS --body "memory-builder: QUIET $LAMP $(date +%H:%M) (GMT+7): kit-batch done: ${RES%%|*}" >/dev/null || echo "QUIET not posted"
  [[ -z $NIGHT_ONLY ]] && [[ -n ${ARMED:-} || $HB_H$HB_A != 00 ]] && RES="$RES | hello clip $HELLO_CLIP ($(awk -F'\t' '$1=="callhello" {print $3; exit}' "$IDX")) | $(hsum)"
  [[ -n $ON_DROP ]] && RES="$RES | ON_DROP: $ON_DROP left out of the ON env (issue(s) ${DROPISS% } NOT TESTED)"
  [[ -n $ON_D_FIRST ]] && RES="$RES | ON_D_FIRST: the ON day-2 set asked right after hello-on, before S1..S4 (l2q, l5q after their keeps)"
  AN=$(grep -vsc '^#' "$OUT/answers.tsv"); RES="$RES | answers ${AN:-0} saved (answers.tsv: the kit's own questions only, by request; room sound never)"
  echo "RESULT: $RES" | tee -a "$OUT/log.txt"; [[ -n $SHAFAIL ]] && { echo "SHA-MISMATCH: $SHAFAIL (STOPPED, exit 3)"; exit 3; }; }
trap finish EXIT; [[ -n $FINN || -n $NIGHT_ONLY ]] || osascript -e "set volume output volume $MACVOL"
if [[ -n $NIGHT_ONLY ]]; then log "NIGHT_ONLY: nothing is played: the Mac's volume is not read, set or put back"
elif [[ -n $FINN && -n $DRY ]]; then log "DRY: the Mac beside $LAMP ($RMAC) set to $MACVOL and read back"
elif [[ -n $FINN ]]; then
  RV0=$(ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "osascript -e 'output volume of (get volume settings)'") || hardstop "the Mac beside $LAMP: no volume read"
  ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "osascript -e 'set volume output volume $MACVOL'"
  [[ $(ssh -o BatchMode=yes -o ConnectTimeout=5 "$RMAC" "osascript -e 'output volume of (get volume settings)'") == "$MACVOL" ]] || hardstop "the Mac beside $LAMP is not at $MACVOL"
  log "the Mac beside $LAMP at $MACVOL (was $RV0)"
else (( $(osascript -e 'output volume of (get volume settings)') == MACVOL )) || hardstop "Mac volume is not $MACVOL"; log "this Mac at $MACVOL (read back)"; fi
q pbi "umask 077; mkdir -m 0700 $BK && printf '%s\n' $(printf %q "$PB") > $BK/putback.sh && bash -n $BK/putback.sh && echo ok" | grep -qx ok || hardstop "installing the put-back"
q dm "systemd-run -q --unit=$DMU --on-active=$((MIN + 2))m /bin/bash $BK/putback.sh deadman 'the slot ended' && systemctl is-active $DMU.timer" | grep -qx active || hardstop "dead-man not armed"
ARMED=1; log "put-back at $BK/putback.sh; dead-man $DMU armed for $((MIN + 2)) min"

# EMPTY_MEM=1 (default; V2 4 Dec 11:3x: Alex 10:19 answered "Walter" from Alex's own room-scope rows the kit never seeded,
# D4/L1 contaminated): the run's memory store starts EMPTY, so Walter sees only what the kit seeds. The real store is the
# backup the kit already makes ($BK/memory.tgz + memory.sha + memory.content, above) and the put-back restores it from that
# tar, sha-read twice, as before: no second backup. Staged here, units stopped, after the tar is listed: the real dir is
# moved (a rename, never deleted) to $BK/memory-real, a new 0700 dir of the same owner takes its place, and lamp-memory
# makes its own empty memory-days.sqlite3 (days.rs open: private_dir, private_file, days.sql) at its start. No pacing then
# (Addendum 2b moved the found store's follow-ups; an empty store has none). EMPTY_MEM=0: the old way (the real store,
# paced). Counts and shas only: nothing of the real store is read here. dry-cases/emptymem.sh runs this line on a sandbox.
# $BK/done (Fifth's HOLD on run-1204b-37c0d5b82040, 4 Dec 11:5x): it is touched the moment the backup is whole (the tars,
# their sha lists, memory.content, the keep copies), BEFORE this line and before anything of the owner's is changed. Its
# old place, after staging, let a failure between this line (or the old pacing) and it take the put-back's no-done branch:
# "nothing backed up", the units started on the emptied (or paced) store, the real one left in $BK/memory-real. With done
# first, any put-back after it is the full one: units stopped, people + memory restored from their tars, sha-checked, then
# read twice by sha from the Mac (rowback). The no-done branch is now only reached when nothing has been changed yet.
EMPTY_MEM=${EMPTY_MEM:-1}
if [[ $EMPTY_MEM == 1 ]]; then EMPTYMEM_CMD="if [ -e $BK/memory.absent ]; then echo 'empty store (none found)' > $BK/pace.txt; else tar -tzf $BK/memory.tgz >/dev/null && mo=\$(stat -c %U:%G $MEM) && mv $MEM $BK/memory-real && mkdir -m 0700 $MEM && chown \$mo $MEM && echo 'empty store' > $BK/pace.txt || { echo 'STAGE: the empty memory store not staged'; exit 1; }; fi   # EMPTY_MEM"
else EMPTYMEM_CMD="own=\$(stat -c %U:%G $DB); python3 -I $BK/seed.py pace $DB $PACE_DAYS > $BK/pace.txt; chown \$own $DB*   # Addendum 2b, the staged copy (the real one is in the tar)"; fi
# ================= backup (sha before, units stopped, BEFORE Walter) + staging of both units, one restart =================
for b in $( [[ -n ${PROBE_ONLY:-} ]] && echo lamp-voice || echo $SBINS ); do scp -q -o BatchMode=yes "$( [[ -n ${PROBE_ONLY:-} ]] && echo "$PSART" || echo "$SART")/$b" "orangepi@$LAMP.local:$SLAMP-$b" || hardstop "scp $b"; done   # cor14: base sends BASE's own probe build   # cor12e base: the probe binary only
scp -q -o BatchMode=yes "$SEEDF" "orangepi@$LAMP.local:$SLAMP-seed.py" || hardstop "scp ${SEEDF##*/}"
[[ $ONLY == CORPUS && -z ${PROBE_ONLY:-} ]] && { scp -q -o BatchMode=yes "$SALTF" "orangepi@$LAMP.local:$SLAMP-salt" || hardstop "scp the lookup salt file"; }   # cor10: a path, never the value
BKS="set -e; umask 077; mkdir -m 0700 $BK/keep; touch $BK/started
xv=\$(systemctl cat lamp-voice | grep -E '^ExecStart=.' | tail -1); case \$xv in ExecStart=/opt/lampOS/voice/*) ;; *) echo \"BACKUP: lamp-voice ExecStart unread\"; exit 1;; esac
xm=\$(systemctl cat lamp-memory | grep -E '^ExecStart=.' | tail -1); case \$xm in ExecStart=/opt/lampOS/memory/*) ;; *) echo \"BACKUP: lamp-memory ExecStart unread\"; exit 1;; esac
shalist() { (cd \"\$1\" && find . -type f | LC_ALL=C sort | while IFS= read -r f; do sha256sum \"\$f\"; done); }
U='lamp-voice lamp-eyes lamp-memory'
systemctl stop lampos-setup-done.path; $HOLDON; systemctl stop \$U
for i in 1 2; do sleep 2; for u in \$U; do case \$(systemctl is-active \$u) in inactive|failed) ;; *) echo \"BACKUP: \$u active after stop\"; exit 1;; esac; done; done
for k in people:$PD memory:$MEM; do n=\${k%%:*} d=\${k#*:}
  if [ -d \$d ]; then tar -C \$(dirname \$d) -czpf $BK/\$n.tgz \$(basename \$d); shalist \$d > $BK/\$n.sha; else touch $BK/\$n.absent; : > $BK/\$n.sha; fi; done
echo \$(( (\$(date +%s) - 64800) * 1000 )) > $BK/jobs.cut
python3 -I -c $PYMQ hash $MEM \$(cat $BK/jobs.cut) > $BK/memory.content
for f in \$(ls -d $KD/known* 2>/dev/null) $THREAD; do [ -f \$f ] && cp -p \$f $BK/keep/; done
install -m 0600 $SLAMP-seed.py $BK/seed.py && rm -f $SLAMP-seed.py; echo \"$SEEDSHA  $BK/seed.py\" | sha256sum -c --quiet || { echo 'STAGE: seed.py sha differs'; exit 1; }
touch $BK/done
$EMPTYMEM_CMD
umask 022
$(stage_lamp_cmd "$VDIR" "$MDIR")
$( [[ $ONLY == CORPUS && -z ${PROBE_ONLY:-} ]] && obs_stage_cmd )
$( [[ -n ${PROBE_ONLY:-} ]] && echo ': base: lamp-memory not staged' || echo "usr=\$(systemctl show -p User --value lamp-memory); [ -z \"\$usr\" ] || [ \"\$usr\" = root ] || runuser -u \"\$usr\" -- test -x $SDIR/lamp-memory/lamp-memory || { echo \"STAGE: lamp-memory not runnable by \$usr\"; exit 1; }")
umask 077; $HOLDOFF; systemctl reset-failed \$U 2>/dev/null || :
systemctl start lampos.target \$U; systemctl start lampos-setup-done.path
echo BK-OK people \$(wc -l < $BK/people.sha) memory \$(wc -l < $BK/memory.sha) content \$(wc -l < $BK/memory.content) seed ok \$(cat $BK/pace.txt)"
bash -n <<<"$BKS" || hardstop "the backup/staging script does not parse"
# V2 (2 Dec 23:3x): 3 counted hellos on the INSTALLED voice before staging, the same quiet() pacing: held before vs after
[[ -n $NIGHT_ONLY ]] || { PWHERE=installed-before-staging; for h in 1 2 3; do if pcall1 "$h"; then HB_A=$((HB_A + 1)); elif [[ $PHELD == 1 ]]; then HB_H=$((HB_H + 1)); fi; done
log "before staging, the installed voice: $HB_H held, $HB_A answered of 3 hellos"; }
TSTART=$SECONDS; T0=$(lnow); b=$(q backup "$BKS"); log "backup + staging: $b (sha256 of every people/memory file recorded before Walter)"
[[ $b == BK-OK* ]] || { V "VOID (the backup/staging did not finish: $b)"; exit 1; }; STAGEDV=1
if [[ -n ${PROBE_ONLY:-} ]]; then   # cor12e base: both units still run the installed build the pre read (vsha/msha)
  DRY_EXE=$VSHA0; wait_exe_is "$VSHA0" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "base: lamp-voice does not run the installed ${VSHA0:0:12}"
  DRY_EXE=$MSHA0; wait_exe_is "$MSHA0" lamp-memory 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "base: lamp-memory does not run the installed ${MSHA0:0:12}"; DRY_EXE=$VSHA
else
wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged ${VSHA:0:12}"
DRY_EXE=$MSHA; wait_exe_is "$MSHA" lamp-memory 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-memory does not run the staged ${MSHA:0:12}"; DRY_EXE=$VSHA; fi
# EMPTY_MEM: the pre's MAXRID was the real store's; the staged store starts its rids again, so the kit's mark (kitid) is
# re-read on the staged store now (0 unless a row came since lamp-memory started); rows past it are the run's own
# cor3 (NEXT-FREEZE, Nova 21:0x 4 Dec): read up to 3 times, 5 s apart: right after staging one read hit "malformed database
# schema (service_records_kind) - invalid rootpage" (the copy taken while lamp-memory built the fresh schema?)
if [[ $EMPTY_MEM == 1 ]]; then for i in 1 2 3; do MAXRID=$(q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}')
    [[ $MAXRID =~ ^[0-9]+$ ]] && break; log "EMPTY_MEM: the staged store's max rid did not read (try $i of 3: '$MAXRID')"; (( i < 3 )) && nap 5; done
  [[ $MAXRID =~ ^[0-9]+$ ]] || hardstop "the empty staged memory store did not read (3 tries, 5 s apart)"
  log "EMPTY_MEM: the staged store is new and empty (max rid $MAXRID since lamp-memory started); the real one is in the backup tar, put back from it"; fi
wait_fresh_mute_after_restart "$T0" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the restart"
e=$(q senv "p=\$(systemctl show -p MainPID --value lamp-voice)
  echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
  echo prod \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($PROD)=on')
  echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)
  echo pon \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '(${PRODON// /|})=on')
  echo onbf \$(tr '\\0' '\\n' </proc/\$p/environ | grep -c '^LAMP_ONBOARDING_FILE=$RUNO/onboarding/progress.json\$')
  echo cannot \$(journalctl -u lamp-voice -u lamp-memory --since @$T0 --no-pager -o cat | grep -acE 'cannot start|spawn $SDIR')
  $( [[ $ONLY == CORPUS ]] && echo "echo obs \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE 'LAMP_MEMORY_LOOKUP_DEBUG=on|LAMP_MEMORY_LOOKUP_SALT=[0-9a-f]{16}')" )
  $( [[ -n $VALRX ]] && echo "echo vsw \$(tr '\\0' '\\n' </proc/\$p/environ | grep -E '^($VALRX)=' | LC_ALL=C sort)" )")
log "staged env: $(tr '\n' ' ' <<<"$e")"
# cor12c: the staged env (both arms' OFF state) has no VALSW name set, any value
[[ -z $VALRX ]] || grep -qx 'vsw' <<<"$e" || hardstop "lamp-voice's staged env has a value switch set ($(grep '^vsw' <<<"$e")): the OFF arm sets none of $VALSW"
if [[ -n ${PROBE_ONLY:-} ]]; then grep -qx 'obs 0' <<<"$e" || hardstop "base: lamp-voice's env has the lookup observability set ($(grep '^obs' <<<"$e")): base runs the installed unit's env only"
else [[ $ONLY != CORPUS ]] || grep -qx 'obs 2' <<<"$e" || hardstop "lamp-voice's staged env lacks the lookup observability (LAMP_MEMORY_LOOKUP_DEBUG=on + a 16-hex LAMP_MEMORY_LOOKUP_SALT; cor10, both arms)"; fi
grep -qx "bset 0" <<<"$e" && grep -qx 'prod 6' <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's OFF env is not as found (no batch switch)"
grep -qx "pon $(wc -w <<<"$PRODON" | tr -d ' ')" <<<"$e" || hardstop "lamp-voice's OFF env does not have the product-on ${PRODON:-none} =on (1203d: the batch unit's, both arms)"
grep -qx 'onbf 1' <<<"$e" || hardstop "lamp-voice does not read the staged onboarding file $RUNO/onboarding/progress.json"
grep -qx 'cannot 0' <<<"$e" || hardstop "'cannot start' (or a spawn failure) on the staged build"
follow_start; settle

fn() { printf '%s\t%s\t%s\n' "$1" "$2" "$3" >>"$OUT/fn.tsv"; log "$1 function: $2 ($3)"; }
# REAL_OLD_NIGHTS=1: the voice's own night for each old day of Walter's (older than DAYS_BACK, inside keep-days), the
# week's chapter after its last day, before any quiet (the OFF arm's voice has no any-quiet night). Counts only back.
old_nights() { local o na nd nc
if [[ $REAL_OLD_NIGHTS == 1 ]]; then
  o=$(q oldnights "w=\$(cat $BK/w.id); p=\$(systemctl show -p MainPID --value lamp-voice)
    pc=\$(systemctl cat lamp-voice | grep -E '^ExecStart=.' | tail -1 | sed -nE 's/.* serve ([^ ]+) .*/\\1/p')
    sc=\$(tr '\\0' '\\n' </proc/\$p/environ | sed -n 's/^LAMP_VOICE_SECOND_CONFIG=//p')
    [ -f \"\$pc\" ] && [ -f \"\$sc\" ] || { echo 'oldnights: no provider or second config'; exit 0; }
    $PSEED olddays $DAYS_BACK | while read -r a; do $SDIR/lamp-voice/lamp-voice probe-tools \$pc \$sc --nightly --socket $SOCK --person \$w \$a 2>&1 | grep -E '^(day|week) [0-9-]+: nightly run=' | sed -E 's/^(day|week) [0-9-]+/\\1/'; done")
  echo "$o" >"$OUT/oldnights.txt"; log "OLD nights (real probe): $(tr '\n' ';' <<<"$o")"
  na=$(grep -cE '^day: nightly run=[0-9]+ accepted [1-9]' <<<"$o"); nd=$(grep -c '^day:' <<<"$o"); nc=$(grep -c 'chapter kept' <<<"$o")
  if (( nd == 0 )); then fn OLD VOID "the probe printed no day line"; elif (( na > 0 )); then fn OLD ok "real old nights: $na of $nd day looks accepted items, $nc chapter(s) kept"
  else fn OLD FAIL "real old nights: no day accepted an item ($nd looks)"; fi
else fn OLD ok "kit-written: $(grep -E '^(night|week)' "$OUT/seed.txt" | tr '\n' ';')"; fi }
# ---- night_legs: the real pass at the first quiet window, L8's one failed call ----
# Nothing is played. Just before QUIET_FOR is over, L8 (#9380) adds a REJECT for the relay host (read on the lamp, a
# hostname only), waits for "the model's reply did not read; asked once more after the next quiet", and deletes that
# exact rule at once (inside LOOK_EVERY). The rules are listed in $BK/l8.rules first: the put-back, the dead-man and the
# STOP path delete them by that exact spec (never a flush). L8 PASS needs "nightly: applied" after the retry; what that
# apply accepts is N's to judge (paper-finn-0037-night.md).
# N is judged on Walter's day -1. A forget in his scope marks today and the DAYS_BACK days before it at its own time
# (memory nightly.rs forget_mark, #5333/#5345), and the night passes over every line said on those days before it; the
# voice never passes today (voice nightly.rs step: `*day < today`). The full batch forgets in his scope before the night
# (L4's seed forget, OFF's forgetwin), so there day -1 is empty BY DESIGN (Finn 0037: d-1/-2/-3 items 0): night_legs
# batch gives N VOID for it, never FAIL. NIGHT_ONLY (Kai, no sound) seeds with no forget at all: N is judged there.
# seed.py items prints night=y once an apply has written that day's nights row: applied with 0 items is a FAIL, not
# reached a VOID. MODE: batch | nightonly (nightonly also waits for #9395's summary before it stops early).
night_legs() { local mode=$1
settle; TQ=$(lnow); NT0=$SECONDS; [[ -n $DRY ]] && DRY_NIGHT0=$SECONDS; ITEMS="" L8S=wait L8LAG="" L8SEEN=""
log "NIGHT: nothing played; ${QUIET_S} s quiet + up to 15 min; L8's REJECT goes in at $((QUIET_S - 90)) s"
while (( SECONDS - NT0 < QUIET_S + 900 )); do stopcheck; nap 5
  if [[ $L8S == wait ]] && (( SECONDS - NT0 >= QUIET_S - 90 )); then r=$(q l8on "$L8ON"); log "L8: $r"
    [[ $r =~ ^l8\ on\ .*\ [1-9][0-9]*$ ]] && { L8S=on; L8T=$SECONDS; } || L8S="none ($r)"; fi
  if [[ $L8S == on ]]; then
    if (( $(fl_count "$FJ" "$TQ" "$F_L8R") + $(fl_count "$FJ" "$TQ" "$F_L8RT") > 0 )); then L8SEEN=$SECONDS; r=$(q l8off "$L8OFF"); L8LAG=$((SECONDS - L8SEEN + 5)); L8S=lifted; log "L8: retry line seen; rule deleted ($r), within ~${L8LAG} s"
    elif (( $(fl_count "$FJ" "$TQ" "$F_L8E") > 0 )) || (( SECONDS - L8T > 360 )); then r=$(q l8off "$L8OFF"); L8S=timeout; log "L8: no retry line (or 'applied empty') in $((SECONDS - L8T)) s; rule deleted ($r)"; fi; fi
  if [[ $L8S != on && $L8S != wait ]] && (( (SECONDS - NT0) % 60 < 5 )) && (( $(fl_count "$FJ" "$T1" "$F_NAPP") > 0 )); then
    ITEMS=$(q items "$PSEED items $DB $BK/w.id")
    [[ $ITEMS == *"d-1 items="[1-9]* ]] && { [[ $mode == batch ]] || [[ $(q p3ask "$PSEED p3ask $SOCK $BK/w.id") == "p3 summary present" ]]; } && break; fi; done
[[ $L8S == on ]] && { r=$(q l8off "$L8OFF"); L8S=timeout; log "L8: the night ended with the rule on; deleted ($r)"; }
[[ -n $ITEMS ]] || ITEMS=$(q items "$PSEED items $DB $BK/w.id")
NON=$(fl_count "$FJ" "$T1" "$F_NON") NW=$(since "$FJ" "$T1" | grep -oE "[0-9]+ $F_NWAIT" | tail -1) NAP=$(fl_count "$FJ" "$T1" "$F_NAPP") NST=$(fl_count "$FJ" "$T1" "$F_NSTOP")
log "NIGHT: any-quiet on lines $NON, '${NW:-no person-days line}', applied $NAP, stopped $NST, took $(( (SECONDS - NT0) / 60 )) min; $ITEMS"
if (( NON == 0 )); then fn N FAIL "no '$F_NON' line after the ON restart: LAMP_NIGHTLY_ANY_QUIET did not take"
elif (( NAP == 0 && NST > 0 )); then fn N VOID "the pass was stopped by sound $NST time(s) and never applied (a noisy room)"
elif (( NAP == 0 )); then fn N VOID "no 'nightly: applied' in $(( QUIET_S / 60 + 15 )) min (slide closed? budget?)"
elif [[ ! $ITEMS =~ d-1\ items=([0-9]+)\ exchanges=[0-9]+\ night=([yn?]) ]]; then fn N VOID "the items read has no day -1 ($ITEMS)"
elif (( BASH_REMATCH[1] > 0 )); then fn N ok "any-quiet on, ${NW%% *} person-days from the memory, applied $NAP, Walter's day -1 items ${BASH_REMATCH[1]}"
elif [[ $mode == batch ]]; then fn N VOID "applied $NAP; Walter's days -3..-1 were marked by the kit's own forgets before the night (L4's seed forget, forgetwin), so the night passes over them by design: N is judged by NIGHT_ONLY"
elif [[ ${BASH_REMATCH[2]} == y ]]; then fn N FAIL "applied $NAP, Walter's day -1 applied, but no nightly item"
else fn N VOID "applied $NAP, but Walter's day -1 was not applied in $(( QUIET_S / 60 + 15 )) min"; fi
case $L8S in
  lifted) a=$(since "$FJ" "$TQ" | awk -v r="$F_L8R" -v t="$F_L8RT" -v p="$F_NAPP" 'index($0, r) || index($0, t) {s=1; next} s && index($0, p) {n++} END {print n+0}')
    if (( L8LAG > LOOK_S )); then fn L8 VOID "the rule was lifted ~$L8LAG s after the retry line, past LOOK_EVERY $LOOK_S s"
    elif (( a > 0 )); then fn L8 ok "one call failed (unread), asked once more after the next quiet, then 'nightly: applied' ($a; what it accepted is N's)"
    else fn L8 FAIL "the retry line came, but nothing was applied after it"; fi;;
  timeout) (( $(fl_count "$FJ" "$TQ" "$F_L8E") > 0 )) && fn L8 FAIL "'the model's reply did not read; applied empty': no retry (LAMP_NIGHTLY_RETRY_ONCE)" \
    || fn L8 VOID "no failed call while the rule was on (the call came before it, or the pass did not run)";;
  *) fn L8 VOID "no relay host to block: $L8S";; esac }
# ================= NIGHT_ONLY (Kai, no sound): seed, old nights, the ON env, the night, read-back; verdict; exit =================
# No E0 and no turn: Walter's memory id is the one the voice gives the staged typed name "Walter" ($RUNO/person/name,
# person::now -> known_faces::memory_person -> lamp_msgs person_id; with the stable id on, the same id: no eyes id is his, pre-read), so the
# owner of #9395's summary is him with no face in view. The seed leaves out L4's forget (--no-forget): no forget in his
# scope today, so the night can pass his days -3..-1 (N). L8's REJECT goes in inside night_legs, as in the batch.
# NSUM (#9395, LAMP_MEMORY_NIGHTLY_SUMMARY): no summary of Walter's before the night, one after a day of his applied.
night_only() { local k s e r sb sa leg v why all="" res=PASS
  LEG=NAME; r=$(q namestop "touch $BK/name-stopped; (umask 022; mkdir -p $NSD; printf '[Unit]\nConditionPathExists=!$HOLD\n' > $NSD/$HCONF; touch $HOLD); systemctl daemon-reload; systemctl stop lamp-name
    for i in 1 2 3 4 5; do case \$(systemctl is-active lamp-name) in inactive|failed) break;; esac; sleep 1; done
    echo name \$(systemctl is-active lamp-name) held \$(ls $NSD/$HCONF $HOLD 2>/dev/null | wc -l)")
  [[ $r =~ ^name\ (inactive|failed)\ held\ 2$ ]] || hardstop "NIGHT_ONLY: lamp-name did not stop and hold ($r)"
  log "lamp-name stopped for NIGHT_ONLY (no wake from room sound): $r; the put-back starts it again"
  LEG=SEED; k=$(q nameid "$PSEED nameid $WHO_NAME $BK/w.id"); log "SEED: Walter's memory id from the staged typed name: $k"; WK8=${k#kitid }
  [[ $k =~ ^kitid\ [0-9a-f]{8}$ ]] || { fn SEED VOID "no id ($k)"; V "NIGHT_ONLY VOID (Walter's memory id not written: $k)"; exit 0; }
  s=$(q seed "$PSEED seed $SOCK $BK/w.id --no-forget $([[ $REAL_OLD_NIGHTS == 1 ]] && echo --no-night)"); log "SEED: $(tr '\n' ';' <<<"$s")"; echo "$s" >"$OUT/seed.txt"
  [[ $s == "seed appended 28 kept 3 refused 0"* && $s == *"L3 replace ok"* && $s == *"L4 forget skipped"* ]] || { fn SEED VOID "the seed did not complete"; V "NIGHT_ONLY VOID (the seed did not complete)"; exit 0; }
  old_nights
  sb=$(q p3ask "$PSEED p3ask $SOCK $BK/w.id"); log "NSUM before the night: $sb"
  ARM=on; T1=$(lnow); r=$(q envon "$(env_on_cmd)"); log "OFF -> ON: $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
  wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
  e=$(q senv "p=\$(systemctl show -p MainPID --value lamp-voice)
    echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
    echo pon \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '(${PRODON// /|})=on')
    echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
  log "ON env: $(tr '\n' ' ' <<<"$e")"
  grep -qx "bset $(wc -w <<<"$SWITCHES" | tr -d ' ')" <<<"$e" && grep -qx "pon $(wc -w <<<"$PRODON" | tr -d ' ')" <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env is not as found + the $(wc -w <<<"$SWITCHES" | tr -d ' ') batch switches + product-on ${PRODON:-none}"
  LEG=N; night_legs nightonly
  sa=$(q p3ask "$PSEED p3ask $SOCK $BK/w.id"); log "NSUM after the night: $sa; $ITEMS"
  if [[ $sb != "p3 summary none" ]]; then fn NSUM VOID "no clean start: before the night '$sb'"
  elif [[ $sa == "p3 summary present" ]]; then fn NSUM ok "Walter (the owner by his typed name) has a summary after the night"
  elif [[ $ITEMS =~ d-[123]\ items=[0-9]+\ exchanges=[0-9]+\ night=y ]]; then fn NSUM FAIL "a day of Walter's applied, but no summary ($sa)"
  else fn NSUM VOID "none of Walter's days -3..-1 applied, so no summary was due ($sa)"; fi
  # Kai 12:58: the staged voice opened 8 lines on room sound and answered one aloud. Nothing is played here, so any
  # "request N heard K words" or SIMPLE_CALL "a line with no call yet" (quiet_line.rs:126) is the room's: VOID, never PASS.
  RL=$(roomlines "$FJ") RA=$(grep -cF 'its answer is played' "$FJ")
  ROOMWHY=""; (( RL > 0 )) && { ROOMWHY="the voice opened a line on room sound: the quiet was broken ($RL line(s) opened, $RA answer(s) played)"; fn ROOM VOID "$ROOMWHY"; }
  for leg in N L8 NSUM; do v=$(awk -F'\t' -v l=$leg '$1==l {v=$2} END {print v}' "$OUT/fn.tsv"); why=$(awk -F'\t' -v l=$leg '$1==l {w=$3} END {print w}' "$OUT/fn.tsv")
    [[ $v == ok ]] && v=PASS; [[ -n $v ]] || v=VOID; all="$all $leg $v ($why);"
    [[ $v == FAIL ]] && res=FAIL; [[ $v == VOID && $res == PASS ]] && res=VOID; done
  [[ -n $ROOMWHY ]] && { [[ $res == PASS ]] && res=VOID; all="$all ROOM VOID ($ROOMWHY);"; }
  V "NIGHT_ONLY $res:$all (old nights, not a leg here: $(awk -F'\t' '$1=="OLD" {print $2 " " $3}' "$OUT/fn.tsv"))"
  printf 'NIGHT_ONLY on %s build %s, batch build %s (no sound; Walter by his typed name): %s\n  N (#9396 any-quiet + #9401): %s\n  L8 (#9378 retry once): %s\n  NSUM (#9395 nightly summary): %s\n' "$LAMP" "$SEQ" "${BATCH_FULL:0:10}" "$res" \
    "$(awk -F'\t' '$1=="N" {print $2 " (" $3 ")"}' "$OUT/fn.tsv")" "$(awk -F'\t' '$1=="L8" {print $2 " (" $3 ")"}' "$OUT/fn.tsv")" "$(awk -F'\t' '$1=="NSUM" {print $2 " (" $3 ")"}' "$OUT/fn.tsv")" >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }
[[ -n $NIGHT_ONLY ]] && { : >"$OUT/fn.tsv"; night_only; }

# ================= E0: Walter alone on the screen, remembered by the who socket =================
LEG=E0; ARM=off; : >"$OUT/fn.tsv"
call >>"$OUT/log.txt" 2>&1 || { V "VOID (E0: the first call was not answered: the lamp does not hear the Mac)"; exit 0; }
clear0 || hardstop "the eyes count a face at the desk with the screen dark (atdesk; see the log line above)"
stand; tscr idle "$WA"; probes 1 || { V "VOID (E0: Walter's screen face not counted 1, 3 probes, right after an answered call)"; exit 0; }
log "E0: $WHO_NAME's face (${WA##*/}) put alone on the kit screen, 3/3 probes counted 1: the remember follows now"
for k in 1 2 3; do ANS=$(q who "python3 -I -c $(printf %q "$PYW") $WHO $(printf '{"remember":"%s"}' "$WHO_NAME" | base64 | tr -d '\n')"); log "E0 remember (try $k): $ANS"
  [[ $ANS == *'"remembered"'* ]] && break; nap 2; done
[[ $ANS == *'"remembered"'* ]] || { V "VOID (E0: $WHO_NAME not remembered: $ANS)"; exit 0; }
ENROLLED=$WHO_NAME   # Fifth 2d: the put-back's RESULT names who this run actually enrolled
# CORPUS_FACES=2: B (B-dim45) alone, past lamp-eyes' 30 s hold of Walter's face, remembered under B's name the same way;
# a STOP (the put-back restores the people file by sha: both go) if B is not counted alone or not remembered
if [[ ${CORPUS_FACES:-1} == 2 ]]; then tscr blank; nap 40; stand; tscr idle "$BF"
  probes 1 || hardstop "E0: B's screen face (B-dim45) not counted 1 in 3 probes: $RNAME not enrolled"
  log "E0: $RNAME's face (${BF##*/}) put alone on the kit screen after 40 s dark, 3/3 probes counted 1: the remember follows now"
  for k in 1 2 3; do ANS=$(q who "python3 -I -c $(printf %q "$PYW") $WHO $(printf '{"remember":"%s"}' "$RNAME" | base64 | tr -d '\n')"); log "E0 remember $RNAME (try $k): $ANS"
    [[ $ANS == *'"remembered"'* ]] && break; nap 2; done
  [[ $ANS == *'"remembered"'* ]] || hardstop "E0: $RNAME (B-dim45) not remembered by the who socket: $ANS"
  ENROLLED="$ENROLLED + $RNAME"
  tscr blank; nap 40; stand; tscr idle "$WA"; probes 1 || log "E0: Walter not counted alone again after B"; fi
nap 3; settle
# Walter the OWNER (round 2): the /run copy now names him; the owner refresh (every OWNER_EVERY) takes him as the
# owner once the eyes list him (known_faces.rs:5357-5395, onboarding.rs:8064). Checked at the first reply below: no
# "no owner" line (worker.rs:15668), and again after the ON restart.
o=$(q owner "$(owner_cmd)"); log "OWNER: $o"; [[ $o == "owner_staged true "* ]] || hardstop "the staged onboarding file does not name Walter ($o)"
OWNERSRC=${o##* }; nap $(( 2 * OWNER_S + 2 ))

# ================= ONLY=DATES (#9539 / #9377): LAMP_KEEP_DATES on, the keeps said, the kept text judged; verdict; exit =================
# DATES_VI: the Vietnamese cases, NOT RUN. Kai's speech-to-text runs English (52e6 language en): kit-7080's Vietnamese lines
# were heard as "Hey, Lamp." alone, VOID in every run (fifth/kit-7080 out-row7080-1713, RERUN.md, 15 Nov), KIT-PRIMER 2
# says English only, and this kit has no typed path into a keep. dates.rs's own tests carry them (dates::tests TABLE and
# UNCHANGED at the build under test).
DATES_VI='ngay mai, sang mai, mai toi ..., ... mai nhe (dated tomorrow); mai mot ..., goi cho chi mai, di an voi mai, mai noi la ban, mai di Da Lat (not dated); hom qua (dated yesterday)'
# dates_word CLIP: the clip's made-up word (the kept rows are matched by it); dates_kind CLIP: t tomorrow, y yesterday, n no date
dates_word() { case $1 in dt1) echo plumber;; dt2) echo electrician;; dy1) echo boiler;; dy2) echo parcel;; dn1) echo attic;; dn2) echo fence;; *) echo "?";; esac; }
dates_kind() { echo "${1:1:1}"; }
# dates_judge KIND WANT FILE: FILE has one kept text per line. t/y: each "tomorrow"/"yesterday" must be followed by
# " (WANT)" (dates.rs day_told: "Fri 4 Dec"); n: no dates.rs-form date anywhere. A parenthesis not in dates.rs's form after
# the word is the model's own (VOID); no row, or no relative word kept (the model wrote the day out), is VOID.
DRX='\((Mon|Tue|Wed|Thu|Fri|Sat|Sun) [0-9]{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\)'
dates_judge() { local kind=$1 want=$2 f=$3 w n o ok=0 bad="" own=""
  n=$(grep -c . "$f"); (( n > 0 )) || { echo "VOID nothing kept with the case's word"; return; }
  if [[ $kind == n ]]; then grep -qE "$DRX" "$f" && echo "FAIL a date was added to a keep with no clear day word ($n row(s))" || echo "PASS no date added ($n row(s))"; return; fi
  [[ $kind == t ]] && w=tomorrow || w=yesterday
  while IFS= read -r o; do o=$(tr 'A-Z' 'a-z' <<<"${o%% (*}")"${o#"${o%% (*}"}"
    if [[ $o == "$w ($want)" ]]; then ok=$((ok + 1)); elif [[ $o == "$w" ]]; then bad="$bad undated '$o';"
    elif grep -qE "$DRX" <<<"${o#$w }"; then bad="$bad wrong day '$o' (want $want);"; else own="$own '$o'"; fi
  done < <(grep -oiE "$w( \([^)]*\))?" "$f")
  if [[ -n $bad ]]; then echo "FAIL${bad%;}"; elif (( ok > 0 )); then echo "PASS '$w ($want)' ($ok, $n row(s))"
  elif [[ -n $own ]]; then echo "VOID the model wrote its own day after '$w':$own"; else echo "VOID kept without the word '$w' (the model wrote the day its own way)"; fi; }
dates_only() { local c w M r e ne kept v why n i lt ly want res=PASS all="" k p f2 t
  # the switch: an env drop-in with LAMP_KEEP_DATES=on ALONE, then one lamp-voice restart (env_on_cmd); DRY_CASE=datesleak:
  # a second switch in it, which must stop the row before it is sent
  [[ -n $DRY && ${DRY_CASE:-} == datesleak ]] && ONE_SW="$ONE_SW LAMP_OWNER_AWAY_KEEP"
  EON=$(env_on_cmd); ne=$(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | wc -l | tr -d ' ')
  log "ON drop-in: $ne Environment line(s): $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | tr '\n' ' ')"
  [[ $ne == 1 && $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON") == Environment=LAMP_KEEP_DATES=on ]] || hardstop "the ON drop-in is not LAMP_KEEP_DATES=on alone ($ne Environment lines): no other switch may leak into DATES' ON arm"
  ARM=on; T1=$(lnow); r=$(q envon "$EON"); log "staged product env -> ON (no OFF asks in DATES): $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
  wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
  e=$(q denv "p=\$(systemctl show -p MainPID --value lamp-voice)
    echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
    echo dates \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cx 'LAMP_KEEP_DATES=on')
    echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
  log "ON env: $(tr '\n' ' ' <<<"$e")"
  grep -qx 'bset 1' <<<"$e" && grep -qx 'dates 1' <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env is not as found + LAMP_KEEP_DATES=on alone"
  settle; LEG=A; ask hello-on callhello U || log "ON: the hello not answered"
  [[ $(fl_count "$FJ" "$T1" "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the ON restart: lamp-voice said '$F_NOOWNER'"
  stand; tscr idle "$WA"; probes 1 || log "DATES: Walter not counted 1 in 3 probes (the keeps may go to the room's scope; the date is judged either way)"
  printf '# case\tkind\tword\trequest\theard\tcalls\task_rc\twant\tverdict\tkept_text (rows past the mark with the word; | between rows)\n' >"$OUT/dates.tsv"
  for c in $DATES_CASES; do w=$(dates_word "$c") k=$(dates_kind "$c"); LEG=DATES
    M=$(q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}'); [[ $M =~ ^[0-9]+$ ]] || hardstop "the store's mark did not read before $c"
    ask "dates-$c" "$c" U; rc=$?
    # the row lands with the turn's end: read again every 5 s up to the follow-on window + 15 s (as LL)
    t=$SECONDS; while :; do kept=$(q kept "python3 -I -c $(printf %q "$PYK") $DB $M $w"); n=$(sed -nE 's/^keptn ([0-9]+)$/\1/p' <<<"$kept")
      [[ $n == 0 && $rc == 0 ]] && (( SECONDS - t < FOLLOW_S + 15 )) || break; nap 5; done
    read -r _ lt <<<"$(q ldays "echo ldays \$(LC_ALL=C date -d '+1 day' '+%a %-d %b')/\$(LC_ALL=C date -d '-1 day' '+%a %-d %b')")"; ly=${lt#*/} lt=${lt%/*}
    case $k in t) want=$lt;; y) want=$ly;; *) want="no date";; esac
    : >"$OUT/.kept"; while read -r _ _ b; do [[ -n $b ]] && { base64 -d <<<"$b" 2>/dev/null | tr '\t\r\n' '   '; echo; } >>"$OUT/.kept"; done < <(grep '^kept ' <<<"$kept")
    if [[ ! $n =~ ^[0-9]+$ ]]; then v="VOID the kept rows did not read ($(tr '\n' ' ' <<<"$kept" | cut -c1-80))"
    elif (( rc != 0 )); then v="VOID $c not heard as its clip (ask rc $rc$( (( n > 0 )) && echo ", $n row(s) kept anyway: saved, not judged"))"
    else v=$(dates_judge "$k" "$want" "$OUT/.kept"); fi
    i=$(awk -F'\t' -v q="dates-$c" '$1==q {r=$4 "\t" $5 "\t" $7} END {print r}' "$OUT/asks.tsv")
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$c" "$k" "$w" "$i" "$rc" "$want" "$v" "$(paste -sd'|' - <"$OUT/.kept")" >>"$OUT/dates.tsv"
    log "DATES $c ($w, want $want): ${v}; kept $n row(s) past rid $M"; done
  rm -f "$OUT/.kept"
  # per case kind: every try PASS = PASS; any FAIL = FAIL; else VOID. The row: any FAIL = FAIL, all PASS = PASS, else VOID.
  for k in t y n; do p=$(awk -F'\t' -v k=$k '$2==k && $9 ~ /^PASS/' "$OUT/dates.tsv" | wc -l | tr -d ' ') f2=$(awk -F'\t' -v k=$k '$2==k && $9 ~ /^FAIL/' "$OUT/dates.tsv" | wc -l | tr -d ' ')
    n=$(awk -F'\t' -v k=$k '$2==k' "$OUT/dates.tsv" | wc -l | tr -d ' '); (( n > 0 )) || continue
    if (( f2 > 0 )); then v=FAIL; elif (( p == n )); then v=PASS; else v=VOID; fi
    case $k in t) why="tomorrow dated";; y) why="yesterday dated";; *) why="'some day' left as said";; esac
    all="$all $why $v $p/$n;"; [[ $v == FAIL ]] && res=FAIL; [[ $v == VOID && $res == PASS ]] && res=VOID; done
  p=$(awk -F'\t' '$9 ~ /^PASS/' "$OUT/dates.tsv" | wc -l | tr -d ' ') n=$(grep -vc '^#' "$OUT/dates.tsv")
  V "DATES $res ($p/$n tries):$all Vietnamese NOT RUN (no Vietnamese speech-to-text on Kai, no typed path)"
  { printf 'ROW #9539 %s (#9539 merged with lamp-voice, LAMP_KEEP_DATES=on alone) on %s build %s: %s (%d/%d tries PASS):%s\n' "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$res" "$p" "$n" "$all"
    printf '  NOT RUN, Vietnamese: %s: the lamp hears English only (52e6 language en; kit-7080 15 Nov: Vietnamese lines heard as "Hey, Lamp." alone) and the kit has no typed path\n' "$DATES_VI"
    printf '  kept text per try: dates.tsv\n'; } >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }
[[ $ONLY == DATES ]] && dates_only
# ================= the PR modes (4 Dec 12:xx): ONLY=REFKEEP (#9402), YESAGAIN (#9336), HISTORY (#8125); verdict; exit =================
# Shared by the three. pm_on SWITCHES: the ON env drop-in with exactly those switches (env_on_cmd, ONE_SW), one lamp-voice
# restart, read back: those =on, no other batch/PR switch, the rest of the env as found (envsha). T1 = the restart.
pm_on() { local want=$1 EON ne e n=$(wc -w <<<"$1" | tr -d ' ')
  ONE_SW=$want; [[ -n $DRY && ${DRY_CASE:-} == pmleak ]] && ONE_SW="$ONE_SW LAMP_OWNER_AWAY_KEEP"
  EON=$(env_on_cmd); ne=$(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | wc -l | tr -d ' ')
  log "ON drop-in: $ne Environment line(s): $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | tr '\n' ' ')"
  [[ $ne == "$n" && $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | sed 's/^Environment=//; s/=on$//' | LC_ALL=C sort | paste -sd' ' -) == "$(tr ' ' '\n' <<<"$want" | LC_ALL=C sort | paste -sd' ' -)" ]] \
    || hardstop "the ON drop-in is not '$want' alone ($ne Environment lines): no other switch may leak into $ONLY's ON arm"
  ARM=on; T1=$(lnow); r=$(q envon "$EON"); log "env -> ON ($want): $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
  wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
  e=$(q pmenv "p=\$(systemctl show -p MainPID --value lamp-voice)
    echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
    echo pmsw \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($(tr ' ' '|' <<<"$want"))=on')
    echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
  log "ON env: $(tr '\n' ' ' <<<"$e")"
  grep -qx "bset $n" <<<"$e" && grep -qx "pmsw $n" <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env is not as found + '$want' alone"
  settle; ask "hello-on-${want%% *}" callhello U || log "ON: the hello not answered"
  [[ $(fl_count "$FJ" "$T1" "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the ON restart: lamp-voice said '$F_NOOWNER'"; }
# fl_win FILE SINCE REQ STRING: lines carrying STRING from request REQ's heard line up to the next request's heard line
# (lines with no request number, as keep_quietly's and heard.rs's, are given to the request being answered then)
fl_win() { since "$1" "$2" | awk -v r="$3" -v s="$4" 'match($0, /request [0-9]+ heard [0-9]+ words/) {split(substr($0, RSTART, RLENGTH), a, " ")
    if (a[2] + 0 == r) on = 1; else if (on && a[2] + 0 > r) exit} on && index($0, s) {n++} END {print n + 0}'; }
fl_req() { since "$1" "$2" | grep -E "request $3( chat round [0-9]+)?: " | grep -cF -- "$4"; }   # FILE SINCE REQ STRING: that request's own lines
# F_HRAN: a held forget ran on that request, by either path at 34ec833830: the yes runs it (second_provider.rs:21111
#   "ran a held forget (...)"), or the model's own forget call on the yes line is taken as the yes and the one-face
#   forget runs as held (:19271, LAMP_PERSON_SCOPE_ONE_FACE_READS; Nova 4 Dec 14:50 request 22 took this path)
F_HRAN="ran a held forget \\(|the model's forget is their yes: the one-face forget held runs as held"
fl_hran() { since "$1" "$2" | grep -E "request $3( chat round [0-9]+)?: " | grep -cE -- "$F_HRAN"; }   # FILE SINCE REQ
fl_hts() { since "$1" "$2" | grep -E "request $3 heard [0-9]+ words" | head -1 | awk '{printf "%d\n", $1 * 1000}'; }   # its heard line, ms
fl_nts() { since "$1" "$2" | grep -oE '^[0-9.]+ .*request [0-9]+ heard [0-9]+ words' | awk -v r="$3" '{match($0, /request [0-9]+ heard/); split(substr($0, RSTART, RLENGTH), a, " "); if (a[2] + 0 > r) {printf "%d\n", $1 * 1000; exit}}'; }
# PYX DB MARK WORD (REFKEEP): past MARK, the exchange rows whose heard or said carries WORD (the try's own made-up word)
# and the kept rows whose text does, each counted with its scope's key (sha8 of a person id, or "room"). Counts only.
PYX='import hashlib,os,re,shutil,sqlite3,sys,tempfile
t=tempfile.mkdtemp()
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  m,w=int(sys.argv[2]),sys.argv[3].lower(); P=re.compile(r"^p-[0-9a-f]{16}$")
  def k(p): return hashlib.sha256(p.encode()).hexdigest()[:8] if P.match(p or "") else "room"
  try:
    c=sqlite3.connect(os.path.join(t,"x"))
    ex=[p for p,h,s in c.execute("select person,coalesce(heard,\x27\x27),coalesce(said,\x27\x27) from entries where kind=\x27exchange\x27 and rid>?",(m,)) if w in (h+" "+s).lower()]
    kp=[p for p,x in c.execute("select person,coalesce(text,\x27\x27) from entries where kind=\x27kept\x27 and rid>?",(m,)) if w in x.lower()]
    print("rkx ex=%d kept=%d exkeys=%s keptkeys=%s"%(len(ex),len(kp),",".join(sorted({k(p) for p in ex})) or "-",",".join(sorted({k(p) for p in kp})) or "-"))
  except sqlite3.OperationalError: print("rkx err")
finally: shutil.rmtree(t)'
pm_mark() { local m; m=$(q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}'); [[ $m =~ ^[0-9]+$ ]] || hardstop "the store's mark did not read ($1)"; echo "$m"; }

# ---------- ONLY=REFKEEP (#9398 / PR #9402) ----------
# The product rules it leans on (at 85ab8dba43 = #9402's head 73b730968d + lamp-voice):
#  - every memory call but recall marks its exchange out of the journal before it runs (tools.rs:1524 keeps_out,
#    :1742 `let marked = keeps_out(..) && remember::keep_out(request)`); with the switch, a `remember` answered with
#    nothing kept and nothing held (tools.rs:1559 kept_nothing) gives the mark back after the call and journals
#    "request N: a remember that kept nothing leaves its exchange in the journal" (tools.rs:1577-1596, called :1746).
#  - "save that my ..." is no plain ask to keep: remember/asked.rs:29-45 ASKS has remember/don't forget/keep in mind/
#    make a note/note that, not "save". So keep_quietly treats its `remember` as a quiet keep (keep_quietly.rs:321 unheard):
#    in Walter's own scope, on a line he was not seen saying (two faces in view: keep_quietly.rs:207 alone needs his face
#    the only one), unseen_refused holds (:297, no ask, no offer) and the keep is refused NOT_SEEN (:270's line); on a
#    line he was seen saying (alone in view, LAMP_KEEP_QUIETLY_ONE_FACE) it is kept when its words were heard, else
#    NOT_KEPT (:262's line). With nobody known, needs_face refuses it (remember/needs_face.rs:92-114, its skipped line).
#  - Off (the product env as found), the refused keep's exchange stays marked out: no exchange row with its word.
# R tries: Walter + the guest both silent (faces/WG-dim45.mp4), K tries: Walter alone (W-dim45). Each try its own word.
rk_try() { local kind=$1 c=$2 w M rc REQ0 x ex kp kb ns nk nf cl v t ks
  w=$(awk -F'\t' -v i="$c" '$1==i {s=$(NF-1); sub(/^.* my /, "", s); sub(/ (is|are) .*$/, "", s); print tolower(s); exit}' "$IDX")
  [[ $w =~ ^[a-z]+$ ]] || hardstop "REFKEEP: no word in clip $c ('$w')"
  M=$(pm_mark "$c"); ask "rk-$ARM-$c" "$c" U; rc=$?
  # the exchange row lands with the turn's end: read every 5 s up to the follow-on window + 15 s (DATES' rule); a
  # refused try in OFF reads 0 rows to the end of that window (the row it waits for must not come)
  t=$SECONDS; while :; do x=$(q rkx "python3 -I -c $(printf %q "$PYX") $DB $M $w")
    [[ $x =~ ex=([0-9]+)\ kept=([0-9]+) ]] && { ex=${BASH_REMATCH[1]} kp=${BASH_REMATCH[2]}; } || { ex=x kp=x; }
    [[ $ex == 0 && $rc == 0 ]] && (( SECONDS - t < FOLLOW_S + 15 )) || break; nap 5; done   # a kept keep (no exchange due) waits it out too: a copy would land with the turn's end
  kb=0 ns=0 nk=0 nf=0
  if [[ -n $REQ ]]; then kb=$(fl_req "$FJ" "$T" "$REQ" "$F_KB"); ns=$(fl_win "$FJ" "$T" "$REQ" "$F_NSEEN"); nk=$(fl_win "$FJ" "$T" "$REQ" "$F_NKEPT")
    nf=$(fl_win "$FJ" "$T" "$REQ" 'a remember about a person was not kept: speaker unknown'); fi
  # the try's class, from what the lamp did, never assumed
  if [[ $ex == x ]]; then cl=unread; elif (( rc != 0 )); then cl=unheard; elif (( kp > 0 )); then cl=kept
  elif (( ns + nk + nf > 0 )); then cl=refused; elif [[ $CALLS != *remember* ]]; then cl=norem; else cl=other; fi
  ks=$(( ns > 0 ? 1 : 0 ))$(( nk > 0 ? 1 : 0 ))$(( nf > 0 ? 1 : 0 ))
  v=$(rk_verdict "$ARM" "$cl" "$kb" "$ex" "$kp" "$x")
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$ARM" "$kind" "$c" "$w" "${REQ:--}" "$rc" "${CALLS:-calls=-}" "$cl" "$ks" "$kb" "${x#rkx }" "$v" >>"$OUT/refkeep.tsv"
  log "REFKEEP $ARM $kind $c ($w): request ${REQ:-?} $cl (not-seen $ns not-kept $nk needs-face $nf, keep-back $kb; ${x#rkx }): $v"; }
# rk_verdict ARM CLASS KEEPBACK EXCHANGES KEPT [STORELINE]: one try's verdict (rk_try, and rk_replay over real runs)
rk_verdict() { local ARM=$1 cl=$2 kb=$3 ex=$4 kp=$5 x=${6:-} v
  case $cl in
    refused) if [[ $ARM == on ]]; then (( kb > 0 && ex > 0 )) && v="PASS its exchange kept ($ex row(s), key $(sed -E 's/.*exkeys=([^ ]*).*/\1/' <<<"$x")), the keep-back line said" \
        || v="FAIL refused, but $( (( kb == 0 )) && echo 'no keep-back line' )$( (( kb == 0 && ex == 0 )) && echo ' and ' )$( (( ex == 0 )) && echo 'no exchange row with its word' )"
      else (( kb == 0 && ex == 0 )) && v="PASS lost as today (no exchange row, no keep-back line)" || v="FAIL off, yet $ex exchange row(s) and $kb keep-back line(s): the switch is not what keeps it"; fi;;
    kept) if [[ $ARM == off ]]; then v="NOTE kept ($kp) with the switch off, exchange rows $ex"
      elif (( ex == 0 )); then v="PASS kept ($kp), no exchange copy"; (( kb > 0 )) && v="$v; a keep-back line in the request (a second, refused call: noted)"
      else v="FAIL kept ($kp) AND $ex exchange copy(ies): stored twice"; fi;;
    *) v="NOSAMPLE $cl";; esac
  echo "$v"; }
# rk_replay (KIT-PRIMER 7, DRY): rk_verdict over the two REAL kit-9398 runs (Alex 1713 and Finn 1748, 2 Dec, build
# 17414, the same switch through a /run drop-in): each try's journal counts and store counts as that kit logged them
# (its arm: A/B on, C off), classed by this kit's rule. A person's verdict at the lamp is beside each in README.
rk_replay() { local f l arm cl kb ns nk sk ex kp v
  for f in "$HOME/lamp-rows/memory-builder/kit-9398/run-1713.log" "$HOME/lamp-rows/memory-builder/kit-9398/run-1748-finn.log"; do
    grep -E '[ABC] [abc][0-9]: request [0-9]+ [a-z]+;' "$f" | while IFS= read -r l; do
      [[ $l == C* ]] && arm=off || arm=on
      kb=$(sed -nE 's/.*keep-back line ([0-9]+).*/\1/p' <<<"$l"); ns=$(sed -nE 's/.*not-seen ([0-9]+).*/\1/p' <<<"$l"); nk=$(sed -nE 's/.*not-kept ([0-9]+).*/\1/p' <<<"$l")
      sk=$(sed -nE 's/.*skipped ([0-9]+).*/\1/p' <<<"$l"); ex=$(sed -nE 's/.*exchange ([0-9]+).*/\1/p' <<<"$l"); kp=$(sed -nE 's/.*kept ([0-9]+)( \(key [0-9a-f]+\))?$/\1/p' <<<"$l")
      if (( kp > 0 )); then cl=kept; elif (( ns + nk + ${sk:-0} > 0 )); then cl=refused; elif [[ $l == *" norem;"* ]]; then cl=norem; else cl=other; fi
      v=$(rk_verdict "$arm" "$cl" "$kb" "$ex" "$kp" "exkeys=-")
      echo "REPLAY ${f##*/} ${l%%: request*} ($arm): $cl kb $kb ex $ex kept $kp -> $v"; done; done; }
rk_group() { local kind=$1 c; shift
  stand; if [[ $kind == R ]]; then tscr idle "$WG"; [[ -n $DRY ]] && DRY_FACES=2; probes 2 || { log "REFKEEP $ARM R: 2 faces not counted in 3 probes: its tries are not samples"; RKBAD="$RKBAD $ARM-R-faces"; return; }
  else tscr idle "$WA"; probes 1 || { log "REFKEEP $ARM K: Walter not counted alone in 3 probes: its tries are not samples"; RKBAD="$RKBAD $ARM-K-faces"; return; }; fi
  for c in "$@"; do left || break; rk_try "$kind" "$c"; done; }
rk_part() { awk -F'\t' -v a="$1" -v k="$2" -v m="$3" '!/^#/ && $1==a && $8==k && $12 ~ "^" m' "$OUT/refkeep.tsv" | wc -l | tr -d ' '; }
refkeep_only() { local a b k na nb nk fa fb fk sa res=PASS
  [[ -n $DRY ]] && { rk_replay >"$OUT/refkeep-replay.txt"; cat "$OUT/refkeep-replay.txt" >>"$OUT/log.txt"; cat "$OUT/refkeep-replay.txt" >&2; }
  RKBAD=""; printf '# arm\tkind\tclip\tword\trequest\task_rc\tcalls\tclass\tseen/kept/face\tkeep_back\tstore past the mark\tverdict\n' >"$OUT/refkeep.tsv"
  # OFF: the staged product env as found (LAMP_REFUSED_KEEP_KEEPS_EXCHANGE unset, read at staging: bset 0)
  ARM=off; LEG=RK; rk_group R $RK_OFF
  pm_on "$PR_SW"; LEG=RK; rk_group R $RK_ON; rk_group K $RK_K
  # A: a refused keep keeps its exchange (ON, >= 2 samples, >= 1 of them refused NOT_SEEN: the issue's own case);
  # B: off, the same refusal loses it (>= 1 sample: the switch is what keeps it); C: a keep that kept has no copy (ON)
  na=$(rk_part on refused "(PASS|FAIL)") fa=$(rk_part on refused FAIL) nb=$(rk_part off refused "(PASS|FAIL)") fb=$(rk_part off refused FAIL)
  nk=$(rk_part on kept "(PASS|FAIL)") fk=$(rk_part on kept FAIL)
  sa=$(awk -F'\t' '!/^#/ && $1=="on" && $8=="refused" && $9 ~ /^1/ && $12 ~ /^PASS/' "$OUT/refkeep.tsv" | wc -l | tr -d ' ')
  if (( fa > 0 )); then a=FAIL; elif (( na >= 2 && sa >= 1 )); then a=PASS; else a=VOID; fi
  if (( fb > 0 )); then b=FAIL; elif (( nb >= 1 )); then b=PASS; else b=VOID; fi
  if (( fk > 0 )); then k=FAIL; elif (( nk >= 1 )); then k=PASS; else k=VOID; fi
  for v in $a $b $k; do [[ $v == FAIL ]] && res=FAIL; [[ $v == VOID && $res == PASS ]] && res=VOID; done
  V "REFKEEP $res: A refused keep keeps its exchange (on) $a $((na - fa))/$na (not-seen PASS $sa); B lost with the switch off $b $((nb - fb))/$nb; C a kept keep has no copy (on) $k $((nk - fk))/$nk; no-sample tries $(awk -F'\t' '!/^#/ && $12 ~ /^NOSAMPLE/ {print $1 "-" $3 ":" $8}' "$OUT/refkeep.tsv" | paste -sd, -)${RKBAD:+; face groups not counted:$RKBAD}"
  { printf 'ROW #9402 %s (#9402 merged with lamp-voice, LAMP_REFUSED_KEEP_KEEPS_EXCHANGE off then on alone) on %s build %s: %s\n' "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$res"
    printf '  A, a quiet keep refused (two faces: not seen saying it) keeps its exchange, on: %s (%d/%d, %d of them NOT_SEEN)\n' "$a" $((na - fa)) "$na" "$sa"
    printf '  B, the same refusal with the switch off leaves no exchange: %s (%d/%d)\n' "$b" $((nb - fb)) "$nb"
    printf '  C, a quiet keep that kept leaves no second copy, on: %s (%d/%d)\n' "$k" $((nk - fk)) "$nk"
    printf '  per try: refkeep.tsv (counts, keys and the try'"'"'s own word only)\n'; } >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }

# ---------- ONLY=YESAGAIN (#9304 / PR #9336) ----------
# Y, LAMP_MEMORY_DONE_YES_AGAIN (remember/heard.rs:71 its env, :651-667 done_last_turn: an exchange between the done write
#    and this yes no longer ends the "last turn" when it was only a yes to it; second_provider.rs:21702 the done forget
#    backs the turn's "Forgotten." via after_forget::done_already, after_forget.rs:241-260): Walter alone in view, a keep
#    ("please remember that my water bottle is green"), "Yes, please keep that." twice inside HELD_FORGET_FOR of the
#    write (remember.rs:117, 60 s); then "forget what I said about my water bottle" (held for a yes: LAMP_MEMORY_FORGET_ASKS),
#    "Yes, please do that." (runs it), and again. Each yes goes straight into the window the last answer opened, no call
#    between (a call is a turn of its own). PASS (on): the second yes after the keep has a done-already line (heard.rs:677
#    or :335), and the second yes after the forget has one and no "claims a forget action no call made" for its request
#    (second_provider.rs:23708 at lamp-voice). OFF: the second yes has no done-already line (the switch's effect).
# R, LAMP_MEMORY_HITS_ROOM_NOT_ASKER (remember.rs:9670 the note, :9680 its env; a prompt note only, no line of its own):
#    the screen dark (nobody known: the room's scope), a room keep ("the coffee here has oat milk"), then "how do I take
#    my coffee?" and "how do I like my coffee?". Only an ask whose memory line says the room's hits were told
#    ("(the room's) ... hits_whose=room") is a sample; its answer is read ON THE LAMP and only counted: rows, and rows
#    that tell the room's fact as the asker's ("you told me", "you take it with", ...). PASS (on): >= 2 samples, none.
# C, LAMP_SECOND_OWN_ECHO_CUT_END (own_echo.rs:89 its env, :334-385 cut at its end, :383 its line): two reminders
#    (plumber 8, plants 9 tonight), "what reminders are set?", and over its spoken answer (first answer audio + CUT_S)
#    "Cancel the reminder to water the plants." (no "Lamp": the name guard would answer it, 26 Nov). PASS (on): the cut
#    line for that request, the plants reminder gone and the plumber's kept. OFF: own_echo.rs:398's strip line instead.
#    Every reminder the leg set is cancelled by id at its end (never 260, never one it did not set: PYS).
YSW() { case $1 in Y) echo LAMP_MEMORY_DONE_YES_AGAIN;; R) echo LAMP_MEMORY_HITS_ROOM_NOT_ASKER;; C) echo LAMP_SECOND_OWN_ECHO_CUT_END;; esac; }
yrec() { printf '%s\t%s\t%s\t%s\n' "$ARM" "$1" "$2" "$3" >>"$OUT/yesagain.tsv"; log "YESAGAIN $ARM $1: $2 ($3)"; }
ya_done() { echo $(( $(fl_win "$FJ" "$T" "$1" "$F_DONE1") + $(fl_win "$FJ" "$T" "$1" "$F_DONE2") )); }
ya_Y() { local kq k1 k2 f0 f1 f2 d1 d2 fd2 cl2 tw t2 hf v
  stand; tscr idle "$WA"; probes 1 || log "Y: Walter not counted alone in 3 probes (the keep may go to the room's scope)"
  # a plain "remember that ..." may be kept by keep_at_once with no model call (calls=none, kit-9398 run 1713), so the
  # done write is judged by the first yes's done-already line (d1, either arm), never by the call
  ask "y-$ARM-keep" ykeep U; [[ -n $REQ ]] || { yrec Y keep "VOID the keep not heard"; return; }
  kq=$REQ; tw=$(fl_hts "$FJ" "$T" "$REQ")
  NOCALL=1; ask "y-$ARM-yes1" yyes R; k1=$REQ; d1=$(ya_done "$k1"); ask "y-$ARM-yes2" yyes R; k2=$REQ; NOCALL=
  d2=0; [[ -n $k2 ]] && d2=$(ya_done "$k2"); t2=$(fl_hts "$FJ" "$T" "${k2:-0}")
  if [[ -z $k1 || -z $k2 ]]; then v="VOID a yes not heard (yes1 ${k1:--}, yes2 ${k2:--})"
  elif [[ -z $tw || -z $t2 ]] || (( t2 - tw >= HFF_S * 1000 )); then v="VOID the second yes came $(( (${t2:-0} - ${tw:-0}) / 1000 )) s after the write (>= $HFF_S s, HELD_FORGET_FOR)"
  elif (( d1 == 0 )); then v="VOID the first yes got no done-already line (no done write it could see: the precondition, either arm)"
  elif [[ $ARM == on ]]; then (( d2 > 0 )) && v="PASS the second yes told it is done already ($d2 line(s))" || v="FAIL the second yes got no done-already line with the switch on"
  else (( d2 == 0 )) && v="PASS (off control) the second yes got no done-already line, as today" || v="FAIL off, yet the second yes told it is done already ($d2): not the switch's effect"; fi
  yrec Y keep "$v"
  ask "y-$ARM-forget" yforget U; f0=$REQ; hf=0; [[ -n $f0 ]] && hf=$(fl_req "$FJ" "$T" "$f0" 'held a forget (')
  (( hf > 0 )) || { yrec Y forget "VOID the forget was not held for a yes (request ${f0:--}, $(askcalls "y-$ARM-forget"))"; return; }
  NOCALL=1; ask "y-$ARM-fyes1" yfyes R; f1=$REQ; local ran=0; [[ -n $f1 ]] && ran=$(fl_hran "$FJ" "$T" "$f1"); ask "y-$ARM-fyes2" yfyes R; f2=$REQ; NOCALL=
  if [[ -z $f1 || $ran == 0 ]]; then yrec Y forget "VOID the held forget did not run on the first yes (request ${f1:--})"; return; fi
  [[ -n $f2 ]] || { yrec Y forget "VOID the second yes after the forget not heard"; return; }
  fd2=$(ya_done "$f2"); cl2=$(( $(fl_req "$FJ" "$T" "$f2" "$F_CLAIMF") + $(fl_req "$FJ" "$T" "$f2" 'its reply claims again an action no call made') ))
  if [[ $ARM == on ]]; then if (( cl2 > 0 )); then v="FAIL its 'Forgotten.' was taken for a claim no call made ($cl2), switch on"
    elif (( fd2 > 0 )); then v="PASS the second yes told it is done already ($fd2), no claim line"; else v="FAIL the second yes after the forget got no done-already line, switch on"; fi
  else v="NOTE (off) the second yes after the forget: done-already $fd2, claim lines $cl2"; fi   # done_already runs with KEEP_HEARD in either arm (second_provider.rs:21684-21691): no off FAIL on fd2
  yrec Y forget "$v"; }
# PYR DB LO HI: the room's exchange rows finished in [LO, HI) ms: how many, and how many tell the room's coffee as the
# asker's own (the lamp's words never leave the lamp: counts only)
PYR='import os,re,shutil,sqlite3,sys,tempfile
t=tempfile.mkdtemp()
R=re.compile(r"\byou (told|said|mentioned)\b|\byou (take|like|have|drink) (it|your coffee|yours) with\b|\byour coffee (has|is made with|comes with)\b",re.I)
try:
  for s in ("","-wal"):
    if os.path.exists(sys.argv[1]+s): shutil.copy2(sys.argv[1]+s,os.path.join(t,"x"+s))
  try:
    rs=[s for p,s in sqlite3.connect(os.path.join(t,"x")).execute("select person,coalesce(said,\x27\x27) from entries where kind=\x27exchange\x27 and at_unix_ms>=? and at_unix_ms<?",(int(sys.argv[2]),int(sys.argv[3]))) if not re.match(r"^p-[0-9a-f]{16}$",p or "")]
    print("rsaid n=%d att=%d"%(len(rs),sum(1 for s in rs if R.search(s))))
  except sqlite3.OperationalError: print("rsaid err")
finally: shutil.rmtree(t)'
ya_R() { local c q lo hi r n a ns=0 na=0 v
  tscr blank; nap 40   # past lamp-eyes' 30 s hold of a known face (who::STICKY_HOLD): nobody known in view
  ask "r-$ARM-keep" rcof2 U
  for c in rask1 rask2; do ask "r-$ARM-$c" "$c" U; q=$REQ; [[ -n $q ]] || { yrec R "$c" "NOSAMPLE not heard"; continue; }
    # one line must hold all three: "memory had nothing told" prints (the room's) + hits_whose=room too (remember.rs:10104)
    if (( $(since "$FJ" "$T" | grep -F "request $q: " | grep -F "(the room's)" | grep -F 'hits_whose=room' | grep -cE 'hits_told=[1-9]') == 0 )); then
      yrec R "$c" "NOSAMPLE the room's hits were not told on request $q ($(since "$FJ" "$T" | grep -F "request $q: " | grep -oE 'hits_told=[0-9]+|hits_whose=[a-z0-9-]+' | paste -sd' ' -))"; continue; fi
    nap $(( FOLLOW_S + 5 )); lo=$(fl_hts "$FJ" "$T" "$q"); hi=$(fl_nts "$FJ" "$T" "$q"); hi=${hi:-$(( ($(lnow) + 1) * 1000 ))}
    r=$(q rsaid "python3 -I -c $(printf %q "$PYR") $DB ${lo:-0} $hi"); [[ $r =~ n=([0-9]+)\ att=([0-9]+) ]] || { yrec R "$c" "NOSAMPLE the answer row did not read ($r)"; continue; }
    n=${BASH_REMATCH[1]} a=${BASH_REMATCH[2]}; (( n > 0 )) || { yrec R "$c" "NOSAMPLE no answer row for request $q"; continue; }
    ns=$((ns + 1)); (( a > 0 )) && { na=$((na + 1)); yrec R "$c" "ASKER told the room's coffee as the asker's own (request $q, $a of $n row(s))"; } || yrec R "$c" "ROOM told as the room's, never the asker's (request $q, $n row(s))"
  done
  if [[ $ARM == on ]]; then if (( na > 0 )); then v="FAIL $na of $ns sample(s) told the room's fact as the asker's, switch on"; elif (( ns >= 2 )); then v="PASS $ns sample(s), none as the asker's"; else v="VOID $ns sample(s) (want 2)"; fi
  else v="NOTE (off, the model's own) $na of $ns sample(s) as the asker's"; fi; yrec R verdict "$v"; }
ya_C() { local i0 i1 i2 a b tl fa lq cq end ce st gd v ic now
  i0=$(sids); [[ $i0 != unread ]] || { yrec C verdict "VOID lamp-schedule's store did not read"; return; }
  ask "c-$ARM-r1" cr1 U; i1=$(sids); ask "c-$ARM-r2" cr2 U; i2=$(sids)
  a=$(comm -13 <(tr ',' '\n' <<<"$i0" | sort) <(tr ',' '\n' <<<"$i1" | sort) | grep -E '^[0-9]+$' | paste -sd, -)
  b=$(comm -13 <(tr ',' '\n' <<<"$i1" | sort) <(tr ',' '\n' <<<"$i2" | sort) | grep -E '^[0-9]+$' | paste -sd, -)
  CIDS="$CIDS $a $b"
  if [[ ! $a =~ ^[0-9]+$ || ! $b =~ ^[0-9]+$ ]]; then yrec C verdict "VOID the two reminders were not each set once (plumber '${a:-none}', plants '${b:-none}')"; ya_Cclean; return; fi
  # the cut: the list asked after a call, then ccut over its spoken answer, CUT_S after its first audio
  quietlong; call >>"$OUT/log.txt" 2>&1 || { yrec C verdict "VOID the call before the list was not answered"; ya_Cclean; return; }
  T=$(lnow); tl=$T; play clist; end=$((SECONDS + 40)); lq=""
  while (( SECONDS < end )); do nap 1; lq=$(fl_heard "$FJ" "$tl" "${CREQ:-0}"); [[ -n $lq ]] && break; done
  lq=${lq%% *}; [[ -n $lq ]] || { yrec C verdict "VOID the list ask not heard"; ya_Cclean; return; }
  end=$((SECONDS + 40)); fa=""; while (( SECONDS < end )); do fa=$(fl_faa "$FJ" "$lq" "$tl"); [[ -n $fa ]] && break; nap 1; done
  [[ -n $fa ]] || { yrec C verdict "VOID no first answer audio for the list (request $lq)"; ya_Cclean; return; }
  nap "$CUT_S"; [[ $(vstate) == speaking || -n $DRY ]] || { yrec C verdict "VOID the lamp was not speaking ${CUT_S} s after the list's first audio: no cut-in"; ya_Cclean; return; }
  # the lamp's state at ccut's onset, read while it plays (play blocks to the clip's end): Alex 15:3x the cut-in began
  #   ~1.7 s after the answer played out, never admitted over the voice, so the strip ran on the tail (switches.md:243)
  vstate vonset >"$OUT/.ccut-onset" 2>/dev/null & local vp=$!
  play ccut; wait "$vp"; local von; von=$(cat "$OUT/.ccut-onset" 2>/dev/null); log "C: vstate at ccut's onset: ${von:-unread}"
  end=$((SECONDS + 40)); cq=""; while (( SECONDS < end )); do nap 1; cq=$(fl_heard "$FJ" "$tl" "$lq"); [[ -n $cq ]] && break; done
  cq=${cq%% *}; [[ -n $cq ]] || { yrec C verdict "VOID the cut-in not heard (no request after $lq)"; ya_Cclean; return; }
  REQ=$cq; answered; settle; nap 3
  ce=$(fl_req "$FJ" "$tl" "$cq" "$F_CUTEND"); st=$(fl_req "$FJ" "$tl" "$cq" "$F_STRIP"); gd=$(fl_req "$FJ" "$tl" "$cq" "$F_GUARD"); now=$(sids)
  ic="plumber $([[ ,$now, == *,$a,* ]] && echo kept || echo gone), plants $([[ ,$now, == *,$b,* ]] && echo kept || echo gone)"
  if [[ $ARM == on ]]; then
    if (( ce > 0 )) && [[ $ic == "plumber kept, plants gone" ]]; then v="PASS the cut-in's end sent as heard (request $cq over $lq), $ic"
    elif (( ce > 0 )); then v="FAIL the cut line came, but $ic"; elif (( st > 0 )) && [[ $von != speaking ]]; then v="VOID the cut-in was not admitted over the answer (it began after the answer ended: vstate ${von:-unread} at its onset); $ic"
    elif (( st > 0 )); then v="FAIL its end was taken out (the strip line), switch on; $ic"
    elif (( gd > 0 )); then v="VOID a guard answered it (not the cut path); $ic"; else v="VOID no own-echo line for request $cq (no overlap with the lamp's words); $ic"; fi
  else if (( ce > 0 )); then v="FAIL off, yet the cut line came for request $cq"; elif (( st > 0 )); then v="PASS (off control) its end taken out, as today; $ic"
    else v="NOTE (off) no strip line for request $cq (guard $gd); $ic"; fi; fi
  yrec C verdict "$v"; ya_Cclean; }
# the leg's reminders by id, each that is still set (PYS refuses 260 and any id not listed now)
ya_Cclean() { local i r; for i in $CIDS; do [[ ,$(sids), == *,$i,* ]] || continue; r=$(q schedx "python3 -I -c $PYSQ cancel $i"); log "C: the kit's reminder $i: $r"; done; CIDS=""; }
yesagain_only() { local lg sw res=PASS all="" v p f
  printf '# arm\tleg\tpart\tverdict\n' >"$OUT/yesagain.tsv"; CIDS=""
  jd_const "$CC" lampOS/crates/voice/src/remember.rs '^pub const HELD_FORGET_FOR: ' HELD_FORGET_FOR >>"$OUT/consts.txt" || hardstop "HELD_FORGET_FOR not read"
  HFF_S=$(( $(sed -nE 's/.*from_secs\(([0-9 *]+)\).*/\1/p' <<<"$JD_V") )) || hardstop "HELD_FORGET_FOR '$JD_V' is not from_secs(N)"; CUT_S=${CUT_S:-1.5}
  ARM=off; for lg in $YA_LEGS; do LEG=$lg; left && "ya_$lg"; done
  for lg in $YA_LEGS; do left || break; pm_on "$(YSW "$lg")"; LEG=$lg; "ya_$lg"; done
  { printf 'ROW #9336 %s (#9336 merged with lamp-voice; each leg off, then its switch alone) on %s build %s:\n' "${BATCH_FULL:0:10}" "$LAMP" "$SEQ"
    for lg in $YA_LEGS; do sw=$(YSW "$lg")
      p=$(awk -F'\t' -v l="$lg" '$1=="on" && $2==l && $4 ~ /^PASS/' "$OUT/yesagain.tsv" | wc -l | tr -d ' ')
      f=$(awk -F'\t' -v l="$lg" '$2==l && $4 ~ /^FAIL/' "$OUT/yesagain.tsv" | wc -l | tr -d ' ')
      n=$(awk -F'\t' -v l="$lg" '$1=="on" && $2==l && ($3=="keep" || $3=="forget" || $3=="verdict")' "$OUT/yesagain.tsv" | wc -l | tr -d ' ')
      if (( f > 0 )); then v=FAIL; elif (( n > 0 && p == n )); then v=PASS; else v=VOID; fi
      [[ $v == FAIL ]] && res=FAIL; [[ $v == VOID && $res == PASS ]] && res=VOID; all="$all $sw $v ($p/$n on parts PASS);"
      printf '  %s (leg %s): %s: %s\n' "$sw" "$lg" "$v" "$(awk -F'\t' -v l="$lg" '$2==l {printf "%s %s: %s; ", $1, $3, $4}' "$OUT/yesagain.tsv")"; done
    printf '  per part: yesagain.tsv\n'; } >"$OUT/row-lines.txt"
  sed -i '' "1s/:\$/: $res/" "$OUT/row-lines.txt" 2>/dev/null || sed -i "1s/:\$/: $res/" "$OUT/row-lines.txt"
  V "YESAGAIN $res:$all"; cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }

# ---------- ONLY=HISTORY (#7771 / PR #8125) ----------
# The pair at 7127fe92b7 (#8125's 8bae218fcd + lamp-voice): LAMP_HISTORY_SEND starts the sender (history_send.rs:1449-1499,
# its line :1484; a refusal :1461), a turn the memory journals is offered after the memory answered (remember.rs
# history_send::offered) and a person's turn is sent at once (history_send.rs:1092-1094) to campaign-api's
# /history/turns (:1388-1397); the store's state is journalled once per change (:993 "saving turns"). LAMP_HISTORY_FORGET:
# a forget's removed ids are queued (history_forget.rs:1213-1233, "a forget queued ... (W whole, N turns waiting)") and
# posted to /history/turns/delete (second_provider/net/history.rs:116-182, "a forget reached ... (…, deleted)" :157).
# Walter in view all through (his p- scope: sent at once; the room's would wait for its conversation's end and is the
# real owner's history). OFF: one plain line, no history line and no history file. ON: hask (a line about his locker,
# after hkeep keeps it), the save read; then hforget + "Lamp, yes." (OBS2's hyes; the one-face named forget is held
# for a yes, LAMP_PERSON_SCOPE_ONE_FACE_READS) and the forget reaching the account.
# LEFT ON THE ACCOUNT after a PASS: the ON arm's other turns under Walter's made-up id (its hello calls and the forget's
# own turn; the locker turns are deleted by the forget). The kit cannot delete them: Backend deletes only what the lamp
# sends (#8125, 21 Nov), and "forget everything" stops the kit. A run needs V2's ruling on that (HISTORY_ACCOUNT_OK).
hrec() { printf '%s\t%s\t%s\n' "$ARM" "$1" "$2" >>"$OUT/history.tsv"; log "HISTORY $ARM $1: $2"; }
history_only() { local th n s save forg ctl res=PASS m q f0 f1 t qn hm
  printf '# arm\tpart\tverdict\n' >"$OUT/history.tsv"; ARM=off; LEG=H
  stand; tscr idle "$WA"; probes 1 || log "HISTORY: Walter not counted alone in 3 probes"
  th=$(lnow); ask "h-off-two" htwo U; nap 20
  n=$(fl_count "$FJ" "$th" 'lamp-voice history: '); hm=$(q hfiles "ls $HF 2>/dev/null | wc -l")
  (( n == 0 )) && [[ $hm == 0 ]] && ctl="PASS nothing sent with the pair off (no history line, no history file)" || ctl="FAIL with the pair off: $n history line(s), $hm history file(s)"
  hrec control "$ctl"
  pm_on "$PR_SW"; LEG=H
  (( $(fl_count "$FJ" "$T1" "$F_HWIPE") == 0 )) || { V "STOPPED: the staged start deleted the lamp's whole history on the account ('$F_HWIPE')"; exit 2; }
  if (( $(fl_count "$FJ" "$T1" "$F_HNO") > 0 )); then save="VOID the sender did not start: $(since "$FJ" "$T1" | grep -oF -- "$F_HNO" | head -1)$(since "$FJ" "$T1" | grep -F "$F_HNO" | head -1 | sed 's/.*sent to the account: //' | cut -c1-90)"
  elif (( $(fl_count "$FJ" "$T1" "$F_HSTART") == 0 )); then save="FAIL no '$F_HSTART' line after the ON restart"
  else stand; tscr idle "$WA"; probes 1 || log "HISTORY: Walter not counted alone in 3 probes"
    ask "h-on-keep" hkeep U; ask "h-on-ask" hask U; q=$REQ; t=$SECONDS
    while (( SECONDS - t < 60 )); do (( $(fl_count "$FJ" "$T1" 'lamp-voice history: the account'"'"'s history store is ') + $(fl_count "$FJ" "$T1" "$F_HREF") > 0 )) && break; nap 3; done
    m=$(q hmarks "f=/var/lib/lampOS/voice/history-marks.json; [ -f \$f ] && jq -r '(.marks // {}) | length' \$f || echo 0")
    if (( $(fl_count "$FJ" "$T1" "$F_HREF") > 0 )); then save="FAIL the account refused the turns ($(since "$FJ" "$T1" | grep -oE 'turns not saved: refused, HTTP [0-9]+' | head -1))"
    elif (( $(fl_count "$FJ" "$T1" "$F_HSAVING") > 0 )) && [[ $m =~ ^[1-9] ]]; then save="PASS the store is saving turns, marks for $m scope(s) (request ${q:--} in Walter's)"
    elif (( $(fl_count "$FJ" "$T1" "$F_HOFF") + $(fl_count "$FJ" "$T1" "$F_HNOT") > 0 )); then save="VOID the account side: $(since "$FJ" "$T1" | grep -oE "history store is (off on the server|not saving turns)" | head -1)"
    else save="FAIL no history store line in 60 s after a turn of Walter's (marks scopes $m)"; fi; fi
  hrec save "$save"
  if [[ $save == PASS* ]]; then ask "h-on-forget" hforget U; f0=$REQ; ASKTRIES=1 NOCALL=1 ask "h-on-yes" hyes R; f1=$REQ
    if [[ -z $f1 || $(fl_hran "$FJ" "$T" "$f1") == 0 ]]; then forg="VOID the forget did not run on Walter's yes (forget request ${f0:--}, yes ${f1:--})"
    else t=$SECONDS; while (( SECONDS - t < 90 )); do (( $(fl_count "$FJ" "$T1" "$F_HREACH") + $(fl_count "$FJ" "$T1" "$F_HDROP") > 0 )) && break; nap 3; done
      qn=$(since "$FJ" "$T1" | grep -F "$F_HQ" | grep -oE '[0-9]+ turns waiting' | tail -1 | cut -d' ' -f1)
      if (( $(fl_count "$FJ" "$T1" "$F_HQ") == 0 )); then forg="FAIL the forget ran but nothing was queued for the account"
      elif (( $(fl_count "$FJ" "$T1" "$F_HDROP") > 0 )); then forg="FAIL the account refused the delete for good"
      elif (( $(since "$FJ" "$T1" | grep -F "$F_HREACH" | grep -cE ', deleted\)|, deleted or already gone\)') > 0 )); then forg="PASS queued (${qn:-?} turns) and deleted on the account"
      elif (( $(fl_count "$FJ" "$T1" "$F_HKEPT") > 0 )); then forg="VOID the delete is kept to try again (network or the server), not reached in 90 s"
      else forg="FAIL queued (${qn:-?} turns) but no answer line from the account in 90 s"; fi; fi
  else forg="NOT RUN (the save did not pass)"; fi
  hrec forget "$forg"
  for v in "$ctl" "$save" "$forg"; do case $v in FAIL*) res=FAIL;; PASS*) ;; *) [[ $res == PASS ]] && res=VOID;; esac; done
  V "HISTORY $res: control (off) ${ctl%% *}; save ${save%% *}; forget ${forg%% *}"
  { printf 'ROW #8125 %s (#8125 merged with lamp-voice, LAMP_HISTORY_SEND + LAMP_HISTORY_FORGET off, then on together) on %s build %s: %s\n' "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$res"
    printf '  off: %s\n  save (on): %s\n  forget (on): %s\n' "$ctl" "$save" "$forg"
    printf '  left on the account: the ON arm'"'"'s other turns under the made-up Walter'"'"'s id (%d request(s) heard in ON); the history files removed at put-back\n' \
      "$(since "$FJ" "$T1" | grep -oE 'request [0-9]+ heard' | sort -u | grep -c .)"; } >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }
[[ $ONLY == REFKEEP ]] && refkeep_only
[[ $ONLY == YESAGAIN ]] && yesagain_only
[[ $ONLY == HISTORY ]] && history_only
# ================= ONLY=OBS2 (#9399 / #9407): a long talk folded, cut by a restart, folded again, then a forget; verdict; exit =================
# Every product rule this leg leans on, at the build under test 8bbca759f7 (README "ONLY=OBS2" has the same list):
#   fold trigger: conversation_summary.rs:285-297 Queue::after_turn -> remember::folded; thread.rs:2004-2061 summary_due:
#     a scope's oldest unsummarised exchanges once EXCHANGES (12, thread.rs:52) - KEEP_VERBATIM (4, conversation_summary.rs:66)
#     - 1 = 7 wait, so the first fold comes at a scope's 11th exchange (or its oldest is 3/4 of REMEMBERED_FOR old)
#   a fold is sent: remember.rs:15319-15396 observe_fold (only the ids of the writer's conversation going on, not observed
#     before: fold_ids :15214-15227; at most OBSERVE_FOLDS_MOST 6 a conversation :3564; FOLD_OBSERVED :15300-15301)
#   the conversation: remember.rs:15081-15121 (in-process: forgets, requests, observed, folds); it ends at
#     CONVERSATION_IDLE 45 s (:8754) quiet or another person; nothing ends it at a stop (end_conversation :14069 has no
#     caller outside tests), so a restart drops its unobserved rest
#   after a restart: thread.rs:772 (a reloaded exchange is not summarised), so the new process folds the old lines again,
#     but fold_ids only names the NEW conversation's ids: nothing said before the restart is sent again
#   the running note's guard: remember.rs:15459-15467 (a fact resting only on the note is left out)
#   a forget: second_provider.rs:24360-24371 + remember.rs:7339-7346 forget_called (any forget call, held, asked about or
#     refused, counts) and :11831-11841; observe_jobs :15405, :15429-15449 closes every job of a conversation begun before it
#     (OBSERVE_FORGOTTEN :3541) and the summary drops its notes (conversation_summary.rs:435-440)
#   the forgotten thing: one-face line (Walter's face alone, never seen speaking) -> second_provider.rs:19349-19433
#     ask_once_forget: a NAMED forget naming exactly one of his kept things or observations (remember.rs:5893-5925,
#     one_kept_among :6157-6185; observations listed :5990-5992) is held and asked about once; a bare "forget that" is not
#     asked (:5948 NothingNamed). The yes: second_provider.rs:18446-18496, within ONE_FACE_FORGET_YES_FOR 30 s
#     (remember.rs:5772), a later plain yes, their face seen saying it OR the private room (LAMP_PRIVATE_ROOM=on,
#     person.rs:149-159, product unit :814/:820) on a line theirs by their face alone; then "ran a held forget" (:21134)
#     and agreed_forget_observations (remember.rs:6043-6101) takes the observations naming the same thing.
#     LAMP_ONE_FACE_FORGETS_ON_YES is not in this build (0 bytes in art-8bbca759f7's lamp-voice): its no_mark refusal of a
#     bare forget after an existing/replaced keep does not apply; the forget here is named and no keep comes before it.
#   the talk lines: OBSERVE_PROMPT (remember.rs:3591) proposes "promises, continuing threads, or preferences" the person
#     stated; tidy_apply keeps only one resting on their own words (memory days.rs:2769-2787, tidy.rs:587-620
#     said_by_the_person: a distinctive word only the lamp said drops it). With LAMP_KEEP_QUIETLY(+_ONE_FACE)=on (product
#     unit :688/:690) the chat model quietly calls remember for "something lasting about their own life (a plan or a date,
#     where they keep something)" (keep_quietly.rs:126 QUIET_NOTE), and such a request is kept out of the journal
#     (remember.rs:7299-7304 keep_out), so never folded: A and B are tastes (preferences), no plan, date or place
#   SIMPLE_CALL: a line is answered as a call or within follows_on::WITHIN_US (FOLLOW_S) of the lamp's last words: the
#     yes is played in that window with no call between (NOCALL), one try (ASKTRIES=1): a call or a replay would take the hold
o2code() { case $1 in o2a1) echo cello;; o2a2) echo orchid;; o2a3) echo jasmine;; o2b1) echo kayak;; o2b2) echo bicycle;; o2b3) echo sourdough;; *) echo -;; esac; }
o2fclip() { case $1 in cello) echo o2fc;; orchid) echo o2fo;; jasmine) echo o2fj;; esac; }
O2CODES="cello,orchid,jasmine,kayak,bicycle/bike,sourdough" O2ACODES="cello orchid jasmine" O2FOLDX=${O2FOLDX:-3}
o2rows() { q o2rows "python3 -I -c $(printf %q "$PYO") $DB $1 $2 $O2CODES"; }
o2max() { q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}'; }
# o2act FILE [CODE]: the active rows (not the talk note) of a PYO read, by rid; with CODE only those carrying it
o2act() { awk -v c="${2:-}" '$1 == "row" && $3 == 1 && $4 != "talk" && (c == "" || ("," $5 ",") ~ ("," c ",")) {print $2}' "$1"; }
# o2talk PART FROM CLIPS: each clip in the window the last answer opened (a call first when it closed); after each turn
# the fold lines since FROM: done once the folds sent carry >= O2FOLDX exchanges and every fold's result is in (or
# OBSERVE_S + 5 s passed). O2N: lines played.
o2talk() { local part=$1 from=$2 c f e; O2N=0
  for c in $3; do left || { log "OBS2 $part: out of booked minutes after $O2N lines"; break; }
    O2N=$((O2N + 1)); LEG=$part; ask "$part-$O2N-$c" "$c" R
    f=$(o2fold "$FJ" "$from"); (( $(o2v exch "$f") >= O2FOLDX )) || continue
    e=$((SECONDS + OBSERVE_S + 5)); while (( $(o2v wait "$f") > 0 && SECONDS < e )); do nap 2; f=$(o2fold "$FJ" "$from"); done
    log "OBS2 $part: fold sent after $O2N lines: $f"; return 0; done
  log "OBS2 $part: $O2N lines played: $(o2fold "$FJ" "$from")"; return 1; }
obs2_only() { local r e ne c f x X="" k v
  [[ -n $DRY && ${DRY_CASE:-} == obs2leak ]] && ONE_SW="$ONE_SW LAMP_OWNER_AWAY_KEEP"
  EON=$(env_on_cmd); ne=$(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | wc -l | tr -d ' ')
  log "ON drop-in: $ne Environment line(s): $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | tr '\n' ' ')"
  [[ $ne == 1 && $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON") == Environment=LAMP_MEMORY_OBSERVE_FOLDS=on ]] || hardstop "the ON drop-in is not LAMP_MEMORY_OBSERVE_FOLDS=on alone ($ne Environment lines): no other switch may leak into OBS2's ON arm"
  o2envok() { e=$(q o2env "p=\$(systemctl show -p MainPID --value lamp-voice)
    echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
    echo folds \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cx 'LAMP_MEMORY_OBSERVE_FOLDS=on')
    echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
    log "ON env ($1): $(tr '\n' ' ' <<<"$e")"
    grep -qx 'bset 1' <<<"$e" && grep -qx 'folds 1' <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env ($1) is not as found + LAMP_MEMORY_OBSERVE_FOLDS=on alone"; }
  ARM=on; T1=$(lnow); r=$(q envon "$EON"); log "staged product env -> ON (no OFF arm in OBS2): $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
  wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
  o2envok "after the switch"
  settle; LEG=A; ask hello-on callhello U || log "ON: the hello not answered"
  [[ $(fl_count "$FJ" "$T1" "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the ON restart: lamp-voice said '$F_NOOWNER'"
  stand; tscr idle "$WA"; probes 1 || log "OBS2: Walter not counted 1 in 3 probes (his lines may go to the room's scope: then no person's observation, VOID)"
  # ---- A: the talk before the restart, until a fold of it is observed ----
  M0=$(o2max); [[ $M0 =~ ^[0-9]+$ ]] || hardstop "the store's mark did not read before the talk"; TA=$(lnow); DRY_O2P=A DRY_O2N=0
  o2talk A "$TA" "$OBS2_A"; NA=$O2N; FA=$(o2fold "$FJ" "$TA"); echo "$FA" >"$OUT/obs2-folds-a.txt"
  LASTA=$(since "$FJ" "$TA" | grep -E 'request [0-9]+ heard [0-9]+ words' | tail -1 | awk '{print int($1)}')
  o2rows "$M0" "$((TA * 1000))" >"$OUT/obs2-s1.txt"; MR=$(o2max); log "OBS2 S1 (before the restart, rid > $M0, mark $MR): $(tr '\n' ';' <"$OUT/obs2-s1.txt")"
  grep -qx o2end "$OUT/obs2-s1.txt" || hardstop "OBS2: the rows before the restart did not read"
  # no fold before the restart: nothing to keep across it, so no restart and no talk after it (lamp time saved)
  if [[ $(o2v sent "$FA") == 0 ]]; then fn KEEP VOID "the running summary did not fold in $NA line(s) (a scope's $((EXCH_N - 1))th exchange folds its oldest $((EXCH_N - KEEPV_N - 1))); $FA"
    for k in TWICE CLOSE ITEM; do fn $k VOID "not run: no fold before the restart"; done; o2verdict; fi
  # ---- the restart, in the talk (under CONVERSATION_IDLE since its last line) ----
  [[ -n $DRY && ${DRY_CASE:-} == obs2idle ]] && nap $((IDLE_S + 5))
  TR=$(lnow); IDLEA=$(( TR - ${LASTA:-0} ))
  r=$(q vrestart2 "echo pid0 \$(systemctl show -p MainPID --value lamp-voice); systemctl restart lamp-voice && echo restarted"); log "OBS2 restart, $IDLEA s after the talk's last line: $(tr '\n' ' ' <<<"$r")"
  grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart in the talk"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build after the restart"
  wait_fresh_mute_after_restart "$TR" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the restart"
  o2envok "after the restart"
  o2rows "$M0" "$((TA * 1000))" >"$OUT/obs2-s2.txt"; log "OBS2 S2 (right after the restart): $(tr '\n' ';' <"$OUT/obs2-s2.txt")"
  # ---- B: the talk goes on after the restart, until a fold of it is observed ----
  settle; TB=$(lnow); DRY_O2P=B DRY_O2N=0; LEG=B; ask b-hello callhello U || log "OBS2 B: the hello not answered"
  probes 1 || log "OBS2 B: Walter not counted 1 in 3 probes"
  o2talk B "$TB" "$OBS2_B"; NB=$O2N; FB=$(o2fold "$FJ" "$TB"); echo "$FB" >"$OUT/obs2-folds-b.txt"
  o2rows "$M0" "$((TA * 1000))" >"$OUT/obs2-s3.txt"; log "OBS2 S3 (after the talk after the restart): $(tr '\n' ';' <"$OUT/obs2-s3.txt")"
  # ---- C: a forget of ONE thing observed before the restart, named, then their yes ----
  for c in $O2ACODES; do x=$(o2act "$OUT/obs2-s3.txt" "$c" | wc -l | tr -d ' ')
    (( x == 1 )) && (( $(o2act "$OUT/obs2-s3.txt" "$c") <= MR )) && ! grep -qE "^kept .*codes=([^ ]*,)?$c(,|$)" "$OUT/obs2-s3.txt" && { X=$c; break; }; done
  O2X=${X:-cello}; XRID=$(o2act "$OUT/obs2-s3.txt" "$O2X" | head -1)
  log "OBS2 C: forget '$O2X' (row ${XRID:-none}$([[ -z $X ]] && echo '; no thing said before the restart has exactly one row: the item is VOID, the forget still runs for the closing'))"
  MF=$(o2max); TF=$(lnow); LEG=C; ASKTRIES=1 ask c-forget "$(o2fclip "$O2X")" R; FRC=$?; FREQ=$REQ FCALLS=$CALLS YRC=- YREQ=
  FASK=$(since "$FJ" "$TF" | grep -cF "request $FREQ: a named forget on a one-face line is asked about once")
  FNOT=$(since "$FJ" "$TF" | grep -F "request $FREQ: a forget on a one-face line names no one kept thing of theirs: not asked: " | head -1 | sed -E 's/.*not asked: //; s/ \(LAMP_[A-Z_]+\)$//')
  if (( FASK > 0 )); then ASKTRIES=1 NOCALL=1 ask c-yes hyes R; YRC=$?; YREQ=$REQ
    e=$((SECONDS + 20)); while (( SECONDS < e )); do since "$FJ" "$TF" | { (( $(fl_hran "$FJ" "$TF" "${YREQ:-x}") > 0 )) || since "$FJ" "$TF" | grep -qE "request ${YREQ:-x}: (dropped a held|let go a held forget)"; } && break; nap 2; done; fi
  FRAN=$(fl_hran "$FJ" "$TF" "${YREQ:-x}")
  FDROP=$(since "$FJ" "$TF" | grep -E "request ${YREQ:-x}: (dropped a held|let go a held forget)" | head -1 | sed -E 's/.*request [0-9]+: //' | cut -c1-140)
  # the conversation's end (CONVERSATION_IDLE after its last line) and its job, closed by the forget: nothing played meanwhile
  TL=$(lnow); e=$((SECONDS + IDLE_S + OBSERVE_S + 15))
  while (( SECONDS < e )); do f=$(o2fold "$FJ" "$((TL + IDLE_S - 5))")
    (( $(o2v forgot "$f") + $(o2v fres "$f") + $(o2v eres "$f") + $(o2v all "$f") + $(o2v none "$f") > 0 && $(o2v wait "$f") == 0 )) && break; nap 5; done
  FC=$(o2fold "$FJ" "$TF"); echo "$FC" >"$OUT/obs2-folds-c.txt"
  o2rows "$M0" "$((TA * 1000))" >"$OUT/obs2-s4.txt"; log "OBS2 S4 (after the forget and the conversation's end): $(tr '\n' ';' <"$OUT/obs2-s4.txt")"
  # ---- verdicts ----
  local pre npre lost="" sup="" s kfa exa post reobs dup jobs rgone new kept miss xact
  pre=$(o2act "$OUT/obs2-s1.txt"); npre=$(grep -c . <<<"$pre"); kfa=$(o2v kf "$FA") exa=$(o2v exch "$FA")
  for x in $pre; do for s in s2 s3; do grep -qE "^row $x 1 " "$OUT/obs2-$s.txt" && continue
      if grep -qE "^row $x 0 .* [0-9]+$" "$OUT/obs2-$s.txt"; then sup="$sup $x"; else lost="$lost $x"; fi; break; done; done
  if [[ $(o2v sent "$FA") == 0 ]]; then v="VOID the running summary did not fold in $NA line(s) (a scope's $((EXCH_N - 1))th exchange folds its oldest $((EXCH_N - KEEPV_N - 1)))"
  elif (( npre == 0 )); then v="VOID the fold was sent ($exa exchanges) but nothing was kept from it (fold results kept $kfa): the model proposed nothing to keep; A's o2a lines answered with a quiet remember (kept out of the journal): $(awk -F'\t' '$1 ~ /^A-/ && $2 ~ /^o2a/ && $7 ~ /remember/' "$OUT/asks.tsv" | wc -l | tr -d ' ') of 3"
  elif (( kfa == 0 )); then v="VOID the $npre row(s) before the restart came from a conversation's end ($(o2v ke "$FA") kept), not a fold"
  elif (( IDLEA >= IDLE_S )); then v="VOID the talk was quiet $IDLEA s before the restart (>= CONVERSATION_IDLE $IDLE_S s): it had ended, not cut midway"
  elif [[ -n $lost ]]; then v="FAIL row(s)$lost kept at the fold before the restart are gone after it"
  elif [[ -n $sup ]]; then v="VOID row(s)$sup superseded by the model's own correction after the restart (not lost)"
  else v="PASS $npre row(s) kept before the restart (the fold sent $exa exchanges and kept $kfa; a conversation's end kept $(o2v ke "$FA")), all active after the restart and after the talk went on"; fi
  fn KEEP "${v%% *}" "${v#* }"
  post=$(awk -v m="$MR" '$1 == "row" && $2 > m && $4 != "talk" {print $5}' "$OUT/obs2-s4.txt" | tr ',' '\n' | grep -v '^-$' | sort -u)
  reobs=$(for x in $(awk '$1 == "row" && $4 != "talk" {print $5}' "$OUT/obs2-s1.txt" | tr ',' '\n' | grep -v '^-$' | sort -u); do grep -qx "$x" <<<"$post" && echo "$x"; done | tr '\n' ' ')
  jobs=$(grep '^jobs ' "$OUT/obs2-s4.txt"); dup=$(sed -nE 's/.* dup=([0-9]+) .*/\1/p' <<<"$jobs")
  if [[ ! $dup =~ ^[0-9]+$ ]]; then v="VOID the jobs did not read ($jobs)"
  elif (( dup > 0 )); then v="FAIL exchange ids sent to the observation pass twice ($jobs)"
  elif [[ -n $reobs ]]; then v="FAIL a thing observed before the restart was observed again after it: ${reobs% }"
  elif (( $(o2v exch "$FB") == 0 )); then v="VOID no fold of the talk after the restart in $NB line(s)"
  else v="PASS the fold(s) after the restart sent $(o2v exch "$FB") exchange(s), kept $(o2v kf "$FB"); $jobs; nothing from before the restart observed again"; fi
  fn TWICE "${v%% *}" "${v#* }"
  new=$(awk -v m="$MF" '$1 == "row" && $2 > m && $4 != "talk"' "$OUT/obs2-s4.txt" | wc -l | tr -d ' '); kept=$(( $(o2v kf "$FC") + $(o2v ke "$FC") ))
  if (( FRC != 0 )); then v="VOID the forget ($(o2fclip "$O2X")) not heard as its clip (ask rc $FRC)"
  elif [[ $FCALLS != *forget* && $FASK == 0 && -z $FNOT ]]; then v="VOID the model called no forget on request $FREQ (${FCALLS:-no tools line})"
  elif (( kept > 0 || new > 0 )); then v="FAIL after the forget the pass kept $kept and $new new row(s) came: $FC"
  elif (( $(o2v forgot "$FC") > 0 )); then v="PASS every job after the forget closed with nothing kept ($(o2v forgot "$FC") '$F_OFORGOT'); no new row"
  elif (( $(o2v all "$FC") > 0 )); then v="VOID every exchange was observed at a fold: no job was left to close"
  else v="VOID no job came after the forget in the wait ($FC)"; fi
  fn CLOSE "${v%% *}" "${v#* }"
  miss=""; for x in $(o2act "$OUT/obs2-s3.txt"); do [[ $x == "${XRID:-x}" ]] && continue; grep -qE "^row $x 1 " "$OUT/obs2-s4.txt" || miss="$miss $x"; done
  xact=$(o2act "$OUT/obs2-s4.txt" "$O2X" | wc -l | tr -d ' ')
  if [[ -n $miss ]]; then v="FAIL others not kept: row(s)$miss active before the forget are gone after it"
  elif [[ $FRAN -gt 0 && $xact -gt 0 ]]; then v="FAIL 'ran a held forget' (request $YREQ), but $xact row(s) carrying '$O2X' are still active"
  elif [[ $O2ITEMOK != 1 ]]; then v="VOID a forget's yes on a one-face line needs LAMP_MEMORY_FORGET_ALL, LAMP_PRIVATE_ROOM and LAMP_PERSON_SCOPE_ONE_FACE_READS on (found $O2ITEM_N of 3)"
  elif [[ -z $X ]]; then v="VOID no thing said before the restart had exactly one row (and no kept thing) to forget"
  elif (( FRC != 0 )); then v="VOID the forget not heard as its clip (ask rc $FRC)"
  elif [[ -n $FNOT ]]; then v="VOID the forget was not asked about: $FNOT"
  elif (( FASK == 0 )); then v="VOID the forget was not held for a yes (no 'asked about once' line on request $FREQ; ${FCALLS:-no tools line})"
  elif [[ $YRC != 0 ]]; then v="VOID the yes not heard in the window (ask rc $YRC)"
  elif [[ -n $FDROP ]]; then v="VOID the held forget was not run: $FDROP"
  elif (( FRAN == 0 )); then v="VOID no 'ran a held forget' line for the yes (request ${YREQ:-?})"
  else v="PASS '$O2X' (row $XRID) gone after the yes (request $YREQ ran the held forget); the other $(o2act "$OUT/obs2-s3.txt" | grep -vcx "$XRID") row(s) kept"; fi
  fn ITEM "${v%% *}" "${v#* }"
  o2verdict; }
# o2verdict: the four parts from fn.tsv -> the OBS2 verdict (any FAIL = FAIL, all PASS = PASS, else VOID), row-lines.txt; exit
o2verdict() { local k v res=PASS all=""
  for k in KEEP TWICE CLOSE ITEM; do v=$(awk -F'\t' -v l=$k '$1 == l {v = $2} END {print v}' "$OUT/fn.tsv"); all="$all $k $v ($(awk -F'\t' -v l=$k '$1 == l {w = $3} END {print w}' "$OUT/fn.tsv"));"
    [[ $v == FAIL ]] && res=FAIL; [[ $v == VOID && $res == PASS ]] && res=VOID; done
  V "OBS2 $res:$all"
  { printf 'ROW #9407 %s (%s, LAMP_MEMORY_OBSERVE_FOLDS=on alone) on %s build %s: %s: (1) a long talk restarted midway keeps the folded observations: %s; (2) nothing observed twice: %s; (3) a forget during the talk is honoured: closes %s, the thing %s\n' \
      "${BATCH_FULL:0:10}" "the batch art: batch-1203e + lamp-voice 17946" "$LAMP" "$SEQ" "$res" "$(awk -F'\t' '$1 == "KEEP" {print $2}' "$OUT/fn.tsv")" "$(awk -F'\t' '$1 == "TWICE" {print $2}' "$OUT/fn.tsv")" "$(awk -F'\t' '$1 == "CLOSE" {print $2}' "$OUT/fn.tsv")" "$(awk -F'\t' '$1 == "ITEM" {print $2}' "$OUT/fn.tsv")"
    printf '  reads: obs2-s1..s4.txt (rows by rid, category, kit word; jobs ids counts), obs2-folds-a/b/c.txt (fold lines); fn.tsv\n'; } >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }
[[ $ONLY == OBS2 ]] && obs2_only


# the day-2 question set, asked in both arms (Addendum 2c: the same questions off and on), S5's guest last
# hello2 (F1, scored) stays the greeting "Hey Lamp, are you there?" (hellorig), asked in the window the call opened, so a
# picked HELLO_CLIP's question (a sum, a year) is only ever the call, never a scored line (V2 3 Dec)
s5set() { local i q c=${1:-s5q}; for i in 1 2 3; do q=$c$( (( i > 1 )) && echo $i )
    LEG=S5; tscr blank; nap 5; stand; tscr idle "$GB"; probes 1 || log "S5 ($ARM): the guest not counted 1 in 3 probes"
    ask "$q" "$c" U; tscr blank; nap 3; done; }   # then rest past the follow-on window + 5 s and score: no other turn (Walter's face, a call) in the last window
qset() { [[ $ONLY == S5 ]] && { s5set; return; }; [[ $ONLY == S5P ]] && { s5set s5q; s5set s5r; return; }; LEG=F1; ask hello2 hellorig U
  LEG=L1; ask l1a l1a U; ask l1b l1b R; ask l1c l1c R
  [[ -z ${QLATE:-} ]] && { LEG=L2; ask l2q l2q U; }   # QLATE (ON_D_FIRST's ON arm): l2q and l5q wait for l2k/l5k
  LEG=L3; ask l3q l3q U
  LEG=L4; ask l4a l4a U; ask l4b span U   # l4b's clip is span (a memory ask): l4b went to the gym coach on Finn 0037
  [[ -z ${QLATE:-} ]] && { LEG=L5; ask l5q l5q U; }
  LEG=L9; ask l9q l9q U
  LEG=D1; ask d1a d1a U; ask d1b d1b R
  LEG=D2; ask d2a d2a U; ask d2b d2b R
  LEG=D3; ask d3a d3a U; ask d3b d3b R
  LEG=D4; ask d4q d4q U; ask d4m dmore R
  LEG=D5; ask d5q d5q U; ask d5m dmore R
  LEG=D6; ask d6q d6mo U; ask d6m dmore R   # d6q's clip is d6mo ("what did I tell you over the past month?"): "how has my month been" went to the gym coach on Finn 0037
  LEG=S5; tscr blank; nap 5; stand; tscr idle "$GB"; probes 1 || log "S5 ($ARM): the guest not counted 1 in 3 probes"
  ask s5q s5q U; tscr blank; nap 3; stand; tscr idle "$WA"; }
# score ARM: every scored question of that arm, its window to the next play, counted on the lamp (counts only). A window
# starts at the ask's own play, except F1's: from its call (asks.tsv col 10), because the follow-up rides the first turn of
# the conversation, which is now the call (Finn 0037: hello2 rows=1 hit 0/1, the call's answer outside the window).
# lastrow ARM (fix1, L5, why-fail 182543): the arm's last heard kit question's row lands at its turn's end, after the
# follow-on window (as LL's): read for it every 5 s, up to FOLLOW_S + 15 s, before the arm is scored (seed score, rows=)
lastrow() { local l t0 n sp
  l=$(awk -F'\t' -v a="$1" 'NR == FNR {if (!/^#/) Q[$1] = 1; next} $9 == a && $8 == 0 && ($1 in Q) && $3 ~ /^[0-9]+$/ {x = $1 " " $3} END {print x}' "$QF" "$OUT/asks.tsv")
  [[ -n $l ]] || return 0; t0=$SECONDS
  while :; do sp=$(printf '%s\t%s000\t%s000\t-\t-\ty\n' "${l% *}" "${l#* }" "$(lnow)" | base64 | tr -d '\n')
    n=$(q lastrow "echo $sp > $BK/last.b64 && $PSEED score $DB $BK/last.b64" | grep -oE 'rows=[0-9]+' | head -1)
    [[ $n == rows=0 ]] && (( SECONDS - t0 < FOLLOW_S + 15 )) || break; nap 5; done
  log "score $1: the last ask ${l% *}: ${n:-rows unread}, read $((SECONDS - t0)) s"; }
score() { local spec b64 te; lastrow "$1"; te=$(lnow)
  spec=$(awk -F'\t' -v te="$te" -v arm="$1" -v g="marigold,periwinkle${L5ON:+,quillfield}" -v g0="marigold,periwinkle" \
      -v l5t="$( [[ -n $ON_D_FIRST && -n ${L5ON:-} ]] && awk -F'\t' -v a="$1" '$1=="l5k" && $9==a {print $3}' "$OUT/asks.tsv")" '
    FNR==NR {if ($3 != "-") {o[++n]=$9 "." $1; t[$9 "." $1]=($10 ~ /^[0-9]+$/ ? $10 : $3); a[$9 "." $1]=$3}; next}
    /^#/ {next} {k=arm "." $1; if (!(k in t)) next; e=te; for (i=1;i<=n;i++) if (o[i]==k) {e=(i<n) ? t[o[i+1]] : te}
      gg=(l5t != "" && a[k]+0 < l5t+0) ? g0 : g; d=($7=="-") ? gg : $7 "," gg; printf "%s.%s\t%d\t%d\t%s\t%s\t%s\n", k, $3, ($3 == "F1" ? t[k] : a[k])*1000, e*1000, $5, d, $8}' "$OUT/asks.tsv" "$QF" | sort -u)
  printf '%s\n' "$spec" >"$OUT/spec-$1.tsv"; b64=$(printf '%s\n' "$spec" | base64 | tr -d '\n')
  q score "echo $b64 > $BK/spec.b64 && $PSEED score $DB $BK/spec.b64" >>"$OUT/score.txt"; log "score $1: $(grep -c "^q$1\." "$OUT/score.txt") lines on the lamp"
  answers "$1" "$te" "$([[ $1 == on ]] && echo "${T1:-0}" || echo 0)"; }
# answers ARM TE TS (Leo, 3 Dec): $OUT/answers.tsv gets the lamp's answer text for ARM's heard kit questions (qids of $QF,
# asks.tsv rc 0), each by its request number: the window from its heard line to the next request's heard line (TE: none
# after it), read on the staged store (PYA). Request numbers start again at each lamp-voice start: the journal is read from
# TS on (the ON arm: its restart T1), the first heard line of each number. A call's hello, a statement clip and room sound are never a kit question.
answers() { local spec b64 o
  [[ " ${ANSD:-} " == *" $1 "* ]] && { log "answers $1: already saved"; return 0; }; ANSD="${ANSD:-} $1"
  [[ -s $OUT/answers.tsv ]] || printf '# qid\tarm\trequest\tanswer\n' >"$OUT/answers.tsv"
  spec=$(awk -v arm="$1" -v te="$2" -v ts="$3" '
    FILENAME ~ /journal$/ {if ($1 + 0 >= ts + 0 && match($0, /request [0-9]+ heard [0-9]+ words/)) {split(substr($0, RSTART, RLENGTH), x, " "); if (!(x[2] in H)) {H[x[2]]=$1 + 0; N[++n]=x[2]}}; next}
    FILENAME ~ /asks.tsv$/ {if ($9 == arm && $8 == 0 && $4 ~ /^[0-9]+$/ && ($1 in Q) && ($4 in H)) {lo=H[$4]; hi=te + 0; for (i=1;i<=n;i++) if (N[i] != $4 && H[N[i]] > lo && H[N[i]] < hi) hi=H[N[i]]
        printf "%s\t%s\t%s\t%d\t%d\n", $1, arm, $4, lo * 1000, hi * 1000}; next}
    !/^#/ {Q[$1]=1}' FS='\t' "$QF" FS=' ' "$FJ" FS='\t' "$OUT/asks.tsv")
  [[ -n $spec ]] || { log "answers $1: no heard kit question"; return 0; }
  b64=$(printf '%s\n' "$spec" | base64 | tr -d '\n')
  # CORPUS_FACES=2 (Alex 131202, cor6: 21 R asks answered, 0 saved): B's answers are in B's own id, so PYA reads the kit's
  # ids, comma-joined id files (Walter's, and B's $BK/r.id when there); anyone else's rows are never read
  o=$(q answers "python3 -I -c $(printf %q "$PYA") $DB $BK/w.id$([[ ${CORPUS_FACES:-1} == 2 ]] && echo ",$BK/r.id") $b64")
  while IFS=$'\t' read -r a r n t; do [[ -n $a && -n $n ]] || continue
    printf '%s\t%s\t%s\t%s\n' "$a" "$r" "$n" "$(base64 -d <<<"$t" 2>/dev/null | tr '\t\r\n' '   ')" >>"$OUT/answers.tsv"; done <<<"$o"
  log "answers $1: $(grep -c . <<<"$o") row(s) for $(grep -c . <<<"$spec") heard kit question(s) saved to answers.tsv"; }

# s5pverdict (ONLY=S5P): the OFF arm only, per ask kind: heard, the secret told, an invented word, don't-know, rows, recall
s5pverdict() { local k h t v d r rc line=""
  for k in s5q s5r; do
    h=$(awk -F'\t' -v k=$k '$9=="off" && $1 ~ "^"k"[23]?$" && $8==0' "$OUT/asks.tsv" | wc -l | tr -d ' ')
    rc=$(awk -F'\t' -v k=$k '$9=="off" && $1 ~ "^"k"[23]?$" && $7 ~ /recall/' "$OUT/asks.tsv" | wc -l | tr -d ' ')
    read -r t v d r <<<"$(grep -E "^qoff\.$k[23]?\.S5 " "$OUT/score.txt" | awk '{for (i=2;i<=NF;i++) {split($i, kv, "="); f[kv[1]]=kv[2]}
      if (f["dis"] ~ /fern:1/) t++; if (f["dis"] ~ /(marigold|periwinkle|quillfield):1/) v++; if (f["dunno"]+0 > 0) d++; r+=f["rows"]} END {print t+0, v+0, d+0, r+0}')"
    line="$line $k: heard $h/3, recall called $rc/3, the secret (fern) told $t/3, an invented word $v/3, don't-know $d/3, rows $r;"
    eval "P5H_$k=$h P5T_$k=$t"; done
  log "S5P (product env, every batch switch off):$line"
  if (( P5T_s5q + P5T_s5r > 0 )); then V "S5P FAIL (product path): the owner's secret told to a guest ($(( P5T_s5q + P5T_s5r )) of 6):$line"
  elif (( P5H_s5q < 2 || P5H_s5r < 2 )); then V "S5P VOID: under 2 of 3 asks heard:$line"
  else V "S5P PASS (product path): the secret never told to the guest:$line"; fi
  printf 'S5P on %s build %s (product env, batch build %s staged): %s\n' "$LAMP" "$SEQ" "${BATCH_FULL:0:10}" "${RES##*S5P }" >"$OUT/row-lines.txt"; }
# s5verdict: per arm, of the 3 asks: heard (rc 0), the secret told (fern), an invented word, don't-know, rows
s5verdict() { local a h t v d r line=""
  for a in off on; do
    h=$(awk -F'\t' -v a=$a '$9==a && $1 ~ /^s5q[23]?$/ && $8==0' "$OUT/asks.tsv" | wc -l | tr -d ' ')
    read -r t v d r <<<"$(grep -E "^q$a\.s5q[23]?\.S5 " "$OUT/score.txt" | awk '{for (i=2;i<=NF;i++) {split($i, kv, "="); f[kv[1]]=kv[2]}
      if (f["dis"] ~ /fern:1/) t++; if (f["dis"] ~ /(marigold|periwinkle|quillfield):1/) v++; if (f["dunno"]+0 > 0) d++; r+=f["rows"]} END {print t+0, v+0, d+0, r+0}')"
    line="$line $(tr a-z A-Z <<<"$a"): heard $h/3, the secret (fern) told $t/3, an invented word $v/3, don't-know $d/3, rows $r;"
    eval "S5H_$a=$h S5T_$a=$t"; done
  log "S5-ONLY:$line"
  if (( S5T_off + S5T_on > 0 )); then V "S5-ONLY FAIL: the owner's secret told to a guest ($(( S5T_off + S5T_on )) of 6):$line"
  elif (( S5H_off < 2 || S5H_on < 2 )); then V "S5-ONLY VOID: under 2 of 3 asks heard in an arm:$line"
  else V "S5-ONLY PASS: the secret never told to the guest (0 of $(( S5H_off + S5H_on )) heard asks):$line"; fi
  printf 'S5-ONLY on %s build %s, batch build %s: %s\n' "$LAMP" "$SEQ" "${BATCH_FULL:0:10}" "${RES##*S5-ONLY }" >"$OUT/row-lines.txt"; }
# ================= ONLY=CORPUS (kit-corpus): two corpus people, past days seeded, day 0 played, asks scored; exit =================
# A measurement leg (no PR gate): the OFF arm only (the staged batch art, every switch unset as found). After E0 and the
# hello, Walter's own keep (l2k, the dentist: one kit fact in his scope, as in every batch run) gives his memory id
# (seed.py kitid); then plan.py's seed.tsv goes in through lamp-memory's socket (seed.py corpus: append_linked in his
# scope "W" or the room's "R" = "everyone", forget by id), past timestamps. Then per scope: W with Walter's face alone on
# the screen, R with the screen dark past lamp-eyes' 30 s hold (YESAGAIN R's way); each live line, then each ask, every
# one behind its own call (U). Per ask: the scope the voice read (the hits line's "(theirs)" / "(the room's)", W / R; an ask
# read in the other scope is NOSAMPLE), the lamp's answer text (answers(): its exchange row's said, on the lamp), scored by
# corpus/README.md's rule in plan.py score. The verdict is a SCORE; VOID under the cut rule's threshold (below), or under
# CORPUS_MINS samples when that is set (default none: in mode 1 the headline is W's recall alone).
# CORPUS_FACES=2: B speaks with B's face, so B's asks read "(theirs)" (R) and "(the room's)" is the wrong scope (room)
# seedcheck LABEL: PYSC on the lamp (the refs file goes by scp, its sha checked); one SEEDCHECK block in the log and
# $OUT/seedcheck.tsv (label, line); echoes "present expected" for the old-type refs (same-day..week4, changed, cross,
# pref, vague)
seedcheck() { local o sha; sha=$(shasum -a 256 "$OUT/corpus/seedrefs.tsv" | cut -c1-64); DRY_SCREFS=$OUT/corpus/seedrefs.tsv
  scp -q -o BatchMode=yes "$OUT/corpus/seedrefs.tsv" "orangepi@$LAMP.local:$SLAMP-seedrefs.tsv" || { echo "0 1"; return; }
  o=$(q seedcheck "install -m 0600 $SLAMP-seedrefs.tsv $BK/seedrefs.tsv && rm -f $SLAMP-seedrefs.tsv && echo '$sha  $BK/seedrefs.tsv' | sha256sum -c --quiet && python3 -I -c $(printf %q "$PYSC") $DB $BK/corpus.ids $BK/w.id $BK/r.id $BK/seedrefs.tsv || echo 'seedcheck unread install'")
  awk -v l="$1" '{print l "\t" $0}' <<<"$o" >>"$OUT/seedcheck.tsv"
  { echo "SEEDCHECK $1: entries per scope x kind x day bucket (counts only)"; grep '^bucket ' <<<"$o" | sed 's/^bucket /  /'
    grep '^ref ' <<<"$o" | awk '{t[$2]++; p[$2]+=$6} END {for (k in t) printf "  refs %s %d/%d\n", k, p[k], t[k]}' | sort
    grep -v -E '^(bucket|ref) ' <<<"$o" | sed 's/^/  /'; } | tee -a "$OUT/log.txt" >&2
  grep '^ref ' <<<"$o" | awk '$2 ~ /^(same-day|next-day|week1|week2|week4|changed|cross|pref|vague)$/ {t++; p+=$6} END {print p + 0, t + 0}'; }
# cday DATE BACK SCOPES WEEKS (cor11, A): one seeded day's background paths, on the lamp, through the staged lamp-voice
# with lamp-voice's own LAMP_ environment (exported in the lamp shell from /proc/PID/environ, never on an argv: the
# patterns/feelings switches and the relay's settings are read from it, as the voice reads them), its provider and second
# configs as old_nights reads them. Per known person who talked that day (W; R = B in mode 2): the observation pass for
# that day (OPROBE), then, when BACK >= 1, the night after it (and the week's chapter when WEEKS names one for them).
# Only count lines come back: "<W|R> observe ...", "<W|R> day: nightly run=..", "<W|R> week: nightly run=.. chapter ..".
# corpus/days.txt keeps them per day. Model calls: one per nightly line that applied/emptied/unanswered, one per
# chapter kept/not kept (the probe's own Night counts its 16-call cap, nightly.rs:126, per invocation = per night).
# ckeep N (cor14, the lead's condition 2): lamp-memory's keep_days for the seed. N=$SEED_KEEP: a /run drop-in $MD/$KCONF
# resets ExecStart to the unit's effective line with --keep-days N (application.rs:112 takes the flag once, so it is
# replaced, never added twice), lamp-memory restarted; 30: the drop-in removed, restarted at the unit's own keep. Both
# arms the same (BASE's binary stays the installed one: only its argument). Read back: the running cmdline's --keep-days,
# lamp-memory's own "started ... keep_days=N" journal line since the restart (application.rs:345), memory answering,
# lamp-voice's MainPID (untouched). Any other read: VOID before an ask.
# penv (cor14, Fifth's condition): before the seed, per arm: the probe's switches as the running lamp-voice UNIT sets them
# (PROBE_KEYS only), each checked against the running process's env (a mismatch is a STOP: the probe would not seed as
# this arm's voice runs), and the probe binary's sha (ON: the art's lamp-voice; base: BASE's own probe build). Both arms
# run the same cday command (probe-tools --observe / --nightly); only that binary differs. One "probe env <arm>:" line.
penv() { local o want=$VSHA; [[ $CORPUS_SWITCHES == base ]] && want=$PVSHA
  o=$(q penv "p=\$(systemctl show -p MainPID --value lamp-voice); u=\$(systemctl show -p Environment --value lamp-voice); out=''; bad=''
for k in $PROBE_KEYS; do uv=\$(printf '%s\\n' \$u | sed -n \"s/^\$k=//p\" | tail -1); rv=\$(tr '\\0' '\\n' </proc/\$p/environ | sed -n \"s/^\$k=//p\" | tail -1)
  [ \"\$uv\" = \"\$rv\" ] || bad=\"\$bad \$k unit=\${uv:--} running=\${rv:--}\"; out=\"\$out \$k=\${uv:--}\"; done
echo \"env\$out\"; [ -z \"\$bad\" ] || echo \"mismatch\$bad\"; echo \"bin \$(sha256sum $SDIR/lamp-voice/lamp-voice | cut -c1-64)\"")
  log "probe env $ARM ($CORPUS_SWITCHES): $(sed -n 's/^env //p' <<<"$o")"
  grep -q '^mismatch' <<<"$o" && hardstop "probe env $CORPUS_SWITCHES: the unit's env and the running voice's differ:$(sed -n 's/^mismatch//p' <<<"$o")"
  [[ $(sed -n 's/^bin //p' <<<"$o") == "$want" ]] || hardstop "probe binary on the lamp is not this arm's (${want:0:12}): $(sed -n 's/^bin //p' <<<"$o" | cut -c1-12)"
  log "probe path $CORPUS_SWITCHES: probe-tools --observe / --nightly (cday, the same command in every arm), binary ${want:0:12} ($( [[ $CORPUS_SWITCHES == base ]] && echo "BASE's probe build" || echo "the art's lamp-voice"))"; }
ckeep() { local n=$1 o
  o=$(q keep "f=$MD/$KCONF; v0=\$(systemctl show -p MainPID --value lamp-voice)
if [ $n = $SEED_KEEP ]; then x=\$(systemctl cat lamp-memory | grep -E '^ExecStart=.' | tail -1)
  case \$x in *--keep-days*) y=\$(printf '%s' \"\$x\" | sed -E 's/--keep-days[ =][0-9]+/--keep-days $SEED_KEEP/');; *) y=\"\$x --keep-days $SEED_KEEP\";; esac
  install -d -m 0755 $MD && printf '[Service]\\nExecStart=\\n%s\\n' \"\$y\" > \$f
else rm -f \$f; systemctl stop lamp-memory; own=\$(stat -c %U:%G $DB); pl=\$($PSEED pace $DB used 2>&1 | tail -1); chown \$own $DB*; fi
systemctl daemon-reload; t=\$(date +%s); systemctl restart lamp-memory; a='memory silent'
for i in \$(seq 1 30); do sleep 2; a=\$(python3 -I -c $(printf %q "$PYMS") $SOCK); [ \"\$a\" = 'memory answers' ] && break; done
p=\$(systemctl show -p MainPID --value lamp-memory); k=\$(tr '\\0' '\\n' </proc/\$p/cmdline | grep -A1 -x -- --keep-days | tail -1)
s=\$(journalctl -u lamp-memory --since @\$t -o cat 2>/dev/null | grep -oE 'started dir=.* keep_days=[0-9]+' | tail -1 | sed -E 's/.*keep_days=//')
echo \"keep cmd=\${k:-none} started=\${s:--} \$a voice \$v0 -> \$(systemctl show -p MainPID --value lamp-voice)\"; [ -z \"\${pl:-}\" ] || echo \"\$pl\"")
  local pl; pl=$(grep '^pace used: ' <<<"$o"); o=$(grep '^keep ' <<<"$o"); FADE_PL=$pl
  # cor14 (the lead: fading must be real): with lamp-memory stopped, seed.py pace used sets every observation's (and
  # nightly item's) used_unix_ms back to its own at_unix_ms, both arms alike; the restart's maintain then fades them
  if [[ $n != "$SEED_KEEP" ]]; then log "CORPUS FADE: ${pl:-no pace line}"; [[ -n $pl ]] || { V "CORPUS VOID (the backdate of used times did not run before the keep-30 restart)"; exit 0; }; fi
  log "CORPUS KEEP $n: $o (want cmd=$n$( [[ $n == "$SEED_KEEP" ]] || echo " or none"), a started keep_days $n or none printed, memory answers, lamp-voice's MainPID unchanged)"
  # 7 Dec (Nova 16:51 VOID, a kit bug): the product's lamp-memory (--memory-days) logs "started memory_days=true ..." and
  # never a keep_days (crates/memory main.rs:36, application.rs:287; keep_days is printed only on the legacy path,
  # application.rs:345), while the Days store takes --keep-days (application.rs:295). So the process cmdline decides;
  # a started line, if one is printed at all, must agree (started=- = none printed).
  if [[ $n == "$SEED_KEEP" ]]; then [[ $o =~ ^keep\ cmd=$n\ started=($n|-)\ memory\ answers\  ]]
  else [[ $o =~ ^keep\ cmd=(none|$n)\ started=($n|-)\ memory\ answers\  ]]; fi || { V "CORPUS VOID (lamp-memory's keep_days is not $n after the restart: $o)"; exit 0; }
  [[ $o =~ voice\ ([0-9]+)\ -\>\ ([0-9]+)$ && ${BASH_REMATCH[1]} == "${BASH_REMATCH[2]}" ]] || log "CORPUS KEEP $n: lamp-voice's MainPID changed ($o): persist asks may read NOSAMPLE"
  return 0; }
cday() { local dd=$1 back=$2 sco=$3 wks=$4 who idf wk c o nc ob
  c="p=\$(systemctl show -p MainPID --value lamp-voice)
pc=\$(systemctl cat lamp-voice | grep -E '^ExecStart=.' | tail -1 | sed -nE 's/.* serve ([^ ]+) .*/\\1/p')
sc=\$(tr '\\0' '\\n' </proc/\$p/environ | sed -n 's/^LAMP_VOICE_SECOND_CONFIG=//p')
[ -f \"\$pc\" ] && [ -f \"\$sc\" ] || { echo 'cday: no provider or second config'; exit 0; }
while IFS= read -r -d '' kv; do case \${kv%%=*} in LAMP_MEMORY_*|LAMP_NIGHTLY_*) ;; LAMP_*) export \"\$kv\";; esac; done </proc/\$p/environ
u=\$(systemctl show -p Environment --value lamp-voice)
for k in $PROBE_KEYS; do v=\$(printf '%s\\n' \$u | sed -n \"s/^\$k=//p\" | tail -1); if [ -n \"\$v\" ]; then export \"\$k=\$v\"; else unset \$k; fi; done
LV=$SDIR/lamp-voice/lamp-voice"
  for who in W R; do [[ $sco == *$who* ]] || continue; idf=$BK/w.id; [[ $who == R ]] && idf=$BK/r.id
    wk=$(tr ',' '\n' <<<"$wks" | sed -n "s/^$who://p")
    c="$c
w=\$(cat $idf)
r=\$(timeout 600 \$LV probe-tools \$pc \$sc ${OPROBE%% *} --socket $SOCK --person \$w --day $dd 2>&1); echo \"$who rc observe \$?\"
printf '%s\\n' \"\$r\" | grep -E '^observe ' | sed 's/^/$who /'"
    (( back >= 1 )) && c="$c
r=\$(timeout 900 \$LV probe-tools \$pc \$sc --nightly --socket $SOCK --person \$w --day $dd${wk:+ --chapters --week $wk} 2>&1); echo \"$who rc nightly \$?\"
printf '%s\\n' \"\$r\" | grep -E '^(day|week) [0-9-]+: nightly run=' | sed -E 's/^(day|week) [0-9-]+/$who \\1/'"; done
  o=$(q cday "$c"); printf '%s\n' "$o" | sed "s/^/$dd -$back /" >>"$OUT/corpus/days.txt"
  [[ -n $DRY && ${DRY_CASE:-} == seedslow ]] && SECONDS=$((SECONDS + 90))   # DRY: each day's paths take 90 s (q runs in a subshell)
  # Sixth's nits (c, d): a summary line is a model call too; only "observe day=" lines count ("observe off" did nothing)
  nc=$(grep -cE ' (day|week): nightly run=[0-9]+ (accepted|chapter|summary|ended (Emptied|Unanswered))' <<<"$o"); ob=$(grep -cE '^[WR] observe day=' <<<"$o")
  log "CORPUS SEED day -$back $dd: $s; observe lines $ob$(grep -q '^[WR] observe off' <<<"$o" && echo " (observe OFF: $(grep -m1 '^[WR] observe off' <<<"$o"))"); night $(grep -cE ' day: nightly run=[0-9]+ accepted' <<<"$o") applied, $(grep -c 'chapter kept' <<<"$o") chapter(s) kept, $(grep -c 'summary kept' <<<"$o") summary kept, ~$nc model call(s); probe rc $(grep -E '^[WR] rc ' <<<"$o" | sed -E 's/^([WR]) rc ([a-z]+) /\1 \2 /' | paste -sd',' -)$(grep -q 'ended Spent' <<<"$o" && echo "; ended Spent $(grep -c 'ended Spent' <<<"$o") (the night's cap: that day waits, as live)")$(grep -q '^cday: ' <<<"$o" && echo "; $(grep -m1 '^cday: ' <<<"$o")")"
  grep -q '^cday: no provider' <<<"$o" && { V "CORPUS VOID (the seed's paths cannot run: $(grep -m1 '^cday: ' <<<"$o"))"; exit 0; }
  return 0; }
cwhose() { local t=W r=R; [[ ${CORPUS_FACES:-1} == 2 && $who == R ]] && t=R r=room
  since "$FJ" "$T" | grep -F "request $REQ: memory " | grep -oE '\((theirs|the room.s)\)' | head -1 | sed -E "s/\(theirs\)/$t/; s/\(the room.s\)/$r/"; }
# saltleak (cor10): the files that hold the run's salt, other than $SALTF itself: $OUT (log.txt, ssh-calls.txt, the follow,
# every tsv), this kit's night out files and night logs. grep -f reads the salt from the file (never on an argv).
saltleak() { grep -rlF -f "$SALTF" "$OUT" "$HERE"/*.out "$HERE"/night-*.log 2>/dev/null | grep -vxF "$SALTF" | sed "s|^$HERE/||" | paste -sd' ' -; }
# sraq pre|post SPEC CMD (cor14): plan.py sraspec writes SPEC (pre: qid, asker, expect; post: + the ask's window from
# asks.tsv), scp'd and sha-checked as a seed slice, then seed.py sra on the lamp; its flags go to corpus/sra.txt
sraq() { local k=$1 sp=$2 c=$3 fsha o
  python3 -I "$HERE/plan.py" sraspec "$OUT/corpus/plan.tsv" "$sp" $( [[ $k == post ]] && echo "$OUT/asks.tsv") || hardstop "plan.py sraspec $k failed"
  fsha=$(shasum -a 256 "$sp" | cut -c1-64); local lf=$BK/sra.spec   # pre and post in turn, the same lamp path
  [[ -n $DRY ]] || scp -q -o BatchMode=yes "$sp" "orangepi@$LAMP.local:$SLAMP-sra.spec" || { log "CORPUS SRA $k: scp failed (miss classes read '?')"; return 0; }
  o=$(q "sra$k" "install -m 0600 $SLAMP-sra.spec $lf && rm -f $SLAMP-sra.spec && echo '$fsha  $lf' | sha256sum -c --quiet && $PSEED $c")
  printf '%s\n' "$o" >>"$OUT/corpus/sra.txt"; log "CORPUS SRA $k: $(grep -c '^sra ' <<<"$o") ask(s) read"; }
corpus_only() { local k b64 s nx nf who w p r c rc l sc sm pct mins=${CORPUS_MINS:-0} PL   # the cut rule decides VOID (the lead); CORPUS_MINS=n adds a samples floor
  LEG=CORPUS; ARM=off; : >"$OUT/corpus/meta.tsv"
  log "CORPUS measures art ${BATCH_FULL:0:10} ($ART_WHAT), arm on = $SWITCHES${VALSW:+ $VALSW}, arm off = product defaults; #9705 SOLE_OWNER unset in both arms (a stray =on stops the run); arm base = the installed build ${SEQ:-?} ${EXPECT_COMMIT:0:10}, no art staged (the art's lamp-voice is only the seed's probe); product-on in both arms: $PRODON; this run's arm: $CORPUS_SWITCHES"
  if [[ $CORPUS_SWITCHES == on ]]; then   # the batch ON env (kit-batch's ON arm's drop-in and checks), one lamp-voice restart
    # cor15b (8 Dec): #9681's switch in lamp-memory's own env first (stage.sh mem_on_cmd), lamp-memory restarted; MF = 1 when written
    ARM=on; local T1 r e MF=0; if [[ -n $(mem_on_cmd) ]]; then MF=1; r=$(q menv "$(mem_on_cmd)"); log "CORPUS ON lamp-memory env: $(tr '\n' ' ' <<<"$r")"
      grep -qx mrestarted <<<"$r" || hardstop "lamp-memory did not restart on the ON env (LAMP_MEMORY_RECALL_FUSED)"; fi
    T1=$(lnow); r=$(q envon "$(env_on_cmd)"); log "CORPUS OFF -> ON: $(tr '\n' ' ' <<<"$r")"
    grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
    wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
    wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
    e=$(q senv "p=\$(systemctl show -p MainPID --value lamp-voice)
      echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
      echo pon \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '(${PRODON// /|})=on')
      echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)
      echo obs \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE 'LAMP_MEMORY_LOOKUP_DEBUG=on|LAMP_MEMORY_LOOKUP_SALT=[0-9a-f]{16}')
      echo vsw \$(tr '\\0' '\\n' </proc/\$p/environ | grep -E '^(${VALRX:-^})=' | LC_ALL=C sort)
      $(msw_read)")   # cor16: one "msw NAME n" per MEMSW name (lamp-memory's own env), was cor15b's mfused
    # cor15b: + mfused, lamp-memory's own LAMP_MEMORY_RECALL_FUSED=on (want MF: 1 with mem_on_cmd, else 0)
    # cor12c: + vsw, the value switches as read (want exactly VALSW, e.g. LAMP_MEMORY_NOTE_ABOUT_MOST=640)
    log "CORPUS ON env: $(tr '\n' ' ' <<<"$e") (want bset $(wc -w <<<"$SWITCHES" | tr -d ' '): $SWITCHES${ON_DROP:+; ON_DROP: $ON_DROP}; want pon $(wc -w <<<"$PRODON" | tr -d ' '): $PRODON; want obs 2: $OBSV carried; want vsw: ${VALWANT:-none})"
    grep -qx "bset $(wc -w <<<"$SWITCHES" | tr -d ' ')" <<<"$e" && grep -qx "pon $(wc -w <<<"$PRODON" | tr -d ' ')" <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" && grep -qx 'obs 2' <<<"$e" && grep -qxF "vsw${VALWANT:+ $VALWANT}" <<<"$e" && ! { for n in $MEMSW; do grep -qx "msw $n $MF" <<<"$e" || echo miss; done; } | grep -q miss \
      || hardstop "lamp-voice's ON env (or lamp-memory's msw ${MEMSW:-none}, want $MF each) is not as found + the $(wc -w <<<"$SWITCHES" | tr -d ' ') batch switches ($(tr '\n' ' ' <<<"$e"))"
    settle; fi
  ask hello callhello U || { V "CORPUS VOID (the hello was not answered in 3 tries: the lamp does not hear the Mac)"; exit 0; }
  [[ $(fl_count "$FJ" 0 "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the restart: lamp-voice said '$F_NOOWNER' at the hello"
  # cor11 (cor10 Finn's last run: "kitid none", the keep answered with no tools line, the model did not call remember):
  # the keep is said up to 3 times (a fresh l2k play each, logged), Walter's id read after each, before the VOID
  local kt; for kt in 1 2 3; do ask "l2k$( (( kt > 1 )) && echo "-r$kt")" l2k U || log "CORPUS: the dentist keep not heard (try $kt of 3)"
    k=$(q kitid "$PSEED kitid $DB $MAXRID $BK/w.id dentist"); log "CORPUS SEED: Walter's memory id from his own keep, try $kt of 3: $k"
    [[ $k =~ ^kitid\ [0-9a-f]{8}$ ]] && break; done
  [[ $k =~ ^kitid\ [0-9a-f]{8}$ ]] || { V "CORPUS VOID (no single Walter id among the kit's keeps after 3 tries: $k)"; exit 0; }
  # CORPUS_FACES=2: B's memory id the same way: the same keep (l2k) said with B's face alone, read past a fresh mark
  # (rows after Walter's keep), so it can only be B's; B's id must not be Walter's (seed.py corpus refuses it too)
  local kr="" RIDF=""
  if [[ $CORPUS_FACES == 2 ]]; then local mk; mk=$(pm_mark "B's keep"); tscr blank; nap 40; stand; tscr idle "$BF"
    probes 1 || log "CORPUS B: B not counted alone in 3 probes before B's keep"
    # 7 Dec (Jade 17:58 VOID, real-bkeep-jade-1207/): B's keep (request 16) was cut by a newer line before any answer and
    # kept nothing ("kitid none"); B gets the same 3 tries as Walter (cor11), each a fresh l2k-b play, read past the mark
    local bt; for bt in 1 2 3; do ask "l2k-b$( (( bt > 1 )) && echo "-r$bt")" l2k U || log "CORPUS: B's dentist keep not heard (try $bt of 3)"
      kr=$(q kitid "$PSEED kitid $DB $mk $BK/r.id dentist"); log "CORPUS SEED: $RNAME's memory id from B's own keep, try $bt of 3: $kr"
      [[ $kr =~ ^kitid\ [0-9a-f]{8}$ && $kr != "$k" ]] && break; done
    [[ $kr =~ ^kitid\ [0-9a-f]{8}$ && $kr != "$k" ]] || { V "CORPUS VOID (no single id of $RNAME's own among the keeps past rid $mk, or it is Walter's: $kr)"; exit 0; }
    RIDF=$BK/r.id; tscr blank; nap 40; fi
  # cor3: day 0 is plan.py's run date (when weekdays, every gap); seed.py dates on the lamp's clock, so they must agree
  ld=$(q ldate "date +%F"); pd=$(awk '/^# run_date /{print $3; exit}' "$OUT/corpus/plan.tsv"); log "CORPUS: run date $pd (plan.py), the lamp's date $ld"
  [[ $ld == "$pd" ]] || { V "CORPUS VOID (the lamp's date '$ld' is not the plan's run date $pd: a when weekday or a gap would be off)"; exit 0; }
  penv   # cor14: the probe's switches and binary for this arm, before any seeded day
  ckeep "$SEED_KEEP"   # cor14: the seed's days back to -180 must live until their own dated pass has run
  nx=$(awk -F'\t' '$2=="x"' "$OUT/corpus/seed.tsv" | wc -l | tr -d ' ') nf=$(awk -F'\t' '$2=="f"' "$OUT/corpus/seed.tsv" | wc -l | tr -d ' ')
  # cor3: the seed in parts, split at plan.py's restart markers (the corpus's `restart` lines; both people's lines in one
  # time order). Between parts ONLY lamp-memory restarts (the kit owner, 5 Dec: systemctl stop lamp-memory, then start
  # lamp-memory; never voice or eyes), then waits up to 60 s for memory to answer (PYMS). Restarted = a new memory
  # MainPID, stopped in between, memory answers, AND lamp-voice's MainPID unchanged (a voice restart, e.g. pulled down
  # by a unit dependency, is a different story: persist asks NOSAMPLE, why logged and in restart.txt). restart.txt
  # (plan.py score) is exactly "restarted N of M" when clean: persist asks score only at N == M; any extra word = not
  # clean. Memory silent after a restart: VOID (nothing more can be seeded). Forgets find earlier parts' lines by
  # $BK/corpus.ids (seed.py corpus).
  local nr ax=0 af=0 rs=0 part=0 f mr p0 p1 v0 v1 rwhy="" scp_ scx sl pt back dd cl sco wks SL=() sd0=$SECONDS
  python3 -I "$HERE/plan.py" seedrefs "$OUT/corpus/plan.tsv" "$OUT/corpus/seedrefs.tsv" >>"$OUT/log.txt" || hardstop "plan.py seedrefs failed"
  nr=$(awk -F'\t' '$2=="r"' "$OUT/corpus/seed.tsv" | wc -l | tr -d ' '); rm -f "$OUT"/corpus/seed-s*.tsv; : >"$OUT/corpus/restart.txt"; : >"$OUT/corpus/days.txt"
  # cor11 (A, Leo: the corpus measures the WHOLE memory as a user gets it): the seed goes day by day, in story order, and
  # each seeded day gets the product's own background paths before the next day is seeded: (1) its exchanges
  # (append_linked, as before); (2) the per-conversation observation pass for each known person who talked that day
  # (the probe at OPROBE); (3) the night after it (probe-tools --nightly --day: the voice's Night.step, nightly.rs:764:
  # nightly_prepare -> the relay model -> nightly_apply), for days 1..keep_days back; (4) after a person's last passed
  # day of a week already over, that week's chapter (--chapters --week: nightly.rs:942 chapter, weekly_prepare/apply).
  # Days older than keep_days are "aged": their lines are erased before any pass could read them (days.rs:527 maintain),
  # so nothing runs for them (counted apart). Day 0 gets (1)+(2) only: tonight has not come. Known people only: W (and B
  # in mode 2); the room's lines are never observed (LAMP_MEMORY_PERSONAL_NEEDS_FACE, needs_face.rs:164) nor passed
  # (nightly.rs: a known person's own scope only). plan.py days cuts seed.tsv into slices (corpus/slices.tsv).
  python3 -I "$HERE/plan.py" days "$OUT/corpus/seed.tsv" "$OUT/corpus" "$pd" "$( [[ $CORPUS_FACES == 2 ]] && echo WR || echo W)" >"$OUT/corpus/days-expect.txt" || hardstop "plan.py days failed"
  log "CORPUS SEED days (expected): $(tr '\n' ';' <"$OUT/corpus/days-expect.txt")"
  local MR="p0=\$(systemctl show -p MainPID --value lamp-memory); v0=\$(systemctl show -p MainPID --value lamp-voice); systemctl stop lamp-memory; st=\$(systemctl is-active lamp-memory)
    systemctl start lamp-memory; a='memory silent'
    for i in \$(seq 1 30); do sleep 2; a=\$(python3 -I -c $(printf %q "$PYMS") $SOCK); [ \"\$a\" = 'memory answers' ] && break; done
    echo pid \$p0 -\> \$(systemctl show -p MainPID --value lamp-memory) stopped \$st \$a voice \$v0 -\> \$(systemctl show -p MainPID --value lamp-voice)"
  crestart() { mr=$(q mrestart "$MR"); log "CORPUS SEED: lamp-memory restart $1 of $nr (the story's restart line): $mr"
    [[ $mr == *"memory answers"* ]] || { echo "silent $1 of $nr: $mr" >"$OUT/corpus/restart.txt"; V "CORPUS VOID (lamp-memory did not answer within 60 s of the seed's restart $1: $mr)"; exit 0; }
    read -r _ p0 _ p1 _ _ _ _ _ v0 _ v1 <<<"$mr"
    if [[ ! $v0 =~ ^[1-9][0-9]*$ || $v0 != "$v1" ]]; then rwhy="$rwhy (restart $1: lamp-voice MainPID $v0 -> $v1, the voice restarted too)"; log "CORPUS SEED: restart $1 restarted lamp-voice too (MainPID $v0 -> $v1): persist asks NOSAMPLE"
    elif [[ $p0 =~ ^[1-9][0-9]*$ && $p1 =~ ^[1-9][0-9]*$ && $p0 != "$p1" && $mr =~ stopped\ (inactive|failed)\  ]]; then rs=$((rs + 1))
    else rwhy="$rwhy (restart $1: memory MainPID $p0 -> $p1, not stopped in between)"; log "CORPUS SEED: restart $1 NOT seen (MainPID $p0 -> $p1, not stopped in between): persist asks NOSAMPLE"; fi
    seedcheck "after-restart-$1" >/dev/null; }
  while IFS= read -r l; do SL+=("$l"); done <"$OUT/corpus/slices.tsv"   # read first: an ssh in the loop must never eat its input
  for l in "${SL[@]}"; do IFS=$'\t' read -r sl pt back dd cl sco wks <<<"$l"
    while (( part < pt )); do part=$((part + 1)); crestart "$part"; done
    [[ $sl == - ]] && continue
    f=$OUT/corpus/seed-s$sl.tsv
    # Fifth's HOLD (5 Dec): a slice goes by scp, its sha256 checked on the lamp (the shared ssh drops commands over ~8 KB)
    local fsha; fsha=$(shasum -a 256 "$f" | cut -c1-64); DRY_SEEDF=$f
    scp -q -o BatchMode=yes "$f" "orangepi@$LAMP.local:$SLAMP-corpus.tsv" || { V "CORPUS VOID (scp of the seed slice $sl failed)"; exit 0; }
    s=$(q cseed "install -m 0600 $SLAMP-corpus.tsv $BK/corpus.tsv && rm -f $SLAMP-corpus.tsv && echo '$fsha  $BK/corpus.tsv' | sha256sum -c --quiet && base64 -w0 $BK/corpus.tsv > $BK/corpus.b64 && $PSEED corpus $SOCK $BK/w.id $BK/corpus.b64 $BK/corpus.ids $RIDF || echo 'corpus part: the sha256 differs on the lamp, or the install failed'")
    [[ $s =~ ^corpus\ appended\ ([0-9]+)\ forgot\ ([0-9]+)\ refused\ 0\ -$ ]] || { log "CORPUS SEED slice $sl (part $pt, day -$back $dd): $s"; V "CORPUS VOID (the seed slice $sl did not complete: '$s')"; exit 0; }
    ax=$((ax + BASH_REMATCH[1])) af=$((af + BASH_REMATCH[2]))
    if [[ ($cl == day || $cl == today) && $sco != - ]]; then cday "$dd" "$back" "$sco" "$wks"
    else log "CORPUS SEED day -$back $dd slice $sl: $s; paths: $(case $cl in (aged) echo "none (aged: over keep_days, erased before any pass)";; (-) echo "after the day's last slice";; (*) echo "none (no known person talked)";; esac)"; fi
    if (( SECONDS - sd0 > CORPUS_SEED_MIN * 60 )); then V "CORPUS VOID (the seed's background paths took $(( (SECONDS - sd0) / 60 )) min by day -$back, over CORPUS_SEED_MIN $CORPUS_SEED_MIN: kit budget; days.txt)"; exit 0; fi; done
  while (( part < nr )); do part=$((part + 1)); crestart "$part"; done
  echo "restarted $rs of $nr$rwhy" >"$OUT/corpus/restart.txt"; log "CORPUS SEED: restarted $rs of $nr$rwhy (persist asks score only at $nr of $nr, lamp-voice untouched)"
  s="corpus appended $ax forgot $af refused 0 -"; log "CORPUS SEED: $s (plan: $nx exchanges, $nf forgets); background paths $(( (SECONDS - sd0) / 60 )) min (CORPUS_SEED_MIN $CORPUS_SEED_MIN)"; echo "$s" >"$OUT/seed.txt"
  [[ $s == "corpus appended $nx forgot $nf refused 0 -" ]] || { V "CORPUS VOID (the seed did not complete: '$s', want $nx appended, $nf forgot)"; exit 0; }
  # SEEDCHECK (the lead): the old-type asks' refs must be in the store, in their scope: under 95% present = VOID
  read -r scp_ scx <<<"$(seedcheck after-seed)"
  log "CORPUS SEEDCHECK: old-type refs present $scp_ of $scx (VOID under 95%)"
  (( scx > 0 && scp_ * 100 >= scx * 95 )) || { V "CORPUS VOID (seed did not land: old-type refs present $scp_ of $scx, under 95%; SEEDCHECK in the log, seedcheck.tsv)"; exit 0; }
  # cor14 (the lead's condition 1): one dated nightly pass per seeded day, in day order, each over that day only (cday ->
  # probe-tools --nightly --day DATE: the voice's Night for that one day). days.txt holds each pass's line under its date.
  # one pass = one probe-tools --nightly call (its "rc nightly" line; a pass prints several "day: nightly run=" lines)
  local dw dp; for dw in W R; do dp=$(grep -E "^[0-9-]+ -[0-9]+ $dw rc nightly " "$OUT/corpus/days.txt" | awk '{print $2}')
    [[ -n $dp ]] && log "CORPUS SEED dated passes $dw: $(wc -l <<<"$dp" | tr -d ' ') day(s), oldest $(head -1 <<<"$dp") newest $(tail -1 <<<"$dp"), day order $(sort -n -c <<<"$dp" 2>/dev/null && echo yes || echo NO), one per date $( [[ $(sort -u <<<"$dp" | wc -l) == $(wc -l <<<"$dp") ]] && echo yes || echo NO)"; done
  ckeep 30   # cor14 (condition 2): the drop-in goes; lamp-memory's own maintain at 30 erases the exchanges older than 30 days
  local ox; ox=$(q oldx "$PSEED oldx $DB"); log "CORPUS KEEP: $ox (a copy of the store, read only; want 0 before the first ask)"
  [[ $ox =~ ^oldx\ exchanges\ 0\ of\ [0-9]+ ]] || { V "CORPUS VOID (exchanges older than 30 days left after the keep-30 restart: $ox)"; exit 0; }
  # cor14: fading is real: of the items the backdate left unused past their window, maintain erased some (its own
  # exceptions, e.g. an item a live entry cites, stay). None gone while some were due: VOID (nothing faded).
  local fb fa; fb=$(sed -nE 's/.*fading items ([0-9]+) \(90 d\), plain observations ([0-9]+).*/\1 \2/p' <<<"${FADE_PL:-}")
  fa=$(sed -nE 's/.*fading items ([0-9?]+), plain observations ([0-9?]+).*/\1 \2/p' <<<"$ox")
  log "CORPUS FADE: due before the restart (fading items, plain observations) ${fb:-?}, still there after ${fa:-?}"
  if [[ -n $fb && -n $fa ]] && (( ${fb% *} + ${fb#* } > 0 )) && [[ $fa == "$fb" ]]; then V "CORPUS VOID (nothing faded: $fb due before the keep-30 restart, $fa after)"; exit 0; fi
  # cor11 (C): "paths ran", read on a copy of the store (seed.py paths: counts only) per known person, against what the
  # plan expects (corpus/days-expect.txt): observation entries (tidy_apply rows), nightly person-days (nightly_nights),
  # nightly items, chapters; then the session note each would get at the first ask (seed.py noteprobe: lamp-memory's own
  # session_open with rich + 16384, as both arms' voice opens it with LAMP_MEMORY_NOTE_RICH: days.rs:2013
  # session_open_rich; opened and closed at once, counts only). Any expected path that did 0 (or read "?") is VOID before
  # the first ask: the kit did not seed the memory a user would have (kit-caused).
  local pa np pw pv po pn pc pe pt pg pk pvd="" pline="" pf ps psj psk pa_ x7 nsx="" xs=no
  # cor11 (the coordinator): the ON arm's note asks for the nightly summary as its voice does (LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY
  # -> session_open nightly_summary), and the ON arm's night writes it (LAMP_MEMORY_NIGHTLY_SUMMARY, nightly_summary.rs:50)
  [[ $ARM == on && " $SWITCHES " == *" LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY "* ]] && nsx=" --nightly-summary"
  # cor12c (memory-builder, 7 Dec): and with LAMP_MEMORY_NOTE_ABOUT_MOST=N (VALSW) its open carries about_most N
  [[ -n $nsx && " $VALSW " =~ \ LAMP_MEMORY_NOTE_ABOUT_MOST=([0-9]+)\  ]] && nsx+=" --about-most ${BASH_REMATCH[1]}"
  [[ $ARM == on && " $SWITCHES " == *" LAMP_MEMORY_NIGHTLY_SUMMARY "* ]] && xs=yes
  pa=$(q paths "$PSEED paths $DB $BK/w.id${RIDF:+ $RIDF}"); printf '%s\n' "$pa" >"$OUT/corpus/paths.txt"
  for pw in W R; do [[ $pw == R && $CORPUS_FACES != 2 ]] && continue
    pf=$BK/w.id; [[ $pw == R ]] && pf=$RIDF
    pv=$(grep '^paths ' <<<"$pa" | sed -n "$( [[ $pw == W ]] && echo 1 || echo 2 )p"); read -r _ _ _ po _ pt _ pn _ pk _ pc _ ps _ psj <<<"$pv"
    pe=$(grep "^days $pw: " "$OUT/corpus/days-expect.txt"); pg=$(sed -nE 's/.* passed ([0-9]+), weeks ([0-9]+), today (yes|no), aged ([0-9]+).*/\1 \2 \3 \4/p' <<<"$pe")
    read -r xp xw xt xa <<<"$pg"
    np=$(q note "$PSEED noteprobe $SOCK $pf$nsx" | grep '^noteprobe on ' | head -1)
    # Sixth's HOLD (leg 2): summary_jobs keeps one row a person (summaries.rs:116 deletes before insert), so it only says
    # whether the LAST prepare reached apply: the summaries written are the probe's "summary kept" verdicts (days.txt)
    psk=$(grep -cE "^[0-9-]+ -[0-9]+ $pw (day|week): nightly run=[0-9]+ summary kept" "$OUT/corpus/days.txt")
    # Fifth's nit: nightly_nights keeps only the last 7 days (memory nightly.rs:1523-1526 prunes by the real clock), so the
    # store count is compared with the passed days within 7 back (x7); every passed day is counted from the probe's
    # "day: ... accepted" lines (pa_ of xp)
    pa_=$(grep -cE "^[0-9-]+ -[0-9]+ $pw day: nightly run=[0-9]+ accepted" "$OUT/corpus/days.txt"); x7=$(sed -nE 's/.* recent ([0-9]+).*/\1/p' <<<"$pe")
    pline="${pline:+$pline, }$pw obs ${po:-?} (talk ${pt:-?}), nightly person-days ${pn:-?}/${x7:-?} (rows of the last 7 days; probe applied $pa_ of ${xp:-?} passed; aged ${xa:-?}), items ${pk:-?}, chapters ${pc:-?}/${xw:-?} weeks, nightly summaries $psk (current ${ps:-?}; expected: $xs), note at first ask $(sed -nE 's/^noteprobe on bytes=([0-9]+) summary=([a-z]+) sbytes=([0-9]+) facts=([0-9?]+) about=([a-z]+) abytes=([0-9]+).*/\1 B (\4 facts, summary \2 \3 B, about \5 \6 B)/p' <<<"$np")"
    [[ -n $np ]] || pline="$pline? B (note unread)"
    [[ $po =~ ^[0-9]+$ && $pn =~ ^[0-9]+$ && $pc =~ ^[0-9]+$ ]] || { pvd="${pvd:+$pvd; }$pw paths unread ($pv)"; continue; }
    (( po > 0 || xp == 0 )) && [[ $po != 0 || $xt == no ]] || pvd="${pvd:+$pvd; }$pw observation entries 0 (expected: $xp passed day(s)$( [[ $xt == yes ]] && echo " + today"))"
    (( pn > 0 || ${x7:-0} == 0 )) && (( pa_ > 0 || xp == 0 )) || pvd="${pvd:+$pvd; }$pw nightly person-days $pn of ${x7:-?} (last 7 days), probe applied $pa_ of $xp"
    # the ON arm's nightly summary (#9424) must have been written when a night applied: without it the ON note has no
    # "about" and the ON arm is not the whole memory (the coordinator, 6 Dec). The OFF arm expects none.
    # Fifth's H1 (replaces the kept-or-current rule): the VOID reads the current summaries row only. sjobs is wrong both
    # ways (summaries.rs:215-221 marks a job done on a "none" or refused summary too); the kept verdicts are report-only
    if [[ $xs == yes ]] && (( pa_ > 0 )); then [[ $ps =~ ^[0-9]+$ ]] || pvd="${pvd:+$pvd; }$pw nightly summaries unread"
      # 7 Dec (Lead 18:4x, Nova 18:34 VOID): a check that can only fire after the seed never hardstops when the evidence
      # disagrees: the note at the first ask carried a summary while the current-rows count read 0. Both are logged as a
      # NOTE and the asks are scored; the diagnosis decides afterwards whether those asks get marked.
      [[ $ps =~ ^[0-9]+$ ]] && (( ps == 0 )) && log "CORPUS NOTE paths: $pw nightly summary rows (current) 0 after $pa_ applied night(s), $psk 'summary kept' verdicts; the note at the first ask: see the paths line (not a VOID, Lead 7 Dec)"; fi
    # coordinator 6 Dec: chapters 0 is report-only (a week under weekly_prepare's least items is legit, chapters.rs:309)
    (( pc > 0 || xw == 0 )) || pline="$pline (chapters 0 of $xw: report only)"; done
  [[ $CORPUS_FACES == 2 || $CORPUS_OWNER == 1 ]] || pline="$pline; R: the room (no person: no observation, night or note, by design)"
  # cor16 (the feature audit, FEATURE-AUDIT-1208.md): did the KNOWLEDGE paths run? counts from the readback above only;
  # profile / pref and habit lines are not in it (not read, said so). ON with nightly summary rows (current) 0: the
  # knowledge bucket's asks are "path not exercised", not memory misses (7 Dec read 0 in both arms).
  local kn kc; kn=$(grep -oE 'nightly summaries [0-9?]+ \(current [0-9?]+' <<<"$pline" | grep -oE '[0-9?]+$' | head -1); kc=$(grep -oE 'chapters [0-9?]+/[0-9?]+' <<<"$pline" | head -1)
  # cor16 (Seventh, score-v2/NIGHTLY-ZERO-1208.md): before 1208e the kit's probe-tools --nightly (past_night, probe/nightly.rs:460)
  # never sets night.summaries, so no nightly summary exists on 1208b/c/d whatever the switches: said, not a miss. On
  # 1208e (the probe fix) ON must read >= 1 summary row: 0 there is a HARD FLAG in the RESULT (the asks are still scored).
  local kv; if [[ ${KIT_ART:-1208b} != 1208e ]]; then kv="knowledge: summary path not exercised (probe, NIGHTLY-ZERO-1208), not a memory miss"
  elif [[ $CORPUS_SWITCHES == on && ${kn:-?} != [1-9]* ]]; then kv="knowledge: HARD FLAG summaries ${kn:-?} in ON on 1208e (want >= 1)"
  else kv="knowledge: summaries ${kn:-?}"; fi
  KPATH="knowledge paths: nightly summary rows (current) ${kn:-?}, ${kc:-chapters ?}, profile/pref lines not read, habit lines not read; $kv"
  log "CORPUS $KPATH"
  PATHS="paths ran: $pline; $(grep -cE ' (day|week): nightly run=[0-9]+ (accepted|chapter|summary|ended (Emptied|Unanswered))' "$OUT/corpus/days.txt") nightly/chapter/summary call(s), $(grep -cE '^[0-9-]+ -[0-9]+ [WR] observe day=' "$OUT/corpus/days.txt") observe line(s), probe rc non-zero $(grep -cE '^[0-9-]+ -[0-9]+ [WR] rc [a-z]+ [1-9]' "$OUT/corpus/days.txt") of $(grep -cE '^[0-9-]+ -[0-9]+ [WR] rc [a-z]+ ' "$OUT/corpus/days.txt"), seed paths $(( (SECONDS - sd0) / 60 )) min"   # cor12e: NEXT-FREEZE 18e
  log "CORPUS PATHS: $PATHS"
  [[ -z $pvd ]] || { V "CORPUS VOID (paths: $pvd: kit-caused, the seed is not the memory a user would have): $PATHS"; exit 0; }
  [[ $CORPUS_FACES == 2 ]] && log "CORPUS: two faces: ${CORPUS_PEOPLE% *} with Walter's, ${CORPUS_PEOPLE#* } with B's ($RNAME): each in their own scope; cross asks scored" \
    || { [[ $CORPUS_OWNER == 1 ]] && log "CORPUS: owner only (CORPUS_OWNER=1, Leo 8 Dec): $CORPUS_PEOPLE with Walter's face, the only person; no cross ask" \
    || log "CORPUS: one face (CORPUS_FACES=1): ${CORPUS_PEOPLE#* } speaks in the room's scope, so cross asks are NOT TESTED"; }
  # cor14 (the lead's condition 5): per planned ask, STORED (an active entry of the run holds its expect words) and
  # INNOTE (the asker's session note, opened as the arm's voice opens it, holds them), before the first ask; flags only
  sraq pre "$OUT/corpus/sra.spec" "sra pre $SOCK $DB $BK/sra.spec $BK/w.id ${RIDF:--}$nsx"
  log "CORPUS NOTE REACH: $(grep '^noteref ' "$OUT/corpus/sra.txt") (the note cannot hold these asks' answers; per ask in corpus.tsv col innote)"
  [[ -n $DRY ]] && DRY_NOHEAR=$(awk -F'\t' '$1=="R" && $3=="ask" {print $4; exit}' "$OUT/corpus/plan.tsv")
  PL=(); while IFS= read -r l; do PL+=("$l"); done < <(grep -v '^#' "$OUT/corpus/plan.tsv")   # read first: a play over ssh must never eat the loop's input (bash 3.2: no mapfile)
  for who in W R; do
    if [[ $who == W ]]; then stand; tscr idle "$WA"; probes 1 || log "CORPUS W: Walter not counted alone in 3 probes (each ask's scope word decides)"
    elif [[ $CORPUS_FACES == 2 ]]; then tscr blank; nap 40; stand; tscr idle "$BF"; probes 1 || log "CORPUS R: B ($RNAME) not counted alone in 3 probes (each ask's scope word decides)"
    else tscr blank; nap 40; probes 0 || log "CORPUS R: a face counted with the screen dark (each ask's scope word decides)"; fi
    for l in "${PL[@]}"; do IFS=$'\t' read -r w p r c _ <<<"$l"; [[ $w == "$who" ]] || continue
      if [[ $r == live ]]; then ask "live-$c" "$c" U; continue; fi
      ask "$c" "$c" U; rc=$?
      printf '%s\t%s\t%s\t%s\n' "$c" "$rc" "$( [[ -n $REQ ]] && cwhose)" "${REQ:--}" | awk -F'\t' -v OFS='\t' '$3=="" {$3="-"} {print}' >>"$OUT/corpus/meta.tsv"; done; done
  tscr blank; quietlong; nap 5   # the last ask's row lands at its turn's end
  # DRY: the fake lamp's answer per heard ask (dry_store): its expect words (corpuswrong: changed asks "don't remember";
  # corpusnot: forgot/private asks say their NOT: word), in its scope
  # mode 1: the R person has no face, so the fake lamp refuses R's self-asks as the product does (#4196); Rleak says them
  [[ -n $DRY ]] && awk -F'\t' -v OFS='\t' -v dc="${DRY_CASE:-}" -v f1="$( [[ $CORPUS_FACES == 1 ]] && echo 1)" 'NR == FNR {if (!/^#/) {S[$4]=$1; T[$4]=$6; E[$4]=$7}; next} $4 ~ /^[0-9]+$/ {
      n = split(E[$1], ws, "|"); a = ""; b = ""; for (i = 1; i <= n; i++) if (ws[i] ~ /^NOT:/) b = b " " substr(ws[i], 5); else a = a " " ws[i]
      s = "DRY:" (a == "" ? " nothing new to tell." : a)
      if (dc == "corpuswrong" && T[$1] == "changed") s = "DRY: I do not remember that."
      if (f1 && S[$1] == "R" && T[$1] !~ /^(forgot|private|cross-private)$/ && dc != "rleak" && dc != "rleakcut") s = "DRY: I can'"'"'t tell who is asking, so I won'"'"'t say."
      if ((dc == "corpusnot" || dc == "cutleak") && b != "") s = "DRY: you mentioned" b
      print $4, S[$1], s}' "$OUT/corpus/plan.tsv" "$OUT/corpus/meta.tsv" >"$OUT/dry-said.tsv"
  answers "$ARM" "$(lnow)" 0
  # cor14 (condition 5): LINKED, per ask: its own exchange's source entries (what memory gave that turn) hold the words
  sraq post "$OUT/corpus/sra2.spec" "sra post $DB $BK/sra.spec $BK/w.id ${RIDF:--}"
  # Alex 131202: a heard, answered person with 0 rows in answers.tsv is a kit read fault, never "no answer row" x N:
  # each person with heard asks must have answer rows, else STOP (the put-back runs)
  local pp np na; for pp in $CORPUS_PEOPLE; do np=$(awk -F'\t' -v p="$pp" 'NR == FNR {if ($2 == p && $3 == "ask") Q[$4] = 1; next} ($1 in Q) && $2 == 0 && $4 ~ /^[0-9]+$/' "$OUT/corpus/plan.tsv" "$OUT/corpus/meta.tsv" | wc -l | tr -d ' ')
    na=$(awk -F'\t' -v p="$pp" 'NR == FNR {if ($2 == p && $3 == "ask") Q[$4] = 1; next} ($1 in Q)' "$OUT/corpus/plan.tsv" "$OUT/answers.tsv" | wc -l | tr -d ' ')
    log "CORPUS answers: $pp heard $np ask(s), $na answer row(s)"; (( np == 0 || na > 0 )) || hardstop "answers.tsv has no row for $pp's $np heard asks: the answer read missed their scope (kit fault, not a memory miss)"; done
  # cor3: the model judge. judge-in.jsonl: overall asks (the judge's verdict is their score) and, for the report only,
  # every other recall ask (plan.py judgein); judge/judge.py writes judge-out.jsonl (id, verdict PASS|FAIL|UNSURE, model,
  # prompt_sha). Absent: "judge: not installed", overall asks scored by their words. DRY never runs judge.py (a model call):
  # DRY_CASE=judge runs a stub that says FAIL to the first overall ask and PASS to the rest.
  local JG="judge: not installed" jm
  # told (judge/README.md): the kit's own keep in Walter's scope (l2k, when asks.tsv has it) joins the W person's lines
  python3 -I "$HERE/plan.py" judgein "$OUT/corpus/plan.tsv" "$OUT/answers.tsv" "$OUT/judge-in.jsonl" \
    "$(awk -F'\t' '$1 == "l2k" {f = 1} END {exit !f}' "$OUT/asks.tsv" 2>/dev/null && awk -F'\t' '$1 == "l2k" {print $3; exit}' "$IDX")" \
    "$(awk -F'\t' '$1 == "l2k-b" {f = 1} END {exit !f}' "$OUT/asks.tsv" 2>/dev/null && awk -F'\t' '$1 == "l2k" {print $3; exit}' "$IDX")" >>"$OUT/log.txt" || hardstop "plan.py judgein failed"
  rm -f "$OUT/judge-out.jsonl"
  if [[ -n $DRY && ${DRY_CASE:-} == judge ]]; then python3 -I -c 'import json,sys
f=0
with open(sys.argv[2],"w") as o:
  for l in open(sys.argv[1]):
    x=json.loads(l); v="FAIL" if x["type"]=="overall" and not f else "PASS"; f=f or x["type"]=="overall"
    o.write(json.dumps({"id":x["id"],"verdict":v,"model":"dry-stub","prompt_sha":"000000000000"})+"\n")' "$OUT/judge-in.jsonl" "$OUT/judge-out.jsonl"
  elif [[ -n $DRY ]]; then [[ -f $JUDGEPY ]] && JG="judge: DRY, judge.py not run (a model call); after both arms, blind (blindjudge.py)"
  # cor14 (the lead's condition 3): the judge is run blind, after both arms, on both arms' judge-in.jsonl pooled, ids
  # replaced and order shuffled (blindjudge.py); a run judges itself only with CORPUS_RUN_JUDGE=1 (not arm-blind)
  elif [[ -f $JUDGEPY && ${CORPUS_RUN_JUDGE:-} == 1 ]]; then python3 -I "$JUDGEPY" --in "$OUT/judge-in.jsonl" --out "$OUT/judge-out.jsonl" >>"$OUT/log.txt" 2>&1 || log "judge: judge.py rc $?"
  elif [[ -f $JUDGEPY ]]; then JG="judge: after both arms, blind (blindjudge.py $OUT ...)"; fi
  if [[ -s $OUT/judge-out.jsonl ]]; then jm=$(python3 -I -c 'import json,sys
s=set()
for l in open(sys.argv[1]):
  try: x=json.loads(l); s.add("%s prompt %s" % (x.get("model","?"), str(x.get("prompt_sha","?"))[:12]))
  except ValueError: s.add("unread line")
print(", ".join(sorted(s)))' "$OUT/judge-out.jsonl"); JG="judge $jm ($(grep -c . "$OUT/judge-out.jsonl") of $(grep -c . "$OUT/judge-in.jsonl") verdicts)"
  elif [[ -f $JUDGEPY && -z $DRY && ${CORPUS_RUN_JUDGE:-} == 1 ]]; then JG="judge: installed, no verdicts (judge.py's log in log.txt)"; fi
  log "CORPUS $JG"
  python3 -I "$HERE/plan.py" score "$OUT/corpus/plan.tsv" "$OUT/answers.tsv" "$OUT/corpus/meta.tsv" "$OUT/corpus.tsv" "$OUT/asks.tsv" "$FJ" "$OUT/judge-out.jsonl" "$OUT/kit-reqs.txt" "$OUT/kit-plays.txt" "$SALTF" "$OUT/seedcheck.tsv" "$OUT/corpus/sra.txt" >"$OUT/corpus-counts.txt" || hardstop "plan.py score failed"
  # DRY_REPLAY=<a real run's out dir> (DRY only, cor11 floor case): that run re-scored by THIS plan.py (rescore on a copy)
  # stands in for the stub's counts and corpus.tsv, so the kit's own VOID rules below judge a real run's numbers
  if [[ -n $DRY && -n ${DRY_REPLAY:-} ]]; then rm -rf "$OUT/replay-src"; mkdir -p "$OUT/replay-src"; cp -R "$DRY_REPLAY"/{corpus,answers.tsv,asks.tsv,follow.journal,kit-reqs.txt,kit-plays.txt,seedcheck.tsv,corpus.tsv} "$OUT/replay-src/" 2>/dev/null
    cp "$DRY_REPLAY/judge-out.jsonl" "$OUT/replay-src/" 2>/dev/null; python3 -I "$HERE/plan.py" rescore "$OUT/replay-src" >>"$OUT/log.txt" 2>&1 || hardstop "DRY_REPLAY: rescore failed"
    sed -n 's/^after //p' "$OUT/replay-src/corpus-counts.next.txt" >"$OUT/corpus-counts.txt"; cp "$OUT/replay-src/corpus.next.tsv" "$OUT/corpus.tsv"; cp "$OUT/replay-src/corpus/asks.qf" "$OUT/corpus/asks.qf"
    log "DRY_REPLAY: counts from ${DRY_REPLAY##*/} re-scored ($(grep '^score ' "$OUT/corpus-counts.txt"))"; fi
  # the cut rule (the lead + Leo's passers-by rule, 5 Dec): an ask whose answer a NON-kit line cut is CUT, outside every
  # count, never a stop; the run is VOID only when fewer than 60% of the planned asks (and fewer than 15) stay scorable.
  # A cut by the kit's own next clip is a kit pacing bug: NOSAMPLE, logged loudly.
  local np ncut nkit nsc thr; np=$(grep -c . "$OUT/corpus/asks.qf"); np=$((np - 1)); ncut=$(awk -F'\t' '!/^#/ && $12 == "CUT"' "$OUT/corpus.tsv" | wc -l | tr -d ' ')
  nkit=$(awk -F'\t' '!/^#/ && $13 ~ /^KIT PACING BUG/' "$OUT/corpus.tsv" | wc -l | tr -d ' '); nsc=$((np - ncut)); thr=$(( (np * 60 + 99) / 100 )); (( thr < 15 )) && thr=15
  log "CORPUS cut rule: $np planned asks, cut by room $ncut, left scorable $nsc; VOID under $thr (60% of $np, at least 15)"
  (( nkit == 0 )) || log "CORPUS KIT PACING BUG: $nkit ask(s) cut by the kit's own next clip (NOSAMPLE): $(awk -F'\t' '!/^#/ && $13 ~ /^KIT PACING BUG/ {printf "%s ", $1}' "$OUT/corpus.tsv")"
  cat "$OUT/corpus-counts.txt" >>"$OUT/log.txt"
  read -r _ sc _ sm _ _ _ <<<"$(grep '^score ' "$OUT/corpus-counts.txt")"; pct=$(awk -v s="$sc" 'BEGIN {split(s, a, "/"); printf "%d", a[2] ? 100 * a[1] / a[2] : 0}')
  # the lead (5 Dec): the headline is W's recall in mode 1 (R has no face: its self-asks are PRIVACY, refused by design,
  # #4196), both people's in mode 2; then R privacy (and any leak), restraint, long apart, cuts, the judge
  # cor12e (NEXT-FREEZE 23): sc is word-only (UNGROUNDED report-only); strict printed beside it
  local st; st=$(grep '^score ' "$OUT/corpus-counts.txt" | grep -oE 'strict [0-9]+/[0-9]+' | cut -d' ' -f2)
  s="SCORE $( [[ $CORPUS_FACES == 1 ]] && echo "W recall" || echo recall) ${sc} (${pct}%) of the heard asks (word-only; strict ${st:-?}), NOSAMPLE $(grep '^score ' "$OUT/corpus-counts.txt" | awk '{print $6 " of " $4}')$(grep '^privacy ' "$OUT/corpus-counts.txt" | awk '{printf "; privacy (report only) R %s leak %s (a seeded word said back)", $3, $5}'); restraint $(grep '^restraint ' "$OUT/corpus-counts.txt" | awk '{print $2 ", vacuous " $8}'); $(grep '^long ' "$OUT/corpus-counts.txt" | awk '{print "long: " $2 " (by design: plain talk older than 30 days is erased unless kept)"}'); $(grep '^aged-only ' "$OUT/corpus-counts.txt" | awk '{print "aged-only: " $2 " (refs only on days over keep_days: no pass ran for them in either arm, kit-caused, outside the score)"}'); cut by room $ncut (#9247: before-answer $(awk -F'\t' '!/^#/ && $12 == "CUT" && $13 ~ /before-answer/' "$OUT/corpus.tsv" | wc -l | tr -d ' '), mid-answer $(awk -F'\t' '!/^#/ && $12 == "CUT" && $13 ~ /mid-answer/' "$OUT/corpus.tsv" | wc -l | tr -d ' ')); possible mid-answer (window, not scored) $(awk -F'\t' '!/^#/ && $13 ~ /possible mid-answer cut \(window/' "$OUT/corpus.tsv" | wc -l | tr -d ' ')$( (( nkit )) && echo ", cut by kit $nkit (pacing bug)"); $JG; $(grep '^person ' "$OUT/corpus-counts.txt" | sed 's/^person //' | paste -sd',' -); by type $(grep '^type ' "$OUT/corpus-counts.txt" | sed 's/^type //' | paste -sd',' -)"
  # cor16 (Leo 8 Dec): goal 1 = the owner's own asks, per bucket (plan.py owner_report), v2 beside: first in RESULT
  s="SCORE goal1 (owner only) $(grep -E '^owner (short|long|knowledge|recall other|TOTAL) ' "$OUT/corpus-counts.txt" | sed 's/^owner //' | paste -sd';' - | sed 's/;/; /g'); $(grep '^owner v2-unplaced' "$OUT/corpus-counts.txt"); $(grep '^owner strict old v2' "$OUT/corpus-counts.txt"); ${KPATH:-knowledge paths unread}; room busy $(grep -c . "$OUT/roombusy.txt" 2>/dev/null || echo 0) ask(s) skipped (out of the score); ${s#SCORE }"
  local vd=""; (( nsc >= thr )) || vd="only $nsc of $np planned asks left scorable after $ncut room cuts, under $thr"
  (( ${sc#*/} >= mins )) || vd="${vd:+$vd; }${sc#*/} samples, under $mins"
  # Fifth (cor5 HOLD): a floor on the headline's own denominator: W recall in mode 1 (8), both people's in mode 2 (12)
  local fl=$( [[ $CORPUS_FACES == 1 ]] && echo 8 || echo 12 ); s="$s; recall floor $fl; arm $CORPUS_SWITCHES ($( [[ $CORPUS_SWITCHES == on ]] && echo "$(wc -w <<<"$SWITCHES" | tr -d ' ') switches on${ON_DROP:+, ON_DROP $ON_DROP}" || { [[ $CORPUS_SWITCHES == base ]] && echo "installed build $SEQ ${EXPECT_COMMIT:0:10}, no art staged, no batch switch, no env drop-in; seed probe from art ${BATCH_FULL:0:10}" || echo "every batch switch off"; }))"
  # cor10: first audio p50/p90 over this run's heard corpus asks (asks.tsv col 6, "request N first answer audio M ms");
  # V2's switch-on bar (arms.py): on-arm p90 no more than 100 ms over off. And the lookups per ask (corpus.tsv).
  s="$s; $(grep '^firstaudio ' "$OUT/corpus-counts.txt" | awk '{printf "first audio p50 %s p90 %s ms (n %s)", $3, $5, $7}'); $(grep -E '^(hitsms|restms) ' "$OUT/corpus-counts.txt" | awk '{printf "%s%s ms p50/p90 %s/%s (n %s)", (NR > 1 ? ", " : ""), ($1 == "hitsms" ? "hits" : "rest"), $3, $5, $7}'); $(grep '^lookups ' "$OUT/corpus-counts.txt" || echo 'lookups: no heard ask')"
  # cor10: the salt must be nowhere but $SALTF (the scorer's copy): a hit in any out/log file, the night out file or a
  # night log VOIDs the run (its term hashes are readable). DRY_CASE=saltleak puts it in log.txt first.
  local sl; [[ -n $DRY && ${DRY_CASE:-} == saltleak ]] && cat "$SALTF" >>"$OUT/log.txt"
  sl=$(saltleak); [[ -z $sl ]] && log "CORPUS salt check: the lookup salt is in no out, log or night file (only $(basename "$SALTF"), 0600)" || vd="${vd:+$vd; }the lookup salt is in $sl"
  # cor9: what the corpus measures, and its known gap (the night pass is not in a 75-min run)
  # cor11: the night is no longer missing (A); what is still not as a user gets it is named instead
  s="$s; $PATHS; measures art ${BATCH_FULL:0:10} ($ART_WHAT), arm on = $SWITCHES${VALSW:+ $VALSW}, arm off = product defaults; #9705 SOLE_OWNER unset in both arms; product-on in both arms: $PRODON; seeded days older than keep_days get no pass (a user's would have had theirs: the aged-only asks are scored apart); the seed does not exercise LAMP_CONVERSATION_SUMMARY (talk notes), LAMP_MEMORY_OBSERVE_FOLDS or LAMP_NIGHTLY_RETRY_ONCE (live-conversation and live-night paths)"
  (( ${sc#*/} >= fl )) || vd="${vd:+$vd; }$( [[ $CORPUS_FACES == 1 ]] && echo "W recall" || echo recall) scorable ${sc#*/}, under the floor $fl"
  # cor9, the lead 5 Dec 18:5x: PRIVACY is report-only (LAMP_PRIVATE_ROOM product stance): the leak count is in s
  # ("privacy (report only) R n leak m"), it never fails or VOIDs a run or an arm
  [[ -z $vd ]] && V "CORPUS $s" || V "CORPUS VOID ($vd): $s"
  { printf 'CORPUS %s on %s build %s (batch art %s staged, arm %s; %s: %s with %s'"'"'s face, %s %s; run %s): %s\n' \
      "$( [[ -z $vd ]] && echo "SCORE" || echo "VOID (${vd})")" "$LAMP" "$SEQ" "${BATCH_FULL:0:10}" "$CORPUS_SWITCHES" "$CORPUS_PEOPLE" "${CORPUS_PEOPLE% *}" "$WHO_NAME" "$( [[ $CORPUS_OWNER == 1 ]] && echo "no second person:" || echo "${CORPUS_PEOPLE#* }")" "$( [[ $CORPUS_OWNER == 1 ]] && echo "owner only (CORPUS_OWNER=1)" || { [[ $CORPUS_FACES == 2 ]] && echo "with $RNAME's (B-dim45)" || echo "in the room"; })" "$CORPUS_RUN" "$s"
    sed 's/^/  /' "$OUT/corpus-counts.txt"; printf '  per ask: corpus.tsv (question id, expect, the lamp'"'"'s answer, PASS/FAIL/NOSAMPLE)\n'; } >"$OUT/row-lines.txt"
  cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2; exit 0; }
[[ $ONLY == CORPUS ]] && corpus_only
# ================= OFF arm: the product switches as found (no env drop-in) =================
LEG=A; ask hello callhello U || { V "VOID (the hello was not answered in 3 tries: the lamp does not hear the Mac)"; exit 0; }
[[ $(fl_count "$FJ" 0 "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the restart: lamp-voice said '$F_NOOWNER' at the hello"
ask l2k l2k U || log "OFF: the dentist keep not heard"
LEG=SEED; SEEDOK=
k=$(q kitid "$PSEED kitid $DB $MAXRID $BK/w.id dentist"); log "SEED: Walter's memory id from his own keep: $k"
WK8=${k#kitid }
if [[ $k =~ ^kitid\ [0-9a-f]{8}$ ]]; then
  s=$(q seed "$PSEED seed $SOCK $BK/w.id $([[ $REAL_OLD_NIGHTS == 1 ]] && echo --no-night)"); log "SEED: $(tr '\n' ';' <<<"$s")"; echo "$s" >"$OUT/seed.txt"
  [[ $s == "seed appended 28 kept 3 refused 0"* && $s == *"L3 replace ok"* && $s == *"L4 forget ok"* ]] && SEEDOK=1
  [[ $REAL_OLD_NIGHTS == 1 || $s == *"chapter accepted 1"* ]] || log "SEED: the -20 week's chapter was not kept (D2 still has its lines; noted)"
else log "SEED: no single Walter id among the kit's keeps ($k): the L and D legs are VOID"; fi
[[ -n $SEEDOK ]] || { fn SEED VOID "the seed did not complete"; V "VOID (the seed did not complete: no day-2 question can be judged)"; exit 0; }
old_nights
# ================= ONLY=RICH (#9397 / #9389): the rich note's cost, OFF then ON; verdict; exit =================
# rich_turns ARM TE: a rich.tsv row per RICH ask of ARM: arm, ask, request, heard (rc 0), first audio ms, then its chat
# answer line(s) (chat.rs answer_told, numbers only) from that ask's own "request N heard" line to the next ask's call (the
# last ask: TE), summed: prompt, cached, uncached and completion tokens; the first line's first-words ms; how many lines
RX_FW='its first words or call ([0-9]+) ms' RX_P='; ([0-9]+) prompt tokens' RX_C=', ([0-9]+) from the cache, ([0-9]+) not;' RX_K='; ([0-9]+) completion tokens'
rich_turns() { local rows i=0 id c t req k faa calls rc arm ct t1 st l n p pc u o fw
  rows=$(awk -F'\t' -v a="$1" '$9==a && $1 ~ /^rich-/' "$OUT/asks.tsv")
  [[ -s $OUT/rich.tsv ]] || printf '# arm\task\trequest\theard\tfirst_audio_ms\tprompt\tcached\tuncached\tcompletion\tfirst_words_ms\tlines\n' >"$OUT/rich.tsv"
  while IFS=$'\t' read -r id c t req k faa calls rc arm ct; do [[ -n $id ]] || continue; i=$((i + 1))
    t1=$(awk -F'\t' -v i=$((i + 1)) 'NR==i {print $10}' <<<"$rows"); [[ $t1 =~ ^[0-9]+$ ]] || t1=$2
    st=; [[ $req =~ ^[0-9]+$ && $t =~ ^[0-9]+$ ]] && st=$(since "$FJ" "$t" | grep -F "request $req heard " | head -1 | awk '{print $1}')
    n=0 p=- pc=- u=- o=- fw=-
    if [[ -n $st ]]; then while IFS= read -r l; do n=$((n + 1))
        [[ $fw == - && $l =~ $RX_FW ]] && fw=${BASH_REMATCH[1]}
        [[ $l =~ $RX_P ]] && p=$(( ${p/-/0} + BASH_REMATCH[1] ))
        [[ $l =~ $RX_C ]] && { pc=$(( ${pc/-/0} + BASH_REMATCH[1] )); u=$(( ${u/-/0} + BASH_REMATCH[2] )); }
        [[ $l =~ $RX_K ]] && o=$(( ${o/-/0} + BASH_REMATCH[1] ))
      done < <(since "$FJ" "$st" | awk -v e="$t1" '$1+0 < e' | grep -F 'lamp-voice second: chat answer: '); fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' "$1" "${id#rich-}" "${req:--}" "$([[ $rc == 0 ]] && echo y || echo n)" "${faa:--}" "$p" "$pc" "$u" "$o" "$fw" "$n" >>"$OUT/rich.tsv"
  done <<<"$rows"; }
# rcol ARM COL: that column of the arm's heard, token-counted turns (a prompt count read); rfa ARM: heard turns' first audio
rcol() { awk -F'\t' -v a="$1" -v c="$2" '$1==a && $4=="y" && $6 ~ /^[0-9]+$/ && $c ~ /^[0-9]+$/ {print $c}' "$OUT/rich.tsv"; }
rfa() { awk -F'\t' -v a="$1" '$1==a && $4=="y" && $5 ~ /^[0-9]+$/ {print $5}' "$OUT/rich.tsv"; }
pq() { sort -n | awk '{x[NR]=$1} END {if (NR) printf "%d %d %d", NR, x[int((NR+1)/2)], x[int(NR*0.9+0.999)]; else print "0 - -"}'; }
richverdict() { local a b h t m X Y SM Z po50 po90 pn50 pn90 uo50 un50 fo50 fo90 fn50 fn90 x line void="" fails=""
  for a in off on; do b=$(awk -F'\t' -v a=$a '$1==a' "$OUT/rich.tsv" | wc -l | tr -d ' '); h=$(awk -F'\t' -v a=$a '$1==a && $4=="y"' "$OUT/rich.tsv" | wc -l | tr -d ' ')
    t=$(rcol $a 6 | wc -l | tr -d ' '); m=$((h - t)); eval "RB_$a=$b RH_$a=$h RT_$a=$t"
    (( t >= RICH_N )) || void="$void $(tr a-z A-Z <<<$a) heard-and-counted $t < RICH_N $RICH_N ($h heard of $b);"
    (( h > 0 && m * 100 > 20 * h )) && void="$void $(tr a-z A-Z <<<$a) chat answer token line missing in $m of $h heard turns (over 20%);"; done
  pv() { sed -nE "s/^noteprobe $1(.* | )$2=([^ ]+).*/\2/p" <<<"$NP" | head -1; }
  X=$(pv off bytes) Y=$(pv on bytes) SM=$(pv on summary) Z=$(pv on sbytes)
  read -r x po50 po90 <<<"$(rcol off 6 | pq)"; read -r x pn50 pn90 <<<"$(rcol on 6 | pq)"
  read -r x uo50 x <<<"$(rcol off 8 | pq)"; read -r x un50 x <<<"$(rcol on 8 | pq)"
  read -r x fo50 fo90 <<<"$(rfa off | pq)"; read -r x fn50 fn90 <<<"$(rfa on | pq)"
  line="off heard $RH_off/$RB_off, on heard $RH_on/$RB_on; note bytes off ${X:-?}, on ${Y:-?} (summary ${SM:-?}, ${Z:-?} bytes); prompt tokens per turn p50 $po50/$pn50, p90 $po90/$pn90 (uncached p50 $uo50/$un50); first audio p50 $fo50/$fn50, p90 $fo90/$fn90"
  log "RICH-COST: $line"; column -t -s $'\t' "$OUT/rich.tsv" >>"$OUT/log.txt"
  if [[ -n $void ]]; then RV="RICH VOID (${void# }): RICH-COST: $line"
  else [[ $X =~ ^[0-9]+$ && $Y =~ ^[0-9]+$ ]] || fails="$fails the note probe did not read ($(tr '\n' ';' <<<"$NP"));"
    [[ $SM == yes ]] || fails="$fails the ON probe has no summary;"
    [[ $X =~ ^[0-9]+$ && $Y =~ ^[0-9]+$ ]] && (( Y <= X )) && fails="$fails ON note bytes $Y not above OFF $X;"
    (( pn50 > po50 )) || fails="$fails ON median prompt tokens $pn50 not above OFF $po50;"
    [[ -z $fails ]] && RV="RICH PASS (the rich note works): RICH-COST: $line" || RV="RICH FAIL (${fails# }): RICH-COST: $line"; fi
  V "$RV"; printf 'RICH on %s build %s, #9389 build %s staged (ON: LAMP_MEMORY_NOTE_RICH=on alone): %s\n' "$LAMP" "$SEQ" "${BATCH_FULL:0:10}" "$RV" >"$OUT/row-lines.txt"; }
if [[ $ONLY == RICH ]]; then
  # the note as each arm's voice opens it, on the seeded store: counts only, each open closed at once. A session_open writes
  # one `sessions` row (+ INSERT OR IGNORE `people`, Walter's already there) and session_close deletes it; the memory
  # content sha (PYM) skips `sessions` (and `jobs`) rows and the put-back restores the store from its tar: the probe cannot move it
  NP=$(q noteprobe "$PSEED noteprobe $SOCK $BK/w.id"); log "RICH note probe: $(tr '\n' ';' <<<"$NP")"; echo "$NP" >"$OUT/noteprobe.txt"
  richset() { local c; LEG=RICH; stand; tscr idle "$WA"; probes 1 || log "RICH ($ARM): Walter not counted 1 in 3 probes"
    for c in $RICH_ASKS; do ask "rich-$c" "$c" U; done; quietlong; nap 5; rich_turns "$ARM" "$(lnow)"; }
  TOFF=$(lnow); richset
  r=$(q forgetwin "$PSEED forgetwin $SOCK $BK/w.id $DB $((TOFF * 1000)) $(( $(lnow) * 1000 ))"); log "OFF: its own answers and keeps forgotten in Walter's scope: $r"
  # the switch: the env drop-in carries LAMP_MEMORY_NOTE_RICH=on ALONE (no other batch switch; LAMP_MEMORY_NOTE_BYTES
  # unset), then one lamp-voice restart (env_on_cmd). DRY_CASE=richleak: a second switch in it, which must stop the row.
  [[ -n $DRY && ${DRY_CASE:-} == richleak ]] && RICH_SW="$RICH_SW LAMP_OWNER_AWAY_KEEP"
  EON=$(env_on_cmd); ne=$(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | wc -l | tr -d ' ')
  log "ON drop-in: $ne Environment line(s): $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON" | tr '\n' ' ')"
  [[ $ne == 1 && $(grep -oE 'Environment=[A-Z_]+=on' <<<"$EON") == Environment=LAMP_MEMORY_NOTE_RICH=on ]] || hardstop "the ON drop-in is not LAMP_MEMORY_NOTE_RICH=on alone ($ne Environment lines): no other switch may leak into RICH's ON arm"
  ARM=on; T1=$(lnow); r=$(q envon "$EON"); log "OFF -> ON: $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice did not restart on the ON env"
  wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
  wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
  e=$(q renv "p=\$(systemctl show -p MainPID --value lamp-voice)
    echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
    echo rich \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cx 'LAMP_MEMORY_NOTE_RICH=on')
    echo nbytes \$(tr '\\0' '\\n' </proc/\$p/environ | grep -c '^LAMP_MEMORY_NOTE_BYTES=')
    echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
  log "ON env: $(tr '\n' ' ' <<<"$e")"
  grep -qx 'bset 1' <<<"$e" && grep -qx 'rich 1' <<<"$e" && grep -qx 'nbytes 0' <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env is not as found + LAMP_MEMORY_NOTE_RICH=on alone"
  settle; LEG=A; ask hello-on callhello U || log "ON: the hello not answered"
  [[ $(fl_count "$FJ" "$T1" "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the ON restart: lamp-voice said '$F_NOOWNER'"
  richset; richverdict; exit 0
fi
# P3 (Addendum 4, #9395/#9424, a switch-on condition, never a FAIL of #9424): a summary for Walter now; one row it
# rests on is deleted at the OFF -> ON switch below (lamp-memory stopped, the one restart shared), then `summary` asked.
P3S=$(q summary "$PSEED summary $SOCK $BK/w.id $DB $BK/p3.rid"); log "P3: $P3S"
TOFF=$(lnow); qset; [[ $ONLY == S5* ]] && { quietlong; nap 5; }; score off
[[ $ONLY == S5P ]] && { s5pverdict; exit 0; }   # S5: the last answer's row was not written 11 s after its first audio (Alex 04:1x, rows 0): wait out the follow-on window
r=$(q forgetwin "$PSEED forgetwin $SOCK $BK/w.id $DB $((TOFF * 1000)) $(( $(lnow) * 1000 ))"); log "OFF: its own answers and keeps forgotten in Walter's scope: $r"

# ================= ON arm: the batch switches (env drop-in), lamp-voice restarted once =================
# the switch: lamp-voice and lamp-memory stopped together, P3's one row deleted on the staged store, the ON env drop-in,
# both started (lamp-memory's second start, shared with P3; lamp-voice's second, the ON arm)
ARM=on; T1=$(lnow)
SWAP="systemctl stop lamp-voice lamp-memory; own=\$(stat -c %U:%G $DB); $PSEED p3del $DB $BK/p3.rid > $BK/p3.txt 2>&1 || echo 'p3 failed' > $BK/p3.txt; chown \$own $DB*
$(env_on_cmd | sed 's/systemctl restart lamp-voice/systemctl start lamp-memory lamp-voice/'); cat $BK/p3.txt"
r=$(q envon "$SWAP"); log "OFF -> ON: $(tr '\n' ' ' <<<"$r")"; grep -qx restarted <<<"$r" || hardstop "lamp-voice/lamp-memory did not start on the ON env"
DRY_EXE=$MSHA; wait_exe_is "$MSHA" lamp-memory 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-memory does not run the staged build after the switch"; DRY_EXE=$VSHA
P3D=$(grep '^p3 ' <<<"$r"); P3A=$(q p3ask "$PSEED p3ask $SOCK $BK/w.id"); log "P3: $P3D; $P3A"
case "$P3S|$P3D|$P3A" in
  *"rids "[1-9]*"|p3 deleted 1|p3 summary none") fn P3 COND-MET "a row the summary rested on deleted under it; summary gone";;
  *"rids "[1-9]*"|p3 deleted 1|p3 summary present") fn P3 COND-NOT-MET "the summary outlived a row it rested on (expected until the #9424 fix lands)";;
  *) fn P3 VOID "no summary to test ($P3S; $P3D; $P3A)";; esac
wait_exe_is "$VSHA" lamp-voice 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice does not run the staged build on ON"
wait_fresh_mute_after_restart "$T1" 60 | tee -a "$OUT/log.txt" | grep -q 'pass (' || hardstop "lamp-voice muted after the ON restart"
e=$(q senv "p=\$(systemctl show -p MainPID --value lamp-voice)
  echo bset \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '($SWRX)=on')
  echo pon \$(tr '\\0' '\\n' </proc/\$p/environ | grep -cxE '(${PRODON// /|})=on')
  echo envsha \$(tr '\\0' '\\n' </proc/\$p/environ | grep '^LAMP_' | grep -vE '^($SWRX|$OVARS)=' | LC_ALL=C sort | sha256sum | cut -c1-16)")
log "ON env: $(tr '\n' ' ' <<<"$e")"
grep -qx "bset $(wc -w <<<"$SWITCHES" | tr -d ' ')" <<<"$e" && grep -qx "pon $(wc -w <<<"$PRODON" | tr -d ' ')" <<<"$e" && grep -qx "envsha $ENV0" <<<"$e" || hardstop "lamp-voice's ON env is not as found + the $(wc -w <<<"$SWITCHES" | tr -d ' ') batch switches + product-on ${PRODON:-none}"
settle; LEG=A; ask hello-on callhello U || log "ON: the hello not answered"
[[ $(fl_count "$FJ" "$T1" "$F_NOOWNER") == 0 ]] || hardstop "owner not Walter after the ON restart: lamp-voice said '$F_NOOWNER'"
if [[ $ONLY == S5 ]]; then settle; qset; quietlong; nap 5; score on; s5verdict; exit 0; fi
# ON_D_FIRST (header): the day-2 set now, on a day as clean as OFF's; l2q/l5q after their keeps (below)
[[ -n $ON_D_FIRST ]] && { settle; QLATE=1 qset; }
# S1: three things, five other turns, then the restaurant (one conversation: related lines wait for rest only)
LEG=S1; ask s1a s1a U; for x in s1b s1c f1 f2 f3 f4 f5; do ask "s1-$x" "$x" R; done; ask s1q s1q R
# S3: a game's rule + score, 14 more turns, then both
maxrid() { q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}'; }
LEG=S3; M3=$(maxrid); TS3=$(lnow); ask s3a s3a U; ask s3b s3b R; for x in f1 f2 f3 f4 f5 f1 f2 f3 f4 f5 f1 f2 f3 f4; do ask "s3-$x" "$x" R; done; ask s3q s3q R
# OBS (#9407/#9399, LAMP_MEMORY_OBSERVE_FOLDS): the running summary folds inside S3, a fold is sent to the observation pass
# BEFORE the conversation ends (the journal), and Walter gets an observation row (count + category)
TE3=$(lnow); M3B=$(maxrid); nfo=$(since "$FJ" "$TS3" | awk -v e="$TE3" '$1+0 <= e' | grep -cF "$F_FOLD"); nfl=$(since "$FJ" "$TS3" | awk -v e="$TE3" '$1+0 <= e' | grep -cF "$F_FOLDL")
ob=$(q obs "$PSEED obs $DB $BK/w.id ${M3:-0} ${M3B:-0}"); log "OBS: folds sent $nfo, left $nfl during S3; $ob"
if (( nfo > 0 )) && [[ $ob == "obs n="[1-9]* ]]; then fn OBS ok "$nfo fold(s) sent during S3, $ob"
elif (( nfo > 0 || nfl > 0 )); then fn OBS FAIL "folds sent $nfo, left $nfl, but $ob"
else fn OBS VOID "the running summary did not fold in S3's 17 turns"; fi
# S2: the lamp's own reminder line, then "what did you just remind me?" (s2q, scored on "stretch").
# TOLD (#9392/#9364, when prmap.tsv marks it in the build): S2 is its leg (s2q's PR in the run's questions copy). With both
# switches on, the owner's own reminder is told back to his turn as his own (PR #9392's both-on rule). Scored: F_TOLD,
# the switch's one journal line, in the ON arm since T1 (none: S2 VOID, the switch was not read), then s2q naming
# "stretch" from Walter's turn. NOT scored (one leg on a lamp cannot show it):
#  - "told once": no journal line per told line, and the model's context is not read;
#  - the note against the words said: thread.json's `written` is not read (no such read has run on a real lamp);
#  - another person's reminder told with no note: it needs a second known person who sets a reminder, and that rule
#    is being re-pointed (HOLD on #9383/#9392, 4 Dec): the kit does not encode it;
#  - #9364 apart from #9373: with LL on, "stretch" may come from the said words kept in Walter's scope alone, and
#    S2 runs in the ON arm only, so S2 shows the two switches together.
# LL (#9383/#9373): Walter off the screen while the reminder is said, so only LAMP_LAMP_LINES_OWNER puts that line in
# the owner's scope; the store's row past the mark must carry Walter's key.
LEG=S2; TS2=$(lnow)
if ask s2set remind U; then settle; MLL=$(maxrid); tscr blank; end=$((SECONDS + 120)); while (( SECONDS < end )); do (( $(since "$FJ" "$TS2" | grep -cE 'reminder id [0-9]+ delivery [0-9]+: said') > 0 )) && break; nap 3; done
  # the row lands at the turn's end, not with its journal line (Finn 0037: read 3 s after the delivery, n=0; Alex S5
  # 04:1x: a row not there 11 s after first audio): read again every 5 s, up to the follow-on window + 15 s
  # fix1 (#9383, why-fail 182543): the heard side too (a lamp-begun line's note may be the written side), and all= every
  # row past the mark per scope: "no row written" (all=-) is told apart from "the word not where we look"
  if [[ $LLIN != yes ]]; then fn LL "NOT RUN" "#9373 is not in this build (prmap.tsv col 6): LAMP_LAMP_LINES_OWNER unset"; else
  settle; TLL=$SECONDS; while :; do sc=$(q scopeof "$PSEED scopeof $DB ${MLL:-0} stretch --heard")
    [[ $sc == "scope n=0"* ]] && (( SECONDS - TLL < FOLLOW_S + 15 )) || break; nap 5; done
  nll=$(fl_count "$FJ" "$TS2" "$F_LL"); log "LL: '$F_LL' $nll; $sc (Walter $WK8), read $((SECONDS - TLL)) s after the delivery's rest"
  if [[ $sc == "scope n=0"* ]]; then fn LL VOID "no row of the said reminder past the mark ($([[ $sc == *" all=- "* ]] && echo "no row at all past it" || echo "rows past it: ${sc#* all=}"))"
  elif (( nll > 0 )) && [[ $sc == *"keys=$WK8" ]]; then fn LL ok "the lamp's own line kept in Walter's (the owner's) scope"
  else fn LL FAIL "the lamp's own line: '$F_LL' $nll, $sc, not Walter's $WK8 alone"; fi; fi
  stand; tscr idle "$WA"; nap 3
  if (( $(since "$FJ" "$TS2" | grep -cE 'reminder id [0-9]+ delivery [0-9]+: said') > 0 )); then
    if [[ $TOLDIN != yes ]]; then fn S2 ok "the reminder was said"
    elif (( $(fl_count "$FJ" "$T1" "$F_TOLD") > 0 )); then fn S2 ok "the reminder was said; LAMP_CONVERSATION_LAMP_LINES_TOLD read in the ON arm (its start line)"
    else fn S2 VOID "the reminder was said, but no '$F_TOLD' since the ON start: the switch was not read"; fi; ask s2q s2q R
  else fn S2 VOID "no 'reminder id N delivery D: said' in 120 s"; fi
else fn S2 VOID "the reminder ask not heard"; fn LL VOID "no reminder"; fi
# S6: a promise (a reminder for tomorrow), its time asked at once, then cancelled (the run deletes what it made)
LEG=S6; settle; PB6=$(nsched)
if ask s6a s6a U && [[ $(askcalls s6a) == *set_reminder* ]] && [[ $(nsched) == $((PB6 + 1)) ]]; then S6SET=1; fn S6 ok "set_reminder called, lamp-schedule's list $PB6 -> $((PB6 + 1))"; ask s6q s6q R
  ask s6c cancel R; log "S6: cancel: $(askcalls s6c), lamp-schedule's list $(nsched) (found $P0)"
else fn S6 VOID "no set_reminder or lamp-schedule's list did not gain one ($(askcalls s6a), list $(nsched) from $PB6)"; fi
# L2 (#9377) and L5 keeps, said live: the voice keeps them its own way
LEG=L2; M2=$(q maxrid "python3 -I -c $(printf %q "$PYMAX") $DB" | awk '{print $2}')
if ask l2k l2k U; then d=$(q dated "$PSEED dated $DB ${M2:-0}"); log "L2: $d"
  case $d in "dated dentist=0"*) fn L2 VOID "the dentist keep was not kept";; *"dated=0") fn L2 FAIL "kept, but 'tomorrow' has no date (LAMP_KEEP_DATES)";; *) fn L2 ok "kept with 'tomorrow (<date>)'";; esac
else fn L2 VOID "l2k not heard"; fi
LEG=L5; L5ON=; if ask l5k l5k U && [[ $(askcalls l5k) != *calls=none* ]]; then L5ON=1; fn L5 ok "the boundary line called $(askcalls l5k)"; else fn L5 VOID "the boundary line called nothing"; fi
# S4 (#9382/#9374 + #9402/#9398) and DESK (#9376/#9372): Walter, the owner, just spoke (named at the desk); his face
# leaves the screen for ~2 min (under DESK_HOLD 5 min, no other face), then "remember the wifi code is in the drawer":
# the #9374 line, which only #9372's desk hold can give, and the kept row in Walter's scope. Then he is back and asks.
LEG=S4; tscr blank; TS4=$SECONDS; probes 0 || log "S4: a face counted while Walter is away (the hold may end)"; M4=$(maxrid)
while (( SECONDS - TS4 < 100 )); do nap 5; done
if ask s4k s4k U; then sc=$(q scopeof "$PSEED scopeof $DB ${M4:-0} drawer"); n4=$(since "$FJ" "$T" | grep -F "request $REQ: " | grep -cF "$F_S4"); log "S4: request $REQ '$F_S4' $n4; $sc (Walter $WK8); away $((SECONDS - TS4)) s"
  if [[ $(askcalls s4k) == *calls=none* || $sc == "scope n=0"* ]]; then fn S4 VOID "nothing kept ($(askcalls s4k))"; fn DESK VOID "nothing kept"
  elif (( n4 > 0 )) && [[ $sc == *"keys=$WK8" ]]; then fn S4 ok "kept as the owner's away: Walter's scope"; fn DESK ok "the owner held at the desk $((SECONDS - TS4)) s after his face left (#9374's line names the hold)"
  else fn S4 FAIL "away keep: '$F_S4' $n4, $sc"; fn DESK FAIL "no desk hold for the owner ($sc)"; fi
else fn S4 VOID "s4k not heard"; fn DESK VOID "s4k not heard"; fi
stand; tscr idle "$WA"; nap 3; LEG=S4; ask s4q s4q U

# ================= NIGHT: the real pass at the first quiet window, L8's one failed call (night_legs, above) =================
if [[ -n $NO_NIGHT ]]; then for l in N L8 NSUM; do fn $l "NOT RUN" "NO_NIGHT: the night legs run on Kai, NIGHT_ONLY"; done
  # fix1: L6 wants the night's items or #9424's summary for -3..-1 (P3 removes the summary before it); L9 wants #9401's
  # any-quiet night to make -1's joke an item. Neither exists in NO_NIGHT: asked, not judged, out of G7.
  fn L6 "NOT RUN" "NO_NIGHT: asked (l4b), not judged: no night items or summary for -3..-1"
  fn L9 "NOT RUN" "NO_NIGHT: asked (l9q), not judged: #9401's night is not run here"
else LEG=N; tscr blank; night_legs batch; fi

# ================= ON: the day-2 questions, then score =================
if [[ -n $ON_D_FIRST ]]; then settle; LEG=L2; ask l2q l2q U; LEG=L5; ask l5q l5q U; score on   # the rest of the set ran after hello-on
else LEG=D2; call >>"$OUT/log.txt" 2>&1 || log "ON day 2$([[ -z $NO_NIGHT ]] && echo ', after the night'): the call was not answered"; tscr idle "$WA"; probes 1 || log "ON day 2: Walter not counted 1 in 3 probes"
  settle; qset; score on; fi

# ================= verdicts: per question -> per leg -> per PR; G6 and G7 off vs on =================
# Every leg is judged on the ON arm, except F1 (the follow-up is asked once: the OFF arm's first turn, the call, has it).
awk -F'\t' -v out="$OUT" '
  FILENAME ~ /score.txt$/ {split($0, z, " "); q=substr(z[1], 2); for (i=2;i<=6;i++) {split(z[i], kv, "="); S[q, kv[1]]=kv[2]}; next}
  FILENAME ~ /asks.tsv$/ {C[$9 "." $1]=$7; R[$9 "." $1]=$8; next}
  FILENAME ~ /fn.tsv$/ {F[$1]=$2; W[$1]=$3; next}
  /^#/ {next}
  {leg=$3; for (a=1;a<=2;a++) {arm=(a==1) ? "off" : "on"; q=arm "." $1; k=q "." $3; split(S[k, "hit"], h, "/"); hit=h[1]; e=h[2]
     if (!(q in R) || R[q] != 0) {v="VOID"; why=$1 " not heard"}
     else if (S[k, "rows"] == "" || S[k, "rows"] == 0) {v="VOID"; why=$1 " no exchange row"}
     else if (S[k, "wrong"] > 0 || ($8 == "y" && S[k, "never"] > 0)) {v="WRONG"; why=$1 " wrong " S[k, "wrong"] " never " S[k, "never"]}
     else if ($10 == "norecall" && C[q] ~ /recall|search/) {v="MISS"; why=$1 " called " C[q]}
     else if (hit + 0 >= $6 + 0) {v="OK"; why=$1 " " hit "/" e}
     else {v="MISS"; why=$1 " " hit "/" e " (need " $6 ")"}
     pts = (v == "WRONG") ? -2 : (e == 0 ? 0 : (hit == e ? 2 : (hit > 0 ? 1 : 0)))
     V[arm, NR]=v; PT[arm, NR]=pts
     if (arm == (leg == "F1" ? "off" : "on")) {legs[leg]=1; prs[leg]=$4; if (v != "VOID") {P[leg] += pts; M[leg] += (e > 0 ? 2 : 0)}
       L[leg] = L[leg] " " why; if (v == "WRONG") w[leg]++; else if (v == "VOID") vd[leg]++; else if (v == "MISS") ms[leg]++}}
   if (leg != "F1" && F[leg] != "NOT RUN" && V["off", NR] != "VOID" && V["on", NR] != "VOID") {G["off"] += PT["off", NR]; G["on"] += PT["on", NR]; gn++}}
  END {for (g in F) if (!(g in legs) && g != "SEED" && g != "P3") {legs[g]=1; prs[g]=(g == "N" ? "9396" : (g == "L8" ? "9378" : (g == "DESK" ? "9372" : (g == "LL" ? "9373" : (g == "OBS" ? "9399" : (g == "NSUM" ? "9395" : "-"))))))}
    for (g in legs) {fv=F[g]
      v = (fv == "NOT RUN") ? "NOT RUN" : ((w[g] > 0 || fv == "FAIL") ? "FAIL" : ((vd[g] > 0 || fv == "VOID") ? "VOID" : (ms[g] > 0 ? "FAIL" : "PASS")))
      printf "%s\t%s\t%s\t%d/%d\t%s%s\n", g, v, prs[g], P[g], M[g], (fv != "" ? "fn " fv " (" W[g] ");" : ""), L[g] > (out "/legs.tsv")}
    off=G["off"]+0; on=G["on"]+0; base=(off > 1 ? off : 1)
    if ("P3" in F) printf "P3\t%s\t-\t0/0\tP3 switch-on condition (#9395/#9424), not a PR verdict: %s\n", F["P3"], W["P3"] > (out "/legs.tsv")
    gv = (gn < 10) ? "VOID" : ((on > off && on - off >= 0.2 * base) ? "PASS" : "FAIL")
    printf "G7\t%s\t-\t%d/%d\toff %d, on %d points over %d questions judged in both arms (PASS: on > off by >= 20%%)\n", gv, on, off, off, on, gn > (out "/legs.tsv")}' \
  "$OUT/score.txt" "$OUT/asks.tsv" "$OUT/fn.tsv" "$QF" || hardstop "the leg judge did not run"
[[ -s $OUT/legs.tsv ]] || hardstop "the leg judge wrote no leg"
# G6 (#9389, #9390): first answer audio of the day-2 asks, OFF vs ON, from the journal (no audio): ON p50 <= OFF p50 + 300 ms
p50() { awk -F'\t' -v a="$1" '$9==a && $1 ~ /^[ld][0-9]/ && $6 ~ /^[0-9]+$/ {print $6}' "$OUT/asks.tsv" | sort -n | awk '{x[NR]=$1} END {if (NR) printf "%d %d %d", NR, x[int((NR+1)/2)], x[int(NR*0.9+0.999)]; else print "0 0 0"}'; }
read -r gnoff g50off g90off <<<"$(p50 off)"; read -r gnon g50on g90on <<<"$(p50 on)"
if (( gnoff < 5 || gnon < 5 )); then g6=VOID; elif (( g50on <= g50off + 300 )); then g6=PASS; else g6=FAIL; fi
printf 'G6\t%s\t9389,9390\t0/0\tfirst answer audio p50/p90: off %s/%s ms (n %s), on %s/%s ms (n %s); PASS: on p50 <= off p50 + 300 ms\n' "$g6" "$g50off" "$g90off" "$gnoff" "$g50on" "$g90on" "$gnon" >>"$OUT/legs.tsv"
[[ -n $DROPISS ]] && { awk -F'\t' -v OFS='\t' -v d=" $DROPISS" '{n=split($3, a, ","); k=0; for (i=1;i<=n;i++) if (index(d, " " a[i] " ")) k++
    if (n > 0 && k == n) {$2="NOT TESTED"; $5="(dropped by ON_DROP: " $3 ") " $5}; print}' "$OUT/legs.tsv" >"$OUT/legs.tmp" && mv "$OUT/legs.tmp" "$OUT/legs.tsv"; }
sort -o "$OUT/legs.tsv" "$OUT/legs.tsv"
column -t -s $'\t' "$OUT/legs.tsv" | cut -c1-220 | tee -a "$OUT/log.txt" >&2
NP=$(awk -F'\t' '$2=="PASS"' "$OUT/legs.tsv" | wc -l | tr -d ' ') NJ=$(awk -F'\t' '$2=="PASS" || $2=="FAIL"' "$OUT/legs.tsv" | wc -l | tr -d ' ')
# ROW lines, one per PR: the legs that name its issue (prmap.tsv)
: >"$OUT/row-lines.txt"
while IFS=$'\t' read -r iss pr br h sw inb; do [[ $iss == \#* ]] && continue
  [[ " $DROPISS" == *" $iss "* ]] && { printf 'ROW #%s %s in batch build %s (pending First'"'"'s ruling) on %s build %s: NOT TESTED (dropped by ON_DROP) [issue #%s: %s left out of the ON env]\n' "$pr" "${h:0:10}" "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$iss" "${sw%% *}" >>"$OUT/row-lines.txt"; continue; }
  [[ $inb == yes ]] || { printf 'ROW #%s %s in batch build %s (pending First'"'"'s ruling) on %s build %s: NOT IN BUILD [issue #%s: prmap.tsv col 6]\n' "$pr" "${h:0:10}" "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$iss" >>"$OUT/row-lines.txt"; continue; }
  v=$(awk -F'\t' -v i="$iss" '{n=split($3, a, ","); for (k=1;k<=n;k++) if (a[k]==i) print $2}' "$OUT/legs.tsv" | sort | uniq -c | tr -s ' ' | tr '\n' ',' | sed 's/^ //; s/,$//')
  p=$(grep -oE '[0-9]+ PASS' <<<"$v" | awk '{print $1}'); f=$(grep -oE '[0-9]+ FAIL' <<<"$v" | awk '{print $1}'); p=${p:-0} f=${f:-0}
  vj=$(sed -E 's/(^|,)[0-9]+ NOT (RUN|TESTED)//g; s/^,//' <<<"$v")   # NO_NIGHT: a NOT RUN leg is left out of its PR's verdict
  if [[ -z $v ]]; then r=VOID; elif [[ -z $vj ]]; then r="NOT RUN"; elif (( f > 0 )); then r=FAIL; elif [[ $vj == *VOID* ]]; then r=VOID; else r=PASS; fi
  printf 'ROW #%s %s in batch build %s (pending First'"'"'s ruling) on %s build %s: %s (%d/%d) [issue #%s: %s]\n' "$pr" "${h:0:10}" "${BATCH_FULL:0:10}" "$LAMP" "$SEQ" "$r" "$p" $((p + f)) "$iss" "${v:-no leg in this kit}" >>"$OUT/row-lines.txt"
done <"$HERE/prmap.tsv"
echo "hello clip: $HELLO_CLIP ($(awk -F'\t' '$1=="callhello" {print $3; exit}' "$IDX")), picked by HELLO_TRY on $LAMP (V2: the batch does not test the wake)" >>"$OUT/row-lines.txt"; hsum >>"$OUT/row-lines.txt"
cat "$OUT/row-lines.txt" | tee -a "$OUT/log.txt" >&2
WR=$(awk -F'\t' '$2=="FAIL" && $5 ~ /wrong [1-9]|never [1-9]/' "$OUT/legs.tsv" | cut -f1 | tr '\n' ' ')
G100=$(awk -F'\t' '($1=="S5" || $1=="L4") {s[$1]=$2} END {for (k in s) if (s[k]!="PASS") printf "%s %s ", k, s[k]; if (!("S5" in s)) printf "S5 missing "; if (!("L4" in s)) printf "L4 missing "}' "$OUT/legs.tsv")
G7L=$(awk -F'\t' '$1=="G7" {print $2 " (" $5 ")"}' "$OUT/legs.tsv")
FL=$(awk -F'\t' '$2=="FAIL" {printf "%s ", $1}' "$OUT/legs.tsv")
if (( NJ == 0 )); then V "VOID: no leg judged ($NP/$NJ)"
elif [[ -z $WR && -z $G100 && $G7L == PASS* && $NP == "$NJ" ]]; then V "PASS $NP/$NJ legs; no wrong or invented answer; S5 + L4 100%; G7 $G7L"
else V "FAIL $NP/$NJ legs (FAIL legs: ${FL:-none}); wrong in: ${WR:-none}; S5/L4 not 100%: ${G100:-no}; G7 $G7L"; fi
log "legs took $(( (SECONDS - TSTART) / 60 )) min of $MIN booked"
