# Answer focus: development comparison, 8 December 2026

This follow-up to #9711 targets the remaining answer-shape problems in #9695's
30-request development diagnostic. It asks the built-in Voice, camera and Fast
instructions to start a factual reply with the answer, keep its precision to the
question, correct a mistaken premise briefly and use explicit facts from a
supplied passage. Requested explanations and stories remain welcome. It changes
wording, not generated text, streaming, token limits or tool permissions.

The thirteen previously non-passing cases have separate dispositions:

| Observed cause | Cases | Treatment |
|---|---:|---|
| Latest user turn loses its tail at 300 bytes | 5 | #9755; independent history fix and device ROW. |
| Unrequested elaboration | 4 | This wording candidate; compare before claiming improvement. |
| Explicit passage fact missed | 1 | This wording candidate; no proven cause or gain yet. |
| Broken opening phrase | 1 | Preserve stream evidence; this wording candidate does not claim a streaming repair. |
| Reference dispute alone | 2 | Unresolved; references and scores stay frozen. |

Some history and elaboration cases also have disputed references. A code change
cannot settle those disputes by replacing the expected answer. The held-out 200
requests are unchanged and are not replayed.

## Frozen comparison

Compare #9711's reviewed wording (the previous candidate) with this candidate,
using the same stable-18217 host spoken worker, typed-STT adapter and thirty
separate development requests. Both arms use the same worker, product settings,
model, isolated temporary state and two-thread limits. This isolates wording;
it does not include #9755's history fix or represent the current physical build.
Calls are serial, alternating which arm goes first for each question. There is
one first attempt per arm and question; no replacement. Raw captures stay private.

Input submission to first response text and to turn completion are separate
latency boundaries. Target: no more than a 10% median first-text regression;
report the tail too. This change adds no blocking I/O or asynchronous work.
Speech HTTP 401 means audible delivery and physical latency are unmeasured.

The first baseline attempt refused an instruction file with mode 0644 before any
model turn. The files were corrected to 0600 without changing their bytes; that
attempt stays failed and was not replayed. The continuation skips its existing
record and collects the remaining 59 first attempts. All original evidence is
retained under `/tmp/third-9695-development-v3` on the collecting Mac.

Primary scores keep every error in each 30-item denominator. A separate text-only
view may use the previously audited completion classifier: exact input/reply,
owned final transcript, generation-complete then idle turn-complete, and verified
forced reap for a cleanup failure. It does not relabel cleanup successful or
upgrade missing/incomplete evidence. Independent judges grade anonymous text;
both views retain the same 30 planned requests. Reference withholding remains.

## Status

Collection and independent judging are in progress. There is no measured gain
for this candidate yet. No held-out, two-lamp, audible or human-preference result
is established. #9711's sealed Fast A/B remains on its original candidate bytes;
this separate experiment does not alter that run.
