# LAMP_LOOK_ASKED_FORCED: the matcher over the look set's heard lines (#9903, Part of #9680)

The figures `LAMP_LOOK_ASKED_FORCED` cites ([switches.md](../../switches.md), [second-voice.md](../../second-voice.md)),
in a place readers can open. A replay, not a lamp result: text only, each line through the force's matcher
(`look_asked::forces`), with no model, sound or picture. The lamp's own count with the switch on is in
[look-train-lamp-6baf-20261209](../look-train-lamp-6baf-20261209/README.md).

[heard-lines.tsv](heard-lines.tsv) holds one row a heard line and [scenes.tsv](scenes.tsv) one row a scene: ids,
request numbers and verdicts, no words. Each figure below is counted again from this folder alone:
`python3 recount.py`.

## The sources

The look set's two runs on lamp-6baf on 8 Dec: quiet at 19:01 (the evening), busy at 13:32 (the office's day). Their files are in
the vision evals (`lamp-vision-evals`), not in this repository:

| File (under `data/look-hillclimb-20261208/`, the last under the evals' root) | SHA-256 |
|---|---|
| `run-20261208-1901/look-eval-1796731299477/bus/voice_heard.jsonl` | `1b6a799b2a3c3a9174aa884ace56ff5392937786b605ced81fcb263bdd96a456` |
| `run-20261208-1901/look-eval-1796731299477/journal.txt` | `cdc0a14bbd011a6ae99da7dadd967749682794c1bb5fc726c3175ac8435ee24f` |
| `run-20261208-1901/results.jsonl` | `9e19c9652c71b6005e77d0b85596a783057a93388e7a2efcb22f50768ce05f24` |
| `run-20261208-1332/look-eval-1796711587416/bus/voice_heard.jsonl` | `c42fb7a2ba53d0fdf497886117eeaad00cae4b3994644bdf1573de988a858c12` |
| `run-20261208-1332/look-eval-1796711587416/journal.txt` | `6c05cb2de5da586cf638ac5d9658632501ca6dc6ee125825364028707d8a498c` |
| `run-20261208-1332/results.jsonl` | `73d324086d204654077ff5c13b33533055963e3dabb6c2709ef39352e7eb4bcc` |
| `look-set/scenes.jsonl` | `14da170ea287763b251fe6fe96c7cc33e2a5e8e99800c3d777b73ebbb7b82c0a` |

## What was replayed

- **The lines:** every finished line on the voice's heard topic (`finished: true`): 252 in the quiet run, 190 in the
  busy one. A line's scene is the one whose `heard_lines` in the run's `results.jsonl` hold its request;
  `should_look` is the scene's in `scenes.jsonl`. A line no scene holds is an **other** line.
- **Named by its words**, as `answer` names it: `attention::called_by_name_on(line, true)`, told the force through
  `make_skill_asked::heard_named`.
- **Three readings of each line,** by what lamp-name heard (`look_asked::name_led`):
  - **as heard:** not heard;
  - **with the journal's hearing:** heard where the run's journal shows lamp-name hearing the name as the line began
    (`its answer is played: lamp-name heard "Hey Lamp" at its start`, `lamp-name heard the name near, at …, by the
    line's start`, `its first word is a sentence of its own, more is said after it, and lamp-name heard it near`, `its
    name, heard in the room's sound, counts by: its hearing at the line's start`, or a hearing that `began N ms into the
    line` with N at most 1000): 34 requests in the quiet run, 60 in the busy one. A floor for live, since the journal
    shows the hearing only on some lines;
  - **on every line:** heard on each.
- **The matcher:** `look_asked::forces` at `0a22318066` (this pull request's head when counted, 11 Dec), run by a
  temporary test that was not committed: for each line, `heard_named(line, named)`, `name_led(line, reading)`, then
  `forces(line)`.
- **`…_man_only`:** the same two readings with `NAMED_STAND_INS` cut to `"man"` alone, to count what holding the
  person-name stand-ins (Lynn, Len, Lan, …) to the same rule costs.
- **The scenes as written:** each scene's question from `scenes.jsonl`, as heard.
- **`call_written`:** `man` where the speech to text wrote the set's "Hey Lamp" as "Hey, man." (or "Hey man"), `lynn`
  where it wrote "Hey, Lynn.", "Hey, Len." or "Hey, Lan."; else `-`.

A look question is **caught** when any line heard for its scene is forced; N is the look scenes with a line heard.

## The figures

| | Quiet (19:01) | Busy (13:32) |
|---|---|---|
| Look questions caught, as heard | **31 of 86** | **30 of 87** |
| With the journal's hearing | 41 of 86 | 55 of 87 |
| On every line | 73 of 86 | 66 of 87 |
| No-look lines forced, even on every line | 0 of 25 | 0 of 18 |
| Other lines forced, even on every line | 0 of 48 | 0 of 48 |
| Lines written "Hey, man.": for look questions / no-look ones | 3 / 0 | 17 / 4 |
| Of those, forced as heard / with the journal's hearing | 0 / 0 | 0 / 7 (none for a no-look one) |
| Lines written "Hey, Lynn.", "Hey, Len." or "Hey, Lan.": for look questions / no-look ones | 8 / 1 | 3 / 0 |
| Of those, forced as heard / with the journal's hearing | 0 / 1 | 0 / 2 |
| Look questions the person-name stand-ins' rule costs, as heard / with the journal's hearing | 2 / 1 | 2 / 0 |

The scenes' questions as written: **79 of 87** look questions forced, **0 of 13** no-look ones.

## Against the figures first cited

First cited (the matcher at `40f4edc566`, 9 Dec): as heard 32 and 30, with the hearing 42 and 56, every line 75 and
68, as written 81 of 87, the stand-ins' cost 3 and 2 as heard, 2 and 0 with the hearing; no-look and other lines as
here. The matcher since dropped "what does/do the … say" (the Reviewer-lead's P2 at `34844d2e3f`: "the" names a thing
said before as well as one in view). That is the whole difference: the set's read-11 ("Hey Lamp, what does the sign
say?") and read-13 ("Hey Lamp, what does the display say?") as written, and 4 heard lines of read-11, read-13 and
read-02, are no longer forced; every other line reads as it did.

## What is left out, on purpose

The heard words, the sound, the stills and the journals' lines: the rows hold scene ids, request numbers and flags only.
