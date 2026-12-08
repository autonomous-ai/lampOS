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
