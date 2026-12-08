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

## First follow-up candidate: no established gain

Both independent judges sealed all 60 answers and 30 pairs. They read only the
anonymous packet, guide and their own review template. Packet canonical digest:
`0276e5f238704e13b30c7852a5ee2ed95777676661881af05af917119c3966bc`.
Review digests: `534c59ae3cdff8d4ff7e37e320c34c91947a012ecf9708910eba18485516a37a`
and `0689be0498e5d7d30d19b19d9d5eb8fb50d33d5dffd54d162290604d9a5bea05`.

| Measure | Previous #9711 wording | First follow-up candidate |
|---|---:|---:|
| Good, all outcomes | 15/30 | 16/30 |
| Good, complete text view | 16/30 | 16/30 |
| Good on 29 pairs with complete text in both arms | 16/29 | 15/29 |
| Correct, complete text view | 21/30 | 21/30 |
| Suitable length, complete text view | 21/30 | 21/30 |
| Both judges prefer this version, complete text pairs | 9/30 | 5/30 |
| Clean worker completion | 26/30 | 29/30 |
| Proven complete text with forced cleanup | 3/30 | 1/30 |
| Median first text, clean completions | 1,446.5 ms | 1,378 ms |
| P90 first text, clean completions | 2,569 ms | 1,618.2 ms |
| Median reply words, clean completions | 18.5 | 20 |

The primary one-case increase includes unequal infrastructure/cleanup outcomes.
It disappears in the text-only view and reverses on matched complete-text pairs.
Six previously good text answers regressed and six improved, one improvement
being the unavailable baseline attempt. Judges identified unnecessary premise
corrections, over-literal abstention and added explanations. This candidate is
not established as a better product change and must not ship on this evidence.
The latency target passed; audible timing remains unmeasured. Six reference
disputes per arm remain withheld. Neither judge reported known identity, but one
missing answer prevents a complete source-masked comparison.

## Narrower revision: mixed result, remains draft

The narrower revision asks for the requested fact and precision, accepts ordinary
paraphrases and directly entailed passage facts, and integrates only necessary
corrections into the answer. The same 30 development requests were collected
again, once per arm, against the unchanged #9711 wording. All prior captures and
scores remain. This is iterative development, not independent held-out evidence.

All 60 text replies passed the separate completion audit. Primary scoring retains
three baseline and two candidate forced-cleanup failures. Both judges independently
sealed 60 answers and 30 pairs. The scorer initially refused Reviewer 1's 30 null
pair identity fields; the reviewer supplied a separately sealed correction with
only those fields changed to false. Votes, reasons, answer records and the original
sealed file are preserved. Neither reviewer reported known source identity.

Packet canonical digest:
`0daf8532c965e589e015841e6ef68fec09f78c340c806183523d026f839804e2`.
Accepted review digests:
`4ed510e90449cf8b779a07cbc5e71722117a7813bdc4c05a264c75e95a6d8a29`
and `926cc58cf27c1503b15aa8e62ccc8bb4bb3d8e61020363ab2d9bb82160fb5b6c`.

| Measure | Previous #9711 wording | Narrower candidate |
|---|---:|---:|
| Good, all outcomes | 13/30 | 18/30 |
| Good, complete text view (all 30 matched pairs) | 15/30 | 18/30 |
| Correct, complete text view | 22/30 | 21/30 |
| Suitable length, complete text view | 21/30 | 24/30 |
| In character, complete text view | 27/30 | 27/30 |
| Both judges prefer this version, complete text pairs | 4/30 | 7/30 |
| Clean worker completion | 27/30 | 28/30 |
| Proven complete text with forced cleanup | 3/30 | 2/30 |
| Median first text, clean completions | 1,283 ms | 1,490.5 ms |
| P90 first text, clean completions | 1,887.4 ms | 1,699.8 ms |
| Median first text, complete text view | 1,341.5 ms | 1,490.5 ms |
| P90 first text, complete text view | 2,186.1 ms | 1,694.6 ms |
| Median turn completion, complete text view | 2,375 ms | 2,130 ms |
| Median reply words, complete text view | 14.5 | 12.5 |

Five text answers improved and two regressed. The regressions are unsupported
passage claims: uncertainty-043 ignores the before/after-conquest distinction;
uncertainty-050 assigns a coast that the passage does not assign to the desert.
The improvement in brevity does not establish a correctness improvement. Seven
reference disputes per arm remain withheld; no expected answers were edited.
The judges are agents, so their seven shared candidate preferences are not human
votes and do not meet the 50% human-preference goal.

Median first text regressed 16.2% on clean completions and 11.1% on all audited
complete text. Both miss the preset 10% limit, despite better P90 and completion
time. The shared Mac's build-cache cleanup overlapped the final collection items;
the unchanged runtime binaries were copied and hash-verified on LampSSD before
cleanup. These timings cannot isolate a causal device latency change. Original
captures, relocation receipt and scores remain under
`/tmp/third-9695-development-v4`. No attempt was replaced.

This revision remains draft: correctness regressions and the latency target miss
are unresolved. The 380 local Rust tests, Mac/ARM64 strict Clippy and formatting
checks pass; they do not establish reply quality. No held-out, two-lamp, audible
or human-preference result is established. #9711's sealed Fast A/B still uses its
original candidate bytes; this experiment does not alter that run.
