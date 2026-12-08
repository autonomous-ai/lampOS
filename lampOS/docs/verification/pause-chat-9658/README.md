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

## End-only route and confirmation controls

The host service supplied pending matching words, a correction, already-settled words, a confirmed pause 400 ms before End, or no interim. Each ran through the production engine with prepared chat on in both arms. The control delivered Nova’s existing early events. End-only delivered the separately tested End event when an interim remained pending. The fixture used a 325 ms pending final and 950 ms to first chat event. Settled and already-confirmed rows used a zero final wait.

On the route that attaches the fixed simple-call instruction, a matching pending interim took 1,285 ms from ordinary End to the first synthetic packet with the existing preparation and 954 ms with End-only. Two requests became one. On the plain route both modes reused the matching pending interim in one request. If the plain route already had correct confirmed words 400 ms before End, waiting until End cost 405 ms (551 → 956 ms). A settled final or a missing interim had similar timing in both modes. Both corrected cases fetched the correct final answer and executed zero provisional tools. All twenty runs delivered the same expected answer. The real frequency of these service states and routes is unknown.

These controls are separate from the 22-question field-profile comparison and its blind judges. The fixed-note result supports a scoped trial. Confirm which simple-call configuration is active on both arms. Early confirmations on other routes can make the same mode slower. [All twenty control outcomes](end-service-controls.jsonl)

```sh
cargo test --locked --offline -j 1 -p lamp-voice --lib end_only_qualification_matrix -- --ignored --nocapture --test-threads=1
```
