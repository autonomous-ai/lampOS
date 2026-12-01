# Late Smart Turn check on sustained quiet (#9204)

The endpoint comparison uses the same audio, VAD and model in both arms. The switch-off arm has the product's 400 ms confident commit, 500 ms speech floor, 200 ms short-verdict floor, 1,200 ms unsure wait and 1,500 ms unfinished wait. The switch-on arm also asks for a second verdict after 900 ms of uninterrupted quiet when the first verdict was unsure. The second probability must reach 0.98 before the original deadline. Resumed speech invalidates the check. An active name or unfinished-word hold prevents the acceleration.

## Paired results, 1 December 2026

All 765 clips reached a final End in both arms. Mean, p50 and p90 are milliseconds over the finished clips in each row.

| Fixture | Clips | Finished | Mean off → on | p50 off → on | p90 off → on | Faster finishes | Internal splits off → on | Extra checks |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Direct desk questions | 12 | 12 | 1241.67 → 1227.50 | 1500 → 1500 | 1500 → 1500 | 1 | 0 → 0 | 3 |
| Questions with a hesitation, list or joining word | 24 | 24 | 1066.67 → 1059.58 | 1200 → 1200 | 1500 → 1500 | 1 | 8 → 8 | 6 |
| Human speech, development | 146 | 77 | 688.31 → 672.86 | 400 → 400 | 1500 → 1500 | 7 | 46 → 46 | 19 |
| Human speech, validation | 583 | 303 | 645.21 → 635.12 | 400 → 400 | 1500 → 1500 | 18 | 179 → 179 | 44 |

The same 233 internal speech boundaries split in both arms. On the direct desk questions, Fred's “Hey Lamp, is anyone else here?” ended 170 ms sooner. The other eleven kept their original endpoint. None of the cohorts moved at p50 or p90.

**Unfinished speech remains a risk.** Two of 349 clips labelled unfinished at the end also ended 170 ms sooner. One was in development (`6a48e9cf-c8ba-4d96-865b-b78aaf29478d`) and one was in validation (`8bf05932-7bcd-4158-9c57-59124df227d8`). Neither recording includes the continuation. If a speaker resumed in those 170 ms, the old endpoint would keep the turn. Replay those two with a continued phrase in the saved window during the board A/B, alongside ordinary hesitations. A new cut-off disqualifies the switch.

Development rejected an 800 ms recheck that split “Could you remind me … to call the dentist tomorrow?” At 900 ms, a 0.995 threshold produced no faster direct questions. The reported 900 ms / 0.98 policy was fixed on the development cohort before scoring shard 5.

## Measurement

The endpoint delay is the silence at the **last** End on a clip labelled finished, measured from the detector's last speech block. A split is an End followed by another onset in the same clip. The scorer compares the speech boundary of every split across arms and separately counts earlier final Ends on clips labelled unfinished. A labelled unfinished clip ends in artificial silence, so it cannot demonstrate when a real speaker would resume.

The macOS host replay uses the exact Smart Turn model and releases each verdict 130 ms after submission on the replay clock. A successful recheck therefore changes a 1,200 ms wait to 1,030 ms. The audio replay has no live transcription or wake-word events. Detector tests exercise those holds separately. The board uses a quantized worker with variable response time. Interleaved playback on lamp-dbda is needed to measure the actual speed, worker contention and one-person cut-offs.

## Reproduce

Run from the lampOS Cargo workspace on macOS with Python 3.10+, PyArrow, ffmpeg and the Samantha, Daniel and Fred system voices. Choose a scratch directory for downloaded files, decoded audio and replay output. The fixtures use the human English and Spanish rows from Pipecat's CC-BY-4.0 test dataset. The development cohort takes every fourth eligible UUID in sorted order in shard 4. The validation cohort takes all eligible UUIDs in shard 5. The 36 generated clips include four direct desk questions and eight interrupted phrases per voice. The phrases, silence durations, rate and trimming are in [fixtures.py](fixtures.py). [Pipecat test recordings](https://huggingface.co/datasets/pipecat-ai/smart-turn-data-v3.2-test/tree/dfc179241fee65b0efe81ca37786f41ce26f38ec/data) · [Pinned Smart Turn model](https://huggingface.co/pipecat-ai/smart-turn-v3/tree/f766f81d3cfdf7737ac64aad813d91bbfd56bf93)

```sh
scratch=$(mktemp -d)
evidence=docs/verification/endpoint-late-recheck
data=https://huggingface.co/datasets/pipecat-ai/smart-turn-data-v3.2-test/resolve/dfc179241fee65b0efe81ca37786f41ce26f38ec/data
for i in 4 5; do
  curl -fL "$data/train-0000$i-of-00010.parquet" -o "$scratch/shard$i.parquet"
done
curl -fL https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-gpu.onnx -o "$scratch/model.onnx"
python3 "$evidence/fixtures.py" "$scratch" "$scratch/shard4.parquet" "$scratch/shard5.parquet"
for cohort in develop holdout; do
  cargo run --release --locked -p lamp-voice-eval --example turn_end_replay -- \
    "$scratch/model.onnx" "$scratch/$cohort.json" \
    --end-silence-ms 600 --verdict-ms 130 --speech-level-db -19 \
    --faint-floor-db -28 --faint-hold-ms 400 --unfinished-below 0.5 --unsure-ms 1200 \
    --profile stock:400:0.9:500:short:start \
    --profile late:400:0.9:500:short:start:late-recheck > "$scratch/$cohort.jsonl"
  python3 "$evidence/score.py" "$scratch/$cohort.json" "$scratch/$cohort.jsonl"
done
```

| Input | SHA-256 |
| --- | --- |
| Smart Turn v3.2 ONNX | `ab8dc64b88713f90b571c15b714bd1330e6c883cad8763dacf65c9376dc539be` |
| Pipecat shard 4 | `4c600774512010880f72dd86cc8abe5d46df594615e472351bd270cc94e1ff66` |
| Pipecat shard 5 | `b4537a3b96498481b98c5d60b8d84ad05109ae0acbeafc18759b15ff1d0d9335` |
