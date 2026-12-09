# p4-turn-to-face runs behind TEST.md's figures

Each file is one `run.py p4-turn-to-face --out` recording (actions: gaze calls only; no senses, no speech, no keys).
The figure is the gap between the last `body/gaze` with a face and the first with the face cleared (actions[5] to actions[6]).

| File | Where | Gap | Row |
|---|---|---|---|
| `lm-sim-1.json` | `lm sim`, this laptop | 0.301 s | differs for other reasons (end joints: lm sim has no body/gaze service here) |
| `lm-sim-2.json` | `lm sim` | 0.201 s | same |
| `lm-sim-3.json` | `lm sim` | 0.200 s | same |
| `container-1.json` (+ `.txt`) | container image from lamp-voice 52d4f4a6e1, `programs.py` with `tick=0.5` | 0.101 s | match |
| `container-2.json` (+ `.txt`) | same | 0.201 s | match |
| `container-3.json` (+ `.txt`) | same | 0.100 s | match |
| CI container job, #9856's head, run 48266744113 | CI | 0.6 s | differs |
| CI container job, same head, run 48276192050 | CI | not kept (a match) | match |
| `../../real/p4-turn-to-face.json` | a real lamp | 0.100 s (3.014 s to 3.114 s) | the reference |
