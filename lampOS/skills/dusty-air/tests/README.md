# Dusty air's tests

**How they were made.** Not on a lamp: no dusty day has been recorded yet
(#1684). Each case's `.jsonl` files were written by a script in the format
`lamp-bus record` writes: `air/state` every 30 s (the trigger's gap is 1
minute), PM2.5 joined by straight lines between the points each case names
(PM1 0.8, PM4 1.05 and PM10 1.1 times it; CO2 700 ppm, humidity 50 %,
temperature 38 °C), and `voice/state` resting unless the case says
otherwise. #9608 set V1's numbers (over 35 µg/m³ for 5 minutes, rearmed
under 30 for 5 minutes, 30 minutes apart, no face needed, no day's most)
and wrote every case again for them. The script is a scratch tool, not kept
in the repository. Each `expect.toml` says what its case holds, and sets
the local time of its first message (`clock`).

**Run** with `lamp-skills test lampOS/skills/dusty-air` (or `cargo test -p
lamp-skills`, which runs every skill's cases).

| Case | What it holds | Result (lamp-skills, #9608) |
|---|---|---|
| `speaks-once-over-35-held-five-minutes` | From 10:00, up to 36 by 10:01, an hour there | Pass: the line once, at 10:06 |
| `never-at-35` | An hour at 35.0 | Pass: nothing (V1: at the line is not over it) |
| `a-dip-to-31-does-not-rearm` | 36 from 10:01, 31 from 10:16 for 24 minutes, then 36 again | Pass: once, at 10:06; the second spell says nothing, the air never under 30 |
| `again-after-five-minutes-under-30` | 36 from 10:01, 29 for 6 minutes from 10:15:30, 31 to 10:35, then 36 | Pass: twice, at 10:06 and 10:41 |
| `waits-for-the-talk-to-end` | 36 from 10:00, a talk from 10:04 to 10:10 | Pass: once, at 10:10:30, the first reading 30 s after it |
| `never-at-night` | 36 from 22:00 to 02:00 | Pass: nothing |
| `once-at-eight-after-a-night-of-dust` | 36 from 22:00 to 10:00 | Pass: once, at 08:00 |

**Four synthetic traces (#1684).** The project lead ruled on 16 Nov 2026
that real dust is not made for this skill. Smoke, dust, a cooking spike and
a slow rise, made by hand inside the sensor's range and at its 5 s period,
are in `lampOS/crates/skills/tests/fixtures/air-traces/` (its README has
their numbers), and `cargo test -p lamp-skills air_traces` replays them
through this skill as it ships, from 10:00: the smoke, the dust and the
slow rise each speak once, 5 minutes after the air passed 35 (485, 645 and
1,055 s in); the cooking spike, over 35 for 250 s, says nothing.

The skill is on in the product since #9608, with V1's numbers (the lead:
V1's, not tuned to an office's own readings; an office at about 100 µg/m³
hears it). What no case shows: the Policy's gate (`nudge`, until #10683), which
`lamp-skills test` skipped, the voice's own gates for a say, and the air's
`[apart]` gap shared with the other air skills.
