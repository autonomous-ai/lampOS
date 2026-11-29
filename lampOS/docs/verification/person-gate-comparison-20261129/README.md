# Person gate: current against the published candidate

**29 November 2026 — NOT QUALIFIED.** This answers the current/new comparison
in [#8971](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7253669024).
The candidate rejects unchanged object images, but also unchanged person
images. Authored displacement admits depicted people again. Neither outcome
establishes physical presence or a safe default-on policy.

## Heads, data and denominator

- Current: `b3a58f3ab2db4d927e35d6054940d45bd18d1ccd`.
- Candidate: [#8975](https://github.com/autonomous-ai/lampOS/pull/8975),
  `22931e0f8c43d6be90d2a2e38975d6cc88e46dbd`,
  `LAMP_EYES_CONFIRMED_PERSON=on`.
- Both use the product's detector floor 0.60. Neither pinned product unit
  enables `--leave-still-faces`; its parser defaults to false. The candidate
  adds `person::Person::why_not` after that optional old filter. Count mode
  would retain every detection, so it is not the candidate column here.
- The frozen [5b set](https://github.com/autonomous-ai/lampOS/pull/8980)
  contains 3,636 images: 1,808 calibration and 1,828 test. The test set
  includes 960 object conditions, 67 primary public person photos, 36 primary
  rendered people, and 16 unknown-label conditions. Other transformed person
  conditions remain in the full numeric report. Do not add overlapping
  primary subsets to the totals.
- These are the original splits, but their results were already inspected
  on 28 November. This is a fixed-code regression comparison, with no new
  threshold selection; it is not a fresh held-out qualification.
- Each percentage is cases with **any accepted frame / all planned cases**
  in that cohort. Missing detections remain failures to keep a person.
  Unknown labels are retained separately, not scored as objects or people.
  Transformations of a source are correlated; the counts are not independent
  sittings or independent spoof trials.

The input is the retained CPU YuNet detections, in their original order.
All 3,636 source image hashes were checked. Detector and picture source are
unchanged since 5b; this does not establish CPU/shipped-runtime inference
parity. The exact Rust candidate and facing modules were replayed, with the
`Face` record and three movement constants extracted verbatim from their
pinned sources. No model or threshold was trained or tuned.

## Unchanged images

For each image, state starts empty. `fresh` processes one frame; `static`
repeats the same detections 21 times at 500 ms intervals, from 0 through
10 seconds. **This is an unchanged-image control, not observed still-human
behavior.** Both scenarios gave the following test results:

| Test cohort | Current accepted | Candidate accepted |
| --- | ---: | ---: |
| Objects: false-person acceptance | 29.48% (283/960) | 0.00% (0/960) |
| Primary public person photos kept | 67.16% (45/67) | 0.00% (0/67) |
| Primary rendered people kept | 100.00% (36/36) | 0.00% (0/36) |
| All person conditions, diagnostic | 34.98% (298/852) | 0.00% (0/852) |

Final-frame counts equal any-frame counts. In calibration, current accepts
339/956 object conditions and 49/67 primary person photos; candidate accepts
zero in both unchanged-image scenarios. These zeros are not evidence that
the candidate distinguishes objects from people: neither has moved.

As a necessary-condition diagnostic only, `person::poor` accepts 30/67
primary person photos and 181/960 objects at their original coordinates.
It also accepts 36/36 primary rendered people. These quality passes are not
confirmed presence. They include the candidate's actual 0.80 score, height,
edge, landmark and estimated yaw/pitch checks, rather than the earlier 5b
score/height/unclipped approximation.

## Authored displacement control

For every positive and negative case alike, translate every box and landmark
across by 0, 0.03, then 0.06 of picture width at 0, 0.5 and 1 second, retaining
0.06 through 10 seconds. This edits detector geometry; it is not a rendered
motion sequence, model rerun, head turn, camera-motion estimate or observed
response to a cue. State again starts empty for every case.

| Test cohort | Current accepted | Candidate accepted |
| --- | ---: | ---: |
| Objects: false-person acceptance | 29.48% (283/960) | 18.85% (181/960) |
| Primary public person photos kept | 67.16% (45/67) | 44.78% (30/67) |
| Primary rendered people kept | 100.00% (36/36) | 100.00% (36/36) |
| All person conditions, diagnostic | 34.98% (298/852) | 18.66% (159/852) |

The candidate's 181 object acceptances comprise 89/268 constructed displays,
90/268 constructed prints and 2/308 public object conditions. The current
counts in those families are 139, 138 and 6. Other negative families have
zero accepted cases in both columns. In calibration the candidate accepts
220/956 objects and 37/67 primary person photos under this same intervention.

This demonstrates what the rule does when eligible geometry moves. It does
not estimate how often actual people, handheld prints or screens produce
such motion. Physical/temporal retention and false acceptance remain
unmeasured. Do not substitute this control for the setup cue trial.

## Separate desk regression

The lead supplied two existing numeric reports from the same empty desk,
and one saved frame. The earlier frame is unavailable. The reports have no
landmarks. No new lamp read or capture was performed.

- Observed scores 0.6167443 and 0.7450857 both pass the current 0.60 floor
  (2/2), and both fail the candidate's 0.80 quality floor (0/2). The exact
  Rust functions reject them as `Faint` before consulting the unavailable
  landmarks. Missing marks were represented as unavailable, not invented.
- The saved frame's CPU YuNet rerun finds one face at **0.82739699**,
  compared with the reported **0.7450857**. The recovered landmarks and
  score are a separate offline observation; the original bus score was not
  reproduced. No claim is made about the cause of that difference.
- This recovered detection passes `person::poor`. Current accepts it (1/1);
  candidate rejects it fresh and during unchanged repetition (0/1), because
  it is unconfirmed. The authored displacement admits it (1/1).
- Even if the optional old still filter were enabled, the reported box is
  taller than its 0.14 person-height threshold. The rounded-box regression
  confirms that repeating it for half an hour cannot teach that filter to
  reject it.

The two reports are not independent scenes. This desk regression is kept
separate from the frozen 5b denominator. No frame, raw bus message, tracked
ID, device ID or local path is included in this evidence directory.

## Cue trial and verification

The [09:02 decision](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7249172153)
calls the setup behavior `trial_cue`, meaning challenge response observed,
and explicitly withdraws a liveness claim. The published #8975 module has
no cue-input contract. Its displacement rule and the setup challenge must
not be presented as one measured implementation. The exact setup trial
implementation was pending in the original comparison. The addendum below pins
the subsequently published setup geometry; complete cue outcomes remain unmeasured.

The replay completed 10,908 rows with zero processing errors. All 29 Rust
tests passed: the retained upstream tests and seven added controls. Those
controls also reproduce three published-candidate weaknesses: nearby faces
can transfer confirmation within one frame, displacement can be accepted
after the origin's nominal ten-second window, and poor observations can
seed later confirmation. These are authored regressions, not additional
empirical accuracy cases; no candidate code is changed here.

A separate SQLite recount, baseline comparison with the original 5b
0.60-floor results, source-hash checks and row checks passed **72,778
assertions**, including all 3,636 source image hashes. This is a separate
implementation by the same builder, not an independent reviewer verdict.

[numeric.json](numeric.json) retains both splits, source-group counts,
any/final counts, negative-family slices, pending fields and evidence
hashes. The protocol, runner, per-case output, recovered desk measurements
and audit stay with the private evaluation evidence. No device, ARM timing,
voice-load timing, real cue sequence or default-on behavior was tested.
This change publishes aggregate evidence only; it changes no runtime,
settings, model, threshold or unit.

## Published setup geometry addendum

**29 November 2026 — still NOT QUALIFIED.** This addendum uses only the public
and synthetic 5b fixtures. The setup code is now published in
[#9013](https://github.com/autonomous-ai/lampOS/pull/9013), pinned here at
`108137509045bd6c7fa06288d56d695aa8087b60`. Its
[`trial::measure`](https://github.com/autonomous-ai/lampOS/blob/108137509045bd6c7fa06288d56d695aa8087b60/lampOS/crates/eyes/src/required_face/trial.rs)
checks one detected face, YuNet score at least 0.85, at least 48 native pixels
between the eyes, valid unclipped geometry, and estimated yaw within 40 degrees.
Front includes ±15 degrees; side bins are (15, 40]. These five-mark angles are
uncalibrated estimates, not measured physical head angles.

This is a **setup frame eligibility check**, separate from the ambient
`LAMP_EYES_CONFIRMED_PERSON` filter. It consumes the entire detector face list
before ambient suppression. A geometry pass does not establish the ordered
spoken cues, stable track, acquisition freshness, look-away/back, identity
verification, liveness or spoof resistance. No full sequence outcome is scored.

The exact Rust trial, facing and picture modules are retained verbatim. The
`Face` and `Yaw` records are verbatim excerpts; the latter has only its serde
import added. The replay reads each original fixture JPEG in place with the
pinned Rust decoder, verifies its SHA-256 and native/filled dimensions, then
feeds the original CPU detections without prefiltering. All fixtures are native
320×240 files: native here means the materialized fixture, not the larger source
photo or an actual setup camera acquisition. No image is enlarged, recropped or re-inferred for this addendum;
the prior CPU/shipped-inference limitation remains.

| Frozen test cohort | Current detector | #8975 unchanged | #8975 authored shift | Setup geometry |
| --- | ---: | ---: | ---: | ---: |
| Objects | 29.48% (283/960) | 0.00% (0/960) | 18.85% (181/960) | 0.00% (0/960) |
| Primary public person photos | 67.16% (45/67) | 0.00% (0/67) | 44.78% (30/67) | 0.00% (0/67) |
| Primary rendered people | 100.00% (36/36) | 0.00% (0/36) | 100.00% (36/36) | 0.00% (0/36) |
| All person conditions, diagnostic | 34.98% (298/852) | 0.00% (0/852) | 18.66% (159/852) | 0.00% (0/852) |

The three earlier columns retain their original meanings and outputs; setup
geometry is one necessary condition for another experience, not an ambient
presence confirmation. Fractions retain all planned cases and correlated source
variants. The 16 test unknown-label cases remain outside accuracy denominators.

**The zero test acceptance is not a discrimination result.** The retained
detector features contain no test face with 48 native eye pixels. Across all
test person conditions the maximum is 39.06 pixels; among primary public person
photos it is 36.78. Of the 67 primary photos, the first rejection is `NoFace` in
22, `MultipleFaces` in 2, `LowScore` in 15 and `Small` in 28. The 960 object
conditions first fail as `NoFace` in 677, `MultipleFaces` in 10, `LowScore` in
135 and `Small` in 138. Both denominators are conserved.

Calibration remains separate: geometry admits **5/956 object variants (0.52%)**
and **1/67 primary public person photos (1.49%)**. The five negatives are two
constructed-display and three constructed-print variants, all in the left yaw
bin. They are geometry passes, not complete challenge-response successes, and
are not five independent spoof trials. No threshold was chosen from these
results. This set lacks close eligible positives in its test split and cannot
qualify the setup challenge or real-person retention.

All 3,636 frozen cases completed without a processing error. Nineteen Rust
source/binding tests and strict standalone Clippy passed. A separate SQL recount
checked the original current/candidate outputs, source pins, complete rows and
every image hash. This is the same builder's cross-check, not independent human
validation. No device or inference latency was measured.

[trial-geometry.json](trial-geometry.json) records the two splits, first-failure
counts, accepted yaw bins, family slices, size-coverage diagnostics and code
hashes for this addendum. The earlier [numeric.json](numeric.json) remains the
frozen original comparison, including its then-pending implementation field.
The current missing evidence is the actual timed cue sequence and a separate,
predeclared close-face test set. Frame eligibility cannot fill those outcomes.
