# Speaking only while a line is heard, and one face at the desk, 8 to 10 December 2026

`LAMP_EYES_SPEAKING_HEARD=on` and `LAMP_EYES_SPEAKING_ONE_FACE=on` (off unless
set, #9157). Offline only: the eyes' replay on a Mac and a Python copy of the
rules, never played on a lamp. These are the files behind every figure that
`eyes.md`, `switches.md` and `crates/eyes/src/speaking.rs` give for the two
switches, recounted on 11 Dec with each n/N.

## The sets and how a figure is counted

- **Desk:** the 2 to 4 Dec desk recordings (solo, exam, live fix, two
  person), labelled as in `../../speaking-lips-20261206/`: 31 talk
  stretches (`M`) and 377 silent ones. A talk stretch is caught by one `yes`
  from its start to 1 s past its end; a silent stretch is wrong when a `yes`
  falls in it and its audit label is `S` or `X`. "+n unlabelled" are flagged
  silent stretches the audit never labelled. The desk's "heard" is the
  scripted talk steps.
- **AMI:** 24 close-ups in 6 meetings. The rules were chosen on ES2002a,
  ES2002b, ES2004a and IS1008a ("chosen from"); **IS1009a and IS1009b are
  held out**. Counted in 2 s stretches while the person is seated (their face
  in at least half the stretch's looks): a talk stretch from 0.5 s into the
  person's talk, caught by one `yes` up to 1 s past its end; a silent
  stretch at least 1 s from any talk or noise of theirs, read speaking by one
  `yes`. "Heard" is every person's speech and vocal sounds in the meeting.
- **GRID:** 3 frontal talkers, 120 sentences, one stretch each.
- **The gate, simulated late:** HEARD takes a line as heard from 0.7 s after
  its first words until 2 s after its end; ONE_FACE's own reading uses
  1.0 s late and the same 2 s.
- **"Today"** is the Python copy of the product read (STEADY on). The
  replay's own states give 14/31, 2 (+1)/377 and 81.1% / 8.4% held out
  (`remeasure-new.txt`).

## How it was recounted

`counts.txt` and `counts.json` come from `counts.py`, a small wrapper (run
with `LAMP_VISION_EVALS` set to that checkout) that imports
lamp-vision-evals' own `tools/attention_climb` (`oneface.load` and `run`,
`oneface_v2.one_face_v2`, `rules.apply`, `score.score`, `desk.score`) and
prints the counts those functions already make. It was run twice: on the
replays as recorded ("old"), which the figures came from, and on #9639's
fixed replays through `tools/attention_fix_20261208/mirror` ("new"). The two
outputs are identical. The AUC is `tools/attention_climb/avsync.py` run
unchanged but for its output path; its result is identical to `avsync.json`.
`inputs-sha256.txt` hashes every file the recount read. `w3` in a session
column means 3 silent stretches wrong in that session.

## The figures

**Changed** marks a figure the recount does not support as worded.

| Figure as the docs give it | Recomputed (n/N) | File here | Original under lamp-vision-evals | Original's sha256 |
|---|---|---|---|---|
| HEARD: desk talk caught 28/31 (16/31 today) | 28/31 (solo 4/5, exam 5/5, live fix 7/8, two-person 12/13); today 16/31 | `counts.txt`, `search2.txt` | `data/attention-climb-20261208/search2.txt` | `67a3800c8aa00b17832f34a9ee9564cd881596190b0fe0a7c9e33c94a3a21fda` |
| HEARD: desk silent read speaking 0/377 (3/377 today) | 0 (+0 unlabelled)/377; today 3 (+2 unlabelled)/377 | `counts.txt`, `search2.json` | `data/attention-climb-20261208/search2.json` | `b262a5d68a1a3adf6162ad80f8dc6a739b1c5fc4eb53415c8fc862d5cf0a8be5` |
| HEARD: AMI held out 86.7% caught (82.2% today) | 1022/1179 (86.7%); today 969/1179 (82.2%) | `counts.txt`, `search2.json` | `data/attention-climb-20261208/search2.json` | `b262a5d68a1a3adf6162ad80f8dc6a739b1c5fc4eb53415c8fc862d5cf0a8be5` |
| HEARD: AMI held out 16.1% of silent read speaking (9.1% today) | 595/3687 (16.1%); today 334/3687 (9.1%). IS1009a 174/1041, IS1009b 421/2646 | `counts.txt`, `search2.json` | `data/attention-climb-20261208/search2.json` | `b262a5d68a1a3adf6162ad80f8dc6a739b1c5fc4eb53415c8fc862d5cf0a8be5` |
| HEARD: GRID 119/120 | 119/120 sentences (today 120/120) | `counts.txt`, `search2.json` | `data/attention-climb-20261208/search2.json` | `b262a5d68a1a3adf6162ad80f8dc6a739b1c5fc4eb53415c8fc862d5cf0a8be5` |
| HEARD: the mouth against the room's loudness, AUC 0.52 | 0.520 over 2 s (0.527 at 3 s, 0.534 at 4 s), 51,728 labelled looks, 10,211 of them talking, on the 4 meetings with mixed audio (ES2002a, ES2004a, IS1008a, IS1009a, chosen-from and held-out together); the mouth's movement alone 0.851 | `avsync.json` | `data/attention-climb-20261208/avsync.json` | `67a8c412eecedaa3706c25b30d249b91df004913f1cdc10395e8530f0ae1eb29` |
| HEARD: gate simulated 0.7 s late | `after=-0.7`, `before=2.0` (`oneface.BASE`) | `counts.txt` (last line) | `tools/attention_climb/oneface.py` | `920ba66ecf8f344d1d801b55cb8f41c2e5edaa7ff67d396f9c30072d9fecf86f` |
| HEARD: the same on #9639's fixed replay | every row unchanged | `remeasure-new.txt`, `remeasure-new.json` | `tools/attention_fix_20261208/remeasure-new.txt` | `b814aba153daf95cb780d566e5140e349804600c8965fb1736be152a533bab5a` |
| ONE_FACE: desk 30/31 (solo 4/5, exam 5/5, live fix 8/8, two-person 13/13) | 30/31, the same by session | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: 28/31 with HEARD alone | 28/31 | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: desk silent 0/377 | 0 (+0 unlabelled)/377 | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: gate simulated 1.0 s late | `LATE = 1.0`, `HOLD = 2.0` | `counts.txt` (last line) | `tools/attention_climb/oneface_v2.py` | `994e76a33328c6f074dc35d3a4ddc7ffce76cd2a884a2bb92902c917ac09c976` |
| ONE_FACE: AMI held out 47.7% of silent read speaking | 1759/3687 (47.7%); caught 1064/1179 (90.2%). IS1009a 518/1041, IS1009b 1241/2646 | `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` (% only) | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: 40.3% on the meetings chosen from | 2765/6864 (40.3%); caught 1236/1749 (70.7%) | `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` (% only) | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: against 16.1% with HEARD alone | 595/3687 (16.1%) | `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` (% only) | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: a floor at 0.0138 gives 28/31 and 16.8% | 28/31; 619/3687 (16.8%) | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: silent face's movement 0.0023 p50, 0.0111 p90, 0.0138 p95 (n 615) | the same | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| ONE_FACE: talking face's 0.0006 p10, 0.0038 p50 (n 435) | the same | `oneface-v2.txt`, `counts.txt` | `data/attention-climb-20261208/oneface-v2.txt` | `fbba0edc647bc69096c5c96b5f68b34e3ad841f66f222dde96beda8e05b76a0d` |
| **Changed:** ONE_FACE: 0.002 "leaves out about half of silent windows"; "0.002 is the silent face's median" | 259/615 silent fit windows (42.1%) move less than 0.002, and 155/435 talking ones (35.6%); 0.002 is just under the median, 0.0023 | `counts.txt` | made here, from `oneface_v2.py`'s own loop | `994e76a33328c6f074dc35d3a4ddc7ffce76cd2a884a2bb92902c917ac09c976` |

The prose the docs cite, `RESULTS.md`, mixes these with other work, so
`results-excerpt.md` holds only its three sections for these figures,
verbatim (lines 26-47, 101-134, 162-184; the original's sha256
`6eda67fcaffc2095de706d9b8a66f46f72f47f9946bba36fa3c0480f95c85760`).

## Off the repository

The recordings, the replays' per-look outputs, AMI's audio and its word
files stay on the vision builder's Mac and are not committed: they hold
faces and speech. Only counts, ids and hashes are here.
