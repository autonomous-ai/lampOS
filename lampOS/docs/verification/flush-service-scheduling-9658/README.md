# Does service scheduling change the private confirmation result?

On the 70 finished human clips, the first raw-quiet trigger reused 8 finals at a 250 ms response time under either service schedule. Its final-confirmation p50/p90 remained 250/250 ms. Six final turns were slower than ordinary with a serial service. With concurrent reads, all six came back at the ordinary 250 ms. The 480 ms maximum from the serial test therefore depends on the service fixture.

The server in the reviewed fixture waits to send its response before reading the next message. The alternative captures the same words and audio range at each Finalize, schedules its response, and continues to accept PCM and subsequent messages. The stream under test is identical. A control with ordinary End 100 ms after the private request returned the same word in 250 ms with no private request, 400 ms with the serial service, and 250 ms with concurrent reads. Both private arms issued two final requests.

| Fixed response time | Reviewed long-wait trigger | Raw-quiet trigger | Retrospective last loud frame |
|---|---:|---:|---:|
| 250 ms | 3 / 23 | 8 / 27 | 25 / 91 |
| 274 ms | 3 / 23 | 6 / 25 | 25 / 90 |
| 330 ms | 3 / 23 | 4 / 23 | 22 / 86 |

Each cell gives reusable finals on **70 finished human clips / all 146 human clips**, with concurrent reads. Every policy also ran on the synthetic clips, across 214 recordings and 272 stock turns in total. Each pair retained the same final fixture words and all input PCM. At 250 ms a single retrospective response landed at the End boundary, producing one fewer reuse under the concurrent schedule. The retrospective policy has access to future audio. None of the schedules or policies advanced the finished-human median. The actual STT service’s scheduling and response times still require observation.

The default ignored test preserves the original serial 250 ms fixture. To run the concurrent scheduling comparison, supply the original frozen PCM and the manifests from [the trigger experiment](https://github.com/autonomous-ai/lampOS/tree/146a172e20decc5ebeca7b957a0015930a80f298/lampOS/docs/verification/confirmation-opportunities-9658).

```sh
LAMP_FIXTURE_READ_WHILE_PENDING=on LAMP_FIXTURE_FINAL_MS=250 \
  LAMP_FLUSH_REPLAY="$MANIFEST" LAMP_FLUSH_RESULTS="$RESULTS" \
  cargo test --locked -p lamp-voice --lib long_wait_frozen_duplex_pairs -- --ignored
cargo test --locked -p lamp-voice --lib overlapping_finalize_delay_depends_on_service_scheduling
```
