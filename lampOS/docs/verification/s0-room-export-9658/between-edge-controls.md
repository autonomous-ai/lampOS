# A 20 ms gap between the question and the answer

On ten synthetic room tracks, a missing 20 ms block could be removed from two different positions between the acoustic edges and both edges were recovered exactly on every track. A second test shows why this still does not qualify a real reply with a gap. For each track, two possible complete recordings had byte-identical samples on either side of the missing block. The pinned scorer accepted one completion and rejected the other for clipping. Friday’s acoustic scorer therefore keeps these rows unresolved.

| Omitted block position | Both readings agreed on original edges and direct grade |
|---|---:|
| In the question | 0/10 |
| At the question end | 0/10 |
| One third of the way to the answer | 10/10 |
| Halfway to the answer | 10/10 |
| Two thirds of the way to the answer | 0/10 |
| At the start of the answer search | 0/10 |
| At the first audible answer | 0/10 |

The complete fixture produced the ten frozen room marks before any block was removed. Its original edges chose the test positions only. The estimator received the two surviving PCM spans. It ran the pinned existing scorer and both independent local word decodes after removing the missing block from the time axis. A second reading also removed one neighboring block from each side. Each reading moved the scheduling clock by the exact omitted duration and restored the original sample coordinate for the answer edge. It required at least 350 ms between the fitted question end and the omitted region, and 120 ms between the region and the start of the independently attributed answer search. At the two acceptable positions the absolute input and answer errors were each zero on all 20 trials. At the late position two exact-width trials passed the guard but the wider reading refused them.

At the middle position, replacing just the unobserved samples with full-scale PCM triggered the intact scorer’s whole-window clipping check on all ten tracks. These two completions establish a difference in the scorer’s verdict. They do not establish that the room clipped during any real lost block. For an individual fixture window, a missing 20 ms can by itself exceed the scorer’s 0.1% clipping allowance when the window is shorter than 20 s. Longer windows would still need checks on their observed clipping and repeated-room-audio evidence. No device, retained recording or provider was used.

[70 numeric controls](between-edge-controls.jsonl) · [Pinned scorer’s clipping and echo checks](https://github.com/autonomous-ai/lampOS/blob/5657c4f81/lampOS/tools/experience-eval/acoustic.py)

Run the following in the same offline environment as the [original gap experiment](gap-fill-sensitivity.md), with the original scorer directory and local decoder configured.

```sh
python3.12 -IB between_edges.py SCORER_DIR
```
