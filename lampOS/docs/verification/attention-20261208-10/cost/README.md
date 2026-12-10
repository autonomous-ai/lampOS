# lamp-eyes' CPU with the attention read on, lamp-6baf, 10 December 2026

The cost figures of `LAMP_EYES_SPEAKING_ASD` in `docs/eyes.md` ("Cost while a
line is heard", "The switch's cost against the NPU goal") and in its
`docs/switches.md` row. They replace the Mac-to-lamp estimates (×7: about
26%, 32% and 49% of a core), as #9827's HOLD (P3) and #10098's HOLD (P2-3)
asked. Measured in the run behind #10098's first ROW (10 Dec, 22:30-22:57
GMT+7, the played set 22:31-22:45, quiet room).

## The run

lamp-6baf, lamp-eyes from the build of 88a2242c0d (SHA-256 `9a9aed3f…`),
with the switch-on's set as a development drop-in. The running process's
environment, as the run kept it (filtered to `LAMP_EYES_SPEAKING*`,
`_SPEECH*`, `_HEARD*`, `_NPU`, `_ASD*`): `LAMP_EYES_SPEAKING`, `_STEADY`,
`_HEARD`, `LAMP_EYES_HEARD_ACTIVITY`, `LAMP_EYES_SPEECH_OWN`,
`LAMP_EYES_SPEAKING_SPAN`, `LAMP_EYES_SPEAKING_ASD`, `LAMP_EYES_ASD_MFCC=own`,
`LAMP_EYES_ASD_CARRY`, `LAMP_EYES_ASD_LOOK_WAITS` and
`LAMP_EYES_NPU=on,mesh,print,asd`. The ROW also names
`LAMP_EYES_CAMERA_READ_RT=21`, which that filter does not show. A monitor in front of the lamp played
AMI's held-out meetings (IS1009a, ES2004a): 8 "alone" steps of 72 s (one
person's close-up and their own talk, 22-50% of the step) and 7 "tv" steps of
30 s (a silent face, the others' talk), with black between.

The sampler read lamp-eyes' utime + stime every 2 s. A sample counts for a step
from 2 s after the step starts to its end; samples within 1 s of a step but
not inside one are left out; the rest (the black gaps and before the start) are
"no face".

| Figure as the docs give it | Here | Samples (2 s each) |
|---|---|---|
| 41.1% of a core with a person's face near (the alone steps, talking or silent) | `cpu.txt`, recomputed by `recount.py` | 278 (p50 41.1, p90 47.3) |
| 43.2% with the TV steps | `cpu.txt` | 98 (p50 43.2, p90 47.3) |
| 16.5% with no face | `cpu.txt` | 14 (p50 17.2, p90 19.9) |

With `LAMP_EYES_SPEAKING_SPAN` on, every frame of a near face is decoded and
cropped whether a line is heard or not, so these follow a face at the lamp,
not talk. The run had no step with a face near and no sound at all.

## Files

| File here | What | Original under lamp-vision-evals `data/attention-live-20261209/monitor-quiet/run-20261210-223043/` | Original's SHA-256 |
|---|---|---|---|
| `cpu.txt` | the three figures, as the run's scorer wrote them | `cpu.txt` | `ed7214a796da189aba57a8dec70226ad58e0da1f684e187fff8021ffc03a6ce1` |
| `eyes-cpu.txt` | the sampler's rows: wall ms, ticks, ticks a second | `attn-mon-1796916687766/eyes-cpu.txt` | `e36b0acf6bcbb73310d327a6bbd9f722285c3f1eaaaa0155b6b9e85161a769cc` |
| `clock-pairs.txt` | the lamp's monotonic µs against wall ms | `attn-mon-1796916687766/clock-pairs.txt` | `dffc6398087234964afac99443fff9a6fd4fa35a9185981642d94c150b385715` |
| `steps.json` | each played step's kind, meeting id, close-up letter and its start and end on the lamp's clock: those fields only | `lines.json` (its `steps`) | `45ae13a6c365642c8cbb7f361d9b8a87f092684b746b1af496fab05c4a9a2874` |
| `recount.py` | `cpu_phases.py`'s arithmetic, reading only this folder; `python3 -I recount.py` prints `cpu.txt` exactly | `../scripts/cpu_phases.py` | `c2ea6eec090baed43e827edd95bd3ad8221c983b6777c54cad1458163a386c8b` |

Numbers and ids only. The run's sound, frames, bus recording and journal stay
on the vision builder's Mac and are not committed.
