# #9658 · Why the 11 December pause arm kept zero early chats

The clearest loss happened **before final admission**. In the 61 pause-arm cases, the saved journal recorded 27 early chat starts, zero keeps and 22 explicit withdrawals (81% of starts). Five starts have no recoverable reason in the published counts. The denominator counts chat starts, so several can belong to one turn. The End arm recorded 39 starts and the ordinary arm 24, both with zero keeps and no recorded withdrawals. [Run records, section 2](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7640537102)

The label “the person went on” is ambiguous. In Friday’s build, `Early::Resumed` discards a prepared chat immediately. Three events can cause it.

- A different interim transcript replaces the held string during quiet. Even punctuation alone can change that string. The second correction can exhaust both offers and leave no preview.
- Audio after a flush exceeds the 32.8 RMS floor. That check alone cannot identify a speaker.
- Nova sends SpeechStarted.

The build's own websocket test produces two identical withdrawal events, first from an interim correction without new audio and then from an audio block. The 22 records cannot distinguish those causes. [Offer replacement](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider/net/stt.rs#L647) · [Audio](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider/net/stt.rs#L1247) · [SpeechStarted](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider/net/stt.rs#L1504) · [Discard](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider.rs#L16863) · [Test](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider/net/stt.rs#L2295)

The saver accepted numeric substitutions and filtered out the variable text of failed final checks. The original journal rolled. That leaves final-word mismatch, changed context, changed notes and earlier silent exits unresolved for the other five. Friday's exact comparison and missing call note are reproducible failure modes. Assigning either to a specific Friday start would require evidence the saver omitted. [Saver details](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7641333533) · [Final checks](https://github.com/autonomous-ai/lampOS/blob/b727b0c957/lampOS/crates/voice/src/second_provider.rs#L16340)

**What could keep useful work.** Compare consecutive quiet previews with the existing case-sensitive word comparison before revoking on a formatting change. Keep withdrawing on real changes, renewed audio or SpeechStarted. The 12 December final-word comparison runs too late to rescue a withdrawn preview. On a repeat, count those three withdrawal sources separately, split formatting-only revisions from changed words and retain numbered final rejection reasons per request and offer. Compare kept chats, total requests, correct openings and latency on matched clips.

## Candidate PR · Reuse the simple-call note at End after a missing or withdrawn Nova preview

Related to #9658. Draft for a separate lamp comparison before train admission. Outside the one-hop run.

In pause mode, use the existing EndWords offer for an unresolved interim when neither a live preview nor a confirmed pause is active. This prepares the simple-call note that the admitted request expects. It uses the existing End send and preserves the pause offer limit. Final words, notes, scope, conversation and admission still control reuse. This prepares a replacement after withdrawal. It cannot recover time already spent on the discarded request.

The two websocket regressions received Words on the base revision. They require EndWords after both offers are withdrawn and when no preview was made. A settled transcript produces no offer. Existing engine controls cover case changes, additional words, punctuation, cancellation and memory changes.

The frozen replay projected 15–40 ms of median improvement over pause alone. The lamp comparison is pending. [Replay analysis](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7667842635)

Local candidate `56c281d102` on `second/9658-pause-end-fallback`. Workspace formatting and build passed, as did lamp-voice Clippy with warnings denied. The final focused run passed 87 tests with one ignored replay. The full library run needed separate macOS reruns. Of 9,889 tests, 9,581 passed initially, 32 were ignored and 276 failed or stalled. All 276 passed across reruns with a canonical temporary directory, two temporary test-only fixture path corrections and five serial retries. Both fixture edits were removed before the final focused run. A clean full run on Linux ARM64 is pending.
