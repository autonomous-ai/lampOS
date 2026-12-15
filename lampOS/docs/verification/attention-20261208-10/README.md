# The attention read's development figures, opened, 8 to 10 December 2026

The figures behind the eyes' speaking switches (#9157), as `eyes.md`,
`switches.md` and the eyes' code give them, each recomputed on 11 Dec from
its source in lamp-vision-evals and given with its counts. The Reviewer-lead
held #9796, #9827, #10076, #10077 and #10092 on the FIGURES RULE (no n/N, no
source a reader can open); those PRs reached `lamp-voice` in train T-C
(#10114) with the points open. This folder is the openable source. #9821's
held-out Light-ASD figures in `npu.md` (its HOLD P3-7) are counted here too,
in `asd`; its figures from lamp-6baf's NPU are in
[npu-light-asd-lamp-6baf-20261208](../npu-light-asd-lamp-6baf-20261208/README.md).

Numbers, meeting and session ids and close-up letters only, as
[speaking-lips-20261206](../speaking-lips-20261206/README.md) was accepted. No
sound, frames, crops, MFCCs, embeddings, words anyone said or names. The
recordings and per-look replays stay on the vision builder's Mac.

| Folder | Switches | HOLD point | Figures that changed when recounted |
|---|---|---|---|
| [heard-oneface](heard-oneface/README.md) | `LAMP_EYES_SPEAKING_HEARD`, `_ONE_FACE` | #9796 P2-2 | ONE_FACE's 0.002 floor leaves out 259 of 615 silent windows (42%), not "about half", and is just under the silent median (0.0023), not at it |
| [asd](asd/README.md) | `LAMP_EYES_SPEAKING_ASD`; `npu.md`'s Light-ASD per-second figures | #9827 P2-3; #9821 P3-7 | none; "bar 0 about 81%" is 80.5% (527/655) and 81.7% (585/716); the table's "as shipped" row is #9827's replay at ad7d19da24 |
| [own-speech](own-speech/README.md) | `LAMP_EYES_SPEECH_OWN` | #10076 P2 | the hold: 6 more silent seconds, not 8; the quiet room's false seconds 17 of 27 and 6, not 17 of 25 and 5; babble 329 and 328 of 332 with the spans in force, not about 90%; "94.7-96%" and "95%" are one figure, 95.0% (433/456) |
| [span](span/README.md) | `LAMP_EYES_SPEAKING_SPAN`, `LAMP_EYES_ASD_LONG_SPAN` | #10092 P3 | the union's silent false is 7.4% (24/324) with the voice's parts as the lamp holds them (8.0%, 26/324, as the re-score held them); LONG_SPAN's "quiet room" is both played-wav runs with nothing mixed in, on the earlier spans |
| [carry](carry/README.md) | `LAMP_EYES_ASD_CARRY` | #10077 P2-1, P3-1 | none: 4 of 183, as the tree says (the PR body's 3 was wrong) |
| [cost](cost/README.md) | `LAMP_EYES_SPEAKING_ASD`'s cost | #9827 P3 | the Mac-to-lamp estimates (26%, 32%, 49%) replaced by lamp-6baf's 41.1% (278 samples), 43.2% (98) and 16.5% (14) of a core |

Each folder's README names every figure, the file here that holds it, its
original under lamp-vision-evals and the original's SHA-256. The recount
scripts here read lamp-vision-evals through `LAMP_VISION_EVALS`, except
`cost/recount.py`, which reads only its own folder.
