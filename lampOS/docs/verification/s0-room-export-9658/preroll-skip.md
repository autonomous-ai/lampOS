# A recording gap before the scheduled question

This host experiment tests a narrow way to recover an acoustic measurement when a single native sequence skip falls entirely in the 650 ms lead-in. It keeps the original scoring result whenever that result already supplies sound marks. On the frozen synthetic fixture, the three eligible gaps recovered the same question edge, answer edge, request identity and direct-opening grade as the intact recording.

The alternate window begins 350 ms before the scheduled question. Its right edge stays at the original boundary. The exporter verifies format, source, boot, header and native sequences and clock continuity over the entire original window. It permits exactly one native sequence step of two with 35–45 ms between the adjacent blocks. The first surviving block after the skip must already have ended before the alternate window starts. All samples used to score the question and answer come from the same uninterrupted interval.

The ordinary onset search must fit inside the recording, from 300 ms before the scheduled audio to 1,600 ms after. The original reference match, acoustic onset detection, detached-sound check, and two word decodes must pass. At least 5,020 ms of original recording must follow the first attributed answer word. The export records the basis as `intact_after_preroll_skip`.

Both the one-slot microphone mailbox and an explicit capture close can produce a native sequence skip. A gap alone cannot identify the cause or its acoustic contents. A preliminary experiment that simply shortened every window also admitted two invalid controls, one with missing bus headers and one with a publisher restart. Checking the entire original window rejected both. [Build 18572 capture close](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/ears/src/privacy.rs#L321) · [Microphone mailbox](https://github.com/autonomous-ai/lampOS/blob/4a4279679eaecbb48c74e9dc14021c168a344e68/lampOS/crates/ears/src/pcm.rs#L174)

| Synthetic fixture | Result |
|---|---|
| All ten intact plays | All ten complete output records matched the original scorer. |
| Three single native skips in the discarded lead-in | All three recovered the intact marks and passed the original word checks. |
| Two plays with an additional skip, two with a later skip, one missing bus header, one publisher restart, one invalid mic source | All seven retained the prior refusal. |

For s0, the number of applicable plays requires the holder’s independent aggregate gap census. This experiment adds no field measurements. The Friday acoustic baseline still has two timed replies.

Run with the original scorer from 5657c4f81, the existing room decoder environment in `ANSWER_VENV` and its local model in `ANSWER_MODEL`. Use a Python 3.12 environment with NumPy and SciPy.

```sh
git show 53967c1f6a:lampOS/docs/verification/s0-room-export-9658/room_marks.py > /tmp/original-preroll-9658.py
python3.12 -IB verify_preroll.py SCORER_DIR /tmp/original-preroll-9658.py
```
