# Speaking from the lips opening and shutting, 6 December 2026

`LAMP_EYES_SPEAKING_LIPS=on` (off unless set, scholes-P3, part of #9157).
Offline only: the eyes' replay on a Mac, never played on a lamp.

## What was wrong

The product read (`LAMP_EYES_SPEAKING_STEADY=on`) leaves out every
look-to-look pair whose eye distance steps more than 5%, then says `no` from
the pairs left. In the four identity recordings (2 to 4 Dec, two people,
mouths cut from the full frame as the product does), the eye distance
stepped past 5% on 30% of a talking face's steps and 41% of a silent one's.
That is the detector's own jitter at about 20 px between the eyes. The pairs
left out were often the ones where the lips moved, so a talking face read
`no`.

## Truth

Blind by-eye labels of mouth strips, 4 looks a second, with no numbers on
them, labelled by Claude (scholes) before seeing any rule's answer. A person
has not spot-checked them yet.

- `lips-truth.json`: every 2 s stretch of the five "talk" steps. `M` lips
  moving, `S` still, `?` unsure, `X` covered, turned, blurred or no face:
  31 `M`, 25 `S`, 20 `?` or `X`. People talked in only about 40% of the
  "talk" time.
- `audit-rows.json` and `audit-labels.json`: every 2 s stretch of the silent
  and covered steps that any candidate flagged (74), in the same order,
  labelled without knowing which rule flagged it. 17 of them had real
  talking or laughing in a "silent" step.

## Candidates

`candidates.txt`: 19 rules beside the product read, run by a Python copy of
the judge on the replay's logged looks. "false" counts the audited `S` and
`X` stretches of 377 silent ones as wrong. Each kind, its variants' range:

| Rule | Talking caught (31) | Silent wrong (377) |
|---|---|---|
| Product read | 15 (48%) | 6 (1.6%) |
| `LAMP_EYES_SPEAKING_SKIP_JUMP` | 18 (58%) | 6 (1.6%) |
| Eye step bar at 10% | 17 (55%) | 7 (1.9%) |
| Every pair kept | 21–23 (68–74%) | 18–29 (4.8–7.7%) |
| Every pair kept, fit looks only | 20–22 (65–71%) | 11–15 (2.9–4.0%) |
| Lips open and shut, every look | 22–26 (71–84%) | 15–33 (4.0–8.8%) |
| Lips open and shut, fit looks, stricter | 18–22 (58–71%) | 4–11 (1.1–2.9%) |
| **Lips open and shut, fit looks (this switch)** | **26 (84%)** | **7 (1.9%)** |

The thresholds were picked on these same recordings, so the chosen row is
optimistic. `sensitivity.txt` moves each one: talking stays 26 of 31 across
open 0.012 to 0.018, shut 0.006 to 0.010, eyes share 0.6 to 0.8 and 4 to 6
fit looks, with silent wrong 1.9% to 3.7%.

## The Rust replay

`rust-replay.txt`: `lamp-eyes-replay --attention on --mouth-full on` with the
switch, over the four sessions, against the Python copy. 99.88% of looks
agree; the 22 that differ are `unknown` (`small`) in Rust where Python said
`no`. Scored by the same labels:

- talking stretches caught 26 of 31 (15 without the switch);
- starts of talking caught 10 of 13 (5), a median 1.7 s from the stretch's
  start;
- still stretches in the talk steps flagged 0 of 25 (0);
- silent stretches wrong 7 of 377 (6);
- covered steps (drinking, rubbing, a hand at the mouth): seconds with any
  `yes`, 2 of 139 (8).

## What it can't do

- A mouth that opens once and stays open (a smile, a yawn) reads `yes`
  until the shut looks leave the 2 s window.
- Laughing reads `yes`.
- The head did not move in these recordings, so the still-head check is
  untested here.
- Below the 90% goal. The attention recording, with the voice's heard lines
  as the truth of who spoke when, is to judge it before any switch-on.

## Off the repository

The mouth strips (pictures of people) and the recordings stay on the vision
builder's Mac and are not committed. The Python scripts that made these
files are kept beside them in `lamp-vision-evals/tools/speaking_lips/`.
