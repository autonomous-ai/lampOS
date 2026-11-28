# Temporal presence: feasibility and evaluation design (#8971)

29 November 2026. [Vietnamese](temporal-presence_vi.md).

**Keep presence observational.** Measure temporal signals before using them to
confirm a person. This is a design and an offline diagnostic, with no runtime
change, lamp access, new model, movement or switch-on. The failed static and
single-model anti-spoof evaluations in [#8980](https://github.com/autonomous-ai/lampOS/pull/8980)
and [#8982](https://github.com/autonomous-ai/lampOS/pull/8982) establish failure
of those candidates and grids, not a theorem about every single-frame method.

## Evidence we actually have

Tests supplied a numeric-only export of existing diagnostics covering
27 November 14:57 to 28 November 17:19, GMT+7: **7,315 body centres, 15,616
paired eyes checks, 110 lifecycle markers, 8,123 eyes summaries and two
recording gaps**. Export SHA256:
`ebbeeec63891e5ec26e8924019dd67f5af27845e29a71b1c2926796d9bfe28fc`.
The earlier [stationary check](https://github.com/autonomous-ai/lampOS/issues/8964#issuecomment-7240923338)
found zero qualifying ten-minute runs at its exact coordinate/gap rule.
That does not label the observations as a person or an object.

The export has **no verified person/print/screen labels, blink traces, capture
clock, frame id, camera epoch, camera-motion history or body-to-eyes frame
join**. Body gaze has other possible producers; eyes geometry lacks vertical
position. Lifecycle subtypes were collapsed, so they cannot reconstruct camera
open intervals. Zero-face summaries and recognition scores are not occupancy
labels. The later [empty-office counts](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7242214024)
do not overlap this corpus and cannot supply its missing labels.

| Stream | Records | Median adjacent log gap | p95 gap |
|---|---:|---:|---:|
| Body centres | 7,315 | 5.200 s | 21.988 s |
| Paired eyes geometry | 15,616 | 2.118 s | 8.741 s |

These are **journal emission intervals**, including sparse/missing periods,
not camera frame rates or physical response times. Body emits at most every
250 steps, with two-decimal coordinates
([source](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/body/src/bin/lamp-body.rs#L2645)).
Its x/y convert from [-1,+1] to frame fractions using `(value+1)/2`; height
already is a frame fraction. At an illustrative 320×240, one rounding step
means 1.6 px horizontally, 1.2 px vertically and 2.4 px in height. The eyes'
three-decimal horizontal/size diagnostics are finer, but still lack a full box
or landmarks ([source](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/who.rs#L2018)).

### Recorded ranges, not measured human micro-motion

The protocol was frozen before analysis. Divide the corpus into disjoint
5/10/20-second wall-clock bins, anchored at its start. Keep every empty or
single-record bin in the coverage counts. Compute ranges only for bins with
at least two valid records and no observed lifecycle/process/clock/step break
or recording-gap overlap. Camera continuity remains unknown even in those
bins. Full counts, quantiles, assumptions and hashes are in the
[numeric evidence](verification/temporal-presence-20261129/numeric.json).

| Stream / bin width | Bins with ≥2 unbroken records / all bins | Median observed first-to-last span | p95 logged ranges, frame fractions |
|---|---:|---:|---|
| Body / 5 s | **0 / 18,984** | unavailable | unavailable |
| Body / 10 s | 2,968 / 9,492 | 5.159 s | x .045; y .035; height .050 |
| Body / 20 s | 1,977 / 4,746 | 15.300 s | x .066; y .076; height .070 |
| Eyes / 5 s | 5,921 / 18,984 | 2.161 s | x .047; width .028; height .048 |
| Eyes / 10 s | 3,743 / 9,492 | 7.277 s | x .069; width .039; height .071 |
| Eyes / 20 s | 2,138 / 4,746 | 16.885 s | x .102; width .051; height .092 |

These ranges mix possible camera motion, changing detections, different
targets and real object motion. They establish neither a stationary-print
noise floor nor a sitter distribution. For example, the body median x/y range
in a ten-second bin is .005/.005, exactly one rounding step; calling that
measured human movement would be unjustified. No threshold was selected.

## 1. Stillness and micro-motion

Reuse the detector's native box and five landmarks, the mesh when available,
upstream one-to-one track ids, and the inactive history foundation in
[#8986](https://github.com/autonomous-ai/lampOS/pull/8986). Do not reuse the
old .05-frame movement heuristic as a validated liveness threshold.

Measure separately: box-centre displacement, scale change, landmark residual
after removing a fitted translation/scale, and their available sample coverage.
Use capture-bound observations, not rounded logs. A known static camera interval
is required for an uncorrected motion estimate. A fitted image transform is
itself uncertain; poor texture, occlusion, a tracking swap or an unknown camera
interval must reset or withhold the result. The existing joint helper keeps one
second and selects the nearest reading; it does not prove a whole 20-second
interval still ([source](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/speaking.rs#L159)).

A stationary print can have moving **estimated** landmarks because of sensor
noise, compression, illumination and model error. A held print or screen can
move physically. A real sitter can be very still. Evaluate those cases at the
same face sizes and lighting before choosing a cutoff; nonzero motion alone
cannot confirm a person.

**Decision time:** report a diagnostic range at 5, 10 and 20 seconds when its
required capture coverage exists. Current body logs cannot support the
five-second measurement. A threshold crossing may be timestamped earlier in a
future experiment, but it is not a qualified confirmation. **Fail closed:**
missing/ambiguous evidence stays `unknown`, never `person` or `nobody`.

## 2. Blink evidence

Blendshape V2 has eye-blink slots 9/10 and a numeric scores API
([source](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/blendshapes.rs#L52)).
Its existing expression/gaze read is at most every **2 seconds**, with
permission and near-face checks; normal eyes looks are requested every
250 ms. Neither cadence is a validated blink sampler
([expression cadence](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/seems.rs#L37),
[runtime](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/lampOS/crates/eyes/src/main.rs#L3460)).
The model provides expression coefficients, not a physical-person verdict
([model documentation](https://developers.google.com/edge/mediapipe/solutions/vision/face_landmarker)).

| Requested real-sitting statistic | Current result |
|---|---|
| At least one verified blink by 5 s | **Not measured; denominator unavailable** |
| By 10 s | **Not measured; denominator unavailable** |
| By 20 s | **Not measured; denominator unavailable** |

Do not fill these with zero, with the fraction of unlabelled episodes, or with
a population-average blink rate. A completed open→closed→open sequence needs
valid measurements of the same track, with separate closure/reopening
thresholds and bounded gaps. Closed eyes at the first sample, a missing eye,
glasses glare, a head turn or an interrupted sequence remains unknown.

A simple authored sampling control shows why cadence matters. For one ideal
200 ms closed interval at uniformly random phase, a noiseless point sampler
sees any closed sample with probability **10% at 0.5 Hz, 80% at 4 Hz and 100%
at 10 Hz**. The formula is `min(1, closed_duration / sampling_period)`; 12,000
phase controls per setting agree. This is an optimistic sampling bound,
not human blink prevalence, a full-sequence detection rate, or a promise that
the lamp can run the model at 10 Hz. Gaps and inference cost need measurement.

A replay video can display the complete same blink sequence. Blink-based
checks have also been bypassed with manipulated prints in published experiments
([primary study](https://doi.org/10.1049/bme2.12015)). A blink can reject some
unchanging depictions; it cannot alone distinguish a real sitter from a replay.

**Decision time:** from first candidate capture to the captured reopening
sample, plus processing delay, reported separately. Report cumulative success,
misses, unavailable coverage and censoring at 5/10/20 seconds. **Fail closed:**
no valid completed sequence means unknown; no blink by 20 seconds is not proof
of absence. Do not block voice admission or ask a person to blink.

## 3. Parallax during an already natural glance

Parallax needs camera **translation**. Rotation about the optical centre alone
does not provide depth separation. A plane can be mapped by a homography;
background-relative motion establishes a depth difference, not a real face
([OpenCV geometry](https://docs.opencv.org/4.13.0/d9/dab/tutorial_homography.html)).
A print or display in front of a wall can show the same foreground/background
parallax as a person at that distance. Compare residual structure **within the
face surface** as well; an inferred mesh z-coordinate is not measured stereo
depth. Curved prints, moving screens and replay motion remain negative cases.

For rectified lateral translation `b`, focal length `f` in pixels, face-plane
distance `Z`, facial relief `d` and background distance `Zb`:

```
foreground/background residual = f b |1/Z - 1/Zb|
face-relief residual            = f b |1/(Z-d) - 1/Z|
translation needed for q pixels = q / (f |1/(Z-d) - 1/Z|)
```

The table is an **authored sensitivity calculation**, not measured lamp optics:
`f=160 px`, `b=5 mm`, `d=30 mm`, `Zb=2 m`. The distance grid is a proposed desk
test range. These inputs, plus f=80/240 px and b=2/10/20 mm, are in the numeric
evidence. Exact pinhole projection independently agrees with the calculations.

| Face-plane distance | Foreground/background shift | Face-relief shift | Translation for 1 px of face relief |
|---|---:|---:|---:|
| 0.50 m | 1.200 px | 0.102 px | 49.0 mm |
| 0.75 m | 0.667 px | 0.044 px | 112.5 mm |
| 1.00 m | 0.400 px | 0.025 px | 202.1 mm |
| 1.50 m | 0.133 px | 0.011 px | 459.4 mm |

For a hypothetical 50 mm pivot-to-camera radius, a 5° glance has a chord of
only **4.362 mm**. Even if all of it is useful lateral translation, the
face-relief shift is **0.089 px at 0.5 m / 0.022 px at 1 m** in this model.
The required real glance size is **not known**. The repository's
[URDF](https://github.com/autonomous-ai/lampOS/blob/55ccf8cf3efa356b452033b06a3428c30ebd84f8/robots/lamp/urdf/lamp.urdf) ends at the head without an optical
frame; gaze gains and approximate body geometry do not supply calibrated lens
intrinsics, distortion or optical-centre extrinsics. A noise floor of 1 px here
is only a sensitivity input, not a measured threshold.

**Decision time:** after an authorized natural glance provides enough measured
baseline, valid correspondences and fresh before/after captures. If no such
glance occurs within 5/10/20 seconds, report unavailable. **Fail closed:**
unknown calibration, pure rotation, inadequate baseline, blur, unmatched
surfaces or stale motion history cannot confirm a person. Do not enlarge a
glance or perform a sweep to obtain a result. No motion is requested here.

## Consented on-lamp evaluation, through the first builder

The Monday desk session is required physical evidence, not something this
offline report replaces. Before scoring, fix source-level tuning/test splits,
the complete thresholds, deadlines, minimum usable coverage and combination
rule. Keep whole people, recording sessions and print/replay source clips out
of both sides of a split. Keep every failed or unavailable episode in the
end-to-end denominator; report detector-conditional numbers separately.

Before implementation, the temporal bookkeeping budget is p95 ≤100 μs per
eight-candidate frame, measured separately from inference. Voice admission must
add zero synchronous waits for vision. The proposed observation deadlines are
5/10/20 seconds; they are not acceptable voice-response delays. Higher-rate mesh
processing remains contingent on an ARM64 budget measured before integration.

- Real cases: arrival, normal conversation, silent reading, deliberate stillness,
  turning away, glasses, partial occlusion and multiple people; do not require
  people to perform a blink or motion for ordinary interaction.
- Negative cases: empty desk, mounted print, held/moving print, curved print,
  static display and a display replaying blinks/head motion. Include a print
  or screen at the same foreground distance as the person, not only on a wall.
- Vary measured distance, face size, lighting and background texture. Measure
  intrinsics/distortion and camera-to-joint geometry on the actual setup before
  interpreting parallax. Record actual encoder motion, not only commanded goals.
- A consenting tester labels real presence and blink times independently of the
  detector. The export needs bound capture time/sequence/epoch, quality and gap
  reasons, transient track id, normalized geometry and numeric blink outcomes.
  Current rounded logs cannot reconstruct this. Unrounded traces stay local to
  the consented evaluation; only aggregates leave the lamp.
- Report by signal and by frozen combination: real retention, object false
  confirmations, unknown/timeout counts, first-candidate-to-result p50/p95 and
  coverage at 5/10/20 seconds. Also measure physical arrival-to-result so missed
  initial detections do not disappear. A finite zero-FP pilot is not fleet proof.
- Measure first and repeated processing on ARM64, CPU/memory/heat, under voice
  load. Keep input/voice independent of optional inference, one bounded worker
  with stale work discarded, and test privacy closure, restart, two faces,
  clock jumps and missing joint data. Existing quiet/passive behavior remains.

Do not OR these signals into a person verdict: a moving replay can satisfy
motion and blink, and a foreground display can satisfy background parallax.
Any combined decision needs its own held-out evaluation. The existing quality
and history drafts remain inert; no previous qualification bar is relaxed.

## OKR and reporting contract

Objective: **notice a real person promptly without inventing one or disturbing
them**. Separate KRs for real-person retention by deadline, false confirmations
per labelled negative episode/empty-room hour, unknown coverage, decision delay,
and added processing/voice latency. Do not aggregate them into an accuracy
score when labels or denominators are missing.

Use the same metric definitions per lamp and across the fleet, with build,
model/evaluator version, window duration, numerator, denominator and unavailable
reason. Sum eligible numerators and denominators for fleet rates; keep different
evaluators, labels and test protocols separate. Preserve sampling and population
coverage alongside every rate. Configurable hourly test or daily production
rollups contain counts/histograms/enums only: no frames, landmarks, face prints,
names, speaker identity, words or individual event timestamps. A passive nightly
check can summarize recorded outcomes; it cannot manufacture absent ground truth.

## Verification

No source observations were dropped or relabelled. Protocol SHA:
`b0630db32da25ebfd98ac1ae4b46e2886664547b0446303c7c6b8155a0a32560`.
The independent implementation (same builder, not an independent reviewer)
uses SQLite grouping/interval queries, separate quantiles and pinhole projection:
**117,021 assertions passed** across all bin counts, ranges, spans, hashes and
theory controls. Inputs, per-bin outputs and both analysis scripts are retained
privately. Public evidence contains aggregates and hashes only. Human blink
coverage, physical-person accuracy, actual parallax and device latency remain
unmeasured.
