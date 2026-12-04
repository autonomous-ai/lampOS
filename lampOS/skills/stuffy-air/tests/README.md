# Stuffy air's tests

**How they were made.** Not on a lamp: lamp-4ace's air sensor is stuck at
about 2,000 ppm (#1021, the first builder, 12:29), so there is no real day to
replay. Each case's `.jsonl` files were written by `lamp-bus record` on a
private bus while its messages were published with `lamp-bus pub ...
--at-us` at the case's times, as Welcome back's were (#938). The air is a
series made by hand: a reading every 30 s, CO2 from 700 ppm up to 1,400 in
30 minutes, an hour at about 1,400 (±15), and back down to 700 in 30
minutes. `voice/state` is `resting` from the start unless the case says
otherwise. Each `expect.toml` sets the local time of the case's first
message (`clock`): the skill keeps still from 22:00 to 08:00. Re-recording a
case on a lamp with a working sensor, with its owner's yes, replaces the
synthetic one.

`once-across-four-minutes-of-good-air`, `once-across-a-dip-to-900`,
`waits-out-the-night`, the shortened `twice-after-good-air` and
`quiet-on-a-short-rise` were written by a script in the same format
`lamp-bus record` writes (a reading every 30 s, CO2 joined by straight lines
between the points the row names), not through a bus. #9608 set V1's
numbers (above 1,000 for 5 minutes, rearmed under 850 for 5 minutes, 30
minutes apart) and wrote those four again for them; the other cases keep
their air, with the new times.

**Run** with `lamp-skills test lampOS/skills/stuffy-air` (or `cargo test -p
lamp-skills`, which runs every skill's cases).

| Case | What it holds | Result (lamp-skills, #9608) |
|---|---|---|
| `once-a-spell` | One spell from 10:00, then 10 minutes at 700 | Pass: `sleepy`, a dim and the line once, at 18 minutes (5 minutes after the air passed 1,000); the dim ends at 108 minutes, a minute after the last reading over 1,000 |
| `once-across-a-dip-to-900` | A spell down to 900 only, 20 minutes at 900, a second spell from 900, then 700 | Pass: once, at 18 minutes; the dim ends in the dip (94.5 minutes); the second spell does nothing, since the air never came under 850 |
| `twice-after-good-air` | A spell; down to 800 by 100 minutes; 6 minutes under 850 (99.5 to 105.5); a second spell | Pass: twice, at 18 and 116 minutes, each dim ending as its air clears (97.5 and 168 minutes). With the next case, it pins the skill's own `rearm` `for = "5m"` between 4 and 6 minutes |
| `once-across-four-minutes-of-good-air` | The same, but 4 minutes under 850 (99.5 to 103.5) | Pass: once, at 18 minutes; the dim ends at 97.5; the second spell does nothing |
| `waits-for-the-talk-to-end` | One spell from 10:00; `voice/state` listening at 17 minutes, speaking at 17.5, resting at 23.5 | Pass: nothing during the talk, then `sleepy`, a dim and the line once, at the first reading 30 s after it, 24 minutes (`wait = "10m"`, #1089); the dim ends at 108 |
| `ends-when-the-sensor-goes-silent` | From 10:00, up to 1,400 and held, the last reading at 59.5 minutes; `voice/state` each minute from 60 | Pass: once at 18; the dim ends at 75, 15 minutes after the last reading (`air/state` names no `expires_ms` yet) |
| `quiet-at-night` | One spell from 23:00, over by 01:00 | Pass: nothing: the chance kept through the quiet hours is spent when the spell ends |
| `waits-out-the-night` | Stuffy (1,400) from 23:00 to 10:00, then down to 700 | Pass: nothing in the night; `sleepy`, a dim and the line once at 08:00, the quiet's end, with the chance that came at 23:05 kept; the dim ends at 10:18 |
| `quiet-on-a-short-rise` | From 10:00, up to 1,040 and back: about 3 minutes above 1,000 | Pass: nothing |
| `stuffy-through-unknown-readings` | From 14:00, stuffy (2,230 to 2,290) from the first reading, every 5 s, with `co2_ppm` null (`feel` unknown) for 90 s in every 4 minutes, 40 minutes | Pass: `sleepy`, a dim and the line once, at 300 s; nothing again while it stays stuffy. The unknown readings are passed over (#6592): before, each 90 s ended the spell past its 1-minute gap and nothing was done or said, as on lamp-52e6 on 12295. Written by a script in `lamp-bus record`'s format, the air part's own message shape (source `air`) |

The `sleepy` look has no case: whether the whole 9.2 s clip reads as a
drowsy lamp, not a gesture on cue, is for the lamp check to judge (still
open; the reviewer on #1066). A smaller droop as a `moves/` file is the
other way, if it does not.

The pause has no case: it is the Policy's gate (#939), which `lamp-skills
test` skips, as Stretch break's `quiet-when-paused` notes.
