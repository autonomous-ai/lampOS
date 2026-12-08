# Reversible STT confirmation during a long pause

This is a host replay of the default-off `LAMP_SECOND_LONG_WAIT_FLUSH` switch against the stock policy on build 18572. Each row gives the result for the **last detector turn of each recording**. The 70 human recordings labelled finished are a subset of the 146 human recordings. An offer is the first qualifying pause in that turn. Reuse requires a matching acknowledgment before ordinary End and no later sound above the Nova stream floor.

| Frozen group | Clips | Final turns with an offer | Final turns reusing words | Off p50 / p90 ms | On p50 / p90 ms | Mean saved per clip, ms |
|---|---:|---:|---:|---:|---:|---:|
| Finished human | 70 | 30 | 3 | 250 / 250 | 250 / 250 | 10.7 |
| All human | 146 | 100 | 23 | 250 / 250 | 250 / 250 | 39.4 |
| Late qualifiers | 36 | 35 | 21 | 250 / 250 | 0 / 250 | 145.8 |
| Ordinary synthetic calls | 32 | 27 | 27 | 250 / 250 | 0 / 250 | 210.9 |

The clock starts at ordinary End and stops when the client returns final words. Each ordinary fixture acknowledgment takes 250 ms on Tokio's virtual clock. Every turn has an independent preview. The client can reuse a timely acknowledgment when it matches that preview exactly. Recordings with no offer or a rejected offer contribute their full wait. The fixture measures client behavior and the acoustic guard under these assumptions. Nova's real preview coverage, transcription accuracy, service latency and time to the first audible answer word still require a paired desk run.

Across all 194 human turns, 23 acknowledgments were reusable and 77 attempts encountered more sound and needed the ordinary final. The switch issued 271 Finalize requests against 194 off. The 70 finished recordings had 82 turns, with 3 reuses and 27 extra Finalize requests. Both arms had 39 intact finished recordings ending by 600 ms and the same 48 interior boundaries across 37 human recordings.

Across the 36 qualifier controls, the two arms had the same 10 interior boundaries. 14 of their turns crossed the stream floor after an offer. Across all 214 recordings, the fixture checked 272 paired turns. The finished-human median gained zero at the selected operating point.

Each stock turn boundary and Smart Turn probability matched the frozen off replay. The duplex service received the entire input byte for byte in both arms. It marked any sound returning above the stream's absolute floor after an offer with a second synthetic word. Every such turn retained that word. The two arms also agreed on the complete synthetic transcript for every other turn. Ambient sound can cross this floor, so the continuation count includes noise. [Frozen clips, labels and stock decisions](https://github.com/autonomous-ai/lampOS/tree/4b48aa3a1803a21506a98ab3d2f573787a20aedc/lampOS/docs/verification/complete-floor-9658) · [Per-clip numeric results](pairs.jsonl)

## Reproduce

From the lampOS Cargo workspace, prepare the pinned Smart Turn v3.2 model and the frozen WAVs from the linked manifest. Supply `clips.json` as an array of `id` and local `wav` paths, one per clip. Use a new local directory for the 16 kHz room PCM. The detector recomputes each verdict on its causal prefix and releases it 130 ms later. All times use the same audio clock.

```sh
mkdir room-pcm
cargo run --locked --release -p lamp-voice-eval --example turn_end_replay -- \
  "$MODEL" clips.json --end-silence-ms 600 --verdict-ms 130 \
  --speech-level-db -19 --faint-floor-db -28 --faint-hold-ms 400 \
  --unfinished-below 0.5 --unsure-ms 1200 --long-wait-flush on \
  --room-pcm-dir room-pcm --profile stock:400:0.9:500:short:start > replay.jsonl
jq -c 'select(.dials == "after")' replay.jsonl > duplex-input.jsonl
LAMP_FLUSH_REPLAY="$PWD/duplex-input.jsonl" LAMP_FLUSH_RESULTS="$PWD/turn-pairs.jsonl" \
  cargo test --locked -p lamp-voice --lib long_wait_frozen_duplex_pairs -- --ignored
```

The duplex fixture runs each turn twice through the Nova client over an in-memory WebSocket. It paces PCM in 10 ms blocks and asserts the byte and transcript comparisons before writing the numeric results. The short regression tests cover a one-block soft qualifier, a changed preview, a late acknowledgment, and suppression of early words.
