# Audited run ledger, kr4-run/1

One JSON file describes one arm on one lamp. All digests are lowercase SHA-256.
Commit IDs have 40 lowercase hex characters. IDs use lowercase letters, digits,
underscores and hyphens. Do not put personal names or utterance text in run IDs.
Input rejects duplicate JSON keys, nonfinite numbers and duplicate case rows.

| Field | Value |
| --- | --- |
| `schema` | `kr4-run/1` |
| `corpus_sha256` | Canonical corpus digest from the frozen lock |
| `evidence_mode` | `played_audited`, `host_replay` or `synthetic_fixture` |
| `lamp`, `run_id`, `pair_id` | Local anonymous IDs; run ID unique across inputs |
| `phase` | `stable_baseline` or `ab` |
| `arm` | `control` or `candidate`; baseline must be control |
| `build` | Object: `sequence`, `commit`, `voice_sha256`, `name_sha256`, `receipt_sha256` |
| `rig_sha256` | Hash of placement/speakers/noise protocol and measured settings |
| `common_settings_sha256` | All shared runtime settings, excluding the one tested switch |
| `stimuli_sha256` | Asset lineage, clip hashes, labels and counterbalanced schedule for both arms |
| `audit_sha256` | Independent audit ledger linking each case to audio and admission proof |
| `switch` | One `LAMP_…` name for A/B; null for the stable baseline |
| `switch_value` | `off` for control, `on` for candidate |
| `capture_complete` | Boolean; false makes all case outcomes unknown |
| `clock_uncertainty_ms` | Nonnegative; over 100 makes all outcomes unknown |
| `rows` | Audited case rows below; missing cases remain unknown |
| `normal_desk` | Null or the desk-exposure object below |
| `artifacts` | Required local file references for `played_audited`, below |

A stable-baseline ledger must match the 18217 or 18263 release pin selected by
its actual sequence, including commit and both binary hashes. Mixed sequence/
commit/binary proofs refuse. Keep each observed build in its own baseline; do
not aggregate them. A/B can use a candidate build, but its two arms must match the
sequence, commit and binary hashes. Their installed receipts may differ. Both
arms share rig, common settings, stimuli and switch. Source-delta review and
off-arm comparison with the stable baseline remain separate review steps.
One arm per lamp/phase/pair is accepted. Do not pool duplicate arms or select the
best pair. Include all scheduled sessions and explain aborted sessions.

## Rows

Each row has:

- `case_id`: a held-out case in the frozen corpus.
- `outcome`: side talk uses `ignored`, `unwanted_reply` or `unknown`;
  wake/follow-up uses `answered`, `missed` or `unknown`.
- `heard`: input hearing independently verified for this case.
- `attributed`: audible outcome or silence belongs to this case, with all
  attempts resolved. It does not mean merely that a nearby log line exists.
- `audio_verified`: retained independent output observation checked.
- `window_complete`: complete observation, including the final resolution of
  any pending attempt. Thirty elapsed seconds alone cannot set this true.
- `context_verified`: intended addressee and required setup confirmed.
- `observation_s`: covered time after acoustic input end; at least 30 to score.
- `late_reply`: an attributable reply after an initial hold/silence decision.
- `audio_cut_in`: independently observed output overlapping the person's speech.
- `answer_start_ms`: null or signed finite acoustic latency. If supplied,
  `latency_boundary` must be `input_acoustic_end_to_owned_audible_start`.

All seven flags above are booleans. A missing proof flag is invalid; a false
proof flag produces unknown, not successful silence. A known late side-talk
reply or owned audible cut-in overrides `ignored` and counts as an unwanted reply. Success without verified hearing becomes unknown.
Use unknown when a recording cannot resolve the outcome. Verify semantic
relevance before labelling a legitimate request answered.

The local audit ledger maps each case ID to input and output intervals,
boot/invocation/PID/route/request identities, exact final verdict and independent
review notes. Preserve earlier attempts and later recoveries. For a valid silence
without an admission, document full hearing and output coverage; the admission
diagnostic may remain unresolved. Do not promote that diagnostic to a fabricated
Hold. The summary trusts audited labels; it does not parse this ledger itself.

## Normal desk exposure

This object has exactly `hours` (positive), `unwanted_replies` and
`unresolved_outputs` (nonnegative integers), `complete` (boolean), and
`audit_sha256`. Its audit lists the occupied intervals, observation gaps, output
ownership and session boundaries. Missing exposure, under three hours,
incomplete observation or unresolved outputs cannot satisfy the hourly check.
Scripted trial duration does not substitute for normal desk talk.

## Artifact integrity

For `played_audited`, `artifacts` maps exactly these roles to
`{"path":"relative/or/absolute/local/path","sha256":"…"}`:

- `build_receipt`, `rig`, `common_settings`, `stimuli`, `audit`;
- `journal`, `capture`, `gate_verdicts`, `case_map`;
- `normal_desk` when desk exposure is supplied.

Relative paths resolve beside the run file. Files are streamed to SHA-256;
missing files, changed bytes and digest-binding mismatches refuse the run.
The first five hashes bind to the corresponding run fields; the desk artifact
binds to its audit digest. The capture may be a local archive containing the
continuous audio and clock metadata. Keep those contents available for review.

Hashes establish integrity of supplied bytes, not authentic evidence or correct
labels. A fabricated file can have a valid hash. The `played_audited` string is
an operator declaration, not automatic certification. Synthetic and host replay
reports cannot satisfy the played-evidence check. A reader still verifies the
build receipt, case map, audio, strict parser output and full exposure before a
physical-lamp claim. No caller field can bypass the scorer's local file check.

## Output

The `kr4-score/2` report stays separate by lamp/phase/pair. It lists counts,
unknown bounds, descriptive Wilson intervals, side-talk context counts, signed
latencies, cut-ins, normal-desk rates, provenance hashes and paired regressions.
Latency includes only fully qualified owned audible-answer rows with verified
hearing; `excluded_latency_count` retains the number of rejected endpoints.
`reported_targets_met` summarizes the supplied audited labels; it is **not a
PASS**. Every result retains `evidence_review_required_no_automatic_device_pass`.
The report lists `baseline_release_pins` rather than stamping every run with
one global baseline build. The actual build remains in each arm's provenance.
There is no pooled all-lamps success. A stable-only report is diagnostic and
unpaired. Exit 0 means the input was processed, not that the goal was achieved;
invalid input exits 2 without a partial report.
