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

## How much earlier must the first output phrase arrive?

Holding every other interval fixed, an equal saving on every complete question would have to remove at least **944.6 ms** from decision to coordinator output phrase for the detector-to-packet median to reach 1,500 ms. Four of those 18 replies would miss even if the phrase arrived at the instant of the decision. With the played-reference clock the corresponding minimum saving is **1,257.7 ms**. The room's microphone gave complete elapsed sound times on only two replies. Those need individual savings of **1,008.5 and 4,216.5 ms**.

| Clock and cohort | Replies | Current p50 / p90, ms | Minimum uniform saving for p50 ≤1,500 ms | Replies in reach by advancing this phrase alone |
|---|---:|---:|---:|---:|
| Turn decision → packet, complete questions | 19 | 1,850.7 / 2,231.2 | 350.7 ms | 19 |
| Detector silence → packet, complete questions with a matched endpoint | 18 | 2,444.6 / 4,124.4 | 944.6 ms | 14 |
| Played reference last word → packet, same 18 | 18 | 2,757.7 / 4,478.4 | 1,257.7 ms | 14 |
| Room sound → room sound, timed complete questions | 2 | 2,508.5 / 5,716.5 | 1,008.5 ms | 2 |
| Room sound → room sound, verified direct opening | 1 | 5,716.5 / 5,716.5 | 4,216.5 ms | 1 |

Each simulated reduction stops at the decision and moves the downstream boundaries by the same amount. A design reaching only some replies must be evaluated on those specific plays. These figures are required savings under a fixed remainder. They neither establish a real speedup nor estimate Friday’s acoustic p50. Reproduce with `python3 phrase_budget.py S0_PREFIX_JSON S0_OUTPUT_PHRASE_JSON` against the two [retained input files](https://github.com/autonomous-ai/lampOS/tree/44f07e792/lampOS/docs/verification/s0-reply-timeline-9658). [Unrounded results](phrase-budget.json)

## Start chat from the interim already available at ordinary End

The additional switch in this comparison is `LAMP_SECOND_PREPARED=on`, alongside #9216’s called-question switch. On the 22 matched questions, two already started chat before End at the +500 ms setting. For the other 20, a correct interim supplied one millisecond after ordinary End reduced **paired packet latency by 318 ms p50 / 409 ms p90 across all 22**. The room clock and the true availability of Nova’s interim remain unmeasured. No simulated packet reached 1,500 ms.

| Same 22 questions | Packet p50 / p90 | Chats | Faster than called-question alone |
|---|---:|---:|---:|
| Called-question alone, +500 ms early-final case | 2,498 / 3,768 ms | 22 | — |
| Ordinary End also supplies a matching interim on every remaining play | 2,146 / 3,450 ms | 22 | 20 |
| Ordinary End supplies a different question on every remaining play | 2,498 / 3,768 ms | 42 | 0 |

On the 13 cases where both blinded judges accepted the frozen answer, the corresponding packet p50/p90 were **2,591 / 3,160 ms** with called-question alone and **2,146 / 2,796 ms** with matching End interims. Two already had a pre-End chat, and the other 11 benefited. All 22 emitted the same final speech pieces in each arm. The engine requested no speech or tool while STT was still pending in the fixture. A changed question discarded its speculative answer and dispatched the final question afresh.

The replay independently tested matching and changed End words on all 22 profiles with and without the called-question switch. The ordinary-End preparation switch alone sent two chats on all 22, even for matching words. The existing final comparison rejected the prepared round because it lacked the product’s fixed simple-call instruction. With called-question on, the prepared round predicted that instruction and still ran the final comparison. The table selects the already-measured pre-End result on plays 26 and 56, following Nova’s one-offer rule. All other plays use their own End-only replay result. The mock backend supplied the same timing profile to a fallback, so two requests show the extra call count but do not measure congestion or charges. [All End-only pairs](end-interim.json) · [Earlier pre-End results](matched-questions.json)

The earlier causal two-preview base.en run provides a separate check on recognition. At ordinary End, the last completed preview matched the final under the production letter/digit comparison on **21/32** ordinary scripts. Nine differed and two were unavailable. Only **8 of those 21** also preserved the intended question under the published script-meaning check. Among the 36 continuation controls’ last stock turns, 18 matched, 17 differed and one was unavailable. These are local recognizer results. Production Nova’s coverage and the quality of live answers are still open. [Frozen causal previews and method](../causal-transcript-9658/README.md)

To reproduce, run the ignored Rust test `replay_s0_end_interim` with `LAMP_S0_TIMELINE` pointing to the retained s0 prefix JSON. The companion `an_interims_words_are_given_early_at_the_lines_end` test exercises the real Nova websocket reader on the host. Under called-question alone it suppresses the ordinary interim. With both switches an ordinary interim can arrive before the final. A fully settled final needs no private request.

### Friday acoustic sensitivity

There are only two plays where both the ordinary replay packet and the actual acoustic interval can be compared. On play 15 the measured 2,508.5 ms exceeded the ordinary replay’s 2,440 ms by 68.5 ms. On play 43 the corresponding numbers were 5,716.5 and 5,546 ms, a difference of 170.5 ms. These differences include both the input-clock discrepancy and the packet-to-sound interval. The complete-short-answer export recovered zero more plays. [Holder’s repeat and per-play recording bases](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7527362406)

Applying the matching-End saving only to its own timed reply gives **2,151.5 ms for play 15** and **5,307.5 ms for play 43**, conditional on an unchanged remainder. Only play 43 had a verified direct opening. Across the 13 host replies accepted by both judges, applying each observed residual as a constant gives a **2,214.5–2,316.5 ms** p50 sensitivity if every eligible End interim matches, or **2,659.5–2,761.5 ms** if each differs. The median packet times used here are 2,146 and 2,591 ms. Only play 43 is common to the 13 judged passes and the two timed room replies. This extrapolation has no measured coverage on the other 12 judged passes and provides no confidence interval. Friday's measured p50 and p90 require the paired lamp recordings.

## Was a usable interim ready at ordinary End on the same questions?

With a local recognizer running on two new synthetic readings of each of the 22 matched questions, **paired savings were 0 ms p50 and 308 ms p90 for each voice**. The preceding perfect-interim experiment establishes what the engine can save on a match. These readings test how often that condition holds under a measured host decode schedule.

| Host voice, 22 questions each | Interim ready by End | Matched the final | Extra chats on a mismatch | First packet p50 / p90, ms |
|---|---:|---:|---:|---:|
| Ordinary End, no preparation | — | — | 0 | 2,498 / 4,015 |
| Samantha, latest ready interim | 21 | 6 | 15 | 2,498 / 3,753 |
| Daniel, latest ready interim | 15 | 5 | 10 | 2,498 / 3,814 |
| Samantha, also require no later detected speech | 7 | 6 | 1 | 2,498 / 3,753 |
| Daniel, also require no later detected speech | 6 | 4 | 2 | 2,498 / 4,015 |

Each row uses its own play's already measured ordinary-End engine pair. A ready interim that matched the full decode selects the matching arm. A different interim selects the measured discard and retry. A missing interim takes the ordinary path. Both sides use the same frozen answer and assume the same backend speed. The simulation includes no pre-End final offer or provider congestion. No first packet reached 1,500 ms. The stricter rule reduced wasted chats in these recordings, and it lost one useful Daniel interim.

Only 11 Samantha and zero Daniel final decodes reproduced the entire scripted line, including the address, under the production letter-and-digit comparison. These counts include address errors even when the rest of the question was recognizable. In one Daniel recording, “ounces” also changed to “answers.” Five Samantha final decodes both reproduced the whole question and had a frozen answer accepted by both prior judges. Their modeled p50 remained 2,468 ms with either arm. These checks leave the live Nova interim rate and Friday answer quality open.

### Reproduce the host observation

The two local Mac voices rendered the existing scripts into 16 kHz mono files. The host front end applied the original replay's −19 dBFS median speech level, deterministic noise, near-speech floor and production VAD. Each track starts 300 ms before its first positive block for recognition. The last positive block plus that play's observed s0 detector wait defines its synthetic End. Before End, a preview can start after 150 ms of quiet and 500 ms of voiced blocks. At most two attempts run serially, and the second needs another 150 ms of voice. Only a decode that finished before End can be used. Requiring no later speech checks the intervening VAD blocks strictly through End.

The [44 frozen observations](end-readiness.jsonl) retain the synthetic transcripts, waveform and PCM digests, VAD bits, gain, and each decode's submission and completion times. The timing summary uses nearest rank. The first command reproduces it from the observed times. The second checks the original voice assets and repeats the offline recognition using faster-whisper 1.2.1, CTranslate2 4.9.2 and Systran base.en revision 3d3d5dee26484f91867d81cb899cfcf72b96be6c. Decode wall time varies with host load.

```sh
python3.12 -I end_readiness.py end-readiness.jsonl
python3.12 -I repeat_end_readiness.py WORK_DIR --local-model BASE_EN_DIR > repeated.jsonl
python3.12 -I end_readiness.py repeated.jsonl
```

A second offline decode verified all 44 PCM hashes, reproduced all 44 full transcripts and gave the same offer counts, match counts, and packet percentiles for both voices.

## How much can a faster chat route change?

On the 13 frozen answers accepted by both judges, a host-local chat stream reduced median detector-to-packet time from **2,591 ms to 1,530 or 1,538 ms**, depending on play order. All 22 questions produced exactly the same spoken pieces in both orders as in the earlier replay. The first content from the local model arrived in 69 ms at the median across all 22 requests in each order. The first request after model load took 1,961 ms and is included. These are measurements of the Mac model and a host engine replay. The production lamp uses a different service and prompt.

| Ordinary admission, no early chat | Profiles | Packet p50 / p90, ms | Within 1,500 ms |
|---|---:|---:|---:|
| Original s0 timing profile and frozen reply | 22 | 2,498 / 4,015 | 0 |
| Local chat, ascending play order | 22 | 1,553 / 2,966 | 9 |
| Local chat, descending play order | 22 | 1,538 / 2,819 | 10 |
| Original, both judges accepted the frozen answer | 13 | 2,591 / 4,015 | 0 |
| Local chat, same accepted answers, ascending | 13 | 1,530 / 2,966 | 6 |
| Local chat, same accepted answers, descending | 13 | 1,538 / 2,926 | 6 |

The real voice engine retained each play's ordinary admission, STT wait, four-word speech release and calibrated synthesis delay. Only the chat timing and token stream were replaced. Each arm issued exactly one chat and zero tools. Both model runs used a single local llama.cpp server, first in ascending play order, then immediately in descending order. The turn at the reversal repeats; it saw an especially warm prefix. The server received the frozen Gemma model, character, synthetic clock and no tools. Previous judges' results apply only to unchanged spoken pieces. The comparison cannot establish parity between Gemma and the production provider.

### Lower bound from the lamp trace

Subtract the entire provider-reported words-to-first-chat-event duration from each observed interval, holding the rest of that same reply fixed. This is a deliberately optimistic test of a faster chat path. The removed time includes dispatch, and the event may be empty or a tool event. The packet and decision stamps come from the trace; the provider's original line-end timestamp remains unknown.

| Start and end | Complete questions | Observed p50 / p90, ms | If that entire interval vanished, p50 / p90, ms | Within 1,500 ms at that limit |
|---|---:|---:|---:|---:|
| Detector quiet to answer packet | 18 | 2,444.6 / 4,124.4 | 1,362.6 / 2,860.4 | 12 |
| Played reference last word to answer packet | 18 | 2,757.7 / 4,478.4 | 1,745.2 / 3,229.4 | 6 |
| Room sound to room sound | 2 | 2,508.5 / 5,716.5 | 1,426.5 / 4,732.5 | 1 |
| Room sound to room sound with verified direct opening | 1 | 5,716.5 / 5,716.5 | 4,732.5 / 4,732.5 | 0 |

On the played-reference clock, even this limit leaves **245.2 ms** to remove elsewhere at the median. On play 43, the only verified direct opening, its first chat event preceded its first answer packet by **3,752 ms** on the provider clock. Improving the connection to chat alone cannot address that interval. A successful Wednesday connection-reuse probe should therefore be evaluated alongside its measured reply coverage and another cut before translating it into a Friday acoustic expectation.

The [44 real local streams](chat-clock-streams.jsonl) and [engine packet results](chat-clock-replay.json) retain both orders. To reproduce from this directory, run the first command to regenerate the streams on a Mac with the pinned GGUF, or use the frozen streams directly. Set the two paths shown when running the Rust test from the lampOS crate workspace. The last command reads the frozen engine output and the holder ledger and prints all per-clock bounds. Each group uses nearest-rank percentiles.

```sh
python3.12 -I capture_chat_clock.py MODEL.gguf > measured-streams.jsonl
LAMP_S0_TIMELINE=/path/to/s0-prefix.json LAMP_S0_CHAT_CLOCK=/path/to/chat-clock-streams.jsonl \
  cargo test --locked -p lamp-voice --lib replay_s0_measured_chat_clock -- --ignored --nocapture
python3.12 -I chat_clock_report.py /path/to/s0-prefix.json
```

### Fitting the first output phrase and first packet together

On play 43 the earlier host replay produced the first packet at 5,546 ms, within 3 ms of the field trace. It released the first nonempty output phrase at 1,824 ms. The coordinator observed that phrase at **5,214 ms**, 3,390 ms later. Only **334.693 ms** elapsed from the observed phrase to the first packet. The earlier replay therefore overestimated how much a faster speech synthesizer could save on this play. A turn-end decision starts the field intervals. For the detector-clock comparison below we add the play’s detector quiet period to each interval.

The revised host replay matches the observed phrase to the nearest millisecond and the first packet within 1 ms on **20 of 22** eligible questions. Play 4 lacked a session. Play 59’s phrase arrived 35 ms earlier than the frozen stream could reproduce. Both excluded answers had passed the earlier two-judge check. The older packet-only fit had median absolute packet error of 5 ms across the 20, while its first phrase arrived early by 140 ms at p50 and 358 ms at p90.

| Scenario on the same 20 questions | Detector to packet p50 / p90, ms | Played last word to packet p50 / p90, ms | Within 1,500 ms on played clock |
|---|---:|---:|---:|
| Field timestamps | 2,475 / 4,022 | 2,761 / 4,181 | 0/20 |
| Local chat, fitted wait retained, ascending | 1,533 / 2,969 | 1,843 / 3,338 | 4/20 |
| Local chat, fitted wait retained, descending | 1,449 / 2,823 | 1,808 / 3,135 | 3/20 |
| Local chat, fitted wait removed, ascending | 1,252 / 2,727 | 1,575 / 3,080 | 9/20 |
| Local chat, fitted wait removed, descending | 1,215 / 2,693 | 1,442 / 2,933 | 10/20 |

To reproduce the two field timestamps, the replay retains the provider’s first event and inserts the unresolved wait before releasing later deltas. Its placement lets us test sensitivity to a faster chat stream. The field records do not establish the cause of that wait. With the original chat stream, removing only that wait yields detector-to-packet p50/p90 of 2,175/3,763 ms, with 0/20 at goal. On play 43 local chat gives 4,642 or 4,623 ms to the packet when the 3,390 ms wait is retained and 1,252 or 1,233 ms when removed.

Both orders preserve the spoken pieces on all fitted answers. Eleven had previously passed both judges. In that subset, the played-reference p50/p90 with local chat and the wait retained is 1,789/3,338 ms ascending and 1,793/3,298 ms descending. Removing the wait gives 1,460/2,099 and 1,441/2,107 ms. These alternatives end at an engine packet. The room measurements remain 2,508.5 and 5,716.5 ms, with only the latter verified as a direct opening.

The [per-play measurements](phrase-clock-fit.jsonl) retain both orders, exclusions and all four host scenarios. To regenerate them, use the frozen streams and the two holder reports from the [s0 timeline at 55df73bda3](https://github.com/autonomous-ai/lampOS/tree/55df73bda3a6c67e83286f637c487b6ed640438e/lampOS/docs/verification/s0-reply-timeline-9658). From the Rust workspace set the three paths and run the ignored test. Each result line begins with `PHRASE_CLOCK `. The Python command summarizes the checked-in rows from this directory.

```sh
LAMP_S0_TIMELINE=/path/to/s0-prefix.json LAMP_S0_OUTPUT_PHRASE=/path/to/s0-output-phrase.json \
  LAMP_S0_CHAT_CLOCK=/path/to/chat-clock-streams.jsonl \
  cargo test --locked -p lamp-voice --lib replay_s0_measured_chat_clock -- --ignored --nocapture
python3.12 -I phrase_fit_report.py phrase-clock-fit.jsonl
```

### How much of play 43 elapsed after the provider’s first event?

At least **3,418.1 ms** elapsed between the second provider reading its first round-one event and the coordinator seeing the first output phrase on play 43. That lower bound comes directly from event ordering on the shipped build. It does not assume the provider and the coordinator stamped the same packet simultaneously. The one listed tool call on this play has no separate duration. [Holder’s verdict and exchange evidence](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7529027194)

On build 18572 the spoken path records final STT before calling the answered-verdict publisher. The worker samples the verdict clock at that callback. The first event read in round one and final STT both use elapsed milliseconds from the same provider clock origin. Taking their difference eliminates the unknown origin. Consequently the first event can follow the verdict by at most the recorded words-to-event interval plus rounding. Any longer verdict-to-phrase span contains time after the first event. [Final STT](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider.rs#L11566) · [Answered verdict](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider.rs#L13464) · [Verdict clock](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider/worker.rs#L7186) · [Elapsed clock](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider.rs#L16732) · [First event](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/voice/src/second_provider.rs#L23404)

In microseconds, compute `max(0, verdict_to_phrase_us - 1000*(chat_first_ms - words_ms) - 1001)` per matched request. The 1,001 µs allowance covers millisecond truncation in the two provider offsets (their difference has less than 1 ms error) and microsecond truncation of the absolute stamps (less than 1 µs). On play 43 the inputs are 4,403,142 µs and 984 ms. Play 15 gives at least 309.4 ms. These are lower bounds on elapsed time and give no estimate of how much a change can save.

| Matched s0 cohort | Positive bounds | Lower bound p50 / p90, ms |
|---|---:|---:|
| All 26 observed verdicts | 25/26 | 142.9 / 390.9 |
| Exchanges listing zero calls | 23/24 | 132.8 / 309.4 |
| Complete questions | 19/19 | 167.4 / 425.2 |

The [numeric source files](https://github.com/autonomous-ai/lampOS/tree/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658) join by play, request and verdict sequence. Use the observed rows of `s0-verdict-stage.json` having a bound exchange and read the offsets in `s0-prefix.json`. Rank the same-reply bounds using nearest rank. Play 55 gives a zero bound, so its post-event time remains unconstrained by this comparison.

### What happens when the chat model receives recognized speech?

The earlier local chat comparison supplied the planned question to the model. This run supplied the **actual base.en final transcript** from each of the two synthetic readings of all 22 questions. The local Gemma model generated a fresh stream for the script and each voice. Input order rotated within each play, and the second pass reversed the entire sequence. The Rust voice engine received each corresponding transcript and stream, preserved ordinary End, and issued one chat with no tools on every trial. The comparison holds admission fixed at these previously answered question profiles.

Claude and Codex independently scored the 37 distinct combinations of intended question and emitted speech among the 132 trials. Each judge received randomized anonymous items and the fixed desk context. They saw the original question and the engine’s spoken pieces. They could not see which input produced them, their timings or the other judge’s ratings. A full pass required a correct, grounded and sufficient answer, including an honest clarification where appropriate. They separately graded the first spoken piece for a direct opening. Both orders gave the same quality counts.

| Input to local chat | Full answer passed both judges | Full pass and direct opening by both | Identical speech pieces to script arm |
|---|---:|---:|---:|
| Intended script | 13/22 | 7/22 | 22/22 |
| Samantha, recognized final | 12/22 | 7/22 | 14/22 |
| Daniel, recognized final | 12/22 | 6/22 | 12/22 |

On play 43, the script asked how many ounces are in a pound and the script arm answered 16. Samantha’s transcript retained the units but changed the opening to “Highlamp.” Its generated answer was 13. Daniel’s transcript changed “ounces” to “answers” and its reply said ten. Both judges rejected both recognized-input answers in both orders. This documents a failure in the synthetic recognition and generation chain. The lamp’s recorded answer content on play 43 was unavailable for comparison.

| Input and finalization delay | Played last word to packet p50 / p90, ascending | Same, descending | Both-judge pass and ≤1,500 ms, ascending / descending |
|---|---:|---:|---:|
| Intended script, s0 STT duration | 1,841 / 3,291 ms | 1,794 / 3,142 ms | 3/20 · 3/20 |
| Samantha transcript, s0 STT duration | 1,790 / 3,137 ms | 1,818 / 3,114 ms | 3/20 · 3/20 |
| Daniel transcript, s0 STT duration | 1,807 / 3,113 ms | 1,813 / 3,144 ms | 3/20 · 3/20 |
| Samantha transcript, measured local STT decode duration | 2,051 / 3,308 ms | 2,056 / 3,309 ms | 0/20 · 0/20 |
| Daniel transcript, measured local STT decode duration | 2,031 / 3,310 ms | 2,050 / 3,322 ms | 0/20 · 0/20 |

All p50/p90 values use the same 20 calibrated plays per arm and order. Plays 4 and 59 remain in the quality denominator of 22. Their field phrase clocks could not be fitted. With the field STT duration, exactly one reply per arm and order met the packet threshold and had both a full pass and a direct opening from both judges. With the local decode duration, all 20 missed the packet threshold in every recognized-input arm. On the ten timed cases that passed in both the script and recognized arms, the paired median change from substituting recognized words was between −10 and +1 ms across the four comparisons. A median on just the accepted cases would conceal play 43 leaving that group.

The model ran on a Mac, with a fixed clock, no tools and the pinned lamp character. The engine replay combines these streams with the existing per-play detector duration, fitted pre-phrase wait and fitted speech delay. For the local STT rows it substitutes the independently measured duration of decoding the full synthetic utterance at End. The clocks end at the first provider audio packet. The blinded judges assessed text. The result supplies no new acoustic measurements or grounds to choose this host-local recognizer/model combination for Friday.

The [model streams](recognized-streams.jsonl), [engine outputs](recognized-engine.jsonl) and [two independent ratings](recognized-quality.json) retain all cases. To generate fresh streams, run the first command from this directory with the frozen model. To reproduce the engine rows from checked-in inputs, run the Rust command from the lampOS workspace with the [exact reviewed timeline](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-prefix.json). The timing of new model requests can change with machine load.

```sh
python3.12 -I capture_chat_clock.py --recognized MODEL.gguf > new-streams.jsonl
LAMP_S0_RECOGNIZED_STREAMS=/path/to/recognized-streams.jsonl LAMP_S0_TIMELINE=/path/to/s0-prefix.json \
  cargo test --locked -p lamp-voice --lib replay_recognized_questions -- --ignored --nocapture
python3.12 -I recognized_report.py
```

### Can a late recognition result start chat while the final is pending?

On the host, waiting for a preview that covered the last detected speech improved the packet median. Its fastest median was **1,768 ms**. Against the existing option to use the latest preview available at ordinary End, the paired median saving was **0 ms for Samantha and 192–194 ms for Daniel** with local final decoding. These paired values compare the same 20 plays. The change in the group median can be larger when different plays occupy the middle rank.

| Synthetic voice and finalization clock | Existing End preview, packet p50 / p90 (ms) | Covered preview, packet p50 / p90 (ms) | Replies within 1,500 ms with both judges passing the full answer | Of those, direct opening |
|---|---:|---:|---:|---:|
| Samantha, local decode | 2,051 / 3,152 · 2,056 / 3,152 | 1,875 / 3,152 · 1,895 / 3,152 | 2/20 · 2/20 | 0 · 0 |
| Daniel, local decode | 2,031 / 3,159 · 2,050 / 3,159 | 1,768 / 3,263 · 1,773 / 3,263 | 3/20 · 3/20 | 1 · 1 |
| Samantha, s0 finalization delay | 1,790 / 2,981 · 1,818 / 2,981 | 1,780 / 2,981 · 1,795 / 2,981 | 3/20 · 3/20 | 1 · 1 |
| Daniel, s0 finalization delay | 1,807 / 2,981 · 1,813 / 2,981 | 1,768 / 3,113 · 1,773 / 3,113 | 4/20 · 4/20 | 2 · 2 |

Values on either side of the dot correspond to the ascending and descending model-request orders. The clock runs from the played question’s last word to the first provider audio packet. Both arms retain the original endpoint, the fitted delay after the first model delta and the fitted synthesis wait. Two of the 22 plays lack a calibrated phrase clock and contribute only to quality and chat counts.

At ordinary End both arms can see the detector’s history. The existing arm offers the latest nonempty preview already available. The candidate offers the latest ready preview whose submitted audio covered the last detected speech. If none qualifies, it accepts the first such preview to arrive while finalization is pending. Each arm offers at most once. The engine can start a private chat and apply its existing admission and final-text comparison. All 352 paired engine cases checked the first packet against finalization. For every provisional dispatch the harness also checked for speech synthesis and tool calls before final. Every discarded preview produced the ordinary final answer pieces.

Across 22 questions, the local-decode candidate reused a private chat on 14 Samantha and 18 Daniel plays, compared with 6 and 5 at End. Extra chats for those 22 fell from 15 to 7 and 10 to 3 respectively. Samantha’s speech pieces changed on plays 35 and 75 and Daniel’s on 39, 40 and 43, compared with their ordinary final answers. Each accepted transcript on those five differed from its final as a string. On play 43 the alternative still gave the wrong number of ounces in a pound. Both judges passed 12/22 full answers in every arm and order. No individual question gained or lost a full pass. A separate arithmetic sensitivity credits only exact-string reuse and otherwise charges the ordinary packet. Local-clock p50 then reaches 1,942–1,951 ms for Samantha and 1,794–1,804 ms for Daniel.

The [150 generated streams](late-interim-streams.jsonl) cover both run orders for all 75 nonempty synthetic previews. The [352 engine rows](late-interim-engine.jsonl) include both clocks and both preview policies. Claude and Codex independently graded the four previously unseen request and spoken-answer combinations in randomized, blinded order. Existing ratings apply only to byte-identical combinations. [Four additional ratings](late-interim-quality.json) · [Original ratings](recognized-quality.json)

The local preview and final recognition durations came from separate decodes. The replay does not charge simultaneous decode contention or a canceled cloud request occupying a provider slot. The s0 finalization variant supplies the field’s delay while retaining the synthetic host previews. The timing and frequency of equivalent Nova previews on the lamp, the quality of speech in the room and the acoustic saving remain unmeasured. These results do not qualify a production switch for Friday.

To reproduce, use the reviewed s0 timeline from the preceding section. The first command generates new local timings. The Rust command replays the frozen timings from the lampOS workspace.

```sh
python3.12 -I capture_chat_clock.py --previews MODEL.gguf > new-preview-streams.jsonl
LAMP_S0_PREVIEW_STREAMS="$PWD/docs/verification/s0-provider-replay-9658/late-interim-streams.jsonl" \
  LAMP_S0_TIMELINE=/path/to/s0-prefix.json \
  cargo test --locked -p lamp-voice --lib replay_late_interims -- --ignored --nocapture
python3.12 -I docs/verification/s0-provider-replay-9658/late_interim_report.py
```

### Do the preview gains survive a fixed local recognition budget?

The preceding replay used independently timed two-thread decodes for the preview and final. This comparison runs the actual frozen audio through one two-thread final versus a competing one-thread preview and one-thread final. If the preview worker finishes by End, the final gets both threads. The worker skips a scheduled preview if the previous decode is still running. Both arms decode the full final audio and measure its completion from the same ordinary End. The private chat can run while final recognition is outstanding. The engine releases audio only after final admission.

The test used 22 synthetic questions in each of two voices, two request orders and a second complete collection. The three decoder workers warmed up before each collection. Adjacent control and candidate trials alternated order, then the entire case order reversed. Both arms saw the original validated PCM and the same scheduled opportunities to submit previews. A new decode that changes a transcript requires a new chat stream and rating before inclusion. The replay matched every final and surviving preview to its frozen input text. The two recognition threads are a CTranslate2 allocation on a shared Mac. The model did not run on the lamp.

| Collection | Voice | Order | Ordinary packet (ms) | Shared packet (ms) | Paired packet change (ms) |
|---|---|---|---:|---:|---:|
| First | Samantha | ascending | 2,071 / 3,316 | 2,220 / 3,161 | 99 / 370 |
| First | Samantha | descending | 2,052 / 3,302 | 2,216 / 3,158 | 109 / 362 |
| First | Daniel | ascending | 2,052 / 3,442 | 2,162 / 3,278 | 67 / 169 |
| First | Daniel | descending | 2,049 / 3,328 | 2,134 / 3,270 | 108 / 173 |
| Repeat | Samantha | ascending | 2,050 / 3,320 | 2,225 / 3,196 | 101 / 363 |
| Repeat | Samantha | descending | 2,054 / 3,314 | 2,221 / 3,171 | 104 / 358 |
| Repeat | Daniel | ascending | 2,025 / 3,310 | 2,091 / 3,278 | 88 / 175 |
| Repeat | Daniel | descending | 2,050 / 3,318 | 2,117 / 3,277 | 87 / 155 |

Each cell reports p50 / p90 in milliseconds using nearest rank and the same 20 calibrated plays. Positive paired changes mean the candidate took longer on the same questions. Two additional questions per voice contributed to the recognition and quality counts. The first collection overlapped local compilation. The second ran after that build and lint finished. Other activity on the shared host remained possible in both.

Sharing the two threads **added 87–104 ms at the paired packet median on the repeat**. Final recognition overlapped a preview on 15/22 Samantha cases and 14/22 Daniel cases in each order. That added 342–349 ms to the paired median time to final words across the four repeat groups. A subset of private chats hid some of this time. The p90 packet time improved in each group, but the candidate missed 1,500 ms on every timed case in both collections. The same 12/22 full answers passed both judges in every group. Each emitted request and reply exactly matched an already rated pair. The Friday decision should give this fixed-budget local path zero saving. Nova’s server-side scheduling remains unmeasured.

[First recognition run](concurrent-stt.jsonl) · [Repeat](concurrent-stt-repeat.jsonl) · [First engine replay](concurrent-engine.jsonl) · [Repeat replay](concurrent-engine-repeat.jsonl). Regeneration requires the original synthetic WAVs or the matching macOS voices, the local pinned base.en model and the same recognition environment as the earlier experiment. From this directory, run the first and last two commands. Run the Rust command from the lampOS workspace, specifying the first or repeat recognition ledger.

```sh
OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1 VECLIB_MAXIMUM_THREADS=1 \
  python3.12 concurrent_recognition.py WORK_DIR BASE_EN_DIR > new-concurrent-stt.jsonl
LAMP_S0_TIMELINE=/path/to/s0-prefix.json \
  LAMP_S0_PREVIEW_STREAMS="$PWD/docs/verification/s0-provider-replay-9658/late-interim-streams.jsonl" \
  LAMP_S0_CONCURRENT_STT="$PWD/docs/verification/s0-provider-replay-9658/concurrent-stt.jsonl" \
  cargo test --locked -p lamp-voice --lib replay_late_interims -- --ignored --nocapture
python3.12 concurrent_report.py
python3.12 concurrent_report.py --repeat
```

### How much did token delivery after first text contribute on the host?

Doubling the local model’s token delivery rate after its first nonblank text saved **16–17 ms at paired p50**. Removing all recorded inter-token delays saved **31–33 ms at paired p50** and **58–63 ms at paired p90**. On the lamp, the broader verdict-to-first-phrase interval took 1,236 ms at p50. The lamp’s own token cadence is still unknown.

Each comparison used both synthetic voices in both playback orders. The table shows the range of nearest-rank p50 and p90 values across the four groups. Each group had 20 calibrated plays out of 22. The clock starts at the played reference’s last word and ends at the first provider audio packet.

| Token delivery after first text | p50 with s0 STT duration | p90 with s0 STT duration | p50 with local STT duration | p90 with local STT duration |
|---|---:|---:|---:|---:|
| Recorded intervals | 1,790–1,818 ms | 3,113–3,144 ms | 2,031–2,056 ms | 3,308–3,322 ms |
| Twice as fast | 1,774–1,808 ms | 3,098–3,126 ms | 2,014–2,039 ms | 3,290–3,304 ms |
| Recorded intervals removed | 1,758–1,798 ms | 3,083–3,108 ms | 1,997–2,023 ms | 3,274–3,286 ms |

The engine replay held the first nonblank text arrival, final STT, fitted post-first-delta wait, speech release rules and synthesis delay fixed within each pair. The two faster arms changed only the timestamps of subsequent local model deltas. Each arm reproduced every emitted phrase, including its boundaries, and the same chat count for all 132 script and recognized-input streams. The original 12/22 recognized answers per group retained both judges’ pass. With the recorded s0 STT duration, removing token delays gave 5/20 packets within 1,500 ms per group, including four full passes and two direct full passes. With the local STT duration, none reached 1,500 ms. The measurement gives no acoustic credit for faster token delivery.

Run the following from this directory with Python 3.12 and Cargo. The replay verifies the SHA-256 of the [holder ledger](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-prefix.json) and requires the recorded arm to reproduce the frozen engine output before it compares the accelerated streams.

```sh
python3.12 token_rate.py /path/to/s0-prefix.json
```
