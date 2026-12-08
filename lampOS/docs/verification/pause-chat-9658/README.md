# Private chat during a recognition pause

On the paired host replay with the s0 service timings, starting a private chat from a provisional transcript during the existing coordinator pause saved **535–575 ms at p50** from final words to first admitted chat text. Candidate stage p50 was **357 ms**. With both services timed from local model runs the same change saved **52–56 ms** at paired p50. The replay measures this stage only.

Enable `LAMP_SECOND_PAUSE_CHAT=on` together with `LAMP_SECOND_EARLY_FINALIZE=on` and `LAMP_SECOND_PREPARED=on` for this trial. Removing the first setting restores the previous pause behavior. It is off by default. It affects Nova request streams with an early-word consumer and bounds new provisional requests to two per turn. Ordinary confirmation, normal End processing and fallback can add requests. A chat started by the new pause event is eligible only after admission and an exact final user text, conversation and notes comparison. The same exact words guard a remembered note. Revocation discards the buffered work.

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

## First packet with paced text

This supplementary host experiment uses each local model stream's recorded gaps between text pieces. The first event and finalization use the respective play's original s0 service waits. The scripted synthesizer releases its first packet after the observed s0 coordinator phrase-to-packet interval for that play. This is a proxy for the synthesis wait and can include other scheduler or publication work. The production engine chooses the phrases, enforces final admission and produces the stage times. Packets contain synthetic samples.

Of the original 22 questions, 21 had that interval. Play 4 stays missing. Each of the two voices and two orders contributes 21 paired trials, using the same models and fixed prompts as above. Both arms must send identical selected messages and emit identical whole sequences of spoken pieces. The reporter binds those sequences to the original [two independent judge returns](blind-judges/README.md). It prints paired savings, direct and full answer counts, and the same played-reference projection with the measured packet saving substituted for each play. Each percentile pair in [the saved summary](packet-summary.jsonl) is p50 followed by p90.

Use the original holder ledger from the command above and its companion [verdict-stage ledger](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/s0-reply-timeline-9658/s0-verdict-stage.json) as STAGES. From the lampOS Cargo workspace run

```sh
D=docs/verification/pause-chat-9658
WORK=$(mktemp -d)
python3.12 "$D/packet.py" "$HOLDER" "$STAGES" > "$WORK/cases.jsonl" &&
LAMP_CADENCE_PROBE="$WORK/cases.jsonl" cargo test --locked -p lamp-voice --lib \
    paired_first_packet_cadence_probe -- --ignored --nocapture > "$WORK/run.log" 2>&1 &&
python3.12 "$D/packet.py" "$HOLDER" "$STAGES" --log "$WORK/run.log"
```

## Preview survival on the frozen human recordings

On the last detector turn of each of the 146 human recordings, seven held pause guesses still matched the local recognizer's final words at ordinary End. For the overlapping 70 recordings labelled finished, one did. At ordinary End itself, the local recognizer's latest available nonempty words matched its final on 123/146 and 50/70 respectively.

Across all 194 detector turns in the human recordings there were 338 provisional offers. The replay withdrew 331. The seven still held all matched the final words. Three passes over the waveforms reproduced all three human counts. The ordinary End snapshot matched on 148/194 turns. Across all 272 turns including synthetic controls, scheduling changed one qualifier's outcome between repeats. The [counts](corpus-previews.jsonl) retain the last-turn and all-turn denominators separately.

The recognizer was local Vosk, with the same general model, 50 ms callbacks, PCM floor and pause schedule as the synthetic-reading experiment above. This measures the availability of matching local text. A production chat also needs a listening prepared-chat route, final admission, matching context and notes. Nova interim contents, its Finalize responses, network requests and acoustic savings were unmeasured on these human recordings.

Run the following in the local Vosk environment with the [frozen duplex corpus](https://github.com/autonomous-ai/lampOS/blob/fff239e599845983b4f12cd1de1247a07036ddf4/lampOS/docs/verification/long-wait-flush-9658/README.md). INDEX is the original WAV inventory with ID, group, finished flag, path and hash. DUPLEX is the stock per-clip turn and room-PCM manifest. PAIRS is the committed pairs.jsonl alongside the corpus instructions. MODEL is the unpacked Vosk model. The reader verifies the original WAVs, PCM/VAD bytes, turn boundaries and labels. Its output contains aggregate counts and times.

```sh
python3.12 corpus_previews.py "$INDEX" "$DUPLEX" "$PAIRS" "$MODEL"
```

## Moving End changes which words are ready

At the first 300 ms pause following at least 300 ms of detected speech, the local recognizer would have closed **before later voiced frames on 45 of 70 finished recordings**. On 42 of those 45, its final words differed from its own ordinary-End transcript. Waiting 600 ms still closed before later voice on 16/70. All 16 transcripts changed. On the 46 late-qualifier control turns, the 300 and 600 ms choices cut later voice and changed the transcript on 34 and 14 turns respectively. Repeating ordinary End changed zero qualifier transcripts.

| Last detector turn | Policy | Ends before later detected voice | Changed final transcript | Matching preview at chosen End¹ |
|---|---|---:|---:|---:|
| Finished human, 70 | Repeat ordinary End | 0 | 6 | 46 |
| | First 300 ms quiet | 45 | 45 | 16 |
| | First 600 ms quiet | 16 | 18 | 30 |
| All human, 146 | Repeat ordinary End | 0 | 14 | 111 |
| | First 300 ms quiet | 84 | 87 | 32 |
| | First 600 ms quiet | 32 | 41 | 66 |

¹ A nonempty interim had to match both the final from the selected boundary and the initial ordinary-End final. The 70 are part of the 146. Results compare exact local strings, and ordinary-End repeats show recognition variability even on identical input. A detected voiced frame can include noise. Each replay begins at the same original turn start. It stops on the first eligible quiet interval or at ordinary End, whichever comes first. It does not simulate how a subsequent turn would handle a continuation. [All 272 turns, including retrospective last-voice controls](retime-corpus.jsonl)

For a second comparison, we gave both synthetic voices the *future* last voiced frame of each of the 18 complete, cue-free, endpoint-matched s0 questions. At each new End the recognizer saw only the PCM up to that instant. If its final transcript changed, another retrospective check restored ordinary End and its interim. All 18 plays per voice stayed in the estimate. The traces supply the original played-reference-to-decision, decision-to-words, words-to-first-chat-event, and chat-event-to-first-provider-audio intervals. Moving End advances the decision by the number of removed PCM milliseconds. An exact interim at that new End permits finalization and chat to overlap. Their combined duration is the larger of those two intervals when matched and their sum otherwise. The post-chat interval is held fixed.

| End used for chat preparation | Exact preview, Daniel / Samantha, out of 18 each | Projected reference-to-packet p50, ms | Projected p90, ms | Within 1,500 ms |
|---|---|---:|---:|---:|
| Ordinary End | 16 / 17 | 2,354–2,428 | 4,167 | 0/18 in each voice |
| Last voiced frame + 600 ms, capped at ordinary End | 16 / 17 | 2,352–2,354 | 2,852–2,935 | 0/18 |
| Last voiced frame + 300 ms, capped at ordinary End | 13 / 14 | 2,186–2,264 | 2,845–3,146 | 0/18 |
| End of last voiced frame | 4 / 5–6 | 2,117–2,189 | 2,846–3,689 | 0/18 |

Three synthetic passes used the same pinned PCM. The last-frame policy reverted one Daniel and two Samantha transcripts. One Samantha interim moved across the callback deadline on repeat. The reported ranges span voices and runs. Even with retrospective knowledge, the 390 ms median End advance in that policy costs most of the private chat opportunities. These estimates use field service timings and synthetic recognition. Room timing and reply quality for a changed input require a separate measurement. [Per-play component results](retime-s0-rows.jsonl) · [Two additional runs](retime-s0-repeats.jsonl)

Reproduce with the corpus inputs above and the [synthetic waveform manifest and fixture loader](https://github.com/autonomous-ai/lampOS/tree/85282cd13a29fa92dffa0c6a9555e96632e8f45a/lampOS/docs/verification/s0-provider-replay-9658). WAV_DIR contains the hash-checked Samantha and Daniel readings. HOLDER is the same retained numeric s0 ledger as the field replay. Both readers use the small English Vosk 0.15 model.

```sh
python3.12 retime_end.py "$INDEX" "$DUPLEX" "$PAIRS" "$MODEL" --jobs 3
python3.12 retime_projection.py "$FIXTURE_DIR" "$WAV_DIR" "$MODEL" "$HOLDER" --rows
```
