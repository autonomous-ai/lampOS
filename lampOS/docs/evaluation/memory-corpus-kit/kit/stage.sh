#!/bin/bash
# stage.sh: the combined memory build (#9376 -> #9383 -> #9382, #9381, #9380, #9397, #9401, #9407, #9392) for
# row-batch.sh: lamp-voice AND lamp-memory (the batch changes both: #9397 and #9401 touch crates/memory). REUSES
# memory-builder/kit-9329/stage.sh (stage6413s method, ~/seventh-watch/kit/kit-6308): each binary in
# /opt/lampOS/mb-batch/<unit> (/run is noexec; install -d -m 0755, KIT-PRIMER 6), its sha256 checked ON THE LAMP, a /run
# drop-in zz-mb-batch.conf resetting ExecStart= to the unit's own line with only the binary path swapped, every other
# file of the installed release dir symlinked beside it (RULES-52e6 "stage every child"), and for lamp-voice an env-only
# drop-in zz-mb-batch-env.conf with the batch's switches (SWITCHES, all lamp-voice's; prmap.tsv names each PR's), written
# only for the ON arm (env_on_cmd): the OFF arm runs with the product env as found (Addendum 2c: every switch is read at
# start, so OFF = staging start with no env drop-in, ON = the env drop-in + one lamp-voice restart).
#
#   ./stage.sh art DIR   Mac only, no lamp: DIR (the CI artifact: lamp-voice, lamp-memory, SHA256SUMS, and REV = the
#                        combined commit, or BATCH_COMMIT=<sha>) -> art/<bin> + .sha256 + art/batch.rev; aarch64 checked.
#   . ./stage.sh         sourced by row-batch.sh: stage_gate (Mac) and stage_lamp_cmd (lamp lines run while the units
#                        are stopped). The put-back (row-batch.sh putback.sh) removes the drop-ins and /opt/lampOS/mb-batch.
SDIR=/opt/lampOS/mb-batch SCONF=zz-mb-batch.conf ECONF=zz-mb-batch-env.conf SLAMP=/tmp/mb-batch
# Walter as the staged OWNER (round 2; fifth/kit5149's way): lamp-voice reads its onboarding file and the typed name
# from LAMP_ONBOARDING_FILE / LAMP_PERSON_NAME, so a drop-in points both at copies under /run/mb-batch, in BOTH arms.
# The real files (/var/lib/lampOS/voice/onboarding/progress.json, /etc/lampOS/person/name) are never written; their
# sha256 (or absence) is read before and after.
OCONF=zz-mb-batch-owner.conf RUNO=/run/mb-batch RONB=/var/lib/lampOS/voice/onboarding/progress.json RPN=/etc/lampOS/person/name
# 3 Dec 06:2x: batch-1203b = 9517dd5bea + memory-builder/9374 bb94263a0d (S5 rules 1-2), for the S5 re-row; the old art is art-9517dd5bea/
# 3 Dec 07:2x: batch-1203c = 1203b + memory-builder/9389 df04cb0021 (rule 3, ungated) + memory-builder/9399 46ced3a881; 1203b's art is art-d258321720/
# 3 Dec 09:xx: batch-1203d = 1203c + 9389 522ecce548 + 9398 73b730968d + 9390 c8868de866; lamp-voice merged (7cfe6c2ce1, CI 47036844551); 1203c's art stays in art/, each build's art now in art-<sha10>/
# 3 Dec 15:5x: lamp-voice merged again (512dbc250d, CI 47070053761) so Kai's 17853 f7de6b4f29 is an ancestor; 7cfe6c2ce1's art stays in art-7cfe6c2ce1/
# 4 Dec 09:3x: batch-1204a = 8bbca759f7 (1203e) + memory-builder/9374 8f8f70036f (Seventh's HOLD fixed) + lamp-voice bf3c7a1db5 (5cc19617f3, CI 47247092031); the default mode only; ONLY=OBS2 keeps 8bbca759f7
# 4 Dec 11:2x: batch-1204b = 1204a + memory-builder/9373 (#9383) + memory-builder/9364 (#9392), both lamp-line switches (dd42456622, CI 47262728047); the default mode only; 5cc19617f3's art stays in art-5cc19617f3/
# 3 Dec 17:2x: lamp-voice merged again (30fc106afb, CI 47078529201) for train 1416 (56048de005, V2's rule); 512dbc250d's art stays in art-512dbc250d/
# 3 Dec 21:xx: batch-1203e = origin/lamp-voice + 9374-follow, 9378, 9389, 9390, 9398, 9399, probe-nightly-past, 9396, 9395, 9395-p3
# (7f3eb22e54, CI 47129490764) so Kai's 17889 cdfb0240bf is an ancestor; #9373 and #9377's branches are NOT in it (#9377's
# LAMP_KEEP_DATES / dates.rs are, through lamp-voice's #9539 squash 8c102578a5); 30fc106afb's art stays in art-30fc106afb/
# 4 Dec 00:2x: lamp-voice c6b575df3a merged into batch-1203e (8bbca759f7, clean, CI 47154739939) so Kai's 17946 c3f1ad57a6
# is an ancestor (V2: no rollback); 7f3eb22e54's art stays in art-7f3eb22e54/
# ONLY=RICH (#9397/#9389, 3 Dec): 9389's OWN art (branch memory-builder/9389, not a batch). BATCH_FULL / ART_RUN come
# from the env (default: the PR head e2a0388eb3 and its CI run); the art sits in art-<sha10>/ (ART_DIR overrides;
# `ONLY=RICH BATCH_COMMIT=<sha> ./stage.sh art DIR` fills it); the gate checks only LAMP_MEMORY_NOTE_RICH in lamp-voice,
# #9389's rich ranking in lamp-memory, and prmap's GATE_PRS rows (default 9389). RICH_SW is the ON arm's one switch.
# ONLY=DATES (#9539 / #9377, 3 Dec): #9539's art merged with lamp-voice (default 4cf8ccf5db, CI 47075009522), not a batch;
# BATCH_FULL / ART_RUN from the env as RICH; art-<sha10>/. The gate checks LAMP_KEEP_DATES and the mai rule's word list
# (DATES_RX, dates.rs MAI_NAMED / MAI_TIME_OF_DAY / MAI_FOLLOWED) in lamp-voice, and that DATES_PR (the mai commit
# 734810581b) is in the art; no lamp-memory string, no prmap row. DATES_SW is the ON arm's one switch.
# ONLY=OBS2 (#9399 / #9407, 3 Dec; re-pointed 4 Dec): the batch art 8bbca759f7 (batch-1203e + lamp-voice c6b575df3a, CI
# 47154739939, which carries #9407 and lamp-voice 17946; 30fc106afb's art stays in art-30fc106afb/), not a PR's own build;
# BATCH_FULL / ART_RUN from the env as RICH. The gate checks LAMP_MEMORY_OBSERVE_FOLDS and the fold line
# ("a fold of the running summary was sent", remember.rs FOLD_OBSERVED) in lamp-voice as bytes, and that OBS2_PR (#9407's
# docs commit 3205a39c49, the kit's F_FOLD cite) is in the art; no lamp-memory string, no prmap row. OBS2_SW: its one switch.
# ONE_SW = the one-switch modes' ON switch (RICH_SW, DATES_SW or OBS2_SW); empty in every other mode (the batch: SWITCHES).
RICH_SW= DATES_SW= OBS2_SW=
if [[ ${ONLY:-} == RICH ]]; then BATCH_FULL=${BATCH_FULL:-e2a0388eb3e81c54727aa872184e1875e464f636} ART_RUN=${ART_RUN:-47003857172} RICH_SW=LAMP_MEMORY_NOTE_RICH
elif [[ ${ONLY:-} == DATES ]]; then BATCH_FULL=${BATCH_FULL:-4cf8ccf5dbec173188bd4c18b9b1d25fa6438133} ART_RUN=${ART_RUN:-47075009522} DATES_SW=LAMP_KEEP_DATES
  DATES_PR=${DATES_PR:-734810581b9faea7cb45c1ae9c982a63b0bede71}
  # the mai rule in the binary: most of its short words are compared inline (no bytes: "nhắn", "chúng", "bọn" are not
  # in 4cf8ccf5db's lamp-voice), but rustc keeps MAI_NAMED's "tên" beside MAI_FOLLOWED's "tớ", "nhá": "têntớnhá" is in
  # 4cf8ccf5db's lamp-voice once and in none of the six older arts here (5 of them carry #9381's LAMP_KEEP_DATES).
  # Laid out by this build: a new art may need a new DATES_RX (read it the same way, as bytes, never through strings).
  DATES_RX=${DATES_RX:-têntớnhá}
elif [[ ${ONLY:-} == OBS2 ]]; then BATCH_FULL=${BATCH_FULL:-8bbca759f70d0244431fb196b103af27145ffd73} ART_RUN=${ART_RUN:-47154739939} OBS2_SW=LAMP_MEMORY_OBSERVE_FOLDS
  OBS2_PR=${OBS2_PR:-3205a39c4908771ae40d4decdba6da60de3209aa} OBS2_RX=${OBS2_RX:-a fold of the running summary was sent}
# 4 Dec 12:1x, the three PR modes: one PR head merged with origin/lamp-voice bf3c7a1db5 each (branch
# memory-builder/art-<pr>-1204, worktree memory-builder-art-<pr>, CI "lampOS on ARM64"). Each is gated like OBS2: its
# switch(es) as strings and one journal line (PR_RX) as bytes in lamp-voice, and its PR head (PR_HEAD) an ancestor.
#   ONLY=REFKEEP  (#9398 / PR #9402) 85ab8dba43 = 73b730968d + lamp-voice, CI 47272067266
#   ONLY=YESAGAIN (#9304 / PR #9336) 34ec833830 = 6787112047 + lamp-voice, CI 47272082260 (each leg's ON: its switch alone)
#   ONLY=HISTORY  (#7771 / PR #8125) 7127fe92b7 = 8bae218fcd + lamp-voice, CI 47272101071 (the pair, always together)
elif [[ ${ONLY:-} == REFKEEP ]]; then BATCH_FULL=${BATCH_FULL:-85ab8dba43eecf1aee614e44ed03a7ddcebd497a} ART_RUN=${ART_RUN:-47272067266}
  PR_SW=LAMP_REFUSED_KEEP_KEEPS_EXCHANGE PR_HEAD=73b730968d13fe819de328bf5c64a879ff0344cc PR_RX='a remember that kept nothing leaves its exchange in the journal'
elif [[ ${ONLY:-} == YESAGAIN ]]; then BATCH_FULL=${BATCH_FULL:-34ec833830d27a0b971f2ca7cb5fe662b78b172e} ART_RUN=${ART_RUN:-47272082260}
  PR_SW="LAMP_MEMORY_DONE_YES_AGAIN LAMP_MEMORY_HITS_ROOM_NOT_ASKER LAMP_SECOND_OWN_ECHO_CUT_END" PR_HEAD=6787112047b926678b523946970743a69fa19913 PR_RX='but it cut that answer as it began'
elif [[ ${ONLY:-} == HISTORY ]]; then BATCH_FULL=${BATCH_FULL:-7127fe92b789bd155d2160ab861de2ed91a4feda} ART_RUN=${ART_RUN:-47272101071}
  PR_SW="LAMP_HISTORY_FORGET LAMP_HISTORY_SEND" PR_HEAD=8bae218fcda135ea104f8e52e054d8ba9aa42df4 PR_RX='each turn the memory keeps is sent to the account'
# cor9 (5 Dec 20:5x): the default art is the merged art-merged-1205 2c7f42f18f = batch-1204b dd42456622 + #9390 F1
# (#9623, LAMP_MEMORY_HITS_TOLD) + F2 (#9626, LAMP_MEMORY_RECALL_STEM) + #9336 + #9333 + #8903 + #9555 (git log
# --first-parent); art-2c7f42f18f/ is a copy of kit-corpus/art-2c7f42f18f (sha256 files beside each binary). No CI run id
# here: ART_RUN is only logged. dd42456622's art stays in kit-corpus (kit-batch/art-dd42456622).
# cor10 (6 Dec): the merged art under test is ONE variable, ART_REV (40-hex; its dir is art-<first 10>/ beside this file,
# as cor9's art-2c7f42f18f): freezing sets only that line. The PLACEHOLDER (40 zeros) is still refused by stage_gate and
# row-batch.sh, so a future placeholder stops; DRY_ART_REV (DRY only) overrides it (the artplaceholder / artnotold cases).
# 6 Dec 08:5x: set to the merged art a14700448f (built, CI green), dir art-a14700448f/.
# cor11 (6 Dec, the coordinator): back to the PLACEHOLDER until the coordinator gives the sha of art-merged-1206b
# (a14700448f + #9631 LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY + #9632 the observe probe; LAMP_MEMORY_LOOKUP_FOCUS later): CI runs.
# DRY runs the positives on a14700448f by DRY_ART_REV (+ DRY_NEW_SW=none, row-batch.sh), the real binary.
# 6 Dec 12:5x (the coordinator): art-merged-1206b built, rev 055834f167, dir art-055834f167/ (lamp-voice 7ba461034c2e, lamp-memory 89cac35eb5f4, lamp-control 7de2c0100cee; shasum -c OK, aarch64 x3,
# both new switches + the observe probe usage in lamp-voice's strings). CI 47612223997: shard 2's settings smoke re-running.
# cor12 (6 Dec 18:0x): 055834f167 + #9634 (recall tells a nightly item, never fails the answer) = 372e4d3bb4, dir art-372e4d3bb4/.
# cor12b (7 Dec 01:4x): 372e4d3bb4 + #9636 (a read marks used once a day) = 2f3c750cc4 (art-merged-1207, CI 47683239463), dir art-2f3c750cc4/.
# cor12c (memory-builder, 7 Dec): 2f3c750cc4 + #9635 cfc6f1dcca (LAMP_MEMORY_NOTE_ABOUT_MOST: the note's nightly summary cut
# to at most N bytes) = 1847649656 (art-about-1207, CI 47698612172), dir art-1847649656/.
# cor15 30-day full run (memory-builder, 7 Dec 23:1x): the memstack art, memory-builder/art-memstack-1208 376a8b9ded =
# lamp-voice e448501aa1 + #9623 #9632 #9630 #9424 #9640 #9382(4c43843628) #9676 #9675 #9656 #9333 #9706(16f7190599) #9392(81897cb409)
# #9718 (ART-NOTES.md in the tree), dir art-376a8b9ded/ (CI artifact lampos-arm64-376a8b9ded…).
# cor15b (memory-builder, 8 Dec 06:3x, the lead 04:1x): art-memstack-1208b a69047e87d = 376a8b9ded's lamp-voice moved to
# e00e352ee3 + #9626 5f8438ba24, #9633 66928a7d6e, #9631 1184bfa847, #9635 0790b67441 (rebased), #9681 96026b5dd6,
# #9682 f4212f3b31, #9705 d4ab343bb6, #9728 3b60fc2a93, #9730 80458f3029 (CI 47913137000), dir art-a69047e87d/.
# cor16 (as kit-9705, 8 Dec): KIT_ART picks the art by the lamp's base: 1208b (default, a69047e87d, for an installed
# 18263) or 1208c (9f650a9815 = 1208b merged with 18380 4a878bb80b, CI 47957396266, for an installed 18380). Anything
# else is refused; SEQ/EXPECT_COMMIT come from the env (night.sh), and stage_gate checks the installed one is an
# ancestor of the art either way (18380 is not one of 1208b's: that pairing is refused).
# 1208d (the coordinator 09:3x: 1208c + #9337 + #9762 RANK_MATCH_FIRST, CI pending) is named but has no rev yet: refused
# until its rev is pinned here.
else case ${KIT_ART:-1208b} in 1208b) ART_REV=a69047e87d3ae892c4f853687bab3ae493661fd0;; 1208c) ART_REV=9f650a98151ead8666dafc205e03e54837003717;;
  1208d) echo "STOP: KIT_ART=1208d has no art rev pinned yet (CI pending): use 1208c"; exit 1;;
  1208e) echo "STOP: KIT_ART=1208e (the nightly-summary probe fix, NIGHTLY-ZERO-1208) has no art rev pinned yet: use 1208c"; exit 1;;
  *) echo "STOP: KIT_ART is 1208b, 1208c, 1208d or 1208e, not '$KIT_ART'"; exit 1;; esac
  [[ -n ${DRY:-} && -n ${DRY_ART_REV:-} ]] && ART_REV=$DRY_ART_REV
  BATCH_FULL=$ART_REV ART_RUN=-; fi
ART_WHAT="art-memstack-${KIT_ART:-1208b} ${ART_REV:0:10}$([[ ${KIT_ART:-} == 1208c ]] && echo " (1208b + 18380 4a878bb80b)" || :): lamp-voice e00e352ee3 + the open memory PRs (#9626 stem, #9633 focus, #9631 note summary, #9635 about cut, #9681 fused, #9682 settle, #9705, #9728 told ids, #9730 said day, #9424, #9676, #9706, #9718 ...; ART-NOTES.md)"
[[ $ART_REV == a14700448fd40218e5f4389b0e9fb8477d69c144 ]] && ART_WHAT="art-merged-1205b 28f81c2202 + #9628 f1-nudge + #9626 F2 + #9630 rel-dates + #9629 lookup-log + 9abb77ab15 told_dated + a14700448f lookup switches in the second worker"
PR_SW=${PR_SW:-}
ONE_SW=${RICH_SW:-${DATES_SW:-${OBS2_SW:-$PR_SW}}}
SBINS="lamp-voice lamp-memory"
# The approved PRs' lamp-voice switches, each read from its branch's docs/switches.md and code (prmap.tsv), none set by
# the product unit at origin/lamp-voice: ON sets each =on, OFF leaves all unset (LAMP_MEMORY_NOTE_BYTES stays unset in
# both: its default with NOTE_RICH on). LAMP_MEMORY_NIGHTLY is the product's (lamp-voice.service:742) in both arms.
# 1203d: the batch's product unit (deploy/product/lamp-voice.service:751, #9389 25b8eba584) sets LAMP_MEMORY_NOTE_RICH=on,
# the installed lamp-voice unit does not: PRODON is set =on in BOTH arms by the owner drop-in (OCONF), so it is no A/B
# switch here; the OFF/ON env checks leave it out of envsha (OVARS) and read it =on in each arm. ONLY=RICH: none.
# cor15 memstack (memory-builder, 7 Dec 22:3x, the lead): the memstack art lacks #9626 (RECALL_STEM), #9631 (NOTE_NIGHTLY_SUMMARY), #9633 (LOOKUP_FOCUS) and #9635 (NOTE_ABOUT_MOST), stacked on old arts and rebased tonight for the next art; it adds #9706 (DAY_LINES_NO_WORD) and #9676 (DONT_KNOW_RECALL_TOOL).
SWITCHES="LAMP_NIGHTLY_RETRY_ONCE LAMP_NIGHTLY_ANY_QUIET LAMP_MEMORY_NIGHTLY_SUMMARY LAMP_MEMORY_NOTE_RICH LAMP_KEEP_DATES LAMP_MEMORY_OBSERVE_FOLDS LAMP_DESK_OWNER_HOLD LAMP_LAMP_LINES_OWNER LAMP_CONVERSATION_LAMP_LINES_TOLD LAMP_OWNER_AWAY_KEEP LAMP_MEMORY_HITS_JOURNAL LAMP_REFUSED_KEEP_KEEPS_EXCHANGE LAMP_MEMORY_HITS_TOLD LAMP_MEMORY_DONE_YES_AGAIN LAMP_MEMORY_HITS_ROOM_NOT_ASKER LAMP_SECOND_OWN_ECHO_CUT_END LAMP_TOLD_DATES LAMP_MEMORY_DAY_LINES_NO_WORD LAMP_MEMORY_DONT_KNOW_RECALL_TOOL LAMP_MEMORY_RECALL_STEM LAMP_MEMORY_LOOKUP_FOCUS LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY LAMP_MEMORY_RECALL_FUSED LAMP_MEMORY_NIGHTLY_SETTLE LAMP_MEMORY_TOLD_SAID_DAY LAMP_MEMORY_NOTE_HABITS"
# cor16 (the feature audit, score-v2/FEATURE-AUDIT-1208.md): + #9425 NOTE_HABITS (#9657, on lamp-voice since train 1434: in both
# arts, stage_gate greps its string); it feeds the KNOWLEDGE bucket.
# cor15b (8 Dec): + #9626 RECALL_STEM, #9633 LOOKUP_FOCUS, #9631 NOTE_NIGHTLY_SUMMARY (back, rebased onto the memstack), #9681
# RECALL_FUSED (no MiniLM on the lamps: fused runs without meaning, the lead 04:1x), #9682 NIGHTLY_SETTLE, #9730 TOLD_SAID_DAY.
# #9705 UNPLACED_SOLE_OWNER stays out: its leg is FACES=1, owner only; #9728 (told ids in the lookup line) has no switch.
# cor10: + LAMP_TOLD_DATES (#9390 rel-dates 3af199b8f6, remember/dates.rs:69 TOLD_ENVIRONMENT), an A/B switch like the rest.
# cor11 (the coordinator, 6 Dec): + LAMP_MEMORY_NOTE_NIGHTLY_SUMMARY (#9631, remember.rs:2777: the nightly summary in the
# rich note's "about", days.rs:2017) and LAMP_MEMORY_LOOKUP_FOCUS (lands later today): bset 19, each gated on the art's
# lamp-voice strings by stage_gate as every ON switch is.
# OBSV: the lookup line's observability (#9390 lookup-log 890d24b197, remember.rs LOOKUP_DEBUG_ENVIRONMENT /
# LOOKUP_SALT_ENVIRONMENT): not memory behaviour, so set in BOTH arms (an explicit exception to "the off arm sets no
# switch"), in the env drop-in $ECONF only (obs_stage_cmd at staging, carried by env_on_cmd), never in SWITCHES / bset,
# left out of envsha (OVARS) and read back as "obs 2". The salt is per run (openssl rand -hex 8), its Mac copy 0600 in $OUT.
OBSV="LAMP_MEMORY_LOOKUP_DEBUG LAMP_MEMORY_LOOKUP_SALT"
# cor9: + the merged art's five memory switches, each `on` only and unset in the installed unit (docs/switches.md @2c7f42f18f):
# HITS_TOLD (#9623) and RECALL_STEM (#9626) need LAMP_SECOND_MEMORY_HITS + LAMP_MEMORY_DAYS; HITS_TOLD takes the place of
# HITS_JOURNAL's week when both are on (both =on here); DONE_YES_AGAIN, HITS_ROOM_NOT_ASKER, SECOND_OWN_ECHO_CUT_END (#9336)
# need LAMP_MEMORY_KEEP_HEARD / LAMP_SECOND_MEMORY_HITS / LAMP_SECOND_OWN_ECHO + LAMP_SAID_AS_HEARD. Those prerequisites and
# LAMP_MEMORY_DONT_KNOW_RECALLS (which HITS_TOLD's don't-know net reads) are =on in the installed unit (c3f1ad57
# deploy/product/lamp-voice.service :214 :231 :282 :589 :713 :715; LAMP_MEMORY_DAYS is row-batch.sh PROD, prod 6): PRODON below, =on in BOTH arms, read back as pon.
# 4 Dec 10:3x: LAMP_CONVERSATION_LAMP_LINES_TOLD (#9392, stacked on #9383; heads: prmap.tsv col 4) is in batch-1204b with
# LAMP_LAMP_LINES_OWNER (#9383): both set =on in the ON arm (earlier builds, 9517dd5bea .. 5cc19617f3, carried neither).
# 4 Dec 07:4x: 17946 (lamp-voice c3f1ad57a6, #9389 2235253fa0) ships LAMP_MEMORY_NOTE_RICH=on in the installed unit, so
# it is the product's in every mode but RICH (whose ON arm is that switch): DATES / OBS2 read it as PRODON too.
PRODON=; [[ $ONE_SW != LAMP_MEMORY_NOTE_RICH ]] && PRODON=LAMP_MEMORY_NOTE_RICH && SWITCHES=${SWITCHES/ LAMP_MEMORY_NOTE_RICH/}
[[ -z $ONE_SW ]] && PRODON="$PRODON LAMP_MEMORY_DONT_KNOW_RECALLS LAMP_SECOND_MEMORY_HITS LAMP_MEMORY_KEEP_HEARD LAMP_SAID_AS_HEARD LAMP_SECOND_OWN_ECHO"   # cor9
# cor12c (memory-builder, 7 Dec): VALSW = the ON arm's switches that take a VALUE, not "on" (NAME=VALUE): #9635's
# LAMP_MEMORY_NOTE_ABOUT_MOST=640 (remember.rs:7771 parses a whole number, with Days; "on" reads as unset). Not in
# SWITCHES (their readback counts NAME=on, the bset): env_on_cmd writes each as is in the ON arm, OFF leaves it unset;
# stage_gate greps each name in lamp-voice; row-batch.sh adds the names to SWRX (out of envsha; the pre's bset 0 catches one
# set as found) and reads them back as "vsw" (ON: exactly VALSW, OFF: none). ONLY=CORPUS only (row-batch.sh empties it else).
[[ -z $ONE_SW ]] && VALSW="LAMP_MEMORY_HITS_WITHIN_MS=150 LAMP_MEMORY_NOTE_ABOUT_MOST=640" || VALSW=   # cor15b: + #9635 ABOUT_MOST=640 (back with NOTE_NIGHTLY_SUMMARY)
# cor15 memstack: the turn's memory searches get 150 ms (60 cut 28/135 own-scope lookups on Jade, 7 Dec); was LAMP_MEMORY_NOTE_ABOUT_MOST=640 (#9635, not in the memstack)
OVARS="LAMP_ONBOARDING_FILE|LAMP_PERSON_NAME|${OBSV// /|}${PRODON:+|${PRODON// /|}}" PRODENV=$(for n in $PRODON; do printf 'Environment=%s=on\\n' "$n"; done)
SREPO=${REPO:-$HOME/lamp-rows/memory-builder/lampos-ref.git}   # cor16 (the Lead 09:0x): a --mirror clone, never a worktree
SART=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)/art
SART=${ART_DIR:-$SART-${BATCH_FULL:0:10}}

# stage_gate: art/<bin> match their .sha256, are aarch64, carry the batch's strings; the installed build is an ancestor
# of the batch commit and so is every PR head in prmap.tsv (when the commit is in $SREPO). Sets BATCH_SHA, VSHA, MSHA.
stage_gate() { local b s n k=$(dirname "$SART")
  [[ $BATCH_FULL != 0000000000000000000000000000000000000000 ]] || { echo "art: ART_REV is the placeholder (the merged art is not built yet; set ART_REV in stage.sh at freeze)"; return 1; }
  BATCH_SHA=$(cat "$SART/batch.rev" 2>/dev/null)
  [[ $BATCH_SHA =~ ^[0-9a-f]{40}$ ]] || { echo "art: no art/batch.rev (run ./stage.sh art DIR first)"; return 1; }
  [[ $BATCH_SHA == "$BATCH_FULL" ]] || { echo "art: batch.rev ${BATCH_SHA:0:10} is not the build under test ${BATCH_FULL:0:10} (Addendum 6)"; return 1; }
  for b in $SBINS; do s=$(cut -d' ' -f1 "$SART/$b.sha256" 2>/dev/null)
    [[ $s =~ ^[0-9a-f]{64}$ && $(shasum -a 256 "$SART/$b" 2>/dev/null | cut -d' ' -f1) == "$s" ]] || { echo "art: $b does not match its .sha256"; return 1; }
    file "$SART/$b" | grep -q 'ARM aarch64' || { echo "art: $b is not aarch64"; return 1; }
    [[ $b == lamp-voice ]] && VSHA=$s || MSHA=$s; done
  for n in ${ONE_SW:-$SWITCHES $PRODON $OBSV} $(for v in $VALSW; do echo "${v%%=*}"; done); do (( $(strings -a "$SART/lamp-voice" | grep -cF -- "$n") >= 1 )) || { echo "art: no '$n' in lamp-voice"; return 1; }; done
  for n in $MEMSW; do (( $(strings -a "$SART/lamp-memory" | grep -cF -- "$n") >= 1 )) || { echo "art: no '$n' in lamp-memory (MEMSW)"; return 1; }; done   # cor16
  if [[ -n $DATES_SW ]]; then local vb; for n in $DATES_RX; do vb=$(LC_ALL=C grep -c -aF -- "$n" "$SART/lamp-voice")
    (( vb >= 1 )) || { echo "art: no mai rule (#9539: '$n') in lamp-voice"; return 1; }; done
  elif [[ -n $OBS2_SW ]]; then local vb; vb=$(LC_ALL=C grep -c -aF -- "$OBS2_RX" "$SART/lamp-voice")
    (( vb >= 1 )) || { echo "art: no fold line (#9407: '$OBS2_RX') in lamp-voice"; return 1; }
  elif [[ -n $PR_SW ]]; then local vb; vb=$(LC_ALL=C grep -c -aF -- "$PR_RX" "$SART/lamp-voice")
    (( vb >= 1 )) || { echo "art: no '$PR_RX' (ONLY=$ONLY) in lamp-voice"; return 1; }
  elif [[ -n $RICH_SW ]]; then (( $(strings -a "$SART/lamp-memory" | grep -cF "CASE category WHEN 'promise' THEN 0 ELSE 1 END") >= 1 )) || { echo "art: no rich-note ranking (#9389) in lamp-memory"; return 1; }
  else (( $(strings -a "$SART/lamp-memory" | grep -cF nightly_pending) >= 1 )) || { echo "art: no 'nightly_pending' (#9401) in lamp-memory"; return 1; }; fi
  if git -C "$SREPO" cat-file -e "$BATCH_SHA^{commit}" 2>/dev/null; then
    git -C "$SREPO" merge-base --is-ancestor "$EXPECT_COMMIT" "$BATCH_SHA" || { echo "art: installed ${EXPECT_COMMIT:0:12} is not an ancestor of ${BATCH_SHA:0:10}"; return 1; }
    [[ -z $DATES_SW ]] || { git -C "$SREPO" merge-base --is-ancestor "$DATES_PR" "$BATCH_SHA" || { echo "art: #9539's mai commit ${DATES_PR:0:10} is not in ${BATCH_SHA:0:10}"; return 1; }
      echo "art: lamp-voice ${VSHA:0:12} + lamp-memory ${MSHA:0:12} = ${BATCH_SHA:0:10} (aarch64, LAMP_KEEP_DATES + the mai rule carried; installed and #9539's ${DATES_PR:0:10} are its ancestors)"; return 0; }
    [[ -z $OBS2_SW ]] || { git -C "$SREPO" merge-base --is-ancestor "$OBS2_PR" "$BATCH_SHA" || { echo "art: #9407's ${OBS2_PR:0:10} is not in ${BATCH_SHA:0:10}"; return 1; }
      echo "art: lamp-voice ${VSHA:0:12} + lamp-memory ${MSHA:0:12} = ${BATCH_SHA:0:10} (aarch64, LAMP_MEMORY_OBSERVE_FOLDS + the fold line carried; installed and #9407's ${OBS2_PR:0:10} are its ancestors)"; return 0; }
    [[ -z $PR_SW ]] || { git -C "$SREPO" merge-base --is-ancestor "$PR_HEAD" "$BATCH_SHA" || { echo "art: ONLY=$ONLY's PR head ${PR_HEAD:0:10} is not in ${BATCH_SHA:0:10}"; return 1; }
      echo "art: lamp-voice ${VSHA:0:12} + lamp-memory ${MSHA:0:12} = ${BATCH_SHA:0:10} (aarch64, $PR_SW + '$PR_RX' carried; installed and the PR head ${PR_HEAD:0:10} are its ancestors)"; return 0; }
    # NIGHT_ONLY (Kai): only the night legs' PRs (#9378/9380 L8, #9395/9424 NSUM, #9396/9401 N) must be in the art;
    # 7f3eb22e54 held neither #9373's head nor #9377's, and #9372/#9374's prmap heads only by their rebased commits
    local ng=0 gp=${GATE_PRS:-9389}; [[ -n ${NIGHT_ONLY:-} ]] && gp=${GATE_PRS:-9378 9395 9396}
    while IFS=$'\t' read -r iss pr _ h _ inb; do [[ $h =~ ^[0-9a-f]{40}$ && $inb == yes ]] || continue
      [[ -z $RICH_SW && -z ${NIGHT_ONLY:-} || " $gp " == *" $iss "* || " $gp " == *" $pr "* ]] || continue; ng=$((ng + 1))
      git -C "$SREPO" merge-base --is-ancestor "$h" "$BATCH_SHA" || { echo "art: PR #$pr head ${h:0:10} is not in ${BATCH_SHA:0:10}"; return 1; }
    done < <(grep -v '^#' "$k/prmap.tsv")
    [[ -z $RICH_SW ]] || (( ng >= 1 )) || { echo "art: no prmap.tsv row for GATE_PRS '${GATE_PRS:-9389}'"; return 1; }
    [[ -z ${NIGHT_ONLY:-} ]] || (( ng >= 3 )) || { echo "art: NIGHT_ONLY: $ng prmap.tsv rows for GATE_PRS '$gp' (want 3 night legs)"; return 1; }
    echo "art: lamp-voice ${VSHA:0:12} + lamp-memory ${MSHA:0:12} = ${BATCH_SHA:0:10} (aarch64, switches + nightly_pending carried; installed and every ${NIGHT_ONLY:+night-leg (issues $gp) }PR head are its ancestors)"
  else echo "art: lamp-voice ${VSHA:0:12} + lamp-memory ${MSHA:0:12} = ${BATCH_SHA:0:10} (aarch64, switches + nightly_pending carried); ${BATCH_SHA:0:10} not in $SREPO: fetch it, the ancestry is unchecked"; return 1; fi; }

# stage_lamp_cmd VDIR MDIR: lamp lines (root, units stopped) installing $SLAMP-<bin> as $SDIR/<unit>/<bin>, the
# release dirs' other files linked beside them, and the ExecStart drop-ins. Any failure exits the enclosing script.
# The caller sets xv/xm = each unit's ExecStart= line, read BEFORE anything is held.
# cor12e (memory-builder, 7 Dec): PROBE_ONLY=1 (the CORPUS base arm, row-batch.sh): only lamp-voice is put in $SDIR, as
# the seed's probe binary (cday runs $SDIR/lamp-voice/lamp-voice probe-tools), and NO ExecStart drop-in is written for
# either unit: lamp-voice and lamp-memory keep running the installed build. The owner drop-in (OCONF) stays (both arms).
stage_lamp_cmd() { local bins=$SBINS vs=$VSHA; [[ -n ${PROBE_ONLY:-} ]] && bins=lamp-voice vs=${PVSHA:-$VSHA}; cat <<EOF
for b in $bins; do case \$b in lamp-voice) i=$1 x=\$xv;; lamp-memory) i=$2 x=\$xm;; esac; d=$SDIR/\$b
  install -d -m 0755 $SDIR \$d && install -m 0755 $SLAMP-\$b \$d/\$b && rm -f $SLAMP-\$b
  s=\$( [ \$b = lamp-voice ] && echo $vs || echo $MSHA );   # cor14: vs = BASE's probe build in base echo "\$s  \$d/\$b" | sha256sum -c --quiet || { echo "STAGE: \$b sha256 differs on the lamp"; exit 1; }
  for f in \$i/*; do [ "\$(basename \$f)" = \$b ] || ln -s "\$f" \$d/; done
  c=\${x#ExecStart=}; c=\${c%% *}
  install -d -m 0755 /run/systemd/system/\$b.service.d && { [ -n "${PROBE_ONLY:-}" ] || printf '[Service]\nExecStart=\n%s\n' "ExecStart=\$d/\$b\${x#ExecStart=\$c}" > /run/systemd/system/\$b.service.d/$SCONF; }
done
install -d -m 0755 $RUNO $RUNO/onboarding $RUNO/person && printf '%s\n' $WHO_NAME > $RUNO/person/name
[ -f $RONB ] && cp -p $RONB $RUNO/onboarding/progress.json
printf '[Service]\nEnvironment=LAMP_ONBOARDING_FILE=$RUNO/onboarding/progress.json\nEnvironment=LAMP_PERSON_NAME=$RUNO/person/name\n$PRODENV' > /run/systemd/system/lamp-voice.service.d/$OCONF
systemctl daemon-reload
EOF
}
# kit-corpus CORPUS_FACES=2 (5 Dec): the name is $WHO_NAME (Walter, or the W person's first name), expanded at call time.
# owner_cmd: after E0 (Walter known to the eyes), the /run copy names Walter as the setup owner: the real file with only
# .owner set (jq, nothing printed of it), or, with no real file (Alex), a minimal walk with every step of
# lamp_msgs::ONBOARDING_STEPS done. Written AFTER E0 on purpose: an owner the eyes do not know is dropped from the file
# for good (known_faces.rs refresh_owner -> onboarding::owner_gone). Prints only whether .owner reads Walter now.
owner_cmd() { cat <<EOF
t=\$(date +%s); f=$RUNO/onboarding/progress.json
if [ -f $RONB ]; then src=copy; jq --arg n $WHO_NAME '.owner = \$n' $RONB > \$f.new
else src=minimal; printf '{"steps":{%s},"owner":"%s"}\n' "\$(for s in where_you_sit who_you_are how_you_sound touch privacy giving_way room_sounds face_expressions preferences; do printf '"%s":{"outcome":"done","at_unix_s":%s},' \$s \$t; done | sed 's/,\$//')" $WHO_NAME > \$f.new; fi
chmod 0644 \$f.new && mv \$f.new \$f && echo owner_staged \$(jq -r --arg n $WHO_NAME '.owner == \$n' \$f) \$src
EOF
}
# env_on_cmd: the ON arm's env drop-in (umask 022, 0644), then lamp-voice restarted on it (ONLY=RICH / DATES / OBS2: ONE_SW alone)
# cor10: the OBSV lines obs_stage_cmd wrote at staging are carried over ON THE LAMP (read from the drop-in itself), so the
# salt never rides this command line; with no drop-in before (the other modes) nothing is carried. The file stays 0600.
env_on_cmd() { local sw; sw=$(for n in ${ONE_SW:-$SWITCHES}; do printf 'Environment=%s=on\\n' "$n"; done; for v in $VALSW; do printf 'Environment=%s\\n' "$v"; done)   # cor12c: + VALSW as is
  echo "umask 077; o=\$(grep -E '^Environment=LAMP_MEMORY_LOOKUP_(DEBUG|SALT)=' /run/systemd/system/lamp-voice.service.d/$ECONF 2>/dev/null); printf '[Service]\\n$sw%s\\n' \"\$o\" > /run/systemd/system/lamp-voice.service.d/$ECONF && unset o && systemctl daemon-reload && systemctl restart lamp-voice && echo restarted"; }
# mem_on_cmd (cor15b, memory-builder 8 Dec): #9681's LAMP_MEMORY_RECALL_FUSED is read by lamp-memory itself, from its own
# unit's env (crates/memory/src/application.rs:319, "recall fused=on"), as well as by lamp-voice (process.rs:1688, its
# workers): the ON arm writes it in lamp-memory's env drop-in $ECONF too and restarts lamp-memory, before env_on_cmd's
# lamp-voice restart. Prints nothing when the ON switches lack it (and with ONE_SW). The put-back removes $MD/$ECONF.
# cor16 (the coordinator 09:3x): MEMSW = every ON switch lamp-memory reads from its OWN env: #9681 RECALL_FUSED (also
# lamp-voice's, in SWITCHES) and, on 1208d only, #9762 RANK_MATCH_FIRST (lamp-memory only). All go in that one drop-in;
# row-batch reads each back ("msw NAME n": 1 in ON, 0 in OFF and after the put-back), stage_gate greps each in lamp-memory.
MEMSW="LAMP_MEMORY_RECALL_FUSED"; [[ ${KIT_ART:-} == 1208[de] ]] && MEMSW="$MEMSW LAMP_MEMORY_RANK_MATCH_FIRST"
[[ -n $ONE_SW ]] && MEMSW=
mem_on_cmd() { [[ -n $MEMSW ]] || return 0; local e; e=$(for n in $MEMSW; do printf 'Environment=%s=on\\n' "$n"; done)
  echo "install -d -m 0755 /run/systemd/system/lamp-memory.service.d && printf '[Service]\\n$e' > /run/systemd/system/lamp-memory.service.d/$ECONF && systemctl daemon-reload && systemctl restart lamp-memory && echo mrestarted"; }
# msw_read: one "msw NAME n" line per MEMSW name (n = its =on count in lamp-memory's /proc environ), lamp side
msw_read() { echo "m=\$(systemctl show -p MainPID --value lamp-memory); for n in ${MEMSW:-none}; do echo msw \$n \$(tr '\\0' '\\n' </proc/\$m/environ 2>/dev/null | grep -cx \"\$n=on\"); done"; }
# obs_stage_cmd (cor10, ONLY=CORPUS, both arms): lamp lines for the staging script, after stage_lamp_cmd. The salt file
# scp'd to $SLAMP-salt is read by the shell (cat's argv holds only the path; printf is a builtin), removed at once, and
# written with LAMP_MEMORY_LOOKUP_DEBUG=on into the env drop-in $ECONF (0600). The put-back removes $ECONF (and any
# $SLAMP-salt left) with the rest of the staging.
obs_stage_cmd() { cat <<EOF
s=\$(cat $SLAMP-salt 2>/dev/null); rm -f $SLAMP-salt
case \$s in *[!0-9a-f]*|'') echo 'STAGE: the lookup salt did not arrive'; exit 1;; esac; [ \${#s} -eq 16 ] || { echo 'STAGE: the lookup salt is not 16 hex'; exit 1; }
(umask 077; printf '[Service]\\nEnvironment=LAMP_MEMORY_LOOKUP_DEBUG=on\\nEnvironment=LAMP_MEMORY_LOOKUP_SALT=%s\\n' "\$s" > /run/systemd/system/lamp-voice.service.d/$ECONF); unset s
systemctl daemon-reload
EOF
}

if [[ ${BASH_SOURCE[0]} == "$0" ]]; then   # ./stage.sh art DIR
  set -eu; [[ ${1:-} == art && -d ${2:-} ]] || { echo "usage: ./stage.sh art DIR (lamp-voice, lamp-memory, SHA256SUMS, REV or BATCH_COMMIT)"; exit 2; }
  D=$2; S=$D/SHA256SUMS; [[ -f $S ]] || { echo "no $S"; exit 1; }
  rev=${BATCH_COMMIT:-$(tr -d ' \n' <"$D/REV" 2>/dev/null)}; [[ $rev =~ ^[0-9a-f]{40}$ ]] || { echo "no 40-hex REV/BATCH_COMMIT"; exit 1; }
  mkdir -p "$SART"
  for b in $SBINS; do want=$(awk -v b="$b" '$2==b || $2=="./"b {print $1}' "$S"); got=$(shasum -a 256 "$D/$b" | cut -d' ' -f1)
    [[ $want =~ ^[0-9a-f]{64}$ && $got == "$want" ]] || { echo "$b $got is not SHA256SUMS' ${want:-none}"; exit 1; }
    file "$D/$b" | grep -q 'ARM aarch64' || { echo "$b is not aarch64"; exit 1; }
    cp "$D/$b" "$SART/$b"; chmod 0755 "$SART/$b"; echo "$got  $b" >"$SART/$b.sha256"; done
  echo "$rev" >"$SART/batch.rev"; echo "art: $SBINS for ${rev:0:10} in $SART"
fi
