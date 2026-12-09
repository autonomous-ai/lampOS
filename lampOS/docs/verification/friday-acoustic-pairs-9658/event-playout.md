# Timing the first reply output from the playback ledger

The primary interval starts at the Mac player's recorded end and ends at the beginning of the first positive-level `voice/playout` interval attributable to the reply. Its end is also reported, since the publisher reports an interval and an envelope level. This is a speaker timing estimate. The two room observations supply the independently measured first word heard.

For an interval starting at `start_us`, compute its lamp wall time from its own publisher header. Add `start_us − header.at_us` to `header.at_unix_ms` after converting both to nanoseconds. Subtract that play's signed `lamp_minus_mac_ns` to return to the Mac clock, then subtract `end_ns`. Keep signed results for a reply that overlaps the played file. The header has millisecond wall precision. The player's offset sampling and the sound hardware introduce further uncertainty. Negative offsets use the same formula. [18572 playout producer](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18572/lampOS/crates/voice/src/expression_out.rs)

Run from this directory on the holder's Mac with the s0 kit and the existing joined ledger from the 5236b310 room export. Python 3.12 and its standard library suffice. The optional endpoint table provides a second input origin from the played start plus the annotated last-word offset. A missing annotation leaves that comparison empty.

```sh
python3.12 -I event_playout.py KIT_DIR S0_JOINED_JSON --references S0_ENDPOINTS_TSV > s0-event-playout.json
python3.12 -I test_event_playout.py
```

The reader opens the play ledger and only the native turn, timing and playout bus files. The input join is pinned by canonical JSON hash. Every answered native verdict must appear exactly once under the same play, request and turn publisher sequence. Different publisher boots across topics are expected. The cue-free answer uses the first positive output for that request, turn and session. A wait cue requires the unique later burst under the scorer's 250 ms separation and 200 ms agreement rule. Unresolved cases retain the first output when attributable and the existing provider-packet and speaker-write milestones in separate columns. A fallback milestone never enters the answer-playout percentile.

Both acoustic anchors are reported with the event-total error, playout-start minus first word heard, and room last-input minus Mac playback end. Those two components explain the total error. The reader applies no fitted correction to another play. Non-calls and incomplete questions stay in the all-reply denominator. The complete-question summary uses the original receipt. No microphone audio, clips, scripts, speech text, or exchange payloads are opened. The output contains numeric measurements, flags and fixed reason codes.
