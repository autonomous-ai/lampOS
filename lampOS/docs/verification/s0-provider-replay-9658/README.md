# Host replay of observed s0 provider timings

On 22 answered questions with an eligible detector-clock profile, the simulated baseline packet arrived at **2,498 / 4,015 ms p50/p90**. Supplying a correct full question at +500 ms for every clip saved **0 ms at paired median**. Assuming that every final transcript was already confirmed at the ordinary End saved 323 ms at paired median. Both ideal improvements together still produced **0/22 packets within 1,500 ms**.

| Same 22 questions | Packet p50 / p90 | Paired saving p50 / p90 |
|---|---:|---:|
| Baseline | 2,498 / 4,015 ms | — |
| Prepared chat, transcript ready at +500 ms | 2,440 / 2,858 ms | 0 / 1,095 ms |
| Fully confirmed STT at ordinary End | 2,145 / 3,752 ms | 323 / 410 ms |
| Both, transcript ready at +500 ms | 2,131 / 2,467 ms | 365 / 1,414 ms |

The baseline uses the same synthetic direct question on each reply’s actual s0 timing profile. Times start at last detector speech and stop at the first provider packet. The +500 and +1,000 ms arrival cases assume a correct early transcript on every eligible turn. A reusable final is also conditional. Production coverage is measured separately. The 31 answered ledger rows include two non-calls. Five rows lacked a detector wait, one had a cue, and play 55’s 3,299 ms final-words-to-event interval exceeded the fixture’s three-second chat deadline. That span includes dispatch and processing before first content. The field reply remains in the numeric source. The host run emits a reason on that row and completes the remaining profiles. [Per-play replay, both arrival times and exclusions](replay.json) · [Holder’s source](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7525963784)

### Which interval could move the median?

On 23 answered question plays with a unique detector silence and cue-free provider offsets, the detector-plus-provider proxy was **2,591 / 4,121 ms p50/p90** to the first packet. Each counterfactual removes one interval on the same reply. It assumes the provider line end coincides with the measured detector decision. Coverage excludes six of the 29 answered questions. The nine backend profiles used in older planning figures are separate.

| Interval removed in full | Interval p50 / p90 | Remaining packet time p50 / p90 | At or below 1,500 ms |
|---|---:|---:|---:|
| Detector silence before decision | 400 / 2,000 ms | 1,979 / 2,760 ms | 0/23 |
| Provider line end to final words | 324 / 421 ms | 2,150 / 3,813 ms | 0/23 |
| Final words to first stream event | 992 / 1,407 ms | 1,485 / 2,803 ms | 12/23 |
| First stream event to provider audio | 474 / 762 ms | 1,873 / 3,616 ms | 2/23 |

Of these hypothetical full removals, only eliminating the entire words-to-first-event interval reaches the packet target at the median. Even then it leaves 15 ms between the median packet and the 1,500 ms acoustic goal. Dispatch, queueing and model time share that interval. Each needs its own measured cut. The single verified room reply took 176.6 ms from its packet to its audible onset. A Friday acoustic forecast needs additional measured room replies.

From the lampOS crate workspace, set LAMP_S0_TIMELINE to the original joined JSON and run the ignored test `replay_joined_s0_detector_profiles`. The separate `replay_joined_s0_desk_profiles` test uses room-qualified origins when the room export is present.

## Match each question to its own backend profile

The stock preparation switch left first-packet p50 at **2,498 ms** on the 22 comparable question plays. It brought p90 from **4,015 to 3,768 ms**. The median paired saving was zero. This run used each play’s frozen question, generated answer stream and observed backend timings. It granted a perfect early transcript only when the stock called-question text check accepted that wording. Fifteen of 37 scheduled scripts passed that check, including nine of the 22 comparable replies. Only two of those nine still had an open turn when the early words arrived.

| Assumed correct transcript ready after last detector speech | Pairs | Chats begun before End | Packet p50 / p90 | Paired saving p50 / p90 | Within 1,500 ms |
|---|---:|---:|---:|---:|---:|
| Ordinary End, no preparation | 22 | 0 | 2,498 / 4,015 ms | — | 0 |
| 500 ms | 22 | 2 | 2,498 / 3,768 ms | 0 / 0 ms | 0 |
| 1,000 ms | 22 | 2 | 2,498 / 3,768 ms | 0 / 0 ms | 0 |

Plays 26 and 56 both asked the time. An eligible final at +500 ms saved 1,014 and 1,413 ms, respectively. At +1,000 ms the savings were 1,014 and 1,263 ms. The remaining 20 timings were unchanged. Both arms emitted identical phrases on every pair, used the same number of chat and speech requests, and made zero tool calls. Eight scheduled questions received no answered verdict, five had no unique detector wait, one had a cue, and one exceeded the fixture’s chat deadline. Confirmed early words and packet timing on the host remain conditional. The lamp’s Friday result requires a room-qualified answer. [All 37 play outcomes](matched-questions.json)

All 22 generated replies reproduced the exact speech pieces in the earlier blinded two-judge study. Both judges accepted 13, including the two time questions, which each answered “Six thirty-five” in the frozen 06:35 scenario. On those 13, ordinary packet p50/p90 were **2,591 / 4,015 ms**, and both early arrival settings gave **2,591 / 3,160 ms**. These judgments concern the frozen generated replies. The live provider’s answer quality remains unmeasured. [Per-play judgments](../first-phrase-9658/quality.json)

Run the ignored Rust test `replay_s0_matching_question_and_gate` from the crate workspace with `LAMP_S0_TIMELINE` pointing to the retained prefix JSON. The test pairs each ordinary question from the frozen first-phrase corpus with its own play number. It calibrates a common speech delay after subtracting the ordinary first-piece assembly time, checks the stock text gate, and runs ordinary and conditional preparation with the same generated answer in both arms.
