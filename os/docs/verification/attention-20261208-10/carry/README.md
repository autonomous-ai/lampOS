# LAMP_EYES_ASD_CARRY's figures, re-scored offline, 10 December 2026

The figures of `LAMP_EYES_ASD_CARRY` in `docs/eyes.md` ("A new line keeps the
face's last veto"), its `docs/switches.md` row and the `CARRY_ENVIRONMENT`
doc in `crates/eyes/src/speaking.rs`. #10077's HOLD (P2-1) found its body
saying "3 of 183" where the tree says "4 of 183", and asked for the source
(P3-1). The source says 4 of 183: every in-tree copy matches it, and the body
was the wrong one.

## How they were scored

The monitor runs with the lamp's own microphone, the bundle's rule
mirrored look by look, Light-ASD's reads landing 1.0 s after their second.
Each run is scored per second: the person's talk seconds caught, the
person's silent seconds read speaking, and the seconds others talk (the TV
steps) read speaking.

`carry-p3.txt` lines 16 and 17 are the rule without the carry ("bundle") and
with it ("carry", 8 s and 2 s, as shipped), counts in brackets:

| Run | Talk caught | Silent read speaking | Others' talk read speaking |
|---|---|---|---|
| 9 Dec 20:45, quiet room (`monitor-quiet/run-20261209-204504`) | 199/221, 199/221 | 24/324, 24/324 | 12/183, **4/183** |
| 9 Dec 13:34, noisy office (`monitor-noisy/run-20261209-133427`) | 169/222, 169/222 | 16/329, 16/329 | 22/187, **16/187** |
| 9 Dec 15:14, loud office (`monitor-noisy/run-20261209-151413`) | 190/222, 189/222 | 60/323, 54/323 | 17/178, **15/178** |
| 10 Dec 06:20, quiet room, held out (`monitor-quiet/run-20261210-062055`) | 209/228, 208/228 | 33/332, 32/332 | 11/196, **5/196** |

Each cell is without the carry, then with it. Lines 1 to 15 and 18 to 19 are
the other settings tried (land 0.6 s, the fast reads, carry 6 s and 10 s), in
percent; the docs cite none of them.

## Files

| File here | Original under lamp-vision-evals | Original's SHA-256 |
|---|---|---|
| `carry-p3.txt` | `data/attention-next-20261210/cv/carry-p3.txt`, copied as it is | `70e9fb06efbfce06ddfcbcb88328577680f8b679c8cc9bd244722e6f86dcedf5` |

The run folders named above are under lamp-vision-evals
`data/attention-live-20261209/`. Numbers only: their sound, frames and bus
recordings stay on the vision builder's Mac.
