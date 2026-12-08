# Recover the question-side timing independently

A gap during the lamp’s reply can leave the person’s question fully recorded. This offline report measures the last sound of the **played question** and its signed distance to the recorded turn decision. Its rows cannot qualify a sound-to-sound answer time.

Save this revision of [acoustic.py](../../../tools/experience-eval/acoustic.py) under a separate name such as `input_component.py`. Use the unmodified scorer directory from commit 5657c4f81. The CLI verifies its three file hashes. It reconstructs the play and bus attribution and checks the turn publisher, verdict sequence, request and playout session against the supplied joined ledger. The cohort is restricted to complete undisturbed question plays whose previous full-window result was measured or had a capture gap. The output includes a reason for every joined row.

```sh
python3.12 -I input_component.py SCORER_DIR KIT_DIR s0-joined.json
```

The mic1 window starts 650 ms before played start and ends 650 ms after played end, capped before the next play. The original mic reader checks its publisher, header and block sequences, sample format, source and clock continuity. The original acoustic path fits the known question WAV only to audio before the earliest supported answer. The compact window must have 100 ms of recording after the estimated question edge. Additional checks verify the final 250 ms and terminal 40 ms against the fitted path. On any overlapping full measurement the two input marks must agree within 1 ms. A later mic gap is outside the measurement. A gap within this window rejects the row.

All ten intact synthetic room recordings reproduced their input marks within 5 microseconds of the original full score, including its decimal rounding. In a ten-play loss fixture, two compact input windows containing source skips were rejected and eight intact ones were measured. Muting the final 40 ms or 250 ms of a synthetic question rejected its edge. The host acoustic suite passed all ten tests.
