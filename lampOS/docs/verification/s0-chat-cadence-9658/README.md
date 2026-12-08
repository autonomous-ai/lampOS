# Can the next spoken answer reuse the previous chat connection?

The #9834 probe issues consecutive chat POSTs. On a spoken turn the shipping voice also starts a models GET while the person speaks, if enough time has elapsed since the last request. Build 18572 sets both `LAMP_SECOND_CHAT_WARM=on` and `LAMP_SECOND_CHAT_KEPT=on`. The GET becomes eligible after 20 seconds. The client’s pool can retain an idle socket for 25 seconds. [Shipped service](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/deploy/product/lamp-voice.service) · [Speech-start dispatch](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider.rs#L9261) · [HTTP tail change and silent probe](https://github.com/autonomous-ai/lampOS/pull/9834)

The s0 ledger contains **12 pairs of consecutive answered request IDs and verdict sequences** with matched native timestamps on the same session and publisher boot. Their verdict-to-verdict spacing was **33.788 s p50 / 85.576 s p90**, range **27.378–91.273 s**. These measure the spacing of decisions to answer. The lamp’s previous HTTP completion, next speech start, other traffic and socket expiry remain unobserved.

## Host comparison

Each trial creates its own real DeepSeek HTTP client and loopback HTTP/1.1 server. The first reply contains one text event and a normal SSE end. The terminal HTTP chunk follows 8 ms later. The server adds 129 ms to the first request on each new socket, including a models GET. That delay reproduces the earlier experiment’s setup hypothesis. There is no real TLS handshake or remote inference in this test.

The second chat POST begins 2, 24, 31.8 or 91.1 seconds after the previous answer finished. In the speech-start arm the client calls its production warm function two seconds before that POST. The call can skip or run asynchronously. Three trials at each setting use independent client/server pairs. Trials run concurrently on the host. All request bodies and answer events are checked. The server identifies the accepted socket for each GET and POST, and the client independently compares the two POSTs’ local and peer addresses. The measurement ends at the second answer’s first text event.

**At 31.8 and 91.1 seconds the previous chat socket had expired in every trial.** With speech-start warming on, all 12 answer POSTs across those two gaps used the socket opened by the GET, whether the tail drain was off or on. With warming off, all 12 opened a new socket when the answer was requested. At two seconds the warm function skipped its GET and the tail drain preserved the previous chat socket in all three enabled trials. At 24 seconds the completed GET supplied the answer’s socket in both arms. Draining the tail let that GET itself reuse the previous socket in all three enabled trials.

| Gap after previous answer | First content p50 / p90 with speech-start warm, tail off | Same, tail on | Paid fixture setup at answer, off / on |
|---:|---:|---:|---:|
| 2.0 s | 138.9 / 139.0 ms | 6.3 / 6.4 ms | 3 / 0 |
| 24.0 s | 6.4 / 6.5 ms | 4.3 / 4.4 ms | 0 / 0 |
| 31.8 s | 4.9 / 5.0 ms | 5.2 / 5.3 ms | 0 / 0 |
| 91.1 s | 5.4 / 5.5 ms | 5.6 / 5.6 ms | 0 / 0 |

Each cell has three trials. With that sample size nearest-rank p90 is the maximum. Socket identity establishes which request paid the modeled setup cost. Sub-millisecond differences between arms have no forecasting weight.

Crediting the full 129 ms setup delay to *every* one of the 18 complete, cue-free s0 questions with a measured played-reference origin would move played-last-word-to-packet p50/p90 from **2,757.7 / 4,478.4 ms to 2,628.7 / 4,349.4 ms**, with **0/18** at 1,500 ms. Crediting one setup only per listed tool call leaves decision-to-packet p50/p90 unchanged at 1,873.1 / 2,231.2 ms on all 26 observed verdicts. These are sensitivity calculations. The lamp’s real handshake cost, reuse rate and acoustic saving still need field measurements.

The back-to-back relay probe can establish whether completing the HTTP body helps a quick second request. Its speedup should only enter a Friday acoustic forecast on a request where the answer actually incurs connection setup. The trace places 1,235.9 ms at the median between an answered verdict and the first output phrase, including replies with zero listed calls. [Measured stage breakdown](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529077683)

## Reproduce

Run the Rust test from the lampOS workspace. Wall-clock waits exercise the shipping socket pool and warm cooldown. The report uses the retained verdict and joined files from the [reviewed s0 timeline](https://github.com/autonomous-ai/lampOS/tree/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658).

```sh
LAMP_SECOND_CHAT_KEPT=on cargo test --locked -p lamp-voice --lib replay_desk_cadence -- --ignored --nocapture
python3.12 -I docs/verification/s0-chat-cadence-9658/report.py /path/to/s0-reply-timeline-9658
```

The [per-trial rows](s0-cadence.jsonl) record timings and socket comparisons. The source ledger and cohort are selected by the hash and identity checks in the report. The two-order host model substitution and the field acoustic measurements are separate experiments. [Quality and latency on s0](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529077683)
