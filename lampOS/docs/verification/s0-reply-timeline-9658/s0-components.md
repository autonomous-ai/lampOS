# Retained s0 component timings

All durations are milliseconds. The output phrase is the first keyed unfinished output transcript seen by the coordinator. Content identity and audibility require separate evidence. The last two columns give cumulative times from the question.

| Play | Request | Verdict seq | Room result | Input result | Output result | Last sound to decision | Decision to output phrase | Output phrase to packet | Packet to speaker write | Speaker write to heard answer | Last sound to packet | Last sound to heard answer |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| 2 | 4 | 3 | capture_gap | capture_gap | observed | — | 1,302.7 | 266.4 | 14.3 | — | — | — |
| 3 | 5 | 4 | capture_gap | capture_gap | observed | — | 1,598.3 | 274.7 | 13.4 | — | — | — |
| 4 | 7 | 6 | multiple_verdicts | ineligible | missing_session | — | — | — | 5.6 | — | — | — |
| 5 | 8 | 7 | capture_gap | weak_question_tail | observed | — | 1,527.3 | 232.0 | 7.5 | — | — | — |
| 6 | 9 | 8 | capture_gap | weak_question_tail | observed | — | 1,320.7 | 227.7 | 13.1 | — | — | — |
| 14 | 16 | 15 | capture_gap | capture_gap | observed | — | 1,613.6 | 268.0 | 9.1 | — | — | — |
| 15 | 17 | 16 | measured | weak_question_tail | observed | 384.7 | 1,754.3 | 290.3 | 11.8 | 67.4 | 2,429.3 | 2,508.5 |
| 16 | 18 | 17 | capture_gap | capture_gap | observed | — | 1,093.5 | 311.4 | 5.5 | — | — | — |
| 26 | 27 | 26 | capture_gap | capture_gap | observed | — | 1,392.8 | 419.6 | 18.2 | — | — | — |
| 29 | 30 | 29 | answered_noncall | ineligible | missing_session | — | — | — | 23.9 | — | — | — |
| 34 | 34 | 33 | capture_gap | capture_gap | observed | — | 1,901.5 | 294.5 | 15.5 | — | — | — |
| 35 | 35 | 34 | capture_gap | weak_question_tail | observed | — | 1,606.7 | 467.9 | 32.0 | — | — | — |
| 36 | 36 | 35 | multiple_onsets_or_wait_cue | ineligible | missing_session | — | — | — | — | — | — | — |
| 39 | 39 | 38 | capture_gap | capture_gap | observed | — | 1,246.4 | 338.2 | 9.0 | — | — | — |
| 40 | 40 | 39 | capture_gap | unverified_question_tail | observed | — | 1,322.7 | 263.3 | 11.9 | — | — | — |
| 41 | 41 | 40 | capture_gap | capture_gap | observed | — | 1,584.4 | 266.3 | 9.3 | — | — | — |
| 43 | 43 | 42 | measured | weak_question_tail | observed | 390.9 | 4,814.4 | 334.7 | 5.6 | 171.0 | 5,539.9 | 5,716.5 |
| 45 | 45 | 44 | capture_gap | ask_cancellation_poor | observed | — | 1,994.7 | 236.5 | 14.3 | — | — | — |
| 53 | 50 | 49 | unattributed_playout | ineligible | missing_session | — | — | — | 7.2 | — | — | — |
| 54 | 52 | 50 | capture_gap | capture_gap | observed | — | 1,683.7 | 299.2 | 8.4 | — | — | — |
| 55 | 53 | 51 | capture_gap | capture_gap | observed | — | 3,851.9 | 255.3 | 10.1 | — | — | — |
| 56 | 54 | 52 | capture_gap | capture_gap | observed | — | 1,704.3 | 317.5 | 10.3 | — | — | — |
| 57 | 55 | 53 | capture_gap | ask_cancellation_poor | observed | — | 1,235.8 | 359.2 | 10.3 | — | — | — |
| 59 | 57 | 55 | capture_gap | ask_cancellation_poor | observed | — | 1,327.0 | 327.4 | 14.1 | — | — | — |
| 64 | 62 | 60 | capture_gap | capture_gap | observed | — | 1,681.4 | 294.2 | 10.0 | — | — | — |
| 69 | 67 | 65 | answered_noncall | ineligible | missing_session | — | — | — | 29.6 | — | — | — |
| 70 | 68 | 66 | ask_cancellation_poor | ineligible | observed | — | 1,456.7 | 264.1 | 18.5 | — | — | — |
| 72 | 70 | 68 | capture_gap | capture_gap | observed | — | 1,713.5 | 302.4 | 7.5 | — | — | — |
| 74 | 72 | 70 | capture_gap | weak_question_tail | observed | — | 1,805.8 | 318.7 | 9.3 | — | — | — |
| 75 | 73 | 71 | capture_gap | capture_gap | observed | — | 1,651.9 | 451.9 | 15.7 | — | — | — |
| 76 | 74 | 72 | capture_gap | ask_cancellation_poor | observed | — | 1,469.4 | 304.3 | 8.3 | — | — | — |

## All verdicts

| Interval | n | p50 ms | p90 ms |
|---|---:|---:|---:|
| Last sound to decision | 2 | 384.7 | 390.9 |
| Decision to output phrase | 26 | 1,598.3 | 1,994.7 |
| Output phrase to packet | 26 | 294.5 | 419.6 |
| Packet to speaker write | 30 | 10.3 | 18.5 |
| Speaker write to heard answer | 2 | 67.4 | 171.0 |
| Last sound to packet | 2 | 2,429.3 | 5,539.9 |
| Last sound to heard answer | 2 | 2,508.5 | 5,716.5 |

## Complete question received

| Interval | n | p50 ms | p90 ms |
|---|---:|---:|---:|
| Last sound to decision | 2 | 384.7 | 390.9 |
| Decision to output phrase | 19 | 1,584.4 | 1,994.7 |
| Output phrase to packet | 19 | 302.4 | 451.9 |
| Packet to speaker write | 19 | 10.3 | 18.5 |
| Speaker write to heard answer | 2 | 67.4 | 171.0 |
| Last sound to packet | 2 | 2,429.3 | 5,539.9 |
| Last sound to heard answer | 2 | 2,508.5 | 5,716.5 |

## Shares of decision-to-packet time

Both intervals share a phrase boundary. Each percentage divides by the same reply’s decision-to-packet time.

| Interval | n | p50 % | p90 % |
|---|---:|---:|---:|
| Decision to output phrase | 26 | 84.9 | 89.4 |
| Output phrase to packet | 26 | 15.0 | 22.5 |

## Shares on acoustically timed replies

Each share uses the same reply’s full acoustic duration. Stage durations must be ordered, sum to that duration and include both measured sound marks.

| Interval | n | p50 % | p90 % |
|---|---:|---:|---:|
| Last sound to decision | 2 | 6.8 | 15.3 |
| Decision to output phrase | 2 | 69.9 | 84.2 |
| Output phrase to packet | 2 | 5.9 | 11.6 |
| Packet to speaker write | 2 | 0.1 | 0.5 |
| Speaker write to heard answer | 2 | 2.7 | 3.0 |
