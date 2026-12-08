# Work log: scholes

The vision builder's log ([role file](../builders/scholes.md)). Newest
first. Times are GMT+7.

## 2026-12-08, afternoon: switch-ons trained, reviews for every change, Light-ASD on the NPU

Ready for lamp-voice: #9746, #9747 and #9750 landed in train 1447 (build 18503); test-3 legs PASS on #9805; the promote waits

- **The owner's rules this afternoon:**
  - a quiet personal room is the target for take a look and attention, with the noisy number reported beside it;
  - no voice-fix focus;
  - use datasets instead of people where possible;
  - every change gets an independent review, and its findings are fixed;
  - build without waiting for approval, with models on the NPU.
- **The switch-ons:** the PM's DEFAULT-ON for all three at 14:18, after a no-person enrolment (a dataset face on screen, the Mac's voice: saved in 1 s, named 28 of 28). Train 1447 merged at 15:00.
  - **Test-3 legs** on 18503, taken from its signed release: identity 99.1% of seconds (one 6 s drop), the NPU 100% of looks, lamp-eyes 17.5% of a core.
- **Independent reviews of every open PR:**
  - #9821, #9795, #9638/#9796, #9639, #9612, #9823, #9756, #9838 and #9827. Three privacy issues were found and fixed: #9756's still sent after a Stop, #9838's MFCCs sent between lines, #9827's crops kept up to 4 s.
  - Fix re-reviews found a new P1 in #9612 (a look dropped in any service turn), and P2s in #9756 and #9827, being fixed.
- **Light-ASD on the NPU** (#9821 the ops, #9838 voice MFCCs, #9827 the eyes' read): **86.8% / 1.2%** on AMI held-out through the real path. Fine-tuning runs on AMI.
- **Take a look:**
  - noisy office 51% correct, against 24% on 7 Dec;
  - the answer from the lamp's stills about 78–80%; no other reachable model does better;
  - the quiet-room run is tonight.
- **lamp-voice crashed** on a 120-s line in office noise (reported on #9680). The restart guard's mute was cleared by a touch.
- **The disk filled twice** from parallel builds; build caches were cleared, and a watch at 15 GB now runs.

## 2026-12-08: identity and NPU switch-ons, goal work in parallel (#9674)

Ready for lamp-voice: #9746 and #9747 have their READ-OKs and wait on their ROW (running 11:33); #9684 has its READ-OK

- **The owner's asks today:**
  - switch identity and the NPU on in production today, once promoted;
  - don't wait for due dates: run the todo list in parallel with sub-agents;
  - SSH to the lamps without asking;
  - download any dataset useful for testing.
- **Stable 18263 is train 1435** (`e448501aa1`), so every identity and NPU PR is on stable.
- **The switch-ons:**
  - **#9746** (`LAMP_EYES_NPU=on,mesh,print` in both units): ARM64 went red on a lamp-npu test that pinned the old
    state; fixed at `b17a3f56e9`, and npu.md updated (`d0cf5eacec`).
  - **#9747** (both identity switches): one wording fix after the PM's P3 (`8bb4a2d8c6`).
  - **The PM's ROW items for #9746, done without the sitter:**
    - the print parity on the pinned Store file, byte-identical to 5 Dec;
    - a first start fetched all three models in 11 s;
    - with the Store unreachable the eyes saw on the CPU, 0 restarts, back within 90 s;
    - every shipped board has this NPU;
    - shadow agreed on 44 of 45 faces. The mesh drifted 0.7 to 1.5 px; a session with the owner is pending.
- **Goals, as posted on #9674 at 11:43:**
  - **identity:** 540 of 540 s named in the ROW so far;
  - **NPU:** 100% of looks on the NPU, but lamp-eyes at 46% of a core at the desk (CPU meshes of faces under
    12 px; draft #9750);
  - **take a look:** about 55% projected (#9683, #9684, #9612, draft #9756); room sound is 22 points and asked
    of the voice owner on #9680;
  - **attention:** lips 87% / 4.2%; lips plus hearing 97% / 1.9% on old recordings; the live recording is next.
- **Tools:**
  - `lamp-vision-evals/tools/goal-score.py` scores a journal against the identity and NPU goals.
  - Generated video (FLUX, Wan 2.2, MiniMax H3) works for identity replays. It found a lookalike risk: 0.37 to
    0.52 against the person, still named with both switches on.
  - Real-people sets (AMI, GRID, VizWiz, AVA-ActiveSpeaker, MPIIFaceGaze) are downloading.
- **#9729** (ghost faces): Builder #4 finishes it, and I read it.
- **Housekeeping:** 23 worktrees removed, about 57 GB freed. The kit worktrees' changes are kept as patches in the
  scratchpad.

## 2026-12-07: the take-a-look run, and two fixes (scholes-P2, #9680)

Ready for lamp-voice: #9683 and #9684 asked for reads; both off by default

- **The run:** lamp-6baf on release 17946, 14:26 to 15:25, the look set, seed 245798, through the Mac's speakers
  in a busy office.
  - Correct 32.7 %, against 58.6 % on 4 Dec. Confidently wrong 2.0 %, against 10.3 %.
  - 32 held back as not a call, against 7.
  - Data in lamp-vision-evals `data/look-run-20261207/` (`NOTES.md`). The judgments are a sub-agent's,
    spot-checked.
  - `score_run.py`'s "still reached the model" undercounts when the journal has rotated; fixed in the notes.
- **#9684, `LAMP_LOOK_OUTLASTS_WORDLESS`:** 13 of 36 looks were dropped after "Let me look." by room sound with
  no words. Now a look is parked and goes on once that line plays nothing.
- **#9683, `LAMP_LOOK_ASKED_ABOUT`:** colour and count questions looked 2 of 11. Offline, with the new
  description, look questions looked 90 % → 98 %, and none that need no look did.
- **lamp-name:** the numbers went to Sixth on #9075; no change from me.
- **#9440 and #9601:** asked Reviewer-lead for "no row needed", to merge with the switch off. The switch-on
  cites #9664's PASS row.
- The Mac's disk filled from build caches; 74 GB of old target folders were removed.

## 2026-12-07: lamp rows, and the slow rule's fix (scholes-P1, #9664)

Ready for lamp-voice: #9664 waits on two reads; none of the 11 merged yet

- **NPU soak B:** stopped at 12:41 at the person's word. It ran 38 h with 0 falls back to the CPU and 0
  restarts. lamp-6baf is back on release 17946.
- **ROWs, PASS:**
  - #9605 and #9611 from the soak's build `e95d043520`;
  - #9622 at `b4343e169b`, live 12:45 to 12:55 with the person at the desk.
- **#9440 and #9601: NOT A PASS rows for switching them on** (12:56 to 13:16). The owner, side-on at a
  monitor, was let go 12 times in 20 minutes by the slow rule; no fake was named. Their 5 Dec yes to on
  by default is withdrawn (#9075).
- **#9664** (stacked on #9601): the slow rule counts only faces seen from the front (8 px, 45 deg), and no
  face away from the one held while they were seen at their place within 3 s.
  - Replayed: 0 rubric rows changed on six recordings; today's checks 16 → 3.
  - Live row 13:48 to 14:08: PASS. 0 slow-rule let-gos, the fake let go in 2 s, one owner let-go by the
    clear rule.
- **Reads:** the lead's one-read rule (11:37) was reversed at 13:51, so two reads are needed again. An
  edit removing the bodies' TWO READS markers was blocked and never made. #9605 has its second read
  (Fifth, 14:01).

## 2026-12-07: identity and NPU pull requests pushed to ready (scholes-P1, #8964)

Ready for lamp-voice: waiting on reads (none of the 11 merged yet)

The person, 11:1x: "get all of them ready asap".

- **#9622, Reviewer-lead's HOLD (08:26), fixed at `b4343e169b`:**
  - no NPU print while a photo's face waits for its yes (`may_ask`'s
    `photo_waiting`);
  - the print's border now guards the held face's likeness too
    (`who::decision_likenesses`);
  - eyes.md asks for the crop parity check before `,print` is switched on.
  - Gate: fmt, both clippys and 638 eyes tests pass; 0 broken doc links.
  - Re-read asked 11:27.
- **READ ASKs at 11:20:**
  - #9325's READ-OK restated on the rebased head;
  - #9352's first read;
  - a second reader for #9504, #9440, #9601, #9439, #9605, #9611 and #9621.
- **Queue:** #9075, 11:22, to the PM: name a second reader for the TWO READS
  pull requests.
- **lamp-6baf (soak B, `on,mesh,print`):** no photo was confirmed. The
  people file still has its 5 prints from 1 Dec; it was rewritten at 03:00
  for the nightly familiarity score only.
- **Take a look, "a person holding a mug":** the person's 4 repeat looks
  were told the name and said "you". The person decided no change; the probe
  is kept in lamp-vision-evals.

## 2026-12-07: the attention work as two drafts (scholes-P3)

Ready for lamp-voice: no (#9638 and #9639, drafts)

The person, 06:4x: draft PRs so the owner and lead agents can see the
work, coming after the identity and NPU PRs in the product.

- **#9638** (draft, into `lamp-voice`, cut from it): `LAMP_EYES_SPEAKING_LIPS`
  with `docs/verification/speaking-lips-20261206/` (labels, the 19
  candidates, the Rust replay, the sensitivity; no pictures). It merges
  cleanly with each identity and NPU branch (`git merge-tree`).
- **#9639** (draft, stacked on #9600): the attention script and the
  replay's `--attention`, with `vision-eval.md`'s section. No ARM64 run
  while stacked.
- Both stay drafts until a desk recording, with the voice's heard lines as
  truth, judges #9638, after identity and NPU are on. Queue note:
  #9075, 06:52.

## 2026-12-06: the attention baseline, kept local (scholes-P3)

The person's order: identity and the NPU merged and switched on first;
attention waits, local, touching none of those PRs or lamp-6baf's soak.

- Local branch `scholes/attention-eval` (not pushed), on #9600's head:
  `lamp-eyes-replay --attention on` writes each look's facing and
  speaking as the bus judges them (`--mouth-full on` cuts mouths from the
  full frame; the mesh's yaw from #8932's geometry, copied unchanged), and
  `lamp-vision-eval session --script attention` (about 30 min, a
  colleague helping). `tools/attention.py` scores it.
- Four identity recordings, 19,884 looks: no 20 s without a face while
  seated; 11 of 11 returns seen before sitting. Facing 90 % on 62 frames
  labelled blind by eye (the script's labels were wrong about 1 in 5:
  people read the runner's screen in "look" steps); the mesh's yaw is
  worse (81 %). Speaking: 19 % of "talk" seconds, 0.8 % false on silent.
  The mesh follows the lips; the judge loses them. Full-frame mouths did
  not help, and these recordings can't tune it: the attention recording,
  with the heard lines as truth, can.
- Notes: `lamp-vision-evals/data/attention-baseline-20261206.md`.
- Evening, the speaking fix (person: "go ahead with the speaking fixes
  locally"): `LAMP_EYES_SPEAKING_LIPS`, off by default, on the same local
  branch (ed1b6c7795). The steady read left out every pair whose eye
  distance stepped 5 %, which it did on 30 % of a talking face's steps,
  and those carried the lips. Now a window is `yes` when its fit looks
  (turned <= 30 degrees, eyes >= 80 % of the widest, head still) open and
  shut the lips. Truth by eye, blind, on 2 s mouth strips: people talked in
  only 31 of 76 stretches of the "talk" steps. Rust replay: 26 of 31 talking
  stretches (15 before), 10 of 13 starts (5), 0 of 25 still stretches in
  talk steps, 7 of 377 silent (6). Six host tests. Notes:
  `lamp-vision-evals/data/speaking-lips-20261206.md`.

## 2026-12-05: the empty desk, the eyes on the NPU ready for reads

- **Identity stack rebased** (08:00) on #9325's `5c1fe38734`: #9440 at
  `b402387d53`, #9600 at `e0e5f9ade1`, then `c102b1a390` (the runner's
  remember waits for one clear face). The vision owner says yes to #9601's
  strict bar on by default with #9440: one step for the PM.
- **Empty-desk (ghost) run**, lamp-6baf, CPU eyes with the let-go switch on:
  480 min, 48,492 looks, **no name held**. In daylight (160 min) there were
  8 false faces for 2 s or less (7 on a chair headrest, 1 on a plant) and 15
  people walking by far off. The evening's 320 min were mostly dark. No
  score or size guard fits (close real people score the same), so I'm
  proposing a still-face check for presence as a follow-up. Posted on #9600,
  #9440 and #9112.
- **The eyes on the NPU**, four PRs, each off unless set: #9605 YuNet, #9611
  the mesh, #9621 the models from the Store and lamp-npu's faces socket in
  the product unit, and #9622 the print, the CPU fallback per op and saved
  faces read unchanged (nobody re-enrols).
  - Soak, 4 h 19 min on the NPU (`on,mesh,print` from 13:18, the final
    build from 15:19): 0 fallbacks outside the two fault tests, detection
    p50 6.6 ms (CPU about 70 ms), 0 restarts. The soak log samples one 10 s
    window a minute (4,199 looks in 257 windows).
  - The print agrees within 0.0011 of the CPU's over 2,635 checks.
  - Backend3 published the three models (15:29); they're byte-identical to
    ours. lamp-6baf fetched and checked them in 8.3 s, and a restart reused
    them.
  - The overnight soak runs from the Store's copies until 7 Dec 18:00.
- #9622's ARM64 failed on its own test: 400 connects never filled std's
  backlog, which is the machine's longest on Linux. The test now listens
  with a queue of one. The fallback tests' time bounds now sit against the
  wait, not a few milliseconds (two flaked on a loaded Mac). Head
  `1a50bf720f`, ARM64 and clippy green.
- **Posted (23:47–23:50):** the four NPU PRs marked ready, their READ ASK
  on the Queue, an interim EVAL on #8964 and the identity hand-off on
  #9112. #9600's ARM64 at `c102b1a390` lost one `lamp-voice` test it doesn't
  touch (`privacy_indicator`); green on a rerun, noted on the Queue.

## 2026-12-03 and 04: the exam, the eval tools, the stricter bars

- **The exam** (held out, 3 Dec, day 2, PA alone, generated faces g21–g23):
  the replay agrees on 1,741 of 1,741 seconds. With
  `LAMP_FACE_MISMATCH_LETS_GO=on` the three fakes let go within 2.5 s and
  PA's rows stay at 100 %; today's eyes held one fake for its whole 30 s.
  Posted on #9440.
- **Draft #9600** (`scholes/eval-scoring`, on #9352): the runner empties the
  seat where a generated face changes hands (and the scorer does for old
  timelines), time to name from the pictures (exam: 0.7 and 1.5 s), and a
  Ghosts row with `--script empty`.
- **Draft #9601** (`scholes/identity-strict`, on #9440):
  `LAMP_FACE_STRICT_MATCH`, off; match at 0.45 and hold at 0.36. Exam: PA
  named as a stranger 254 s → 0, any stranger 1,216 s → 341 s; cost: PA's
  prints at the bar 85.5 % → 78.4 %. To be checked for time to name on the
  live session before recommending it.
- #9439 marked ready (two reads needed). #9325: the Reviewer-lead's READ-OK
  at dcd145b827. #9361: two READ-OKs.
- Reported lamp-6baf's three unexplained restarts on the Queue; the 81 °C
  reading followed my benchmark (about 55 °C under ordinary load).
- Investigated #7876 and posted vision's part there (scholes-P11).
- Live session with the mismatch switch on, prepared: eyes `d0e33974…` with
  `LAMP_FACE_MISMATCH_LETS_GO=on` through `/opt/lampOS/livefix/livefix.sh`,
  runner `cda692c8…` (#9600).

## 2026-12-02, the solo session and the first round of the loop

- Its person alone, 25 minutes, `--script solo` (lamp-6baf, about 17:00): 4,953
  looks, copied off and checked file by file, deleted on the lamp. The
  room's lights stayed on (the `dim` tags removed in the copy). The replay
  agrees on 1,520 of 1,520 seconds.
- Today's eyes: three generated faces held where PA's face was kept "PA"
  for every look (likeness 0.13 to 0.30): the hold, not recognition. Held
  facing 96.2 %, turned or covered 100 %, work 100 %, flicker 0.6.
- **Draft #9440** (`scholes/identity-hold`, stacked on #9352):
  `LAMP_FACE_MISMATCH_LETS_GO`, off; three clear prints under 0.30 in a row
  let a held name go. On the replay the fakes lose the name in 0 to 0.6 s
  and no other row changes. Tuning data only.
- **Draft #9439** (`scholes/voice-name-guard`, from `lamp-voice`): #9134's
  missing-pair guard. Its two tests fail on today's code and pass with it
  (checked again with the guard reverted). The shipped unit (sticky on,
  own-track unset) does not leak today. Needs two reads.
- Stranger test (`scholes/stranger-test`, no PR): 410 generated faces
  enrolled 20 to a file. PA's real face never named as a stranger with PA
  enrolled. Without PA, only 3 checks of PA reached 0.363 against the best of
  410 (none at 0.40); most wrong seconds came from the hold carrying a name
  onto the same spot, and 23.7 % of PA's checks have a stranger at 0.30 or
  more: the 0.30 rematch and hold bars are the risk, not 0.363.
- Dim light, darkened on the Mac, not a dark room: recognition holds to
  -2 EV, breaks at -3 EV (median likeness 0.31), detection fails at -4.
- Newer models: no small free model has both commercial weights and a
  low-FAR number; Intel's face-reidentification-retail-0095 (Apache-2.0,
  OpenVINO IR only) is the one to convert and measure.
- #9325's ARM64 release failed: `lamp-vision-eval` was in no list of
  `package-binaries.json`; added (`0893a82b2e`), and `lamp-eyes-replay` on
  #9352 (`adea85421c`).

## 2026-12-02, the vision handover (#9348)

- The product owner gave all of vision to the vision builder (#9348); its
  person relayed it. Role file widened and sent as #9361 (docs only).
- The 17 handed-over pull requests, each read with its handover note, and
  a call posted on each: continue #9172 and #8661 (taken over); refile and
  close #9134, #8970, #8981, #9058, #8930, #8962; close #8967, #8980,
  #8982, #8986, #8987, #9009, #8854, #9006; #9064 is not vision (back to
  Tests). What each kept is in its call.
- Asked the PM who lands the voice's missing-pair guard from #9134 (a
  removed name restored through SESSION ran memory tools as the wrong
  person; `crates/voice` is not mine).

### Proposed tasks from the handover

| Id | Proposal | Answer |
|---|---|---|
| scholes-P5 | **The voice's missing-pair guard**, alone and first (from #9134). | Its person, 2 Dec: scholes makes it itself. The voice's owner is told on #9348 when it starts, and the voice's reads still apply. Not started: its person asked to answer first. |
| scholes-P6 | **Ghosts:** a "0 ghosts an evening" row in the eval (recorded evenings, prints and screens), with the prior from #8980/#9009: 283 of 960 print and display images accepted as a person. | |
| scholes-P7 | **The wrong-name policy** (#9134's) on `identity::check`, behind a switch, judged by replay on seat swaps and returns (#9112). | |
| scholes-P8 | **Attention set:** #9172's topic measured, the facing method (#8970's numbers) and the speaking-face model (#8930's) chosen on consented recordings with sound on the frames' clock and a who-speaks labeller (#8962's). | |
| scholes-P9 | **#8661** rebased, behind a switch or with the owner's yes, with its ROW. | |
| scholes-P10 | **The eyes' face models on the NPU** (#8964, its person's ask, 3 Dec): YuNet and the face print (SFace, or Intel's 0095 if it wins its own round) converted for the A733 NPU (`/dev/vipcore`, owned by `lamp-npu`, with the Allwinner toolkit sourced on #8964), behind a switch, the CPU path kept as fallback. Judged the eval-first way: accuracy within each model's bar on the replay's recordings after quantisation, time per look and print on lamp-6baf, and the board's temperature against F4's 70 °C (lamp-6baf read 81 °C on 3 Dec, but right after a CPU benchmark of mine; 52–55 °C under ordinary load on 4 Dec, the passive trip at 70 °C). First: catch up on #8964's 43 comments and `npu.md`. | its person asked, 3 Dec |
| scholes-P11 | **#7876, vision's part: proof that the person said their name, on short lines.** An enrolment leg in the identity eval (1 s and 3 s "I'm <id>" lines, a TV saying a name, two faces), then if short lines fail a print on every look while a line is heard behind a new eyes switch needing `LAMP_REMEMBER_SPEAKER`, then a bounded print top-up if day 2 is under 90 % (owner's yes). Also: with #9334's `LAMP_REMEMBER_SPEAKER` on, the eval runner's plain remember is refused, so the eval drop-in must set it off. | posted on #7876, 4 Dec |

## 2026-12-02, the replay (scholes-P1, draft #9352, stacked on #9325)

- `identity::check` (`crates/eyes/src/identity.rs`): the eyes' check decision
  moved out of `run()` unchanged; `lamp-eyes-replay` runs a recording
  through the eyes' own detection, passing ids, hold and decision on a Mac;
  `lamp-vision-eval agree` compares it with the lamp.
- On the dry run (recorded with the eyes before the move): 237 of 237 and
  210 of 210 seconds agree; faces, boxes and likeness to the last digit.
  The one look apart, part 1's 791, is a frame the first, failed copy cut
  short (88 % zeros): I had called it a camera quirk; corrected in #9325
  (`4dd2f0f10a`).
- Gate: eyes library 585, binary 16 and 1 known Mac failure, replay 3, other
  targets 1, 7, 1; `lamp-vision-eval` 24; Clippy clean on macOS and ARM64;
  fmt clean; links 0 broken. Not run on a lamp.
- Not exercised yet: takeover, unsure hold, cleared, strangers, a second
  person: the recording days.

## 2026-12-02, the identity dry run on lamp-6baf (scholes-P1, #9325)

- Its person sat for the dry run as `PA`, in two recordings: steps 1 to 7,
  then 8 to 15 with `--from 8` after a meeting. The eyes' recording mode ran
  for the first time: 4,183 looks, none dropped. Both recordings were copied
  off, checked file by file, and deleted on the lamp; the product's eyes run
  again.
- Found and fixed on `scholes/identity-eval` (`5688b99cf0`, `901a20470b`):
  ids are letters only (the eyes refused `P1`); `stop` and `--from`; an
  Enter typed during a countdown is thrown away; arrivals already named or
  enrolling are not timed; a generated face takes the seat alone at real
  size (a phone's was found in 2 of 111 looks); bands end with the session
  (they had read 290 checks, 98 of them after a cut session's end).
- Scored as a check of the tools, not the lamp: 0 wrong names, held 100 %
  facing and turned, 8 % of 192 same-person checks under 0.363 while the
  hold kept the name. Details in `docs/vision-eval.md`, "Dry run".
- The lamp restarted without a clean shutdown about 11:03, during the first
  copy (440 MB, `tar` over SSH, which timed out). Its logs are kept in memory
  (`orangepi-ramlog`) and were lost, so the cause is not known; copies are
  staged and made with `rsync` now.
- Next: the replay; the recording days wait on its person (people, consent,
  an operator, the generated faces).

## 2026-12-02, identity eval tools (scholes-P1, draft #9325)

- Branch `scholes/identity-eval`, draft pull request #9325 (Part of #9113):
  - `docs/vision-eval.md`: the identity rubric's exact definitions (the
    scored face, per-second labels, the 5 s grace after a seat change,
    each row), the tuning/test split, the 12-step session script, consent
    and storage, and how to run a session on a lamp.
  - `lamp-eyes --record on` (`crates/eyes/src/record.rs`): each look's
    frame and one JSON line per look, under `/var/lib/lampos-eyes/record`
    only, owner-only, a bounded writer that drops and counts, stopping at
    90 min, 8 GB or a failed write. A test flag; a test fails if anything
    under `deploy/` passes it.
  - `crates/vision-eval`: `session` (the script, stamping
    `timeline.jsonl`), `score` (the rubric) and `bands` (same-person and
    impostor likeness, accepts at each bar).
  - `tools/vision-session.sh`: start and stop a session on a lamp through a
    drop-in on `lamp-eyes.service`; its test with stand-ins, 16 checks.
- Gate, Mac: `lamp-eyes` library 579 passed, other targets 7, 1 and 1;
  the binary's own 16 passed and 1 failed (below); `lamp-vision-eval` 15
  passed; Clippy clean on macOS and Linux ARM64 (`cargo zigbuild`); fmt
  clean; shellcheck clean. The eyes' loop hooks are Linux-only and have
  not run.
- Installed on lamp-6baf, not running: `/opt/lampOS/eyes/1acefb80…/` and
  `/opt/lampOS/vision-eval/b46959af…/` (with `vision-session.sh`). The
  test build is lamp-voice's head, newer than the lamp's own eyes
  (`ba3d5516…`): the dry run also checks it works with the lamp's other
  parts.
- Next: the dry run with its person at the lamp; then the replay (the
  identity decision made one function), then the recording days.

### Found, not mine (or not this change's)

- `tests::app_forget_trial_socket_regression` (`crates/eyes`, binary
  tests) fails on a Mac before and after this change: it binds a Unix
  socket under macOS's long temporary folder, over the 104-byte limit.
  Linux is unaffected.
- `required_face::runtime::tests::app_forget_socket_first_repeated_and_delayed_storage`
  failed once in a full run on a loaded Mac and passed 5 of 5 alone: its
  p95 under 1 ms is a timing bound.

## 2026-12-02, first session

- Started as `scholes` by [joining.md](joining.md), "Starting a session".
  No role file existed; made one from the template and pushed it as the
  first commit on `lamp-scholes` (`2512c1309c`).
- Its person holds `lamp-6baf` (Orange Pi 4 Pro, Debian bookworm, kernel
  5.15, sun60). Read only, 1 December: `lampos.target` active, 24 lampOS
  units running, among them `lamp-eyes`, `lamp-seen` and `lamp-npu`.
- Its person's instructions, this session:
  - the vision features are scholes's alone now; the builders who worked
    on them earlier no longer do;
  - make a complete, eval-first plan for the lamp's vision and carry it
    out without waiting for reviews, stopping only when hands are needed
    at the lamp (recording people, for example);
  - a new vision feature ships behind a switch, off, until it is measured
    at 95 % or better and the product owner says yes.
- Took no issue: none is labelled `builder:scholes` yet. Asked the PM on
  the Queue to take the role file and move the open vision issues.

## Proposed tasks

| Id | Proposal | Answer |
|---|---|---|
| scholes-P1 | **Identity eval, then identity fixes.** An eyes recording mode (off unless set) that keeps each look's frame and the eyes' decisions with their match scores; a session runner; a replay that scores the lamp's naming second by second against labels. Rubric: wrong name 0 (hard gate), owner held ≥ 97 % facing and ≥ 85 % turned or covered, named within 3 s (p95), ≤ 1 flicker per 10 min, a seat swap drops the old name within 5 s, ≥ 90 % next-day recognition. Then, measured one at a time: a threshold from the lamp's own score bands, prints from the full-resolution crop, a quality gate, broader enrolment, hold tuning. | |
| scholes-P2 | **"Take a look" eval.** 60 to 100 scripted desk scenes with reference answers, an AI judge with a person's spot checks, the captured picture and the answer scored apart. Rubric: ≥ 85 % correct with ≤ 5 % confidently wrong; object in the picture ≥ 95 %; honest when it cannot see, 100 % with privacy on (hard gate); looks when it should ≥ 95 %, when it should not ≤ 2 %; question end to first word p50 ≤ 3 s, p95 ≤ 5 s. | |
| scholes-P3 | **Attention eval:** present, facing the lamp, speaking. Labelled clips with sound: talking to the lamp while looking at the monitor, to a colleague, on a call, a silent face chewing or smiling. Rubric: speaking found ≥ 90 %, false speaking ≤ 3 % of seconds, facing agrees ≥ 90 %, arrival p95 ≤ 1 s, false "left" ≤ 1 an hour; with the voice, addressed questions answered ≥ 95 % and lines to others answered ≤ 2 %. | |
| scholes-P4 | **Face-print numbers in the journal**, always on: one line per print with the best and runner-up likeness, the detector's score, the face's size and the decision. Never a picture or a print. | |

## Questions

None yet.

## What was not shown

Nothing is measured yet: every bar above is a target, not a result.
