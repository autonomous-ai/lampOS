# Tip check of a long dance laid over itself, MuJoCo, 2026-12-16

Simulation only; no lamp. Each of the five dances was run twice in a row
through the body loop (the test helper `long_dance` in
`crates/body/src/body/tests.rs`), at the default energy and at level 5, and the
goals the body wrote were posed in the lamp's MuJoCo model
(`tools/mujoco/lamp`, 1.49 kg).

- static: horizontal distance of the whole lamp's centre of mass from the base's axis.
- ZMP: horizontal distance of the zero-moment point, from the centre of mass and
  its acceleration (20 ms samples, 140 ms mean), angular momentum left out.
- "hand-over" is the middle fifth of the two plays; "first" and "second" are the
  two fifths either side of it. Maxima, mm.

| dance | energy | laid over | ZMP first | ZMP hand-over | ZMP second | static first | static hand-over | static second |
|---|---|---|---:|---:|---:|---:|---:|---:|
| chill | default | yes | 9.1 | 9.3 | 9.1 | 9.0 | 9.2 | 9.0 |
| chill | 5 | yes | 7.5 | 7.1 | 7.4 | 7.7 | 6.4 | 7.4 |
| waltz | default | yes | 18.6 | 19.8 | 18.6 | 18.3 | 19.3 | 18.3 |
| waltz | 5 | yes | 19.1 | 19.8 | 19.1 | 18.5 | 19.1 | 18.5 |
| groove | default | yes | 19.5 | 18.1 | 19.5 | 18.5 | 17.0 | 18.5 |
| groove | 5 | no, eased home | 23.9 | 22.2 | 23.9 | 19.7 | 19.4 | 19.7 |
| hype | default | yes | 10.3 | 11.0 | 13.0 | 9.7 | 9.8 | 11.2 |
| hype | 5 | yes | 22.1 | 21.2 | 22.1 | 19.9 | 19.9 | 19.0 |
| jazz | default | yes | 14.2 | 16.2 | 14.2 | 14.1 | 16.0 | 14.1 |
| jazz | 5 | yes | 9.7 | 9.1 | 9.7 | 9.2 | 7.7 | 9.2 |

The largest static figure, 19.9 mm, is hype at energy 5, and the dance reaches
it in its first fifth, before any hand-over; its hand-over reads the same
19.9 mm. The hand-over that adds most to its own dance's first fifth is jazz at
the default energy: 16.0 mm against 14.1 mm.

The table was printed by `tip.py`, beside this file, run on the GPU box with
`LAMP_MUJOCO` set to `tools/mujoco/lamp` (built) and a `poses.txt` in the working
folder: one line per written goal, `POSE <dance> <level> <blended> <ms> <yaw>
<shoulder> <elbow> <roll> <pitch>` (encoder counts, in servo order), logged from the `long_dance` runs. The
`poses.txt` is committed beside it (the goals the body wrote, 8,955 lines).
