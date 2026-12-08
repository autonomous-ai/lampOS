# Can a host recognizer provide the right early question?

On 32 frozen ordinary scripted calls, a single causal recognition attempt supplied a timely, complete request with the intended meaning on three calls. A second opportunity raised coverage to five. All five arrived more than 500 ms after the last detected speech block.

| Final stock turn | At most one decode | At most two decodes |
|---|---:|---:|
| Ordinary calls with at least one timely preview passing the called-question check | 4/32 | 8/32 |
| Preview identical to full decode, with no subsequent detected speech | 3/32 | 7/32 |
| Also matching the script’s meaning | 3/32 | 5/32 |
| Late-qualifier and hesitation controls with a timely qualifying preview | 5/36 | 13/36 |
| Controls also matching the full decode with no subsequent detected speech | 0/36 | 0/36 |

The actual opening rule was compiled from the called-question source with the wording extension off. It requires a punctuated, addressed question. Reuse here requires a byte-identical full-transcript match and no later positive VAD block. These conditions model part of preparation. Production Nova also needs an eligible final and its audio coverage. The 36 continuation controls include 10 clips already split at a stock End. Their final-turn scores cannot repair an earlier split.

Three two-attempt matches agreed with the strict scripted word sequence after converting single digits. Five preserved the question after ignoring an accepted Lamp/Lamb address and allowing number words through twenty. Among the remaining two, the recognizer changed *hot* to *heart* and *bees* to *these*. The two-attempt correct offers became available at 664 / 692 ms p50/p90. Inference time on the lamp is unmeasured.

## Paired scheduling replay

Each clip kept its own stock End. The nine historical desk profiles provided the subsequent STT, chat and synthesis delays. The production Rust engine replayed the same synthetic admitted question, using only the correct opportunities from the recognition run. Other clips received the ordinary fallback. This excludes provider contention and charges no discarded-chat overhead.

| 32 clips × 9 backend profiles | First provider packet p50 / p90 | Paired savings p50 / p90 | At or below 1,500 ms |
|---|---:|---:|---:|
| Ordinary | 3,394 / 3,844 ms | — | 0/288 |
| One opportunity | 3,200 / 3,844 ms | 0 / 0 ms | 0/288 |
| Up to two opportunities | 3,200 / 3,844 ms | 0 / 1,013 ms | 0/288 |

The 194 ms difference between the marginal medians reflects which cases occupy their ordered positions. The paired median saving was zero. These are synthetic request timings on historical backend profiles. The finish line for Friday is audible speech on lamp-dbda.

## Reproduction details

The measurements used faster-whisper base.en at revision 3d3d5dee26, CTranslate2 int8 CPU, two threads, one worker, beam size three, English and temperature zero. The full decode and each partial decode start at the first frame of the stock turn. PCM was captured at 16 kHz in 10 ms blocks. At the first 150 ms VAD pause after at least 500 ms detected speech, the probe decoded only the audio available then. A second pass could start at a later such pause, after at least another 150 ms of speech and completion of the previous inference. Readiness includes measured wall time. The full-turn decode was used only for retrospective evaluation. The ordinary calls’ 47 candidate decodes took 487 / 525 ms p50/p90. The local run used synthetic recordings with frozen source WAV hashes.

[Per-turn decoder output](previews.jsonl) includes membership, time origin, decode times and gate decisions. [Recognition counts](summary.json) use the last stock turn of each clip. The replay rounds an accepted arrival up to the next millisecond. To repeat the scheduling test, run this in the lampOS crate workspace.

```sh
cargo test --locked -p lamp-voice --lib replay_causal_scripted_offers -- --ignored --nocapture
```

## Does teaching the recognizer the device name help?

The same 32 scripted calls and 36 continuation controls ran again with one change to the local recognizer. Its initial prompt read “The device is named Lamp.” We compared each timely, eligible preview with both its original unprompted full transcript and the independently decoded prompted final. Each clip kept its stock End and up to two opportunities.

| Prompt used by preview / final | Eligible previews (calls) | Stable matches to final | Matched the intended request | Other stable matches | Correct preview ready after last speech, p50 / p90 |
|---|---:|---:|---:|---:|---:|
| Neither | 8/32 | 7 | 5 | 2 | 664 / 692 ms |
| Preview only | 15/32 | 3 | 3 | 0 | 669 / 672 ms |
| Both | 15/32 | 15 | 11 | 4 | 660 / 669 ms |

The table uses the prepared-chat word comparison (case-insensitive alphanumerics, punctuation converted to spaces). A byte-for-byte requirement would reduce the preview-only arm to zero. Both-prompted stable errors changed *spider* to *fighter*, *hot* to *heart*, *bees* to *these*, and *moo* to *move*. Across 36 continuation controls, the hint increased timely gate openings from 13 to 18. None survived the full transcript and later-speech checks. No prompt inserted a greeting with the device name into the ten scripted unaddressed follow-ups in this sample.

The preview-only change reduced correctly reusable coverage from five calls to three. Conditioning both decodes raised it to eleven, with four additional stable matches to incorrect questions. Production uses its own final recognizer. The host result gives no measured gain from changing that recognizer on the lamp. [Frozen references, decodes and matches](device-name.json)
