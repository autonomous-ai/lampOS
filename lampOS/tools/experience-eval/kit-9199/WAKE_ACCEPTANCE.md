# Offline wake-model acceptance

`wake_accept.py` compares one candidate classifier with the pinned installed model
and heylamp-7. It uses the same verified 800 mic2 clips and continuous AMI meeting
as the independent replay on #8907. It never plays audio or connects to a lamp.
Task: #9251. The First builder confirmed the numerical bars at 13:54 GMT+7 on
1 December 2026.

## One command on this evaluation Mac

```sh
python3 -B ~/lamp-tools/experience-eval/wake_accept.py \
  --candidate /absolute/path/to/name.onnx \
  --out ~/lamp-research/wake-results/heylamp8-seed0
```

Use a **new** output directory for each invocation. An existing directory is
refused without altering its evidence. Optionally add `--candidate-sha256` with
the expected full lowercase SHA-256. The classifier is copied before replay;
`report.json` and the printed table identify its exact bytes. Each candidate is run fresh.

The command prints one comparison table and `PASS` or `FAIL` for **offline
acceptance only**. Exit status is 0 for an offline pass, 1 for an offline failure,
and 2 for an incomplete or invalid run. After creating a new output directory, an error writes `error.json`, keeps
the available raw receipts and never writes a completed `report.json`.

## Fixed acceptance bars

All four rows must pass, separately. Better results in one corpus cannot offset
a failure in another.

| Row | Installed reference | Heylamp-7 reference | Candidate requirement |
| --- | ---: | ---: | ---: |
| Quiet mic2 calls: **offline far proxy** | 11/41 | 25/41 | At least 12/41 |
| All held-out mic2 calls | 240/400 | 339/400 | At least 339/400 |
| Mic2 non-call clips with an emitted hearing | 135/400 | 25/400 | At most 80/400 |
| AMI meeting emitted hearings, 29.7808 minutes | 15 | 6 | At most 10 |

The false-wake limits retain at least half of heylamp-7's improvement over the
installed model: `135 - (135 - 25)/2 = 80` clips; `15 - (15 - 6)/2 = 10.5`, so
at most **10** integer AMI events. Mic2 counts distinct hit clips; multiple
hearings in one clip count once in that row. The JSON also records event counts.
A highest score alone is never counted as an emitted hearing.

**The deciding live same-pose far gate is at least 9/10. This suite does not
measure it or infer it from the quiet proxy.** Heylamp-7 passes these offline
bars but failed the same-pose live far comparison. An offline PASS is not a ship
or promote approval. A volume-45 capture replay is explicitly `NOT_RETAINED`: Sixth confirmed that
no mic2 PCM was retained for any volume-45 arm, including the same-pose run
([capture receipt](https://github.com/autonomous-ai/lampOS/issues/8907#issuecomment-7303998846)).
Journal scores or clean source WAVs cannot substitute for that microphone set.
A new microphone recording would be needed; this suite does not start one.

## Input and detector contract

- Hearing bar 0.90; grid step 10 ms; supplementary-grid wake gate 0.03;
  `LAMP_NAME_INPUT_GAIN=off`; `--quiet-below` omitted; no rescue or stop model.
- Pinned detector source `94dd487e85df5a97aaa0abff00391dfa1506a7b8`, built fresh
  locally with Rust 1.96.0, release mode and locked dependencies. The CLI checks
  the binary hash and copies the runner into the output directory.
- Pinned installed model:
  `1d238ca7c468bc3b22d6de94155abaec422f7433693e0696302f20157e9af50f`.
- Pinned heylamp-7:
  `d09ea533d033a688f02ba625dce295bb93c66bf6f1707f77990df3a2697ecc35`.
- Identical pinned October mel and embedding front ends for all models.
- The 41 quiet calls are a fixed subset of the 400 calls, chosen before candidate
  scoring by original speech-interval 90th-percentile 20 ms RMS below -25 dBFS.
  They are not 41 extra test cases. The recording was made at Mac volume 70,
  about 0.4–0.6 m from mic2; it is not the separate volume-45 physical gate.
- Each clip has 300 ms leading and 500 ms trailing context, with detector state
  reset per file. AMI EN2002b distant array channel 1 is one continuous
  28,589,568-sample, 16 kHz mono s16le input. There is no resampling or gain.
- Every manifest, PCM, reference model and front-end hash is checked before
  scoring and again after completion. Private PCM stays local. Results contain
  numeric clip IDs, times, scores and hashes, never words or audio.

The prepared assets are under
`~/lamp-research/tests-wake-accept-9251/assets/`. Manifest SHA-256:
`c8b061d94a2be98f9b1607b56b0d0a0c8b664a865eb6e6d0ebe43d6834846a76`.
The reproducible materializer is
`~/lamp-research/tests-wake-accept-9251/prepare_assets.py`; it uses the earlier
verified original recording, aligned block offsets and fixed cohort metadata.
All 400 non-call PCM hashes match Builder #2's independently published manifest.

This command uses the prepared local assets and pinned x86_64 Mac executable
at `~/lamp-research/tests-wake-accept-9251/bin/lamp-name`. The executable is kept
outside compiler caches so cleaning a finished build does not remove the suite.
It does not download missing inputs or build software implicitly. `--assets`
and `--binary` can relocate them, but their pinned hashes must still match.
A different host build requires a reviewed runner pin and new reference
calibration, not bypassing the check.

## Evidence and reference reuse

The first run calibrates both references against the complete fixed dataset.
Their four measured counts must match the table above, or the suite returns an
error instead of adjusting the bars. Later runs may reuse references from
`~/lamp-research/tests-wake-accept-9251/reference-cache/`. The cache key covers
suite code, protocol/settings, input manifest/location, runner and model hashes.
Before reuse, both raw stdout files are hash-checked and parsed again; all
expected file completions and calibration counts must still match. A corrupt
cache fails closed. `--cache /new/path` requests a clean recalibration.

`report.json` records full model hashes, counts, per-file events and peaks,
reference source (fresh or cache), the four gate results and the untested live
gate. `table.md` is the printed table. Per-model directories retain commands,
exit codes, elapsed times, raw stdout/stderr and hash receipts. Incomplete
output, a failed detector, a timeout, invalid numbers, unexpected files and
changed inputs are errors, never zero-wake passes.

At most two model jobs run together per invocation by default. Use `--jobs 1` to serialize.
The suite also snapshots its own source. Editing that source or a copied model
during replay makes the run an error, rather than changing its provenance.

Each detector invocation has a 3,600-second timeout, allowing for measured contention
on the shared evaluation Mac; `--timeout` changes only
that execution bound, not an acceptance bar. Candidate models must consume the
same pinned front ends; incompatible ONNX files are errors.

## Tests

```sh
cd ~/lamp-tools/experience-eval
python3 -B -m unittest -v test_wake_accept
```

The tests cover exact and adjacent cutoffs, separate false-wake limits,
emitted events versus peaks, incomplete/invalid output, hash and cache
mismatches, forced child failures and timeouts, reference calibration, environment
isolation, and preserving existing evidence. They use mocked inference. Real
known-model runs are retained separately under the task's evidence directory.
