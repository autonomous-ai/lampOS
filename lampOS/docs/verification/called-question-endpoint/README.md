# Called-question endpoint experiment (#9204)

Sixteen of the 22 name-led A/C questions replayed with an unfinished Smart Turn verdict and a 1,500 ms wait. Two hit the 1,200 ms unsure deadline, and four ended at 400 ms. All ten uncalled C follow-ups were analysed separately. On the lamp, the 16 saved A/C excerpts from the slow direct answers had a 1,400 ms median from playback end to inferred detector End. Those request journals did not record the basis. [Direct and human comparison](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7298422570) · [A/C reasons by line](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7298519817)

## What the switch does

With `LAMP_ENDPOINT_CALLED_QUESTION=on`, one spontaneous Nova speech-final segment must contain an opening call and a punctuated English question. The final must cover the current pause on this request’s microphone clock. The call alone, a separate name segment, an interim, a reply to our own Finalize, a stale read stamp or a pending name/unfinished-word hold cannot qualify.

As soon as the final covers the current quiet interval, the coordinator can send one called-question pause. The worker checks the vote again against the audio FIFO and offers those words to the existing prepared-chat path. Finalize runs on the open Nova stream. The ordinary acoustic End and final admission still govern playback and tools. A continuation revokes the offer; a change in words, history or notes discards the buffered answer. A busy preparation slot or an unverified personal scope skips preparation. One slot covers both buffered and in-flight speculative chat. No second switch is required. The default is off.

## Verified desk speaker

The same preparation function accepts a second source of evidence on a named turn. Once the microphone has ended, the worker can match the completed hardware-timed audio interval to a single speaking face and its current identity lease while STT finalizes. An independent call must already have admitted this turn. Only a successful match can acquire the shared slot for personal lookup and chat. Late evidence, a busy slot, a missing timestamp, or a change in identity leaves the ordinary final path available. The same collector buffers text and tool calls until final admission. Resumed speech can cancel a pending lookup or a buffered round.

The called-question switch enables both cases. The original verified-speaker switch enables the named case alone. The stock mic2 resampler supplies no per-output-sample link clock, so its named turns currently skip personal preparation. Timed host fixtures exercise the positive case. [Capture prerequisites and scope checks](../../second-voice.md)

## Paired replay

Endpoint p50 and p90 are the detector’s quiet duration at its final End. All latency values are milliseconds. The real Nova final arrival, covered interval, punctuation and network trip for these plays were unavailable. The host baseline and acoustic verdicts use the real model. The on arm supplies a *simulated* spontaneous final covering the rendered file through +300 ms and delivered at +500 ms. Its timing measures what the implementation can do if the service supplies that evidence.

| Cohort | Clips | Endpoint p50/p90 off | Endpoint p50/p90 on | Flushes before End | Internal splits off → on |
| --- | ---: | ---: | ---: | ---: | ---: |
| A calls | 20 | 1500 / 1500 | 1500 / 1500 | 17 | 0 → 0 |
| C seeds | 2 | 400 / 1500 | 400 / 1500 | 1 | 0 → 0 |
| C follow-ups | 10 | 1500 / 1500 | 1500 / 1500 | 0 | 0 → 0 |
| All A/C | 32 | 1500 / 1500 | 1500 / 1500 | 18 | 0 → 0 |
| B call, 3 s pause, question | 10 | 1200 / 1500 | 1200 / 1500 | 0 | 10 → 10 |
| A0/A5 with a late qualifier | 2 | 1500 / 1500 | 1500 / 1500 | 2 before resumption | 0 → 0 |

The timely final produced 980 ms median and 1,010 ms p90 of lead on the 18 qualifying calls. Across all 22 openings, assigning zero to four missed calls, the lead was 950 / 1,010 ms p50/p90. At +1,450 ms only 11 qualified with 40 / 60 ms of lead. With no final, none qualified. The duplex Nova test checks an offer before the flush acknowledgment, a raw-audio cancellation, continued words on the same stream, and an ordinary End in both arms.

On the engine’s virtual clock, the candidate arrived 500 ms into a 1,500 ms quiet tail. The scripted chat took 700 ms, Finalize took 250 ms in every arm, and TTS emitted the first answer packet without a service delay. Times run from speech end to first provider answer audio.

| Route case | First audio | Chat calls |
| --- | ---: | ---: |
| Switch off | 2,450 ms | 1 |
| Switch on, admitted words match | 1,750 ms | 1 |
| Switch on, continuation and fresh full question | 2,450 ms | 2 |
| Switch on, preparation slot already occupied | 2,450 ms | 1 |
| Switch on, final conversation instruction differs | 2,450 ms | 2 |

The engine fixture installs the product’s simple-call mode and its direct-answer instruction. At `b5fe94c38c` the room preparation omitted that instruction: the chat was discarded and the engine made two requests, taking 2,450 ms. Including the same instruction at preparation let the matched fixture reuse one request and save 700 ms. The alternative conversation instruction still requires a fresh chat. This exercises the simple-call prompt in isolation; other product notes can also cause a discard. The previous 950 ms estimate also removed 250 ms of Finalize delay from the enabled arm. The continuation fixture uses the same commit time in each arm to isolate cancellation overhead. The two acoustic long-pause replays separately include the actual later End after the added words. The provider test checks that TTS and tools remain idle before End and only the final answer reaches TTS.

Across 349 public human clips labelled unfinished and 24 generated hesitation/list/continuation clips there were 129 internal splits in each arm at the same speech boundaries and zero earlier terminal Ends. For the human controls we supplied the reference transcript with terminal punctuation forced to a question mark. For the generated controls we supplied the pre-pause phrase with a question mark and then the rest. Human data is from the English/Spanish development and validation selections in the [pinned fixture recipe](https://github.com/autonomous-ai/lampOS/blob/89842481d834e745c93996ee6d574dfc56a5801e/lampOS/docs/verification/endpoint-late-recheck/README.md).

Three generated hesitation clips qualified on deliberately punctuated prefixes before later words. All 349 human reference transcripts failed the gate. These fixtures exercise the cost of a false guess alongside the endpoint checks.

## Room exposure and chat cost

The faithful-transcript replay uses the exact 30 dialogue and 13 monologue lines from scene D. The test sends all 43 through the production text gate. Zero qualified. Six recorded runs played 688 lines over 1.489394 wall hours including gaps and watchdogs. At faithful recognition this yields **0 starts and 0.00 cancellations per room hour**. The old runs lack the sequence of spontaneous Nova finals, and B4 had no scene D. A played run is needed for the false-address and cancellation rates.

The host calls used scripted services and cost $0. For a completed chat comparable to the 40 historical B4 usage records, average cached input was 15,286.4 tokens, uncached input 828.85 and output 13.125. Applying the [repository’s illustrative DeepSeek tariff](../../../fixtures/voice-eval-cost-prices.example.json) gives $0.00035612 peak or $0.00017806 off-peak per completed call. A kept direct turn uses one call. A resumed direct turn uses one fresh call plus whatever the provider charges for the abandoned request. If both consume the historical mean, that scenario costs $0.00071225 peak, or $0.00035612 off-peak. The historical records omit model/rate IDs and usage for abandoned streams. These estimates exclude STT, TTS and tool rounds.

For the played arm, join each spoken HTTP chat attempt to its completion by worker PID and `chat attempt` ID. The start includes request, origin and model. Group by request for calls per turn and by the actual model tariff for cost. Join the request’s `preparation disposition` (kept or discarded) as well. Interrupted streams report any usage already returned by the provider. Count missing receipts separately. Use the request’s early-chat drop reason for resumed speech and divide by the recorded scene-D wall hours. Check the first answer packet against playback end for measured audio latency. The original paired baselines and manifests are in `replay-2e84ea5731.tar.gz`; `replay-immediate.tar.gz` contains the updated numeric arms and unfinished-control pair.

An earlier version made the 1.2 s decision a hard End. It moved opening-call p50/p90 to 1,200/1,200, but cut off A0 “in base three?” and A5 “and then minus two?” when the speaker continued in the saved interval. With the reversible flush both remained one turn. [Rejected hard-End results](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7298856434)

The B4 audit found nine explicit drops across the 36 recorded A/C/E plays, one more in an unrecorded C-seed interval, and no confirmed keeps. Its 40 token receipts cannot be assigned to prepared vs. cancelled turns. [Scene and request counts, token ranges and costing assumptions](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7299739792)

## Does the model hear the call?

Yes, when the opening call is in the captured turn and within the rolling model window. `Confirmation::begin` retains the onset prefix, `observe` retains incoming blocks and `submit_as` sends that audio to Smart Turn. It does not trim words at the wake boundary.

In a paired input probe, each of the 22 name/question pairs was rendered as separate parts. Both arms used the same question waveform. The addressed arm prepended the name waveform and 150 ms of quiet. Removing the name reduced mean endpoint delay from 1,123 to 1,032 ms, and unfinished verdicts from 13 to 9. Five lines improved, two worsened and fifteen were unchanged. Separate-part synthesis changes natural prosody, and the probe supplies an ideal boundary. This does not establish where to crop a live microphone recording.

## Reproduce A, B, C and the long-pause controls

From the lampOS workspace, use macOS with the 10 named system voices, Python and ffmpeg. Each scene part uses `say -v VOICE TEXT` at that system voice’s default rate. Its historical version and rate were not recorded. Use the pinned [Smart Turn v3.2 model](https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-gpu.onnx) (SHA-256 `ab8dc64b88713f90b571c15b714bd1330e6c883cad8763dacf65c9376dc539be`). Replay uses exact host inference with 130 ms simulated return, 600 ms lead-in and 2.5 s noise tail. Percentiles use nearest rank.

```sh
evidence=docs/verification/called-question-endpoint
scratch=$(mktemp -d)
python3 "$evidence/fixtures.py" "$scratch"
replay() {
  cargo run --locked --release -p lamp-voice-eval --example turn_end_replay -- \
    "$model" "$1" --called-finals "$2" --end-silence-ms 600 --verdict-ms 130 \
    --speech-level-db -19 --faint-floor-db -28 --faint-hold-ms 400 \
    --unfinished-below 0.5 --unsure-ms 1200 --profile stock:400:0.9:500:short:start
}
# Set model to the local ONNX file before running replay.
replay "$scratch/manifest.json" off > "$scratch/off.jsonl"
replay "$scratch/manifest.json" on > "$scratch/on.jsonl"
python3 "$evidence/score.py" "$scratch/off.jsonl" "$scratch/on.jsonl"
python3 "$evidence/fixtures.py" "$scratch" --continue-baseline "$scratch/off.jsonl"
replay "$scratch/continuations.json" off > "$scratch/control-off.jsonl"
replay "$scratch/continuations.json" on > "$scratch/control-on.jsonl"
python3 "$evidence/score.py" "$scratch/control-off.jsonl" "$scratch/control-on.jsonl"
```

## Second completion vote, 8 December (#9658, host experiment held)

The 1,500 ms wait applies to an **unfinished** verdict in the product profile. The 22 opening calls gave four complete votes (400 ms), two unsure (1,200 ms) and sixteen unfinished (1,500 ms). The single virtual route fixture deliberately fixes its microphone End at 1,500 ms.

Three policies were replayed against the same PCM, spontaneous-final script and model as the control. Asking the model again at 600 ms (completion probability ≥0.90) or at 900 ms (≥0.98) gave five new splits each on the twelve qualifiers. A0's second vote reached 0.989 while its caller still had “in base three?” to say.

This research branch retains the third policy. On a current covered, flushed question, an initial unfinished verdict vetoes another vote. An initially uncertain verdict may be rechecked once after 600 ms of quiet; a probability of at least 0.98 and current coverage permit End. A covered question with inconclusive evidence waits the full unfinished deadline. Resumed speech invalidates the pending vote. Both switches are off in the product. Use `--called-finals on` for both replay arms and toggle `--called-complete off|on`. The runtime switch is `LAMP_ENDPOINT_CALLED_COMPLETE=on` with `LAMP_ENDPOINT_CALLED_QUESTION=on`.

| Set | Endpoint p50/p90, off → on (ms) | Splits off → on | Projected first provider audio p50/p90, off → on (ms) |
| --- | --- | --- | --- |
| 22 opening calls | 1,500/1,500 → 1,500/1,500 | 0 → 0 | 1,750/1,750 → 1,750/1,750 |
| 32 A/C including ten follow-ups | 1,500/1,500 → 1,500/1,500 | 0 → 0 | 1,750/2,450 → 1,750/2,450 |
| Twelve near-deadline qualifiers | 1,500/1,500 → 1,500/1,500 | 2 → 2 | 2,450/2,450 → 2,450/2,450 (ten whole in both arms) |
| Six qualifiers on A6 | 1,500/1,500 → 1,500/1,500 | **2 → 5** | One whole pair; 2,450 ms both ways |

The endpoint is the last End's quiet duration; every internal boundary was compared separately. Percentiles use nearest rank. For whole questions the projection uses a 250 ms Finalize and a 700 ms first chat event. When a final-turn preparation survives, first packet time is the later of End + 250 and preparation start + 700. A continuation discards the guess and incurs both stages after End. The projection assumes immediate TTS and omits speaker delay.

A6 (“what is the opposite of hot?”) ended at 770 instead of 1,200 ms, giving projected first audio at 1,330 instead of 1,450 ms. A2 ended 300 ms later. A6 was the only accelerated opening. Appending “in French?” to that opening at +850, +1,000 or +1,150 ms split it only in the candidate. Preserve the quality hold.

To reproduce the six A6 controls after generating the original fixtures and the off arm:

```sh
python3 "$evidence/completion_qualifiers.py" "$scratch" "$scratch/off.jsonl"
```

Run the two arms again on `$scratch/completion-qualifiers.json`. The twelve earlier stress inputs use the [#9816 fixture generator](https://github.com/autonomous-ai/lampOS/blob/87ca42cde5953490b88ca32512012e14c8f96243/lampOS/docs/verification/called-question-endpoint/fixtures.py) with `--continue-baseline "$scratch/off.jsonl" --stress-qualifiers`. Neither dataset requires access to a lamp.
