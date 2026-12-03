**MultiPosture phase 1, 30 November 2026 — completed offline.** Recommendation: **STOP progression to product implementation or enabling from this evidence. CONTINUE only a separately scoped feasibility design** that establishes automatic upright enrollment, ordinary desk-view observability, and head/support negatives. Signed trunk direction works for the narrow supplied categories, but the broader label assay fails and automatic settled-sitting calibration remains unvalidated.

The authorized input is [MultiPosture v1](https://zenodo.org/records/14230872), DOI 10.5281/zenodo.14230872, by David Carneros Prado, Luis Cabañero Gómez, Jesus Fontecha, Ramon Hervas, Iván González Díaz and Esperanza Johnson (2024). Both the public record and preserved API metadata identify **[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)**. This report adds derived statistics and a research rule; the source CSV is unchanged and author endorsement is not implied. No registration, licence-acceptance form or payment was used.

The sole listed download, `data.csv`, is **9,327,935 bytes**. Its MD5 matches the official `7efbc94d653acf32eefecec3ff26d6c6`; SHA-256 is `d21579200db9a57dd01c24fa6ece961b0be73aa0d5d402ae8e629761c03ebe38`. The actual file has **4,794 rows, 13 subjects and 102 columns**: subject, two categorical labels, and **99 numeric coordinates for 33 joints**. The record's 4,800/11-joint summary is not the downloadable schema. The six-row difference is unexplained. The [authors’ paper, pp. 180200–180202](https://doi.org/10.1109/ACCESS.2024.3510034), describes selecting 11 joints for its classifier from 33 original landmarks, which explains that dimension discrepancy.

All 33 joint triples are inventoried in `results/inventory.json`: nose; six eye points; two ears; two mouth corners; paired shoulders, elbows, wrists, pinkies, index fingers, thumbs, hips, knees, ankles, heels and foot indices. Four shoulder/hip joints suffice for this assay. Having face/hand coordinates does not supply head orientation, contact labels or accuracy. There are no nonfinite coordinate values or exact duplicate coordinate vectors. The numeric torso gate accepts 4,783/4,794 rows (99.77%); eleven have a non-upward shoulder–hip vector. This is computability, not visibility coverage.

| Upper label | Meaning | Rows | Participants |
|---|---|---:|---:|
| TUP | Upright trunk | 1,615 | 13 |
| TLF | Forward trunk lean | 1,897 | 13 |
| TLB | Backward trunk lean | 442 | 12 |
| TLL | Left trunk lean | 420 | 13 |
| TLR | Right trunk lean | 420 | 13 |

Lower labels are LAP/apart 1,153; LWA/wide apart 1,030; LCS/closed 631; LCR/right-over-left 571; LCL/left-over-right 609; LLR/rightward 419; LLL/leftward 381. Each covers 13 people except LLL, which covers 12. Subject 5 has no TLB; subject 12 has no LLL. Individual contributions range from 270 to 540 rows. Exact participant/class/combination counts are preserved in the inventory and aggregate.

The [official study](https://doi.org/10.1109/ACCESS.2024.3510034) describes instructed chair/sofa poses, a frontal camera 1–2 metres away with slight lateral placement changes, full seated bodies, and MediaPipe Pose Heavy world landmarks estimated in metres around the hips. Its source frames were resized to 640×480. These are monocular estimates, not independent measured depth. The CSV has **no timestamp, frame ID, session, camera ID, confidence, visibility or calibration marker**. Subject blocks are contiguous, but chronology, sampling rate, durations and session boundaries are unknown. The source reports manual frame labels; independent geometric accuracy and label reliability cannot be measured here.

The protocol was frozen before inspecting feature distributions or fitting. A seeded SHA-256 ordering split whole participants: training **3,9,8,4,2,13,12** (2,490 rows); development **10,7,6** (1,050); test **1,5,11** (1,254). No person crosses partitions. Unknown sessions remain inside their participant group. Exact-coordinate duplicate checks found no overlap; near-duplicate independence is not established. A guard test throws if fitting accesses held-out labels or coordinates.

For shoulder midpoint S, hip midpoint H and v=S−H, the feature is `atan2(-v.z,-v.y)` in degrees. Training-only forward/backward medians selected its sign. The reference is the median of training participants’ labelled-upright medians: **0.51756°**. Development selected **10°** from frozen candidates 10/15/20 by participant-balanced error, with larger thresholds breaking ties. Predict forward above reference+10°, backward below reference−10°, otherwise upright; invalid geometry is unknown. No standardization, verticalizing rotation or test-person baseline was fitted. The frozen model hash and timestamp precede evaluation. This is a population reference, not automatic personal calibration.

| Held-out supplied class | Predicted upright | Forward | Backward | Unknown |
|---|---:|---:|---:|---:|
| Upright, 452 | 448 | 1 | 3 | 0 |
| Forward, 500 | 10 | 490 | 0 | 0 |
| Backward, 62 | 0 | 0 | 62 | 0 |

Within those three categories, **1,000/1,014 agree (98.62%)**; participant accuracies range 98.10–99.22%. Backward evidence comes from only two people: 54 rows from subject 1 and eight from subject 11. Treating absolute tilt as forward instead causes **62/62 backward false-forward calls**, compared with zero for the signed rule.

The broader challenge is poor: the signed rule calls **94/120 left-lean and 23/120 right-lean rows forward**. Across all five labels, with other labels counted as nonforward, forward precision is **490/608 = 80.59%**, with 490/500 recall. These are mismatches to the exclusive dataset labels; combined lateral/forward truth is unavailable. The favorable three-class result cannot stand in for general posture quality. Three held-out participants and correlated staged frames do not support independent-frame confidence bounds or intervention-rate claims. No test-informed tuning followed.

**Automatic baseline finding:** all 13 subjects’ first 20 exported rows are entirely non-upright. Subject 5's prefix is 20/20 forward, with angle IQR **0.77°** and a median **12.61°** above its labelled-upright median. A compact initial cluster therefore need not be upright. These rows are not seconds or a verified settled interval. Upright frame labels support supervised classification, but the export cannot identify a separate, verified settled-sitting/setup enrollment sequence. Post-evaluation per-person upright medians are diagnostic only and never calibrate the test rule. Learning from arbitrary initial sitting remains unjustified.

For ordinary frontal desk use, retained estimated z is material. A checked synthetic pair of trunks has identical orthographic x/y and opposite ±20° depth tilt. That illustrates missing sign information, not RGB or 2D-model accuracy. Full-body staged views cannot certify cropped hips, desk occlusion, camera movement, comfortable recline, chin support, forward head or spinal slouch. No RGB inference, five-minute timing, lamp behavior or hardware latency was measured. Future design must honor automatic/setup calibration without opt-in and the **group-wide 1/hour, 6/day wellbeing limit including silent straighten**; later speech cannot evade it.

The assay was performed offline in research scratch. This directory preserves its research receipt; it is not a runtime implementation. During the assay no product code, lamp, credentials, team recordings, other datasets, image/video downloads or uploads were used. `freeze-receipt.json` records the pre-evaluation model and source hashes; `inputs/zenodo-record.json` preserves the public source metadata. The source CSV is excluded from Git. `results/aggregate.json` contains the complete assay; `results/summary.json` provides compact derived findings. Verification covers five Node tests, independent Python recomputation and byte-identical repeat outputs.

Reproduce with Node 22 or later, from this directory. Download only the
public numeric source (the assay refuses any checksum/schema change):

```sh
curl --fail --location https://zenodo.org/records/14230872/files/data.csv --output inputs/data.csv
node --check assay.mjs
node --test assay.test.mjs
node assay.mjs run --out results/reproduced
cmp results/model.json results/reproduced/model.json
cmp results/inventory.json results/reproduced/inventory.json
cmp results/aggregate.json results/reproduced/aggregate.json
```

The commands after download are offline and do not alter the frozen results.
The original parent verification also used an independent standard-library
Python CSV/parser calculation in private scratch (not a lampOS dependency);
its result is preserved in `results/verification.json`. This checks the numeric
assay, not the missing temporal, visibility or hardware evidence.
