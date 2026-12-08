# First speech phrase after three or four words

Keep the four-word setting. In 720 host pairs, releasing speech after three complete words changed zero speech boundaries and saved zero milliseconds. A separate long-opening control ran through the same engine and advanced the first packet by 75 ms.

## Packet timing

Each of the 37 frozen s0 question plays and three late-qualifier controls was crossed with nine historical desk timing profiles. Both arms used early chat, the original turn decision and the same generated token stream. The times run from the last detected input speech to the first provider audio packet on a virtual clock. Percentiles use nearest rank.

| Cases | Assumed early full words after input | Paired / scheduled | Four words p50 / p90 | Three words p50 / p90 | Paired saving p50 / p90 |
|---|---|---:|---:|---:|---:|
| 37 questions | 500 ms | 333 / 333 | 2,200 / 2,586 ms | 2,200 / 2,586 ms | 0 / 0 ms |
| 37 questions | 1,000 ms | 333 / 333 | 2,599 / 3,035 ms | 2,599 / 3,035 ms | 0 / 0 ms |
| Three continuations | Before the continuation | 27 / 27 per setting | 3,200 / 3,844 ms | 3,200 / 3,844 ms | 0 / 0 ms |

On ordinary questions, 296/333 and 259/333 chats respectively began before End. All 27 continuations per setting canceled the first chat and dispatched the full request. Their before-continuation input is identical at both arrival settings. No arm invoked a tool or requested speech before End. None of the first packets met 1,500 ms. The answer-level sample contains 40 scripted plays. Crossing timing profiles and repeated asks does not add independent answers.

## Reply quality

Two judges received separately shuffled pairs with independently randomized left/right assignment and opaque item IDs. Each received the complete synthetic request, desk context and emitted phrase boundaries. One profile per play was assigned cyclically in source order, at the 500 ms assumption. Across the 40 plays, both judges tied all pairs, agreed that 24 opened with filler, and independently passed 18 answers and failed 15 in common. They differed on seven. Claude scored 23 pass, 15 fail and two uncertain. Codex scored 18 pass and 22 fail. Both rejected the base-three and subtraction continuations and accepted the French translation. Each judge rated the full reply separately from the opening. Their per-item reasons and the exact emitted phrases are in [quality.json](quality.json).

The host model produced unsupported calendar and weather claims and some incorrect arithmetic. These are outcomes of the synthetic chat generator. The judges reviewed text and clause boundaries. Production voice prosody, provider performance, and sound-to-sound latency require a separate recording.

## Replay

The clip requests, actual token deltas, relative timings, model/character hashes and generation settings are in [streams.json](streams.json). Gemma-3-4B-it ran in llama.cpp 9870 (2d973636e) with the checked-in lamp character, a synthetic Friday 06:35 desk context and no tools. The historical profiles supply chat dispatch to first stream event and event to first audio. For each profile and reply the replay measures first-phrase assembly at four words and subtracts it from the latter interval to set a common synthesis delay in both arms. A negative residual is excluded and reported via paired/scheduled counts. Real model first-token waits are replaced by the historical timings. Every later inter-token gap is preserved. Prepared chat still requires final admission before output.

From the lampOS crate workspace, using Node 22 or newer for the summary

```sh
LAMP_PHRASE_STREAMS="$PWD/docs/verification/first-phrase-9658/streams.json" \
  cargo test --locked -p lamp-voice --lib compare_first_phrase_on_prepared_chat \
  -- --ignored --nocapture > /tmp/first-phrase.log 2>&1
node docs/verification/first-phrase-9658/summarize.mjs /tmp/first-phrase.log
cargo test --locked -p lamp-voice --lib three_word_first_phrase_can_advance_a_packet
```

For a separate timing sensitivity run, set LAMP_S0_TIMELINE to the holder’s joined s0 JSON as well. Skipped timing profiles have a reason in the test log. A trace-only profile uses a detector origin and cannot establish acoustic latency.
