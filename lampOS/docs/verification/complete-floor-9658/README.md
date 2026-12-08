# Complete-verdict silence floor on build 18572

The 350 ms trial stays off. Three synthetic questions acquired a new internal split when a qualifier began 360 or 380 ms after the last detected speech block. The shipped 400 ms floor kept all six of those questions together. These deliberately placed pauses establish a failure mode. Their frequency at a desk is unknown.

## The desk trace

The 8 December dbda trace covers 16:04:35–16:40. It contains 241 endpoints, including 70 complete verdicts. Of those, 62 ended at 400 ms. Holding the verdict arrival and speech history fixed, those can advance by 0–50 ms each. One ended at 410 ms, after the floor had elapsed. Seven spoke for less than 500 ms and ended at the short-line floor of 600 ms. The 171 uncertain, incomplete and fallback ends keep their original deadlines. Median paired saving across all 241 observed endpoints is zero. The upper bound on the mean is 12.9 ms.

Of the 62 eligible ends, 16 had another admission within 50 ms and 36 within two seconds. Seven had speech over the answer. None of the 70 complete rows joined a discarded endpoint. An admission after End does not identify a same-speaker continuation. A pause that resumed before 400 ms may never appear as a local endpoint. The trace lacks the time at which the model result became usable. Actual newly split historical turns therefore remain unknown. [Trace estimate and denominators](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7517383115)

## File-only replay

Both arms use the 18572 detector and VAD, the same frozen Smart Turn v3.2 model, a simulated 130 ms verdict return and identical 16 kHz mono files. The switch selects the same commit field as the native replay's 350 ms profile. The minimum speech length is 500 ms, the complete threshold is 0.90, the incomplete threshold is 0.50, and the fallback, uncertain and incomplete waits are 600, 1,200 and 1,500 ms. No lamp, provider or playout took part.

For each clip, compare internal Ends at their last speech block (`end_ms - silence_ms`). A different commit time on the same pause does not count as a new split. Clip-final Ends are reported separately for finished and unfinished clips. An unfinished recording has no observed continuation beyond the file.

| Set | Clips | Final End earlier on finished clips | Median final wait, 400 → 350 ms arm | Internal splits, stock → trial | Clips with an added split |
|---|---:|---:|---:|---:|---:|
| Synthetic calls and follow-ups | 32 | 5/32 | 1,500 → 1,500 ms | 0 → 0 | 0 |
| Synthetic long-pause qualifiers | 18 | 1/18 | 1,500 → 1,500 ms | 4 → 4 | 0 |
| Qualifiers at 320–420 ms | 18 | 2/18 | 1,200 → 1,200 ms | 6 → 12 | 6 |
| Held-out English and Spanish speech | 146 | 45/70 | 400 → 350 ms | 48 → 55 | 5 |

The human replay added seven internal splits across five clips and removed none. Four of the 76 clips labelled unfinished also ended earlier. Their continuation fell outside the recording, so these four are separate from the seven observed new splits. Among the 70 finished human clips the median paired gain was 50 ms. Among the 32 synthetic calls and follow-ups it was zero (mean 7.81 ms). An internal split can change the rest of the turn. A quicker final End after such a split cannot establish quicker completion of the original request.

## Reproduce the comparison

From the lampOS workspace, rescore the bundled timing records with Python 3.10 or newer.

```sh
e=docs/verification/complete-floor-9658
for group in calls late_qualifiers challenge human; do
  python3 "$e/score.py" "$e/clips.json" "$e/results.jsonl.gz" --group "$group"
done
```

To rerun inference with a local WAV manifest of `id` and `wav`, use the following command. The local model SHA-256 is `ab8dc64b88713f90b571c15b714bd1330e6c883cad8763dacf65c9376dc539be`. The manifest in this directory records the SHA-256 of every input WAV. The results file contains turn timings and decisions for the configured thresholds (`dials=after`).

```sh
cargo run --locked -p lamp-voice-eval --example turn_end_replay -- \
  "$model" "$manifest" --end-silence-ms 600 --verdict-ms 130 \
  --speech-level-db -19 --faint-floor-db -28 --faint-hold-ms 400 \
  --unfinished-below 0.5 --unsure-ms 1200 \
  --profile stock:400:0.9:500:short:start \
  --profile trial:350:0.9:500:short:start > "$output"
```

The 32 opening and follow-up clips and 18 long-pause qualifiers come from the earlier called-question replay. For the new 18 challenge files, run `continuations.py ORIGINAL_WAV_DIRECTORY BASELINE_JSONL NEW_DIRECTORY` with the original A3, A10 and A13 files and their stock replay. It renders each qualifier using the original question's macOS voice, trims its leading quiet, and joins it at six offsets relative to the stock detector's last speech block. [Original fixture source](https://github.com/autonomous-ai/lampOS/tree/7525c741c/lampOS/docs/verification/called-question-endpoint)

The human set is every fourth sorted eligible ID from shard 5 of the pinned Pipecat test data. Use the earlier fixture helper's `human(output_dir, shard5, 4)` to select nonsynthetic English and Spanish recordings and decode them to WAV. This selects 146 clips before examining either arm. The shard SHA-256 is `b4537a3b96498481b98c5d60b8d84ad05109ae0acbeafc18759b15ff1d0d9335`. [Fixture helper](https://github.com/autonomous-ai/lampOS/blob/89842481d834e745c93996ee6d574dfc56a5801e/lampOS/docs/verification/endpoint-late-recheck/fixtures.py) · [Source data, pinned revision](https://huggingface.co/datasets/pipecat-ai/smart-turn-data-v3.2-test/tree/dfc179241fee65b0efe81ca37786f41ce26f38ec/data)
