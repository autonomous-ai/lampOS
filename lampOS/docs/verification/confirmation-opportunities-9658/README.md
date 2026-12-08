# Earlier private STT confirmation on the frozen turns

Keep the reviewed long-wait trigger for further qualification. Moving its single private confirmation to the first 100 ms VAD pause after 500 ms of detected speech lost all three successful reuses on 70 finished human recordings. A trigger that used 100 ms of raw quiet gained five net reuses, left both percentiles at 250 ms, and delayed six replies past the ordinary 250 ms final wait. The slowest took 480 ms.

Each of 272 ordinary turns in the same 214 recordings went through the actual STT stream and a local WebSocket service with a scripted 250 ms final response. The server updates its provisional words on sound after the selected pause. Both sides received identical PCM, returned the same fixture transcript and retained the original End. This measures final-confirmation timing and extra Finalize requests. Word recognition accuracy and first audible answer time need independent evidence.

| Frozen group | Reviewed long wait | First VAD pause | First raw-quiet opportunity | Earliest possible with future audio |
|---|---:|---:|---:|---:|
| 70 finished human clips | 3 | 0 | 8 | 26 |
| All 146 human clips | 23 | 2 | 27 | 92 |
| 32 ordinary synthetic calls | 27 | 10 | 17 | 31 |
| 36 synthetic continuations | 21 | 5 | 10 | 36 |

Counts are successful reuses on each clip’s final stock turn. The 70 finished clips are included in the 146. Across all 82 stock turns on the finished clips, the reviewed trigger added 27 Finalize requests above the ordinary one per turn, the VAD trigger added 82, and the raw-quiet trigger added 35. A private request still in flight when End arrives can delay the ordinary response. The results per cohort, including p90, slowest wait, and counts faster and slower than the reviewed trigger, are in [summary.json](summary.json).

The raw-quiet rule takes the first qualifying ten consecutive 10 ms frames at or below the stream’s own 32.8 RMS floor, or the reviewed opportunity if that comes first. The retrospective comparison uses the last above-floor frame in the stock turn and at least 500 ms of detected speech. It was permitted to send immediately after that frame. Only 26/70 finished clips had the timing to reuse even with future knowledge and perfect fixture previews. Abstaining on all remaining clips would still leave 44/70 with the ordinary 250 ms wait. This bound applies to the specified floor, response time, and minimum speech. A real provider’s response distribution can change it.

## Reproduction

Use the frozen replay workspace containing index.json, the source WAV paths it names, and the unchanged 10 ms PCM and VAD frame files. The reviewed baseline file is the output of the long_wait_frozen_duplex_pairs test. Generate the three manifests into an existing output directory, then run that same test from the reviewed flush workspace once per manifest.

```sh
node opportunities.mjs "$FROZEN_ROOT" "$REVIEWED_PAIRS" "$OUT"
for policy in vad raw_quiet retrospective; do
  LAMP_FLUSH_REPLAY="$OUT/$policy.jsonl" LAMP_FLUSH_RESULTS="$OUT/$policy-pairs.jsonl" \
    cargo test --locked -p lamp-voice --lib long_wait_frozen_duplex_pairs -- --ignored
done
```

The manifest builder verifies the source WAV hashes and stock decision boundaries. All 816 turn opportunities reproduced independently. The original duplex fixture and reviewed package are pinned at [74506133f](https://github.com/autonomous-ai/lampOS/tree/74506133f9858e8abe1cf0bfed37b274809db2b5/lampOS/docs/verification/long-wait-flush-9658).
