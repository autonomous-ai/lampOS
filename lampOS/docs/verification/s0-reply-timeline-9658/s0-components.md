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

## Answered verdict within the decision-to-packet interval

The verdict time is the voice publisher’s mark for accepting the turn. Listed calls cover the whole exchange. Their start and finish times are unknown. Each row gives three successive intervals in milliseconds.

| Play | Request | Verdict seq | Verdict result | Listed calls | Decision to verdict | Verdict to output phrase | Output phrase to packet |
|---:|---:|---:|---|---:|---:|---:|---:|
| 2 | 4 | 3 | observed | 0 | 366.9 | 935.8 | 266.4 |
| 3 | 5 | 4 | observed | 0 | 362.4 | 1,235.9 | 274.7 |
| 4 | 7 | 6 | unverified_identity | — | — | — | — |
| 5 | 8 | 7 | observed | 0 | 359.6 | 1,167.7 | 232.0 |
| 6 | 9 | 8 | observed | 1 | 278.8 | 1,041.9 | 227.7 |
| 14 | 16 | 15 | observed | 0 | 234.8 | 1,378.9 | 268.0 |
| 15 | 17 | 16 | observed | 0 | 361.9 | 1,392.4 | 290.3 |
| 16 | 18 | 17 | observed | 0 | 277.9 | 815.6 | 311.4 |
| 26 | 27 | 26 | observed | 0 | 325.3 | 1,067.5 | 419.6 |
| 29 | 30 | 29 | unverified_identity | — | — | — | — |
| 34 | 34 | 33 | observed | 0 | 254.3 | 1,647.2 | 294.5 |
| 35 | 35 | 34 | observed | 0 | 327.4 | 1,279.3 | 467.9 |
| 36 | 36 | 35 | unverified_identity | — | — | — | — |
| 39 | 39 | 38 | observed | 0 | 253.0 | 993.4 | 338.2 |
| 40 | 40 | 39 | observed | 0 | 280.9 | 1,041.8 | 263.3 |
| 41 | 41 | 40 | observed | 0 | 616.6 | 967.8 | 266.3 |
| 43 | 43 | 42 | observed | 1 | 411.2 | 4,403.1 | 334.7 |
| 45 | 45 | 44 | observed | 0 | 387.9 | 1,606.8 | 236.5 |
| 53 | 50 | 49 | unverified_identity | — | — | — | — |
| 54 | 52 | 50 | observed | 0 | 250.5 | 1,433.2 | 299.2 |
| 55 | 53 | 51 | observed | 0 | 2,504.4 | 1,347.5 | 255.3 |
| 56 | 54 | 52 | observed | 0 | 266.7 | 1,437.6 | 317.5 |
| 57 | 55 | 53 | observed | 0 | 344.6 | 891.1 | 359.2 |
| 59 | 57 | 55 | observed | 0 | 312.6 | 1,014.4 | 327.4 |
| 64 | 62 | 60 | observed | 0 | 331.5 | 1,349.9 | 294.2 |
| 69 | 67 | 65 | unverified_identity | — | — | — | — |
| 70 | 68 | 66 | observed | 0 | 252.7 | 1,204.0 | 264.1 |
| 72 | 70 | 68 | observed | 0 | 345.5 | 1,367.9 | 302.4 |
| 74 | 72 | 70 | observed | 0 | 310.8 | 1,495.0 | 318.7 |
| 75 | 73 | 71 | observed | 0 | 352.7 | 1,299.2 | 451.9 |
| 76 | 74 | 72 | observed | 0 | 322.0 | 1,147.3 | 304.3 |

Each share divides the interval by the decision-to-packet time on that same reply. The denominator changes only when the cohort changes.

| Cohort | Interval | n | p50 ms | p90 ms | p50 share % | p90 share % |
|---|---|---:|---:|---:|---:|---:|
| All observed | Decision to verdict | 26 | 325.3 | 411.2 | 17.4 | 23.4 |
| All observed | Verdict to output phrase | 26 | 1,235.9 | 1,606.8 | 66.0 | 73.3 |
| All observed | Output phrase to packet | 26 | 294.5 | 419.6 | 15.0 | 22.5 |
| Complete question | Decision to verdict | 19 | 327.4 | 411.2 | 17.4 | 23.4 |
| Complete question | Verdict to output phrase | 19 | 1,204.0 | 1,647.2 | 66.4 | 75.0 |
| Complete question | Output phrase to packet | 19 | 302.4 | 451.9 | 15.1 | 22.6 |
| Zero listed calls | Decision to verdict | 24 | 325.3 | 387.9 | 17.4 | 23.4 |
| Zero listed calls | Verdict to output phrase | 24 | 1,235.9 | 1,495.0 | 65.7 | 72.3 |
| Zero listed calls | Output phrase to packet | 24 | 294.5 | 419.6 | 15.1 | 22.5 |
| One or more listed calls | Decision to verdict | 2 | 278.8 | 411.2 | 8.0 | 18.0 |
| One or more listed calls | Verdict to output phrase | 2 | 1,041.9 | 4,403.1 | 67.3 | 85.5 |
| One or more listed calls | Output phrase to packet | 2 | 227.7 | 334.7 | 6.5 | 14.7 |

## Sound-to-sound shares with the verdict observed

Each row uses the same two timed recordings and all six intervals sum to the measured duration on each play.

| Interval | n | p50 ms | p90 ms | p50 share % | p90 share % |
|---|---:|---:|---:|---:|---:|
| Last sound to decision | 2 | 384.7 | 390.9 | 6.8 | 15.3 |
| Decision to verdict | 2 | 361.9 | 411.2 | 7.2 | 14.4 |
| Verdict to output phrase | 2 | 1,392.4 | 4,403.1 | 55.5 | 77.0 |
| Output phrase to packet | 2 | 290.3 | 334.7 | 5.9 | 11.6 |
| Packet to speaker write | 2 | 5.6 | 11.8 | 0.1 | 0.5 |
| Speaker write to heard answer | 2 | 67.4 | 171.0 | 2.7 | 3.0 |
