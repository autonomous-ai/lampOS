# Private chat during a recognition pause

On the paired host replay with the s0 service timings, starting a private chat from a provisional transcript during the existing coordinator pause saved **535–575 ms at p50** from final words to first admitted chat text. Candidate stage p50 was **357 ms**. With both services timed from local model runs the same change saved **52–56 ms** at paired p50. The replay measures this stage only.

Enable `LAMP_SECOND_PAUSE_CHAT=on` together with `LAMP_SECOND_EARLY_FINALIZE=on` and `LAMP_SECOND_PREPARED=on` for this trial. Removing the first setting restores the previous pause behavior. It is off by default. It affects Nova request streams with an early-word consumer and bounds new provisional requests to two per turn. Ordinary confirmation, normal End processing and fallback can add requests. A chat started by the new pause event is eligible only after admission and an exact final user text, conversation and notes comparison. The same exact words guard a remembered note. Revocation discards the buffered work.

The comparison branch also supports `LAMP_SECOND_PAUSE_CHAT=end` with `LAMP_SECOND_PREPARED=on`. It sends a provisional request at ordinary End only if Nova still has interim words and awaits its final. An earlier pause can still ask Nova for recognition confirmation when early finalize is enabled. In `end` mode a confirmed pause starts no chat. If final words are already settled at End the normal final path runs. An interim chat uses the same exact words, full prompt and note checks as `on`. Flux keeps its existing behavior.

On the last detector turn in the overlapping 70 finished and 146 all-human cohorts, the local End snapshot matched on 50/70 and 123/146. A guess retained from the pause matched on 1/70 and 7/146. This tests local recognition opportunities. Actual Nova must supply the interim at that time. The table's “End with fixed call note” row is the host control for this setting. Repeating the field schedule with this branch's native End event gave 323–328 ms paired p50 and 388–419 ms p90 with 23–24 requests per 22 answers. Both judges' grades and all emitted pieces matched the ordinary arm. [Human replay and coverage](https://github.com/autonomous-ai/lampOS/blob/6514681b2/lampOS/docs/verification/pause-chat-9658/README.md#preview-survival-on-the-frozen-human-recordings)

Durations are in milliseconds. Each table cell is the range across two voices and two orders. Each group contains the same 22 matched questions. Percentiles use nearest rank. Paired savings are computed on individual questions before ranking.

| Service clock | Arm | Ordinary p50 | Arm p50 | Arm p90 | Paired saving p50 | Paired saving p90 | Chat requests per 22 |
|---|---|---:|---:|---:|---:|---:|---:|
| s0 final and chat | Existing End preparation | 988–991 | 988–991 | 1,357–1,358 | 0 | 1–2 | 44 |
| s0 final and chat | End with fixed call note | 988–991 | 627–662 | 1,090–1,100 | 323–329 | 387–417 | 23–24 |
| s0 final and chat | Pause candidate | 988–991 | 357 | 988–1,099 | 535–575 | 1,220–1,295 | 41–44 |
| Local final, s0 chat | Existing End preparation | 988–990 | 988–990 | 1,357–1,358 | 0 | 1–2 | 44 |
| Local final, s0 chat | End with fixed call note | 988–990 | 973–975 | 1,340–1,350 | 16–18 | 22–27 | 23–24 |
| Local final, s0 chat | Pause candidate | 988–990 | 716–734 | 1,097–1,226 | 254–257 | 954–983 | 41–44 |
| Local final and chat | Existing End preparation | 58–60 | 58–62 | 74–80 | 0 | 1–3 | 44 |
| Local final and chat | End with fixed call note | 58–60 | 40–46 | 56–66 | 15–18 | 24–28 | 23–24 |
| Local final and chat | Pause candidate | 58–60 | 2–3 | 52–80 | 52–56 | 60–74 | 41–44 |

The ordinary arm made 22 chat requests per group. For Samantha, both judges passed 10/22 answers, including 3 with a direct opening. For Daniel they passed 12/22, including 3 with a direct opening. The arms agreed on every request selected for the final answer and every spoken piece. Preserving these answers also preserved their errors.

## Implication for Friday

Holding all the other s0 intervals fixed, subtract each play’s *own* field-profile stage saving from its played-reference last-word to first-packet time. On the 18 complete, cue-free questions with the needed reference mark, the resulting first-packet p50 is **2,217–2,297 ms**, with **0/18** within 1,500 ms in each group. The projection uses the detector decision as the provider line end. Network and room behavior can change on the lamp.

The two measured room replies were 2,508.5 ms (play 15, continuous prefix) and 5,716.5 ms (play 43, full window and direct opening). Subtracting the synthetic reading’s same-play saving gives 1,903.5–1,908.5 ms and 5,171.5–5,716.5 ms respectively. Only two of 31 answered rows have both acoustic marks. Friday still needs an instrumented sound-to-sound measurement.

## What the host measured

Each of 22 previously answered s0 questions had two synthetic recordings, made with the Samantha and Daniel voices. Vosk 0.3.44 with the general US English small model consumed 50 ms of PCM at a time. Each provisional callback includes measured compute time. The simulator used only callbacks available before ordinary End. It replayed the coordinator’s existing rule of 150 ms of quiet after 300 ms of speech and the STT worker’s withdrawal on a 10 ms block above 32.8 RMS. It allowed two provisional requests per turn. In a repeat from the waveforms all 44 final transcripts and all 44 End snapshots matched. The offer and withdrawal sequence matched on 43/44. One Daniel reading changed with host scheduling.

The commercial STT service and the production relay were not contacted. The host test injected the synthetic recognition events into the normal Rust voice engine, replayed each turn’s service waits using real monotonic time, and read final-words and first-event timestamps from its ordinary stage report. All chat replies in this experiment consisted of text and ended with a normal stop. The field profile uses the s0 finalization and first-event waits measured on each respective play. The local profile uses Vosk finalization time and the local model’s measured time to first nonblank text. The mixed profile keeps local finalization and restores the field chat wait.

The ordinary arm waited for the final words. The End arm supplied the most recent observed text at ordinary End under the existing prepared-chat behavior. The fixed-note End control supplied the same snapshot with the strict text and note comparison used by the candidate. It isolates the benefit of correcting the prompt separately from starting earlier. These two controls assume that the streaming service makes the latest snapshot available as an interim at End. Production Nova may confirm a pause before End, or may have different interim words and timing. This replay does not establish how often either happens.

For each utterance Gemma generated replies from the recognizer’s actual final text in forward and reverse play order, using the pinned lamp character, a fixed desk context and no tools. The engine streamed those content deltas without additional spacing after the first event. The primary clock stops at that first event. A discarded private prompt received a sentinel answer, which would fail the spoken-output comparison if it escaped. The engine checked the complete selected message list and emitted speech against the ordinary arm and observed zero tool calls.

Claude and Codex independently rated the intended question and the actual spoken pieces in anonymous, independently shuffled packets. Both judges saw the same fixed desk context. They graded the full answer and whether its first spoken piece opened directly. The per-turn report looks up a judgment only when the question, spoken words and piece boundaries match. The two synthesis fixtures trim whitespace at piece boundaries differently. Their words and boundaries agree after trimming. Repeated orderings are paired observations of the same questions.

This experiment holds admission fixed at previously answered plays. The production change starts work only when a prepared-chat listener receives the existing explicit pause, with ordinary admission still controlling speech and tools. Acoustic end-to-end latency, unaddressed desk traffic, actual Nova partials, request charges and the effect of competing real requests remain for the instrumented lamp comparison. A mismatch or a conversation change can require an additional chat request.

## Reproduce

From the lampOS Cargo workspace, set `HOLDER` to the pinned [s0 ledger](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-prefix.json). The input builder verifies its SHA-256. These commands generate three schedules, run the real engine against scripted services and check all paired outputs against the [two independent judgments](quality.json). The [frozen row results](results.jsonl) can also be summarized with `python3.12 "$D/report.py"`.

```sh
D=docs/verification/pause-chat-9658
WORK=$(mktemp -d)
for clock in field local field-chat-only; do
  python3.12 "$D/replay.py" "$HOLDER" "$clock" > "$WORK/$clock.jsonl" || exit 1
  LAMP_PAUSE_REPLAY="$WORK/$clock.jsonl" cargo test --locked -p lamp-voice --lib \
    paired_pause_chat_host_replay -- --ignored --nocapture > "$WORK/$clock.log" 2>&1 || exit 1
done
python3.12 "$D/report.py" --logs "$WORK/field.log" "$WORK/local.log" "$WORK/field-chat-only.log"
```

The checked-in [speech events](speech.jsonl) and [chat streams](replies.jsonl) are synthetic. To collect new speech events use `capture_speech.py FIXTURE_DIR WAV_DIR VOSK_MODEL_DIR` with NumPy and Vosk installed locally. The [fixture directory](https://github.com/autonomous-ai/lampOS/tree/85282cd13a29fa92dffa0c6a9555e96632e8f45a/lampOS/docs/verification/s0-provider-replay-9658) contains the reference PCM hashes, VAD and regeneration helper. The general English model is `vosk-model-small-en-us-0.15`, archive SHA-256 `30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498`. The [frozen chat setup](https://github.com/autonomous-ai/lampOS/blob/85282cd13a29fa92dffa0c6a9555e96632e8f45a/lampOS/docs/verification/s0-provider-replay-9658/capture_chat_clock.py) pins the local model and character. Recognition and model generation are host validation tools.

## End-only preparation with Friday’s provider clocks

This host tree combines the two exact reviewed heads, #9918 `54ce6e759` and #9914 `bbc7b4b99`. Git merged them without conflicts (tree `703f506ee2a90f1b84b0475b864bd2b94b1ad4a4` before adding test controls). The Nova transport’s 54 native tests passed on the combined tree.

The additional engine control uses the fixed simple-call prompt and submits End before delivering the native End-only interim event from a fixture. The engine uses the production HTTP client over loopback. The test holds finalization until the private chat has received its text, then supplies either matching or corrected words. Ordinary finalization, disabled clocks and a retried selected request run alongside those two cases. Every case speaks the same answer.

The archive’s clock reader received each engine sample with its actual decision-call and observation timestamps, a fixture session/request envelope and an answered-room ledger with synthetic identities. On the matched request, the selected text arrived before finalization and all post-final chat waits were zero. On correction, the selected POST followed finalization and its non-overlapping intervals reconciled to the final-to-text wait. A retry retained the STT mark and two-post count, while the disabled case had no clock map. All six stage-clock controls and all five reader outcomes passed on the initial sampled run and five repeats. These checks exercise selection and reporting on host loopback. The build, service timing and room result on Friday still need verification. [One numeric sample](end-clock-sample.jsonl)

From the composed Cargo workspace, set READER to `analysis/clocks/read_clocks.py` from the [sealed analysis archive](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7534459218).

```sh
cargo test --locked --offline -j 1 -p lamp-voice --lib stage_clocks -- --test-threads=1 --nocapture > sample.log 2>&1
python3.12 -I docs/verification/pause-chat-9658/check_end_clock_samples.py "$READER" sample.log
```

## Paced first packet with End-only and the ordinary prepared control

Both arms use prepared chat, the fixed simple-call instruction and the provider-stage instrumentation on the combined host tree. The control receives the ordinary interim event. The candidate receives the End-only interim at the same ordinary End. The host schedules the measured local token intervals and the available play-specific s0 phrase-to-provider-packet waits. The replay covered 21 questions in each voice and order. Each paired trial selected identical final messages and emitted the same pieces in the same order. The test allowed at most two simultaneous turns. The ascending group ran the control first and the descending group ran the candidate first.

| Synthetic reading and order | Paired packet saving p50 / p90 | Chats, control / End-only | Conditional played-reference to packet p50 / p90 |
|---|---:|---:|---:|
| Daniel, ascending | 329 / 391 ms | 42 / 23 | 2,420 / 4,159 ms |
| Daniel, descending | 328 / 390 ms | 42 / 23 | 2,423 / 4,159 ms |
| Samantha, ascending | 320 / 370 ms | 42 / 22 | 2,349 / 4,158 ms |
| Samantha, descending | 323 / 364 ms | 42 / 22 | 2,352 / 4,164 ms |

The projections use the 18 complete cue-free question references with matched endpoints, carrying over the measured per-play packet saving from the corresponding host pair. They assume comparable original control-stage timing and hold the other s0 intervals fixed. All four groups had 0/18 within 1,500 ms. Both judges accepted the full answer on 9/21 Samantha and 11/21 Daniel plays. Each reading had three direct full passes. Intersecting these with the projection left eight and ten full-answer rows respectively and only two direct full passes per voice. None of those rows reached the packet target.

The original Friday sampling frame contains 37 distinct questions. Of these, 29 have an s0 answered ledger row, 19 have a complete-question receipt, two have room time and one qualifies as direct. The first two Friday blocks contained 19 distinct questions and zero original acoustic measurements. The third contains the original strict play 43; the fourth contains the continuous-prefix play 15. Preserve the preselected order and count a truncated or unscorable run explicitly. The original s0 outcomes give neither arm of Friday’s acoustic comparison.

[All 84 paired rows](end-packet-rows.jsonl) · [Cohort and block summaries](end-packet-summary.jsonl)

Generate the case file from the [pinned cadence fixture](https://github.com/autonomous-ai/lampOS/blob/6514681b2/lampOS/docs/verification/pause-chat-9658/packet.py) using the holder ledger and stage export. Its SHA-256 is `a5b6a30bac29df7100b73f6996b860c33d92433f134d119054b4e0fa35cb7b28`. Then run from the composed Cargo workspace.

```sh
LAMP_END_PACKET_CASES="$CASES" cargo test --locked --offline -j 1 -p lamp-voice --lib paired_end_only_packets -- --ignored --nocapture --test-threads=1 > end-packets.log 2>&1
python3.12 docs/verification/pause-chat-9658/end_packet_report.py end-packets.log "$CASES" "$HOLDER" "$FRIDAY_ORDER"
```

## How much of the End-only saving remains with faster services?

Three further host replays change only the wait for final STT words, the wait for the first chat piece, or both. Each uses the same 84 pairs, spoken pieces, paced tokens, play-specific synthesis waits, ordinary turn end and two-arm admission as the field-clock comparison. The faster timings came from the matching local synthetic reading and model request. They span 2–30 ms from End to final words and 27–1,967 ms to the first chat piece, including model startup. These timings describe services running on the host.

| Final STT / first chat timing | End-only saving within that profile, paired p50 | Projected reference to first packet, p50 | p90 | Within 1,500 ms |
|---|---:|---:|---:|---:|
| Both from s0 | 320–329 ms | 2,349–2,423 ms | 4,158–4,164 ms | 0/18 |
| Local final STT / s0 chat | 16–19 ms | 2,347–2,349 ms | 4,158–4,164 ms | 0/18 |
| s0 final STT / local first chat piece | 89–98 ms | 1,697–1,779 ms | 3,158–3,190 ms | 4–6/18 |
| Both local | 16–17 ms | 1,508–1,555 ms | 2,950–3,025 ms | 7–8/18 |

Once End-only has submitted the accepted chat during finalization, a faster STT final can leave essentially the same packet time. Reducing the wait for the first chat piece moved the projection most on this cohort. Even the dual-local profile left the overall projected p50 above 1,500 ms. On the subset with full answers from both judges it was 1,397–1,403 ms, covering 8/18 or 10/18 by voice. Restricting to those successful answers changes the denominator.

For each play, the calculation starts with its retained played-reference-to-packet interval. It replaces the field control’s finalization wait and measured post-final packet stage with the profile’s supplied finalization wait and its engine-measured post-final packet stage. Thus chat work completed while STT was pending is counted once. The field control and each new profile were separate host runs. Order, prompt and words match across corresponding cases. The pre-End timing, production network behavior, service load and room time on Friday require their own measurements. Friday’s configuration still uses the production services.

From the same composed workspace and with the same pinned case and holder files as above, regenerate either the trial inputs or the table. The committed text files contain only the packet output records and the final pass line from each engine run.

```sh
for profile in local-final local-first local-both; do
  reader=docs/verification/pause-chat-9658/packet_clocks.py
  python3 "$reader" "$CASES" "$HOLDER" "$profile" > "$profile.jsonl"
  LAMP_END_PACKET_CASES="$PWD/$profile.jsonl" cargo test --locked --offline -j 1 -p lamp-voice --lib paired_end_only_packets -- --ignored --nocapture --test-threads=1 > "$profile.log" 2>&1
  python3 "$reader" "$CASES" "$HOLDER" "$profile" --log "$profile.log"
done
```

### The two measured s0 room replies

Both s0 room-timed plays appear in the 84 field-clock pairs. On play 15, the measured interval was 2,508.5 ms and the same-play packet saving on the host was 361–367 ms. If that packet saving carried through to first audible speech and all other waits stayed fixed, its sound-to-sound interval would be 2,141.5–2,147.5 ms. On play 43, the measured interval was 5,716.5 ms. Daniel's reading saved 415–416 ms and Samantha's saved 2 ms in both orders, giving a 5,300.5–5,714.5 ms sensitivity range. The original play 43 had a verified direct opening. Both judges failed the full synthetic answer on both readings for each play. **Zero of the two acoustic anchors also have a full-answer pass from both judges on this replay.** These individual calculations cannot support a quality-qualified Friday acoustic p50 or p90. [Original acoustic measurements](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7526258393)
