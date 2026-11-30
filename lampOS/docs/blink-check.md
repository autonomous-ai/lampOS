# Blink confirmation experiment

Status: implementation under validation, 30 November 2026, #8971. This is an
experiment. No setting is selected, and no production presence, recognition,
welcome-back, lamp-seen or motion consumer uses its result. A blinking replay
can pass. The experiment cannot establish identity or general liveness.

The [frozen plan](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7257907960)
compares the current gate, the movement candidate, and quality plus a bilateral
OPEN → CLOSED → OPEN transition on the same inputs. Movement is never an OR
fallback for a missing blink. `crates/eyes/src/blink.rs` implements the numeric
candidate. `Config::default()` is disabled, with no parameters selected.

## Timing and state

A `Gate` belongs to one independently labelled sitting. Its origin is the first
raw candidate's **capture** timestamp, before filtering. Replacing a track,
losing observations, or changing permissions cannot restart that deadline.
The delivery context rechecks the exact track, camera and consent generation.
No confirmation transfers through reidentification or `follows`.

Initial bilateral OPEN arms the gate. A consecutive bilateral CLOSED run then
needs a bilateral reopening. Intermediate or unilateral scores break an
unfinished consecutive run. The reopening limit starts at the first CLOSED;
more CLOSED samples never extend it. Starting closed is not a blink. Missing,
invalid, duplicate, reversed or interrupted samples revoke active evidence.
A valid post-gap OPEN can rearm. Continued valid observations retain an earlier
confirmation without requiring periodic blinks. Historical success and current
confirmation are separate fields: a later revocation does not erase the
recorded first completion time.

| Quantity | Bound or search | Meaning |
|---|---|---|
| OPEN coefficient | 0.2, 0.3 | Both eyes at or below it |
| CLOSED coefficient | 0.6, 0.7 | Both eyes at or above it |
| Consecutive CLOSED samples | 1, 2 | Authored search, not tuned thresholds |
| Capture gap | at most 100 ms | A missing job also invalidates coverage |
| First CLOSED to reopening | at most 500 ms | Capture time, not processing time |
| N | 1, 2, 3, 5, 10 s | Result must be available by original candidate + N |
| Candidates per gate | 1 | Multi-person qualification remains open |
| Numeric update target | under 1 ms on ARM | Not a measured device result |

`ready_us` means availability to the reducer, including queue/delivery delay;
never substitute an earlier worker completion for actual availability. Capture
and ready times must use the same monotonic clock. A timer or loss event must
call `check_current`/`reset` even when no model result arrives. A queue drop uses
`observe_after_drop` for the next sample; old queued results cannot restore a
revoked generation. A timeout means **unconfirmed**, not that nobody is there.

## Optional camera trace

`LAMP_EYES_BLINK_TRACE=on` explicitly enables a diagnostic worker in lamp-eyes.
It requires the existing `--mouth-model` and `--seems-blendshapes` arguments.
`LAMP_EYES_BLINK_TRACE_FPS` accepts only 15 or 30, defaulting to 30 when the trace
is enabled. No unit enables either setting. The camera requests that rate (or
25 when a frame-stream client needs 25 and the trace requests 15); actual
capture/processing cadence is measured, never assumed from the request.
Ordinary look cadence and all presence outputs keep their existing behavior.

The trace owns one model worker, one active JPEG and one pending newest JPEG,
up to 8 MiB each. It uses the pinned YuNet, Face Mesh V2 and Blendshape V2,
with the existing native-frame crop, and takes eyeBlink indices 9/10. It does
not infer on multiple faces. No new model or training is introduced. Model
loading and inference, permission-file reads and trace writes happen on the
worker. The input path only copies a bounded frame and offers it; target
additional offer cost is under 2 ms, to be measured cold and warm on the lamp.

This diagnostic requires an **explicit** face-expression yes; default-on
noticing and the gaze-only exception do not authorize the trace. Camera hold,
camera epoch and the exact consent-file generation are checked before inference
and again before writing. Frames older than the newly observed grant, unknown
capture timestamps, and obsolete results are discarded. A camera close clears
the pending frame before the existing close operation. Before appending, the worker prepares and bounds the numeric record, rechecks
the consent generation then the camera hold/epoch, and discards a failed check.
These checks are not atomic with external consent changes: one historical
record that passed them may finish appending after concurrent revocation.
Camera closure never waits for trace I/O. Historical records authorize no live
evidence.

After the first authorized model load starts, collection lasts at most 30 s.
The last in-flight result may finish later and carries its actual ready time.
The file stops at 2,000 lines or 2 MiB, including its header. It is created
exclusively as `/run/lampos-eyes/blink-trace.jsonl`, mode 0600. Existing files
are refused, not overwritten or appended. There is no automatic uploader.
The standard service runtime directory is removed on service stop/reboot, so
an authorized operator must retain the numeric trial locally before restoring
the trial kit. No code here performs that device operation.

The header names the schema, requested rate, window, model hashes and cold model
load time. Each numeric record has capture, processing-start, model-finish and ready times;
local sequence/camera/hold/consent/track generations; queue-drop count; processing
cost; both eyeBlink coefficients; score, width/height fractions, minimum
normalized border margin, in-frame eye/nose marks, native eye separation,
yaw/pitch and clipping; and an
unavailable code. It never contains an image, mesh, name, embedding or words.
The detector duration is the shadow worker's decode + detector cost, **not** a
measurement of the ordinary product gate's latency. Trace `ready_us` is sampled
after serialization and the final permission checks, before appending its
bounded timestamp suffix; it excludes file
write and any future consumer delivery. Include those costs when measuring
actual presence availability. A geometric track is not
proof of physical identity. The trace uses adjacent single-face IoU ≥0.5 and
gaps ≤100 ms only to split ephemeral sequences; crossings still need labels.
A changed camera hold also starts a new track, including a revoke/regrant
between main-loop checks; a replay importer must keep that boundary.

`sequence` is the offered-frame order. Gaps in emitted sequences and original
capture times remain missing coverage. `dropped_total` is the cumulative queue
replacement counter at result-ready time; it can include newer pending offers,
so it must not be interpreted as a drop occurring before that same capture.
No interpolation or gap filling is allowed. An unavailable coefficient is
null, never zero. Geometric mark visibility is not proof that eyelids are
unoccluded; independent visibility labels stay separate from model inputs. Codes: 0 measured, 1 decode, 2 detector, 3 no face, 4 multiple
faces, 5 crop/geometry, 6 model or invalid scores.

## Offline replay and evidence

`blink_features` reads local JPEG requests from JSONL stdin and runs the same
pinned model path, outputting numeric features. It accepts 5,000 inputs at most,
8 KiB per request, 8 MiB per regular non-symlink image. It never writes images.

```sh
cargo run --locked --offline --release -p lamp-eyes --example blink_features -- DETECTOR MESH BLENDSHAPES < images.jsonl > features.jsonl
cargo run --locked --offline --release -p lamp-eyes --example blink_replay -- --enable < trials.jsonl > results.jsonl
```

The replay requires `lamp-blink-trial/1` metadata and numeric samples, evaluates
the full 40-setting grid, and preserves every planned trial. Without `--enable`
its candidates remain disabled. No-candidate, unusable and timeout trials stay
in the denominator. It reports by-N and late completion separately, paired
baseline losses at the same deadline and over the full window, entry-relative
latency only when entry is known, and retention at the window end. It does not
select settings from exposed regression cases. Input bounds are 1 MiB per
JSONL line, 128 MiB total, 5,000 trials, 2,000 samples and 30 s per trial.

The retained 3,636-case 5b corpus contains still images. The earlier movement
baseline translated detections: it had no observed movement or blink history.
Repeating constant coefficients is an invariance control. Warping pixels and
rerunning models is an authored-motion control. Neither is an observed moved
print/screen test or evidence of human retention. Keep those cohorts separate
from consented desk sequences and public videos. Previously inspected test
cases are regression data, not a fresh held-out set.

For the consented lamp trial, retain all planned 30-second windows including
no-blink people, glasses, looking down, head turns, already-seated people,
physical print/screen movement, replay video and track crossings. Freeze groups
by person/source before scoring. Independent labels must distinguish people,
objects, blink uncertainty, and entry timing. No pictures or audio are added
by this trace. Report source-group counts and missing coverage, actual frame
gaps, CPU/temperature, cold/warm processing latency and paired voice latency.

Report conditional p50/p90 among confirmations **and** the fraction confirmed
by N over all planned sittings. A percentile among successes omits timeouts;
if the complete-window evidence does not identify an unconditional percentile,
report it as unavailable/censored. Natural blink waiting, reopening and model
processing all contribute to the person's wait.


## Decoder, cadence and timing checks

The first JPEG comparison failed: Pillow decoding versus the lamp's Zune
changed eyeBlink by as much as 0.06924 and crossed frozen thresholds in two
of six selected baselines. That result is retained. Crossing both decoders
with both runtimes isolated the difference to decoded RGB: all 24 same-RGB
checks passed (12 measured faces, 12 matching no-face results), maximum
eyeBlink difference 0.000009328 and no classifications changed at 0.2, 0.3,
0.6 or 0.7. Shared-face crop math and shared-landmark point mapping were
bitwise identical. Six cases do not establish whole-corpus parity.

The object rerun decodes the same frozen JPEGs with the existing Rust Zune
path, then runs the unchanged pinned model/preprocessing pipeline. Pillow
outputs remain a separate exploratory corpus. Public videos retain their
native 640×480 pixels without JPEG re-encoding. Their frame-to-acquisition
timestamp alignment remains unestablished, as detailed below. All 16 predetermined public-video checks at scale 0.5 passed
(12 faces and four matching no-face cases), maximum eyeBlink difference
0.000003577. Neither check validates target-device inference or liveness.

The offer limiter advances from scheduled deadlines, skipping missed slots
without catch-up work. It resets with a new camera hold/epoch, rejects repeated
or reversed clocks and fails closed on deadline overflow. This avoids losing
nearly half the frames when a camera arrives slightly earlier than its nominal
period. On the same authored 10-second input with a frame every 32 ms, the old
limiter accepted 105/157 frames at requested 15/30 fps; the correction accepts
150/300. These are deterministic input-offer counts, before inference or queue
loss. Actual processing cadence and gaps still need to be measured on the lamp.
The correction used timestamps only, before any real gate scoring; no blink
threshold, N, source, window or outcome was selected from it.

Offline timing has three explicitly separate meanings. `ideal` uses zero
processing time to measure coefficient opportunity. `warm` simulates one active
job plus a newest pending job using each measured host model duration; replaced
pending samples create missing-coverage events. `cold` adds the fixed first
host model-load measurement to the first job. It is a model-construction
sensitivity check, not a cold-boot or lamp measurement. All exclude decoder,
serialization, file-write, consumer and product scheduling costs. Delivery
rechecks a geometric context reconstructed from offered observations; treating
that context as immediately known is another simulation assumption.

The paired detector and frozen movement references use the same offered
detections with the original Rust rules, at capture plus the shadow detector
stage duration, without a product queue. Their added-delay figures therefore
are modeled comparisons, not measured time-to-presence. Source gaps, unknown
annotations, missing inference, late results, censoring and baseline losses
remain explicit. All 40 settings are reported; none is selected.

## Offline object results, 30 November 2026

The [complete numeric aggregates](verification/blink-check-20261130/object-results.json)
retain every setting, source split, family, timing mode and requested rate.
Their column arrays reconstruct every aggregate metric without publishing
source identifiers or per-frame data. There are 1,088 cases from 138 source
groups: calibration 540/68 groups and previously inspected regression
548/70 groups, with no group overlap. Families are 540 prints, 544 screens
and four other objects. Repeated variants are not independent objects.

Zune decoding plus the frozen model path produced 18,496 feature attempts
(one baseline and 16 pixel translations per case): 10,076 measured single
faces, 8,215 no-face results and 205 multi-face results. The controls repeat
the baseline or the 16 translated feature rows over an authored 30-second
clock. They do not add fresh inference, observed movement or independent data.

| Control | Requested rate and service | False print confirmations / 540 | False screen confirmations / 544 |
|---|---|---:|---:|
| Constant numeric repetition | 15/30 fps, ideal/warm | 0 | 0 |
| Authored pixel-motion cycle | 15 fps, ideal/warm | 0 | 0 |
| Authored pixel-motion cycle | 30 fps, ideal | 0 | 0–1 (0–0.184%) |
| Authored pixel-motion cycle | 30 fps, warm queue simulation | 0 | 0 |

The range preserves the eight threshold/sample-count combinations at each N.
The same calibration screen case confirms for all four OPEN/CLOSED pairs with
one CLOSED sample, at 0.233333 or 0.266666 s, hence by every N. It is one
source group, not 20 separate false objects. Within calibration screens the
result is 1/272 (0.368%); regression screens have zero observed confirmations.
Requiring two CLOSED samples produced zero in these controls, but this is not
a selection: person retention and physical-object behavior remain unqualified.
Warm queue losses removing an ideal false accept do not establish robustness.
Zero observed confirmations are not zero population error, and missing or
unusable observations remain explicit in the aggregate denominators.

A pre-existing movement-positive subset contains 401 cases from 71 groups
(calibration 220; regression 181). It has the same single screen false accept
under the ideal 30 fps, one-CLOSED-sample condition. The old movement baseline
translated detections by 6%; this control translates pixels by at most eight
pixels and reruns the models. These are different authored motions, so their
rates are not a paired physical-motion improvement. The new same-input
movement reference accepts 181/1,088 cases at 15 fps and 5/1,088 at 30 fps;
its 30-second calculation is cadence-sensitive. Full-window current-gate
positives are 614/1,088 for constants and 629/644 at 15/30 fps for cycles.
The aggregates retain current-gate losses and movement-reference positives;
rejecting those object baselines says nothing about lost real people.

Host model-service cost for the corrected object run was p50 30.452 ms,
p90 47.112 ms and p99 64.257 ms. The separate once-per-case Zune decode RPC
was p50 2.934 ms and p90 4.206 ms; its first 591.718 ms includes process/model
startup. These shared-Mac measurements exclude the product path and cannot be
compared as a speedup against the discarded Pillow run.

## Public-video timing is unqualified

Eyeblink8 extraction retained all 48 predetermined windows and 42,219 planned
positions. It produced 42,020 single-face feature rows and 101 no-face rows;
98 decode-order positions are unavailable. There are eight source files and
four people according to the creator, without an established file-to-person
mapping. Windows and files are dependent; eight files are not eight people.
Two of the planned 30-second windows have shorter timestamp follow-up.

**Measured capture-time confirmation fraction at N and wait p50/p90 are
unavailable for all 48 windows.** Every AVI contains 49 zero-length index
entries before its encoded packets. Packet DTS begins at 49 without original
PTS; decoded best-effort timestamps do not establish a match to the supplied
acquisition or annotation counters. The creator links annotation IDs to the
timestamp file but does not resolve decoded order. Neither identity mapping
nor a +49 correction was proven. The 98 unavailable stored positions cannot
be declared missing original tails. Earlier tail interpretations remain in
local history, explicitly superseded; no frames were retimed or relabelled.

The following tables are **only an unverified alignment sensitivity**: they
retain the pre-outcome assumption that decoded index equals acquisition index.
They are not empirical public recall, blink-event recall, person-entry latency
or lamp latency. No setting can qualify from them. The
[complete sensitivity aggregate](verification/blink-check-20261130/public-sensitivity.json)
places qualified results as null before these conditional calculations. All
40 settings, every planned window and unavailable position remain represented.

Ranges span the eight threshold/sample-count combinations, not confidence
intervals or selected operating points. Each percentage uses all 48 planned
windows under the unverified alignment assumption:

| Assumed service / fps | N=1 s | 2 s | 3 s | 5 s | 10 s |
|---|---:|---:|---:|---:|---:|
| ideal / 15 | 2.1–6.2% | 2.1–8.3% | 4.2–12.5% | 4.2–18.8% | 4.2–33.3% |
| ideal / 30 | 2.1–8.3% | 2.1–10.4% | 2.1–14.6% | 2.1–20.8% | 4.2–39.6% |
| warm / 15 | 2.1–6.2% | 2.1–8.3% | 4.2–10.4% | 4.2–18.8% | 4.2–33.3% |
| warm / 30 | 0.0% | 0.0–2.1% | 0.0–4.2% | 0.0–8.3% | 0.0–12.5% |
| cold / 15 | 0.0–4.2% | 0.0–6.2% | 2.1–8.3% | 2.1–16.7% | 2.1–31.2% |
| cold / 30 | 0.0% | 0.0–2.1% | 0.0–4.2% | 0.0–8.3% | 0.0–12.5% |

The next table uses first confirmations anywhere in the available window,
including those later than N. Percentiles are conditional on a confirmation;
added wait is paired against the queue-free current-gate reference. They
remain sensitivity calculations under the same unverified alignment:

| Assumed service / fps | Confirmations / 48 | p50 (s) | p90 (s) | Added p50 (s) | Added p90 (s) |
|---|---:|---:|---:|---:|---:|---:|
| ideal / 15 | 3–28 | 2.90–18.88 | 18.88–25.87 | 2.90–18.88 | 18.88–25.87 |
| ideal / 30 | 5–32 | 6.13–18.94 | 20.85–25.84 | 6.13–18.94 | 20.85–25.84 |
| warm / 15 | 3–28 | 2.94–18.92 | 18.92–25.92 | 2.93–18.90 | 18.90–25.91 |
| warm / 30 | 0–12 | 9.84–20.05 | 20.05–28.32 | 9.83–20.04 | 20.04–28.30 |
| cold / 15 | 3–28 | 9.81–20.05 | 21.44–25.92 | 9.78–20.04 | 21.43–25.91 |
| cold / 30 | 0–12 | 9.84–20.05 | 20.05–28.32 | 9.83–20.04 | 20.04–28.30 |

Two of eight threshold/sample combinations at warm/cold 30 fps have zero
confirmations and null percentiles; the displayed time ranges use the other
six. No failed trial is assigned N as its wait. This report conservatively
leaves unconditional wait percentiles null whenever any planned trial stays
unconfirmed; the all-setting file also contains by-N conditional quantiles.
The current-gate reference is positive in all 48 simulated windows. At warm
15 fps, 32–46 of those positives are lost by N=10 s and 20–45 over the full
window; at warm 30 fps these ranges are 42–48 and 36–48. Only 0–6 and 0–1
confirmations respectively remain valid at the window end. Those results
expose the proposed gap/reset cost under the assumption, not measured human
retention. The cold simulation adds the fixed first 125.412 ms host model
load; later phase loads are retained separately, not chosen for speed.

None of these public calculations resolves the source alignment or replaces
consented lamp trials with original capture/availability clocks, physical
objects, known entry times and independent labels. The gate stays default-off
with no chosen N or thresholds.

## Public evidence and waiting-time priors

The creator explicitly licenses [Eyeblink8](https://www.blinkingmatters.com/research)
data under GPLv3. It is a full-face video candidate; the archive hash, labels,
timebase and source-group split must be frozen before inference. Code licences
from other repositories do not authorize their video data. Public media and
numeric per-frame traces remain local; publish only method, hashes and counts.

Published rest/screen inter-blink distributions are not the same as waiting
from an arbitrary camera entry. For representative complete intervals T,
stationary independent-entry opportunity is `sum(min(T, N)) / sum(T)`, not the
fraction of intervals shorter than N. Missing tails, task changes, voluntary
blinks, and conditioning on initially open eyes affect that inference.
[Acosta et al.](https://doi.org/10.1006/exer.1998.0656) report rest and computer
work histograms; rates alone do not recover their random-entry p50/p90.
[Johnston et al.](https://pmc.ncbi.nlm.nih.gov/articles/PMC3565584/) describe
variability and serial dependence during screen viewing. Neither a rate nor a
blink opportunity is the gate's measured person-confirmation recall. A Poisson
sensitivity calculation must explicitly assume exponential intervals, perfect
observation and no processing delay; it cannot choose N or qualify activation.

The following is a **model sensitivity calculation**, not observed gate recall
or measured lamp latency. For a homogeneous Poisson process with the reported
mean rate r, `P(blink by N) = 1 - exp(-r*N/60)` and the unconditional waiting
quantile is `-60*ln(1-q)/r`. Group means do not imply that individuals follow
this process. These probabilities assume perfect observation, an instantaneous
blink, and zero queue/model delay; actual confirmation also needs reopening.

| Acosta condition | Rate/min | N=1 s | 2 s | 3 s | 5 s | 10 s | Model p50 wait | Model p90 wait |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Rest | 12.4 | 18.7% | 33.9% | 46.2% | 64.4% | 87.3% | 3.35 s | 11.14 s |
| Computer work, 10 min | 7.3 | 11.5% | 21.6% | 30.6% | 45.6% | 70.4% | 5.70 s | 18.93 s |
| Computer work, 30 min | 6.1 | 9.7% | 18.4% | 26.3% | 39.9% | 63.8% | 6.82 s | 22.65 s |

The paper's rest/computer interval means are 4.8/7.5 s, with non-normal
histograms. The exact per-bin counts and tails have not been recovered here;
empirical random-entry p50/p90 and recall by N therefore remain unavailable.
The model table cannot select N or replace the public-video and consented-lamp
measurements. Report their results separately when available.
