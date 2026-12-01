# lamp-dbda: words-window comparison kit

Fourth. Prepared after First relayed the owner's 1 December 17:09 approval.
First books and operates the slot; this document does not install or activate
anything. Keep the PR draft and train-held until the separate review and train
conditions are satisfied. Do not overlap the 22:27 core-loop A/B.

## Pins and preflight

Use one reviewed ARM64 build of this PR for **both** arms: A has
`LAMP_WINDOW_WORDS` unset; B has `LAMP_WINDOW_WORDS=on`. Record its full commit,
CI artifact identifier and SHA-256 of the exact executable before either arm.
The measured Mac replay binary is not a lamp artifact. An unpinned ARM64 build
or missing review is a stop, not a reason to use another binary silently.
Pin this kit with `shasum -a 256 lamp-session.md`; record that hash in the row.

First records today's installed build and effective service configuration
privately before preparing the session. Record only non-secret switch states,
route, executable hash and override-file hashes in the public artifact. Keep
restorable local copies of any files First changes. Never print credentials or
full process environments. Verify the worker actually receives the switch.

Required in both arms: native DeepSeek chat route, voice-only route,
`LAMP_SIMPLE_CALL=on`, the worker's attention/heeding path enabled, and no
personal chat override. Leave existing ordinary window rules unchanged.
`LAMP_WINDOW_NEEDS_ATTENTION` and `LAMP_WINDOW_SAME_VOICE` stay unset in both
arms. Policy/core-loop overrides that admit, hold or change the conversation
window **confound this comparison**: First must remove them for both arms and
restore them afterward. Record each difference from today's configuration. If
this changes today's admission behavior, describe A as a controlled baseline,
not today's behavior, and obtain the owner's agreement before interpreting it.
Do not disable unrelated safeguards or change model, STT, volume or positions.
Keep `LAMP_CUT_IN_STALE_ONSET` at the same recorded value in both arms; changing
it is a separate experiment, not this words-rule treatment.

A startup should have no words-judge-on message. B must have the closed startup
message `window words judge on`; `judge unavailable` invalidates B. The feature
is read on worker startup, so First uses the established service restart route
under the booked slot. Check voice readiness before speaking a case.

## Inputs and order

Two consenting people, called A and B in the result, sit at fixed positions on
opposite sides of the desk, at the same distance throughout. A speaks the first
scripted role, B the second. Both direct room-talk lines to each other; direct
calls/follow-ups go to the lamp. No saved audio, video, pictures, raw ASR, model
prompts or lamp reply text. Record only scripted case keys and closed outcomes.
If someone speaks unscripted words, stop scoring that case and record an
interruption, without transcribing it.

Use the existing two-person script as a **reading sheet only**:
`twopeople829.sh`, SHA-256
`ff075145d0a2dddbbbab652a044943fb4d7376877e56f0037fe67c133b2d169f`.
Local source: `/private/tmp/tests-two-person-voice-inventory-20261201/`.
Its old runner prints lamp speech: **do not execute it for this kit**. First
must have those exact script bytes before the slot. Read its four scenes,
including explicit seed calls, in their fixed order and with the listed gaps;
score the same 24 room-talk positions per round. Keep scenes within a round
connected. Record missed/overlapped input instead of silently changing a gap.

Use the two five-follow-up `FOLLOW_CHAINS` from
`/Users/autonomous/lamp-tools/experience-eval/scenes.py`, SHA-256
`68834efe8fe9e7a6bfd6d260e35c6af219196feb7f4bc0c5e83d80307f52990a`.
Use its text only, not an unreviewed recording runner. Each chain starts with
its explicit call; each follow-up begins six seconds after the reply ends.
If a reply is absent, count that outcome, then explicitly re-seed the next
follow-up and flag the re-seed; never drop a failed case from the denominator.

Run **A1, B1, B2, A2**. Each block contains one complete 24-position room-talk
round, then one five-follow-up chain: chain 1 in A1/B1, chain 2 in B2/A2.
Before each block and between the negative round and positive chain, wait at
least 25 seconds after all lamp audio has ended; if it speaks again, restart
the quiet interval. This yields 48 negative positions and 10 follow-ups per
arm. Seed calls are counted separately, never in the 48/10 denominators.
If the slot runs out, stop with incomplete denominators rather than rush gaps.

## Score while running

For each scripted case key record arm/block, relative start/end time,
`answered`, `silent` or `invalid`, and whether the observer saw a wrong hold.
An answer means audible lamp output before the next scripted line; capture a
late answer separately, because it can contaminate the next case. A silent
case is not automatically a rule hold. Keep seed failures, overlap and actual
rule holds separate. Retain invalid cases in a separate count and show the
complete planned denominator.

Read journal entries through a transient allowlist filter, without saving the
raw stream. Export only counts of the fixed `LAMP_WINDOW_WORDS` hold reason,
`Lamp`/`Room`/`Unknown` window-words diagnostics and numeric elapsed milliseconds.
Correlate journal request numbers in memory only; export scripted case keys,
not request IDs. A diagnostic `Room` is not an admission hold by itself: check
the final hold reason. The runtime combines model-unknown, unavailable and late
outcomes into `Unknown`; do not claim a valid-arrival count from that category.
If the collector cannot exclude raw text, use the observer's counts alone and
mark rule attribution unavailable. Do not export the journal to debug it.

First's 17:20 report of #9247 c7307796927 requires a separate cut-in stratum.
For every case mark whether it actually began while lamp answer audio was
playing, whether that audio stopped, and whether the lamp then answered the
room line. Scene 4 is the planned cut-in scene, but stratify by observed overlap,
not its name: a slow/short answer can change whether overlap happened. Report
room negatives with overlap separately from those begun in quiet, with the
same answered/silent/invalid/rule-held columns. These are subsets of the 48,
not additional successes. If no actual cut-in occurred, that stratum is untested.
An explicit call is a separate control and is not a room-talk failure. This
candidate judges words after capture; holding the eventual answer does **not**
undo the duplex interruption. Report unwanted cuts separately even when the
words rule holds the reply. Do not call this a fix for cutting the lamp off.

Report A and B held-by-rule/answered/silent/invalid counts on the 48 negatives,
and answered/wrongly-held/other-silent/invalid counts on the 10 follow-ups.
Compare matched case keys as well as totals. Do not subtract today's historical
38 failures from a new run. Holding changes later context/window renewal, so
report this as a closed-loop comparison, not independent per-line efficacy.
Target: at least 90% room talk left alone with zero wrong follow-up holds.
Stop B on an observed wrongly held follow-up; retain the failure and unrun count.

Timing: preserve the runtime's last-forwarded-packet-to-verdict milliseconds
separately from observer speech-end-to-first-audio timings. The latter are
manual approximate timings, including endpoint/STT/output work. Record first
use, subsequent cases, missing verdicts and late answers separately. Do not
claim acoustic one-second qualification from the runtime diagnostic alone.

## Put-back and row

First removes the session's switch/override edits, restores the exact saved
configuration and executable if changed, and uses the established restart.
Verify the restored executable SHA-256, non-secret effective switch states and
ordinary explicit call plus one follow-up. Confirm the words judge is off if
it was off before, and restore the booked core-loop setup before its next slot.
A failed restoration is a failed session and an immediate action for First.

Post this block on #9154 and the PR, with counts-only evidence SHA-256. `ROW`
is a human-readable session receipt here; it does not claim train-bot approval.

```text
Fourth / First operator: ROW words-window comparison
lamp=lamp-dbda slot=<start/end> head=<full sha> binary_sha256=<sha>
kit_sha256=<sha> evidence_sha256=<sha> order=A1,B1,B2,A2
baseline_build=<build> controlled_baseline_changes=<closed switches or none>
A: negatives planned=48 run=<n> answered=<n> silent=<n> invalid=<n> rule_held=0
B: negatives planned=48 run=<n> answered=<n> silent=<n> invalid=<n> rule_held=<n>
A: followups planned=10 run=<n> answered=<n> wrong_hold=<n> other_silent=<n> invalid=<n>
B: followups planned=10 run=<n> answered=<n> wrong_hold=<n> other_silent=<n> invalid=<n>
A: room_cutins=<n> audio_stopped=<n> then_answered=<n> silent=<n> invalid=<n> rule_held=0
B: room_cutins=<n> audio_stopped=<n> then_answered=<n> silent=<n> invalid=<n> rule_held=<n>
A/B: room_quiet_subset=<same outcome columns; sums with cutins to scored room positions>
seeds=<answered/planned per arm> late_answers=<n per arm> reseeds=<n per arm>
B: diagnostics lamp=<n> room=<n> unknown=<n> missing=<n>; valid_arrivals=unmeasured
latency_packet_to_verdict_ms=<first/median/max> observer_end_to_audio_ms=<first/median/max>
put_back=<pass/fail> restored_binary_sha256=<sha> next_slot_protected=<yes/no>
verdict=<pass/fail/incomplete> recordings_saved=0 personal_text_exported=0
```
