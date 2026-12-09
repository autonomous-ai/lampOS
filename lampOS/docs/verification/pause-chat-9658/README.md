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

## Friday cuts after End-only preparation

The Friday candidate already includes the 320–329 ms paired p50 saving from preparing the scoped chat at ordinary End. It still projects 2,349–2,423 ms p50 from the played last-word reference to the first provider packet. Each row below compares a further change with that candidate on the same 18 complete, cue-free s0 plays. The ranges cover the two synthetic readings in both orders. A saving is the nearest-rank median of the per-play differences, which can differ from the difference of the two medians.

| Additional change | Paired p50 saving | Projected packet p50 | Projected packet p90 | Within 1,500 ms |
|---|---:|---:|---:|---:|
| First chat content at the measured local service time | 691–739 ms | 1,697–1,779 ms | 3,158–3,190 ms | 4–6/18 |
| Halve the phrase-to-provider-packet wait on each play | 149–151 ms | 2,198–2,212 ms | 4,001–4,009 ms | 0/18 |
| Trim 119 ms from the chat wait to model a reusable connection | 120–121 ms | 2,228–2,303 ms | 4,037–4,044 ms | 0/18 |
| Faster STT final alone | −1–0 ms | 2,347–2,349 ms | 4,158–4,164 ms | 0/18 |
| Fast chat and fast STT final together | 917–928 ms | 1,508–1,555 ms | 2,950–3,025 ms | 7–8/18 |
| Fast chat, fast final and half the synthesis wait together | 1,118–1,121 ms | 1,279–1,395 ms | 2,739–2,891 ms | 11–12/18 |

The last row leaves 105–221 ms between its projected packet median and the audible target. Only 7–8/18 plays both meet the packet threshold and pass both full-answer judgments. Across all 18, both judges accepted 8 answers in one reading and 10 in the other. These clock substitutions preserve every emitted piece and the selected request counts on all 84 host pairs per profile. A new service that changes the answer needs new judgments. Halving synthesis is an engineering target. Connection reuse is a subset of the first-chat budget and depends on the relay actually reusing its response socket. The booked paired probe will measure that condition. [Connection experiment](https://github.com/autonomous-ai/lampOS/pull/9834)

Moving End earlier using retrospective knowledge of the last voiced frame saved 140–142 ms at paired packet p50 in the stored per-play endpoint run. It advanced End by 390 ms at p50, but reduced the number of already-correct word previews. A causal 300 ms quiet rule cut before later detected voice on 45/70 finished human recordings and changed 42 of those transcripts. At 600 ms, all 16 early cuts changed the transcript. Friday keeps ordinary End. Doubling the post-first-content token rate separately saved 16–17 ms. Moving the first phrase from four words to three saved 0 ms in 720 paired cases. [Endpoint evidence](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7534084960) · [Token pacing](https://github.com/autonomous-ai/lampOS/blob/85282cd13a29fa92dffa0c6a9555e96632e8f45a/lampOS/docs/verification/s0-provider-replay-9658/README.md)

The first-chat opportunity is being tested with the production OpenAI-compatible client, the engine-selected simple-call note, the lamp character, synthetic context and the 12 declarations from the standard cache probe. The local model receives both readings of 21 plays in both orders. The reader records first nonblank content, tool-call timing, complete content chunks and completion status. It executes no proposed tool. The fixture omits the unit-specific action catalog and live history. A usable Friday route still needs equivalent reply and tool behavior plus a reachable service at the measured speed.

Recompute all four groups from the pinned cadence and holder files with `python3 rank_friday.py "$CASES" "$HOLDER"`. Use `--emit PROFILE` to generate inputs for the existing `paired_end_only_packets` test. The three new `clock-replay` files retain every paired result and the completion line. The local route uses `python3.12 -I capture_declared.py MODEL.gguf TEST_BINARY "$CASES"` with the ignored `measure_declared_local_chat` test compiled into the binary. [Per-group results](friday-ranked.jsonl)

### What happened with a real fast chat service

With the stock pinned Gemma template, the local service refused all 84 first-turn requests with HTTP 400 before any text arrived. Each request was 18,184–18,211 bytes and carried 12 declared functions. A four-case control isolated the cause. Two leading system messages triggered the template’s alternating-role error with or without a declared tool. Combining their text into one system message preserved the order and the role, and both small controls returned content.

On the 84 matched first turns, the host-only `--coalesce-system` option then returned 84 complete text streams. Time from send to first nonblank content was 58 ms p50 and 77 ms p90, including a 1,961 ms first request. The original service waits, measured new token cadences and actual new answers went through the paired speech engine. The additional packet saving compared with field-clock End-only was 691–740 ms at paired p50 across groups. The 18 complete cue-free references projected 1,700–1,819 ms p50 and 3,158–3,189 ms p90. Only 4–6/18 projected within 1,500 ms. These are first-packet estimates on synthetic input with field intervals held fixed.

**The model fails the tool requirement.** With an explicit clock-tool request, the rendered prompt was byte-identical with and without the tool declaration and never named the function. Both automatic and forced tool selection returned text with no call. Moving the text of an adjacent system message into the first one repairs this template’s role error but leaves it unusable as a general replacement for Friday’s service. This experiment used a host process with no device connection. [Actual streams](declared-chat/streams.jsonl) · [Captured packet rows](declared-chat/packets.txt) · [Tool controls](declared-chat/tool-controls.jsonl)

For the alternate request shape, append `--coalesce-system` to the capture command above. Generate packet replay inputs with `python3 declared_packets.py "$CASES" declared-chat/streams.jsonl` and supply them to `paired_end_only_packets`. To inspect the template on the same pinned local service, run `python3.12 -I template_controls.py LOOPBACK_PORT` outside the timing sample.

Two independent judges received separately shuffled packets containing all 67 distinct question and spoken-piece combinations across both services. Each judge graded the full answer in the fixed desk context and the opening on the first spoken piece alone. The archived packets and returns allow a fresh join on the question and every spoken piece. On the 18 complete references, both judges passed 10 original Daniel answers and 5 alternate answers, with five losses and no gains. On Samantha they passed 8 original and 7 alternate answers, with two losses and one gain. Only 2/18 Daniel and 3/18 Samantha answers from the alternate service both reached a packet within 1,500 ms and passed both judges. Both orders produced the same quality counts. The scope and quality failures each rule this route out for Friday. Run `python3 declared_report.py "$HOLDER"` to reproduce the per-group results. [Blind packets and independent returns](declared-chat/quality) · [Results](declared-chat/summary.jsonl)

### Starting the same chat before ordinary End

A host-only variant made up to two private offers once the streaming recognizer had three words, at least 300 ms of detected speech had accumulated and 150 ms of detector quiet had elapsed. Resumed voice or a changed partial withdrew the offer. A scoped End preview remained available in both arms. The full request and the output after final admission matched in all 84 engine pairs. This variant uses the detector's voice flag and needs its own device integration to supply that signal. The service waits came from s0. Local Vosk supplied the interim words, and all 42 local final and End snapshots matched the frozen ones.

On the 18 complete cue-free plays, the extra packet saving at paired p50 was 183–184 ms for Daniel and 2–3 ms for Samantha. Projected packet times across both orders were 2,217–2,278 ms p50 and 3,157–4,165 ms p90. Zero of 18 reached 1,500 ms in any group. Across each 21-play group, Daniel went from 23 chat requests to 40, and Samantha from 22 to 44. The matched spoken pieces retain their archived two-judge grades.

Only 12/70 finished human recordings and 26/146 human recordings held the exact final words before End on their last turn. Including misses, the median usable head start was zero in both cohorts. Across all 272 turns, the policy made 499 offers, withdrew 415 and held 65 exact final texts. Ordinary End remains the Friday candidate. [Human coverage](quiet-replay/human-counts.jsonl) · [Host pairs](quiet-replay/packets.txt) · [Per-group results](quiet-replay/summary.jsonl)

Generate `LAMP_QUIET_PREVIEW_CASES` with `quiet_preview.py FIXTURE_DIR WAV_DIR MODEL_DIR CASES` and run the ignored `paired_quiet_preview_packets` Rust test. The human check takes the directory containing the pinned [corpus verifier](https://github.com/autonomous-ai/lampOS/blob/d61a425fe/lampOS/docs/verification/pause-chat-9658/corpus_previews.py), index, duplex input, frozen pairs and model directory as arguments to `human_quiet.py`. `quiet_report.py HOLDER` recomputes the packet table.

### The 2.2 s Friday goal on the observed speaker clock

The retained s0 event export supplies an actual played last-voiced-frame to first-positive-answer interval for each of the 17 comparable complete eligible questions. Applying each play’s own host packet difference to that interval assumes the saving reaches the speaker. Each profile uses both readings and run orders. The previous 18-play replay also contained cancellation play 76. The eligible-question index excludes it. The four comparisons preserve selected requests and spoken pieces on 84 host pairs. The intervals below are projected speaker estimates. Friday’s observed first word is still to be measured.

| End preparation and additional change | Projected median, ms | Projected p90, ms | Within 2,200 ms |
|---|---:|---:|---:|
| End preparation only | 2,480–2,520 | 4,232–4,238 | 4/17 |
| With a 119 ms reduction in chat wait | 2,359–2,397 | 4,111–4,118 | 4–5/17 |
| With half the phrase-to-packet wait | 2,326–2,329 | 4,075–4,083 | 5–6/17 |
| With both reductions in the same engine run | 2,206–2,213 | 3,954–3,960 | 7–8/17 |

Only 3–4/17 in the last profile also passed both full-answer judges. The 119 ms reduction is a favorable loopback scenario. The 09:40 relay probe tests whether the live connection behaves that way. Halving synthesis is also conditional. The eligible event baseline for retained c, a separate configuration and larger sample, was 3,233 ms median on 107 questions. [Retained baseline](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537206502) · [Paired engine output](clock-replay/half-synthesis-http119.txt) · [Four-profile table](clock-replay/event-forecast.jsonl)

To reproduce the combined engine input, run `python3 event_forecast.py S0_EVENTS HOLDER --emit-combined PINNED_CADENCE` and set `LAMP_END_PACKET_CASES` to its output in the existing `paired_end_only_packets` test. Keep the `END_PACKETS` and passing test-result rows. Run `python3 event_forecast.py S0_EVENTS HOLDER` to regenerate the table.

### What a 150 ms synthesis saving would buy

The silent speech probe's advancement threshold is a 150 ms paired median improvement in first provider audio. To size that change, the host replay shortened each recorded synthesis wait by 150 ms, stopping at zero. It kept the accepted End-only chat, pace of its words, final transcription and question-specific speaker timing. All 84 engine pairs preserved the original request counts and spoken pieces. The 17 eligible, complete, cue-free question plays with both sides of the join give these estimates from last voiced frame to first attributable speaker interval.

| Reading and order | Projected p50 / p90 (ms) | At or below 2,200 ms | Timely and both whole-answer judges pass |
|---|---:|---:|---:|
| Daniel, ascending | 2,370 / 4,082 | 5/17 | 2/17 |
| Daniel, descending | 2,366 / 4,086 | 5/17 | 2/17 |
| Samantha, ascending | 2,330 / 4,082 | 6/17 | 3/17 |
| Samantha, descending | 2,333 / 4,087 | 6/17 | 3/17 |

At that size of improvement, the projected median remains 130–170 ms above the 2,200 ms goal. A provider result could distribute its saving differently across questions. The simulation provides no new acoustic or voice-quality observation. To reproduce the input, run `event_forecast.py S0_EVENTS HOLDER --emit-synthesis-minus150 PINNED_CADENCE` and use the output as `LAMP_END_PACKET_CASES` in the paired engine test above. The retained test rows are in `clock-replay/synthesis-minus150.txt`.

### Transfer of the measured chat gain onto the s0 replay

The silent lamp-dbda comparison qualified 50 pairs. Enabling the HTTP tail
reused 48 response sockets against 3 with it unset. The paired median to first
content improved by 112 ms. The arm p90 improved from 1,231 to 1,123 ms,
while p90 of the paired on-minus-off differences was +209 ms. The off arm
always ran first. Both halves had equal prompt-cache counts and a positive
median saving. [Holder receipt](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7539150565)

For the transfer model subtract 112 ms from each field first-content wait,
bounded at zero, while preserving the per-piece stream cadence and synthesis
wait. Generate the 84 engine inputs with the same three pinned inputs via
`event_forecast.py S0_EVENTS HOLDER --emit-http-tail112 PINNED_CADENCE`.
The paired production-engine test reproduced the same request counts and
spoken sequences on all 84 rows. The 17 eligible cue-free questions per
group project as follows with End-only preparation.

| Voice | Order | p50 ms | p90 ms | Within 2,200 ms | Both grades pass and within 2,200 ms |
|---|---|---:|---:|---:|---:|
| Daniel | ascending | 2,408.368 | 4,127.932 | 4 | 2 |
| Daniel | descending | 2,407.368 | 4,122.932 | 4 | 2 |
| Samantha | ascending | 2,367.175 | 4,121.932 | 5 | 3 |
| Samantha | descending | 2,367.175 | 4,124.932 | 5 | 3 |

These projections end at an attributable speaker event. They assume the
observed relay median transfers uniformly to ordinary spoken questions.
Actual paired tails and room timing still need the room comparison.

### If prepared synthesis also saved 150 ms

The prepared speech probe has no paired lamp result yet. To size its
advancement threshold after End-only and the measured 112 ms chat gain,
the same 84 engine pairs shortened first-content wait by 112 ms and
synthesis wait by 150 ms in each fixture, each bounded at zero. Request
counts and spoken sequences still matched the field replay in all pairs.

| Voice | Order | p50 ms | p90 ms | Within 2,200 ms / 17 | Both grades pass and within 2,200 ms |
|---|---|---:|---:|---:|---:|
| Daniel | ascending | 2,258.368 | 3,971.932 | 7 | 3 |
| Daniel | descending | 2,257.368 | 3,972.932 | 7 | 3 |
| Samantha | ascending | 2,215.175 | 3,968.932 | 8 | 4 |
| Samantha | descending | 2,218.175 | 3,976.932 | 7 | 3 |

Even if both changes transfer as modeled, the median speaker event is
15–58 ms above the owner's 2,200 ms goal and 715–758 ms above 1,500 ms.
The as-booked Friday comparison toggles only End preparation. Its field
replay projects 2,480–2,520 ms p50 and 4,232–4,238 ms p90. Neither
experimental transport has established a saving on spoken room replies.
Generate this sensitivity input with the same three pinned files using
`--emit-http-tail112-synthesis150`.

### How long the engine gives speech preparation

Two test-only monotonic marks bracket the real engine's call to
`open_speech_ahead` and its first synthesis call on the same request.
Each replay engine handles one turn with announcements disabled. One
profile uses the frozen field cadence and the other shortens only chat's
first-event wait by 112 ms, the separate silent connection-reuse result.
All 84 paired cases per profile kept the frozen selected behavior,
request counts and speech pieces. Four runs of the same question set use
two synthetic voices and two execution orders. Each run has 21 plays,
including 17 eligible complete, cue-free questions.

| Host profile and arm | At least 400 ms, per 17 | Median available ms across the four runs | p90 available ms across runs |
|---|---:|---:|---:|
| Field, existing End preparation | 17 | 1,022–1,026 | 1,444–1,450 |
| Field, End-only | 16 | 694–743 | 1,135–1,147 |
| Chat 112 ms earlier, existing End preparation | 17 | 910–912 | 1,332–1,337 |
| Chat 112 ms earlier, End-only | 13 | 584–630 | 1,022–1,035 |

Play 41 had only 205–215 ms with End-only at field cadence. Advancing
the chat clock also put plays 2, 6 and 57 below 400 ms. These intervals
show where a transport dial could fit in the host schedule. On lamp-dbda,
TLS completed in 136.8 ms within a 401.5 ms lead. The authenticated
WebSocket upgrade then timed out after 401.0 ms without a successful
upgrade or any PCM. The synthetic lead supplies no saving on that failed
call and no acoustic measurement. [Holder's correction](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540006614)

Use the ignored `paired_end_only_packets` test with the previously pinned
cadence (`a5b6a30b…`) as `LAMP_END_PACKET_CASES`. Repeat with the
`--emit-http-tail112` fixture (`59502ca9…`). For each complete test log run
`python3 speech_lead.py LOG end-packet-rows.jsonl EVENT_DIRECTORY S0_PREFIX_JSON`.
The reducer checks all 84 frozen identities, speech pieces, request counts,
and the evidence defining the 17-question subset. It emits one pair of
microsecond leads per identity followed by group summaries.
[Field rows](clock-replay/lead-field.jsonl) · [Chat sensitivity rows](clock-replay/lead-chat112.jsonl)

Trên 17 câu đủ điều kiện, chế độ End-only cho ít nhất 400 ms để chuẩn bị
âm thanh ở 16 câu. Khi giả lập chat nhanh hơn 112 ms, còn 13 câu đạt mức
đó. Trên đèn, kết nối TLS đã sẵn sàng nhưng bước nâng cấp WebSocket hết
giờ trước khi nhận được âm thanh.

## How much more can an earlier private chat save after End-only?

Revising a private chat while the question was still arriving saved 130–150 ms at paired p50 on the 17 eligible profiles. All 84 paired trials kept the same selected messages and spoken pieces. [Verdict-to-first-phrase measurements, quality and replay](verdict-to-phrase.md)
