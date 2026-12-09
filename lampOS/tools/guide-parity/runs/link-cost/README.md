# What one `lm` command costs more to a real lamp: the allowance behind `LINK_S`

The CLI pages (`cli*` rows) are lists of `lm` commands. The gap between two kept actions is the time the
commands in between take, and a command that has to reach a real lamp over a network takes longer than one on a
container on the same computer. `compare.py` allows a real gap longer than the virtual one by `LINK_S` seconds for
each `lm` command in it (`commands_in_gaps` in `run.py` counts them from the page), and never the other way.
`LINK_S` is 0.15 s. It rests on these numbers, all in this folder or beside it:

## 1. A command timed alone: 10 runs each (`lm-echo-real-lamp.txt`, `lm-echo-lm-sim.txt`)

`lm echo light/state --once --timeout 2 --json`, the whole process, from one laptop, one lamp at rest.

| | n | min | median | max |
|---|---|---|---|---|
| a real lamp over the network | 10 | 298 ms | 370 ms | 399 ms |
| `lm sim` on the same laptop | 10 | 226 ms | 264 ms | 276 ms |

The lamp adds 106 ms at the median (72 ms at the minimums, up to 173 ms between a lamp's slowest and the sim's
fastest). A command that sends something (`pub`, `call`, `move`) asks the lamp more than one thing.

## 2. The gaps of the pages themselves (`../cli04/`, `../cli05/`, `../../real/`)

The gap after an action that is one `lm call` alone (cli05, actions 2 and 3), in seconds:

| source | n | gaps |
|---|---|---|
| real lamp (`real/cli05.json`) | 1 | 0.497, 0.456 |
| container in CI (`ci-<runid>.json`, five recordings) | 5 | 0.211 to 0.337 |
| `lm sim` (`lm-sim-1..3.json`) | 3 | 0.290 to 0.335 |

That is 0.12 to 0.29 s a command more on the real lamp than in CI, and 0.12 to 0.21 s more than `lm sim`.
cli04's last gap (one `lm pub`): real 1.038, CI 0.721 to 0.778 (five recordings), `lm sim` 0.758 to 0.795: 0.26 s.

## 3. What it allows, and where it leaves the two rows

`LINK_S` is 0.15: above the 0.106 s of section 1 (a command that sends something does more than an echo) and at
the bottom of section 2's 0.15 to 0.19. The two rows that differed in CI:

| row, gap | commands | real | CI virtual (job logs, rounded) | difference | allowed before | allowed now |
|---|---|---|---|---|---|---|
| cli04, 1 | 2 | 1.427 | 0.9 (runs 48380497578, 48394235524) | 0.53 | 0.50 | 0.80 |
| cli05, 1 | 2 | 3.135 | 2.4 (same two runs) and 2.5 (48394291581) | 0.74, 0.64 | 0.63 | 0.93 |

The CI runs whose recordings were not kept (48380497578, 48394235524, 48394291581) are known from the job log's
figure, which rounds to 0.1 s. The recordings that were kept are in `../cli04/` and `../cli05/`: the two runs on the branch (48394362356, 48394418902) matched both rows (cli04 1.067 and 1.03 s, cli05 2.624 and 2.538 s), the two lamp-voice runs that failed them showed 0.9 and 2.4 s, so the CI runs are spread on both sides of the old edge.

## 4. What it is not

The body's tick holds at 20 ms, moving or not (a real lamp's `body/joint_states` captures in
`docs/verification/v1-moves-lamp-06c1-20261016/` and `dance-lamp-06c1-20261016/`: 80.0 ms between messages, which are
4 steps apart, while a joint moves (103, 56 and 157 intervals) and at rest; the journal in
`pitch-window-lamp-52e6-20261014/`: steps 692, 717, 742, 767, 792 at 0.500 s apart while the head moves). The CI job
log shows team-turn taken at step 6544 and over at 6644 (run 48394235524), 6706 and 6807 (48394362356): 100 steps,
2.0 s, on the container as on the lamp. So nothing is slowed or sped in the sim. What remains of cli05's gap after the
link (about 0.2 s) is inside CI's own run-to-run spread (2.4 to 2.65 s over eight runs: 2.4, 2.4, 2.5, 2.454, 2.538, 2.597, 2.624, 2.652).

Laptop container runs (`container-laptop-lite-N`, `-full-N`: 6 of 6 matched, gaps 1.56 to 1.67 s and 3.11 to 3.23 s)
are slower in the commands (0.55 to 0.69 s a call after the move) than CI or `lm sim`: a loaded computer's own cost,
which the allowance does not take on.

## 5. The container job with the allowance

The same workflow, on this branch's head 3fb55692aa (dispatched by hand: 48410618615 was cancelled by GitHub, whose
concurrency group keeps one pending run): 3 of 3 runs 28 of 28, the recordings in `../cli04/` and `../cli05/`.

| run | cli04 gaps | cli05 gaps |
|---|---|---|
| 48410566135 | 0.930, 0.721 | 2.454, 0.211, 0.217 |
| 48410673224 | 1.095, 0.775 | 2.597, 0.310, 0.337 |
| 48419463791 | 1.018, 0.778 | 2.652, 0.314, 0.336 |

The lamp-voice tip without the allowance: 26, 26, 27 of 28 over three runs (48380497578 at a8c1e9706d, 48394235524 and
48394291581 at 6ac38f3483). Of the three recordings above, cli05's 2.454 s is below the old edge (2.508 s, real
3.135 s less 20 %) and passes only with the allowance; cli04's 0.930 s is 3 ms above its old edge (0.927 s).
