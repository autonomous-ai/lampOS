# The identity eval's dry run, lamp-6baf, 2 December 2026

The first run of the eyes' recording mode and the session runner on a lamp
(scholes-P1, [vision-eval.md](../../vision-eval.md), "Dry run"). One person,
the vision lead, enrolled as `PA`, no glasses, ordinary office light, day 1.
A check of the tools, not a measurement of the lamp: one person over 7.5
minutes says nothing about the rubric's bars.

## How it was taken

- lamp-6baf (Orange Pi 4 Pro, Debian bookworm, kernel 5.15), on the product's
  build otherwise. For each recording, `tools/vision-session.sh start` pointed
  `lamp-eyes.service` at the test eyes with a drop-in (`--record on`, the
  session's own people file and who socket, no known file), and `stop`
  removed it.
- **Part 1**, recording `1796182448905`, 10:34 to 10:38 (GMT+7): steps 1 to 7
  (arrive, remember, look, monitor, head down, talk, covered). During step 8
  the person was called away; the runner waited at step 10 until it was
  ended at 11:00. Before it, a first attempt as `P1` met the closed privacy
  slide (`eyes_shut`) and, once the slide was open, was refused by the eyes
  (`not_a_name`); that recording was deleted unread.
- **Part 2**, recording `1796185890849`, 11:31 to 11:35: `--from 8`, steps 8
  to 15 (lean, passer, leave, away, back, look, a face on a phone, go).
- The recordings were copied to the vision lead's machine with `rsync`
  from a staged copy, compared file by file by SHA-256 (part 2; part 1 by
  count only, its one checksum difference not read before the lamp's copy
  was deleted: frame 791, below), and deleted on the lamp.

## The builds

- Eyes: `/opt/lampOS/eyes/1acefb80c268c606e62c0073dda007c5a35ec93dfedaecfd8cc911b73a38a12b/lamp-eyes`,
  built from `2ce52e122b`; `cargo zigbuild --release -p lamp-eyes --target
  aarch64-unknown-linux-gnu.2.36` at `901a20470b` gives the same SHA-256.
- Runner: `b46959af…` (from `9e7b06ada0`) for part 1, `5dd3fc90…` (from
  `5688b99cf0`, `--from` and `stop`) for part 2.
- Scored with the scorer at `901a20470b`, on the Mac.
- Not in `deploy/`: a test build, run by a drop-in for the session only.

## Files

- `part1-timeline.as-recorded.jsonl`: the runner's file, unchanged.
- `part1-timeline.cut-at-step-8.jsonl`: the same, with the events from
  step 8 on removed and an end event at step 8's start, so the time the
  person was away is not scored. The only edited file here.
- `part2-timeline.jsonl`: the runner's file, unchanged.
- `score.txt`, `bands.txt`: `lamp-vision-eval score` and `bands` over the
  cut part 1 and part 2.
- `per-step.txt`: for each step, the looks, the faces found in them, the
  recognition checks, the name held and the paths the checks took.
- `off-repo.txt`: what is kept off the repository, with the looks files'
  SHA-256: the frames (pictures of a person) and `looks.jsonl` (each look's
  face boxes and likeness to the person's prints). They are kept on the
  vision lead's machine until the evaluation ends.

## What it showed

- The recording mode works on the lamp: 4,183 looks in the sessions'
  folders, none dropped; frames 1280 by 960, about 130 KB each; two pictures
  the camera sent were unreadable, on the lamp too. Part 1's frame 791 has
  no JPEG end marker because the first, failed copy cut it short (88 % of
  it zeros, its size and time kept); the lamp read it whole and found a
  face. Found by the replay on 2 December (`lamp-eyes-replay`, `agree`).
- Steps 1 to 15 ran, with `stop`/`--from` added between the parts.
- The lamp held `PA` in every look from enrolment to the end, including
  while a second or third face was in the picture (44 looks in "monitor",
  26 in "head down") and the 31 s the seat was empty.
- Score (tools check only): 0 wrong names; held facing 117 of 117 s, turned
  or covered 164 of 164 s; no flicker; time to name and swaps not measured.
- Same-person likeness, 192 checks: p5 0.240, median 0.725; 16 under 0.363.

## What was not shown

- Time to name: no arrival could be timed (an enrolment, a person already
  in view, a return while the name was held).
- Any stranger or impostor: the phone's face was found in 2 of 111 looks.
- Seat swaps, the next day, other light, glasses, more than one person.
- The replay.
- Why the lamp restarted at about 11:03, during the first copy of part 1
  (`tar` over SSH, which timed out): its logs were in memory and are lost.
