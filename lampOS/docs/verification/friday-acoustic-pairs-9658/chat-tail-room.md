# Room comparison for chat connection reuse

The holder operates lamp-dbda during a separate booked sound slot. The silent comparison qualified 50 pairs and saved 112 ms at median first content. This run asks whether the previous chat connection survives the normal gap between spoken questions and advances the first heard word. The Friday End-only comparison keeps its own setting, kits and disposition ledger. [Silent result](https://github.com/autonomous-ai/lampOS/issues/9658#issuecomment-7539150565)

## Before playback

Use the same qualified executable in both arms, from source `863b1cce89c0d8cfe23d8c7eeee698f36cdb35bc`. Bind its running SHA-256 to the reviewed ARM64 release artifact in the holder's execution receipt. Record the original build, service configuration and executable digest and have the holder's tested restoration procedure available. The card requires the holder's booking, exact source and kit read, verified original product state, and an empty room. Record the booking's last start and restoration times. Stop on a changed binary, occupied room, unsupported flag or loss of the recorder.

Use the 74 original attempts in `friday-order.json`, SHA-256 `444a3be90a4daba811d4f47ddeec741a97ce8c0f4fbd3f7ee56b4ddd89f0a4ed`, as a new named session. Run all eight original block descriptors in chronological order, 37 attempts per arm. The 20 reserve attempts belong only to Friday. Create fresh local kits and a separate result directory for each recording. Use the same speaker level, clips, placement, playing order, rest times, empty-room guard, microphone and recorder as the frozen schedule.

The off arm unsets `LAMP_SECOND_CHAT_HTTP_TAIL`. The on arm sets it to `on`. Both arms use simple-call on and pause-chat unset. Preserve the other product settings and verify the complete environment digest in each recording. Apply each arm with the holder's approved temporary service procedure and begin each block on a fresh invocation. Use the same settling interval for all eight invocations and record it. There are no additional paid or audible warm-ups. Keep every scheduled first play after a restart in the main results and report it separately from later plays. The frozen Friday wrapper sets the pause-chat rule from the kit name and cannot run this comparison. The holder needs a separate adapter that sets the HTTP-tail flag alone, checks the before/after receipts, and restores product state. A silent rehearsal must show the eight expected arms, complete ledgers and interruption handling before playback.

## Execution checks

1. Take the settings observation just before and immediately after every block on the lamp with `python3 -I arm_settings.py --chat-tail observe`. Retain numeric clock readings, system boot, invocation, measured binary SHA and configuration digests. Also record the native service restart count, current build, activity and worker configuration. Match the Mac player's start/end to the same bracket with the measured lamp-minus-Mac offset. Every counted play must fit wholly within one verified bracket.
2. At each of the four reversal groups compare its off/on receipts in arm order. Run `python3 -I arm_settings.py --chat-tail compare VOICE_SHA OFF_BEFORE OFF_AFTER ON_BEFORE ON_AFTER`. A mismatch invalidates the group. Verify the same system boot, build, executable, other configuration, settling interval and clock basis across the four comparisons. Keep stopped, unmatched, unverified and unanswered attempts visible in the denominator.
3. Record the eight local play/stop ledgers and the original native bus and room capture using the reviewed player and recorder. On interruption, apply the holder's stop and restoration procedure. Run the post-slot service and original configuration/digest comparison even if scoring fails. Keep recordings, words and answers on Mac 2.

## Offline scoring on Mac 2

Use the staged analysis tar with SHA-256 `f45d792258f208e42a3ca439cf8a946723e8b3128ff6d353c7d0a2e7e6fcd527`. Verify its manifest. Run the local decoder with its pinned model enabled. For each kit follow the commands below, with a fresh output directory and the actual observed arm derived from its verified settings bracket. The operator must retain and check the complete native playback disposition for each block.

```sh
python3.12 -I room/room_marks.py scorer BLOCK_KIT > ROOM.json
python3.12 -I pairs/whole_answer.py scorer BLOCK_KIT ROOM.json --lamp-zone Asia/Ho_Chi_Minh > FACTS.json
python3.12 -I pairs/make-block-receipt.py scorer pairs/friday-order.json BLOCK PLANNED_ARM OBSERVED_ARM BLOCK_KIT ROOM.json FACTS.json > RECEIPT.json
node pairs/paired-blocks.mjs pairs/friday-order.json blocks.json > acoustic.json
python3.12 -I event/friday_event_times.py --block KIT1 RECEIPT1 --block KIT2 RECEIPT2 --block KIT3 RECEIPT3 --block KIT4 RECEIPT4 --block KIT5 RECEIPT5 --block KIT6 RECEIPT6 --block KIT7 RECEIPT7 --block KIT8 RECEIPT8 > events.json
```

Report p50/p90 by arm and paired off-minus-on differences on common questions from last sound to first audible answer. Retain full-window and prefix bases, direct-opening/whole-answer cohorts, coverage by arm and order, missed answers and all loss reasons. Report the event-derived speaker clocks separately, with their paired discrepancies against room timing wherever both exist. The two earlier s0 checks were 27 and 132 ms apart. List counts per arm for wrong or unresolved answers, waits, cutoffs, tool or permission regressions and out-of-attempt audio. When available from the numeric stage clocks, report chat first content and the number of timed requests separately by block position.

Keep the product default off. For a positive room comparison require at least 30 eligible audible pairs, a positive median paired acoustic saving, on-arm p90 no higher, positive paired median in both leading-arm orders, no loss of answered coverage, and no added quality or tool/scope failure. Missing coverage or unverified quality leaves the result inconclusive. Report both the 2,200 ms owner threshold and 1,500 ms acoustic stretch threshold with their denominators. A gain on the distinct silent benchmark alone does not qualify a goal row.
