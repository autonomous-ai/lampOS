# Warming the second chat connection during speech

On lamp-dbda, 134 of 270 chat-connection observations opened a new socket. In 67 of those 134 observations the client’s most recent answer or warm had ended 5–19 seconds earlier. A connector start can also come from concurrent work or a cancellation. The historical journals measure that gap from completion. The warm throttle measures from the last send or warm attempt. The 67 observations describe an opportunity, without identifying how many would have reused a socket under the candidate. [Measurements and populations](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7301197627)

The room-context implementation reports 142 extra bytes for the 31-word one-person line and 211 bytes for the 44-word two-person line (about 0.20% and 0.30% of B3’s median request). The original estimate of 40–60 extra model tokens is approximate. B3’s measured 432-token increase over B1 includes other prompt changes. [World context and size measurements](https://github.com/autonomous-ai/lampOS/pull/9164)

With `LAMP_SECOND_CHAT_WARM_EARLY=on`, a worker already using `LAMP_SECOND_CHAT_WARM=on` and `LAMP_SECOND_CHAT_KEPT=on` can send the existing authenticated GET to its models endpoint after five seconds. It runs on the same client while the person speaks. Another early warm skips an outstanding GET, and a chat POST can proceed immediately. This experiment adds no periodic traffic. A line ultimately held as room speech can also trigger the GET.

## Paired fixture

The fixture passes the exact 20 A calls, two C seeds and ten C follow-ups to the product chat client. The middle column of `questions.tsv` is the duration in milliseconds of each original host-rendered WAV, rounded to the nearest millisecond. The local peer supplies the same first text and completion under both settings. Each pair uses the same question, prior idle interval, speech duration and connection setup cost. The first arm alternates with fixture index. [Eval sources and voices](https://github.com/autonomous-ai/lampOS/issues/9204#issuecomment-7298519817)

A seed POST establishes the starting state. The server either retains its socket or closes it after the seed. The fixture advances the last-send age to 10 s and starts a warm task when speech begins. After the recorded speech duration (814–4,476 ms), it sends the question. It times POST to the first text event and counts models GETs and new sockets at the POST. Every new connection has a scripted 120 ms setup delay. The peer serves HTTP on loopback. An older physical lamp probe measured about 60 ms TCP and 69 ms TLS on a new connection. The fixture isolates that scale of setup cost. [Historical lamp probe](https://github.com/autonomous-ai/lampOS/issues/2135#issuecomment-6289743593)

| Peer after the seed | Early warm | Questions | Models GETs | New sockets at POST | First text p50 / p90 |
| --- | --- | ---: | ---: | ---: | ---: |
| Retained | Off | 32 | 0 | 0 | 0 / 0 ms |
| Retained | On | 32 | 32 | 0 | 0 / 0 ms |
| Expired | Off | 32 | 0 | 32 | 123 / 124 ms |
| Expired | On | 32 | 32 | 0 | 0 / 0 ms |

Elapsed times are whole milliseconds, with nearest-rank percentiles. Each fixture produced one completion POST and the same first text in every arm. [All paired outcomes](results.tsv)

Run the replay from the `lampOS` Rust workspace.

```sh
LAMP_SECOND_CHAT_KEPT=on cargo test -p lamp-voice --lib first_event_on_the_evals_questions -- --ignored --nocapture
```

A matched relay run is needed to establish how often a real POST can reuse the early warm, its effect on end-to-end answer speed, and the extra GETs during uncalled room speech.
