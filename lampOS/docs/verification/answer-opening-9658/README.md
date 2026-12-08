# Does asking the model to lead with its answer reduce the wait?

Keep the current character instruction. The trial produced two substantially earlier useful openings, but the paired median saving was **0 ms**. The number of replies both judges accepted fell from 19 to 18 across 40 prompts. One correct answer to “How many ounces in a pound?” became “Seventy-six.”

The original and trial used the same Gemma-3-4B-It model, lamp character, context, seed, and 37 frozen s0 question plays plus three continuation controls. The trial added “Start with the answer itself. Skip introductory filler. Retain required qualifiers.” Both arms used four-word speech release. All generated replies ran through the host’s second-provider engine. [Frozen trial streams](streams.json) · [Original streams](../first-phrase-9658/streams.json)

## Whole-answer quality

Claude and Codex each reviewed the complete request and both emitted answers. Each received independently shuffled case IDs and left/right order. Judges rated the whole reply and marked the first answer-bearing word, including a necessary clarification. A returned greeting could answer a greeting.

| All 40 prompts | Original | Trial |
|---|---:|---:|
| Claude pass / fail / uncertain | 23 / 12 / 5 | 24 / 15 / 1 |
| Codex pass / fail / uncertain | 19 / 16 / 5 | 19 / 15 / 6 |
| Accepted by both | 19 | 18 |
| Accepted by both and begins answering on word one | 12 | 13 |
| No answer-bearing word, each judge | 2 | 5 |

Four prompts lost the two-judge pass and three gained it. Both judges passed 15 prompts in both arms and agreed on the relevant word in all 15. For these, the interval from the opening spoken word to the start of the useful reply improved on two prompts and stayed equal on 13. The stretch advice started 1,235 ms sooner and a clarification started 1,080 ms sooner in the host voice. The ordinary s0 group had 18/37 vs 16/37 accepted by both. The separate qualifier group had 1/3 vs 2/3. The trial corrected subtraction after a late qualifier and kept the French translation, while still answering the base-three question incorrectly. [Per-play words, timings and judgments](ledger.json) · [Judgment counts](summary.json)

## Paired host replay

The production engine received one frozen generated stream per arm. Each prompt used all nine historical desk backend timing profiles and two assumed early full-transcript times, +500 and +1,000 ms after last detected speech. The ordinary four-word response calibrated the synthesis delay once per prompt and backend profile. Both arms then used that delay, the same first-stream-event wait, and their own recorded inter-token gaps. All 720 pairs ran. The three continuation controls canceled the premature chat before redispatch. No arm spoke or invoked a tool before stock End.

| Ordinary s0 prompts | Pairs per timing | Original p50 / p90 | Trial p50 / p90 | Paired saving p50 / p90 |
|---|---:|---:|---:|---:|
| First provider packet, +500 ms | 333 | 2,200 / 2,586 | 2,200 / 2,578 | 0 / 8 ms |
| First provider packet, +1,000 ms | 333 | 2,599 / 3,035 | 2,599 / 3,026 | 0 / 13 ms |
| First accepted word, +500 ms | 126 | 2,517 / 4,257 | 2,505 / 4,048 | 0 / 1,080 ms |
| First accepted word, +1,000 ms | 126 | 2,656 / 4,626 | 2,658 / 4,325 | 0 / 1,078 ms |

The 126 pairs per timing come from the same 14 ordinary prompts accepted in both arms by both judges, crossed with nine profiles. Neither arm reached 1,500 ms on any such pair. These counts are repeated backend conditions on 14 prompts. The other ordinary prompts remain in the quality and packet counts.

First accepted word adds a local synthesized inter-word interval to the fixture’s first provider packet. eSpeak NG 1.52.0 rendered each reply to memory in en-us at the default rate and reported word events against the generated samples. The interval begins at the first word event. Rendering each engine phrase separately in order gave the same paired speech savings on the 15 common passes. Hardware playout and room onset still require the mic1 recording. [Full host summary, including controls](paired.json)

From the lampOS crate workspace, run

```sh
cargo test --locked -p lamp-voice --lib compare_answer_openings_at_fixed_synthesis_delay \
  -- --ignored --nocapture > /tmp/answer-opening.log 2>&1
python3 docs/verification/answer-opening-9658/summarize.py /tmp/answer-opening.log
```

To reproduce the local voice marks with eSpeak NG development headers and library installed, build the small synchronous renderer. Its first argument is the directory containing `espeak-ng-data`. Each WORD row records the one-based character position, length and milliseconds into synthesized PCM. DONE records the sample rate and total frames.

```sh
cc docs/verification/answer-opening-9658/word_times.c -lespeak-ng -o /tmp/answer-word-times
/tmp/answer-word-times "$ESPEAK_DATA_PARENT" "Hmm. Let me look."
```
