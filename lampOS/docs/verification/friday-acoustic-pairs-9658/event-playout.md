# Timing the first reply output from the playback ledger

The primary interval starts at the Mac player's recorded end and ends at the beginning of the first positive-level `voice/playout` interval attributable to the reply. Its end is also reported, since the publisher reports an interval and an envelope level. This is a speaker timing estimate. The two retained s0 room observations contain the historical exporter's first-word estimates. Their word-edge qualification was withdrawn after unrelated sounds reproduced an early mark in the shared scorer. Report the room rows and any event-minus-room residuals as historical diagnostics. The independent native speaker interval keeps its original definition. [Word-onset dependency review](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7540738222)

For an interval starting at `start_us`, compute its lamp wall time from its own publisher header. Add `start_us − header.at_us` to `header.at_unix_ms` after converting both to nanoseconds. Subtract that play's signed `lamp_minus_mac_ns` to return to the Mac clock, then subtract `end_ns`. Keep signed results for a reply that overlaps the played file. The header has millisecond wall precision. The player's offset sampling and the sound hardware introduce further uncertainty. Negative offsets use the same formula. [18572 playout producer](https://github.com/autonomous-ai/lampOS/blob/lampos-lamp-voice-18572/lampOS/crates/voice/src/expression_out.rs)

Run from this directory on the holder's Mac with the s0 kit and the existing joined ledger from the 5236b310 room export. Python 3.12 and its standard library suffice. The optional endpoint table provides a second input origin from the played start plus the annotated last-word offset. A missing annotation leaves that comparison empty.

```sh
python3.12 -I event_playout.py KIT_DIR S0_JOINED_JSON --references S0_ENDPOINTS_TSV > s0-event-playout.json
python3.12 -I test_event_playout.py
```

The reader opens the play ledger and only the native turn, timing and playout bus files. The input join is pinned by canonical JSON hash. Every answered native verdict must appear exactly once under the same play, request and turn publisher sequence. Different publisher boots across topics are expected. The cue-free answer uses the first positive output for that request, turn and session. A wait cue requires the unique later burst under the scorer's 250 ms separation and 200 ms agreement rule. Unresolved cases retain the first output when attributable and the existing provider-packet and speaker-write milestones in separate columns. A fallback milestone never enters the answer-playout percentile.

Both historical acoustic anchors are reported with the event-total discrepancy, playout-start minus the scorer’s word mark, and room last-input minus Mac playback end. Those two components explain the total error. The reader applies no fitted correction to another play. Non-calls and incomplete questions stay in the all-reply denominator. The complete-question summary uses the original receipt. No microphone audio, clips, scripts, speech text, or exchange payloads are opened. The output contains numeric measurements, flags and fixed reason codes.

## Retained c question timing

The c command reads the play ledger and the native turn, exchange, timing and playout topics. It uses the numeric cue and first-answer offsets from the exchange. Input microphone and provider audio files stay closed. The output contains numbers, flags and fixed attribution codes. All 163 eligible question plays remain in the table. Only whole played questions with one verdict and an attributable positive answer interval contribute to the timing distribution. The arithmetic median averages the two middle values for an even sample. The report also gives nearest-rank p50 and p90.

The 400 clip references use the last 10 ms frame above −60 dBFS and within 35 dB of each clip’s peak. The holder found identical values for all 80 s0 plays. This locates the end of audible energy in the played question. The first positive speaker interval estimates the reply onset and can precede its first audible word. [Numeric reference table and method](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537058632) · [Two s0 room checks](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537039716)

The eligible index uses the pinned scorer’s question cohort, excluding greetings with no following request and stop or cancel requests. On s0, those exclusions remove plays 55 and 76 from the 37 scheduled call clips. On c, the source must reconcile all 400 played clips, 163 eligible questions, 119 answered question plays and 179 answered verdicts overall. Source scripts SHA-256 `c2c17e45fc00212600fe4c73f2e1c73c3f2d9ef0fd87eec071529351c765465b`. [Original c census and build/switch receipt](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7535309822)

```sh
python3.12 -I event_questions.py KIT_DIR > c-event-questions.json
python3.12 -I test_event_questions.py
```

## Friday block report

On the holder’s analysis Mac, pass each executed block kit with the receipt from `make-block-receipt.py`. The receipt’s observed arm comes from the running settings checks. This reader verifies the room file digest, all in-window native answered identities, clip IDs, monotonic attempt order and the frozen 74-attempt schedule. For each of the 35 eligible questions per arm it reports the event latency from the original clip’s last voiced frame. It also reports the corresponding original scorer interval when present. A populated room field alone cannot qualify the first audible word until the shared edge reader passes an independent requalification. Missing, partial, ambiguous and unknown-arm observations remain visible. Compare the two arm summaries separately.

```sh
python3.12 -I friday_event_times.py --block BLOCK_KIT BLOCK_RECEIPT.json --block NEXT_KIT NEXT_RECEIPT.json > friday-event-times.json
python3.12 -I test_friday_event_times.py
```

The proposed reserve contains the first 20 distinct eligible clips after original play 80 in playlist order. It excludes every clip in the 74 scheduled attempts. Selection uses only the clip identity, source order and eligibility. On an after-the-fact coverage check, the same 20 clips on retained c yielded 14 answered questions and 13 attributable event starts. The holder approved the reserve on the same Friday. The original 74 start at 05:00 GMT+7. Run the reserve directly afterward only if fewer than 30 candidate questions qualify. Verify the room is empty at the start. No new case starts after 07:45. Restore product state and release the lamp by 08:00. Keep reserve trials separately identifiable. [Published reserve order](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7537269743) · [Updated booking](https://github.com/autonomous-ai/lampOS/issues/8309#issuecomment-7537304160)

## Friday reserve

The original eight block kits run first. On the holder’s Mac, pass their kit and observed-arm receipt paths to `python3.12 -I friday_reserve.py` using eight `--block KIT RECEIPT` options in the frozen order. The report verifies the original playlist, the played and not-played dispositions, each block’s terminal receipt and the booking times. A slot missing from both player ledgers, including an interruption while audio was playing, leaves the trigger unknown. An original candidate with fewer than 30 qualifying timings sets `reserve_triggered_by_count`. This is an offline count check. The holder also applies the room, device, setting and time rules before operating.

Obtain the reserve’s receipt order with `python3.12 -I friday_reserve.py --print-reserve-order > reserve-order.json`. The existing receipt maker accepts that order for block 5, planned arm on, kit 09-r1-on. Supply the independently observed candidate arm. If the reserve was authorized and ran, append `--reserve KIT RECEIPT` to the original report command. The output preserves the primary arms, adds a reserve-only summary and reports the pooled candidate median, p90 and coverage on `arms.on`. The original paired sample is reported separately. Every unused position stays visible. First starts are bounded by Fri 11 Dec 05:00–07:45 GMT+7, and every played interval must finish by 08:00. A separate holder receipt documents restoration of product state.

The player writes its UTC offset in `started=`. The reserve reader uses that offset for `ended=`, checks both calendars against Friday’s booking, and checks that the player’s interval contains the recorded plays. All blocks, including empty ones, must finish before the following block starts. If adjacent receipts show the same second, their ordering is unresolved. A stopped play can only be the final played row and must have a guard-stop reason. The not-played ledger is the remaining contiguous suffix.

Hai mốc âm thanh s0 do bộ chấm cũ xuất ra hiện chỉ dùng để đối chiếu. Mốc phát ra loa vẫn có giá trị theo đúng định nghĩa riêng. Cần kiểm tra độc lập trước khi dùng lại mốc từ đầu tiên.
