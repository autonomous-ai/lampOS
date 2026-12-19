# Real-voice wake block scoring

`wake_score.py` reads a saved **pai-name journal** (`lamp-name` in exports from before the rename) and operator
block marks.
It performs no device access, audio capture, speech recognition, or model calls.
Output contains opaque block labels, model hashes, times, scores and counts only.
Do not put people’s names or utterances in block labels. Raw journal messages are
never copied to output, including error messages.

Run on the Mac that holds the kit:

```sh
cd ~/lamp-tools/experience-eval
python3 -B wake_score.py --journal results/real-voice-name.journal --blocks results/real-voice-blocks.json --format json > results/real-voice-wakes.json
python3 -B wake_score.py --journal results/real-voice-name.journal --blocks results/real-voice-blocks.json --format table
```

For today’s detector running with `--near 0.5`, rescore the **near hearing
peaks**, using the same journal and block marks:

```sh
python3 -B wake_score.py --journal results/real-voice-name.journal --blocks results/real-voice-blocks.json --source near --near-bar 0.5 --format json > results/real-voice-near.json
python3 -B wake_score.py --journal results/real-voice-name.journal --blocks results/real-voice-blocks.json --source near --near-bar 0.5 --format table
```

`os/docs/name.md` documents `--near` and its count-only journal line. The
producer writes exactly `pai-name: near its name: score=0.815 began_ms_ago=320` (`lamp-name: …` before the
rename).
The same format is accepted inside journal JSON’s `MESSAGE`. **No bus tap is
needed.** A tap-file adapter is not provided because the producer already logs
these events.

`--source near` selects only that stream. It never adds `heard` lines, pairs
nearby timestamps, or falls back to `heard` when near records are missing. A
0.815 peak counts at 0.80 only; a 0.850 peak counts at 0.80 and 0.85. The same
hearing present on both streams therefore counts once in each separate report.
Use the default `--source heard` report for actual wake lines.

`--near-bar` records the operator-declared near setting for all blocks in this
invocation; split invocations when that setting changes. It must be at least
0.05 and below every declared active `logging_bar`. In near mode, each block’s
`logging_bar` in the output is the selected stream’s floor, and
`wake_logging_bar` preserves the input’s active wake bar. Omitting `--near-bar`
leaves that floor unknown. The near report flags requested bars below this
floor, rather than below the higher wake bar.

JSON schema is now `wake-block-score/2`, with explicit `source`. Near mode uses
`near_hearings`, `logged_near_hearings`, `call_near_hearings`,
`room_near_hearings`, `near_hearings_per_said_call`,
`room_near_hearings_per_hour` and `unassigned_near_hearings`, instead of claiming
these are actual wakes. Both modes retain block `by_bar` and
`by_model_and_bar`. The table labels room crossings as false **candidates**.
The default heard mode preserves its earlier metric names.

Near peak rescoring uses real retained scores below the wake bar. It is still
not an exact replay of changing `--least`: `crates/name/src/said.rs` keeps
separate `Hearings` state for near and heard, closes at a threshold crossing or
800 ms maximum duration, and holds off for one second. Different thresholds
can therefore change segmentation and suppression. Speaking/moving gates and
missing capture remain outside this report; zero near lines alone cannot prove
complete capture. Individual-call recall still needs per-call attribution.

Use a single nonoverlapping journal export in `journalctl -o short-unix`,
`-o short-iso-precise` (explicit timezone), or `-o json` format. JSON records must
identify `_SYSTEMD_UNIT=pai-name.service` (or `lamp-name.service`), `__REALTIME_TIMESTAMP` (microseconds),
and `MESSAGE`. Short text records must identify `pai-name` (or `lamp-name`) as the emitting unit.
This command only **reads** that existing file; it does not collect a journal.
Date-less `short-precise` wake lines are rejected: the scorer will not guess a year
or timezone. Invalid wake records cause exit 2 and no partial report. Empty
journals have zero *logged* events, not proof that logging covered the blocks.

The marks file is a JSON array. Example (synthetic hash and times; replace them):

```json
[
  {
    "name": "model-a-calls-1",
    "model_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "kind": "calls",
    "start": "2026-12-01T10:00:00+07:00",
    "end": "2026-12-01T10:05:00+07:00",
    "calls_said": 20,
    "logging_bar": 0.90
  },
  {
    "name": "model-a-room-1",
    "model_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "kind": "room_talk",
    "start": "2026-12-01T10:05:00+07:00",
    "end": "2026-12-01T10:10:00+07:00",
    "calls_said": 0,
    "logging_bar": 0.90
  }
]
```

Each name must be unique and contain only letters, digits, underscores, periods
or hyphens (at most 80 characters). Model hashes must be full SHA-256 values.
Times accept Unix seconds or ISO 8601 with an explicit timezone, using the same
clock as the journal. `calls` blocks require a positive operator count;
`room_talk` blocks require zero. No overlapping blocks are permitted, even across
models. Adjacent blocks use `[start, end)`: a line at the boundary belongs to the
later block. Ownership uses **journal emission time**, not `began_ms_ago`.

`logging_bar` is optional metadata for the detector’s active `--least` during
that block. The report explicitly flags each requested bar below it, or unknown
when omitted. This metadata does not change which logged events count.

In default heard mode, every `pai-name: heard its name: score=...` line (or `lamp-name: …`) counts once, including duplicate
lines. `near its name`, passed-over hearings, other services and startup messages
are excluded. Scores must be finite and within [0, 1]; known count-only suffixes
(`began_ms_ago`, `rescued`, `after_speech_ms`) are accepted. Unrecognized wake
formats fail closed. Events outside all blocks are counted as unassigned.

The heard-mode JSON includes each block’s wake times/scores and counts at **0.80, 0.85, 0.90**
(inclusive, using the logged decimal score), plus totals per full model hash/bar.
The table shows call wake events / operator calls said, room false wakes, and
logged false wakes per room-talk hour. Room duration is the sum of marked
room-talk intervals. Missing block types show unknown, rather than a fabricated
zero denominator.

A block count alone cannot match each wake to a distinct call. The numerator is
therefore **wake events in call blocks**; it can exceed calls said. JSON leaves
`unique_calls_heard` null. Do not use that event ratio as individual-call recall.
Each qualifying event in a room-talk block is a false wake by the operator’s
zero-call declaration.

These are descriptive counts from the retained journal. A 0.90 run does not log
all potential 0.80 wakes. Re-filtering it cannot recover lower-bar misses, or
simulate changed gating and cooldown behavior. Even a logged score exactly at a
bar is rounded to three decimals by the producer. No counterfactual recall or
full logging coverage is claimed. The model hash and said-call count come from
the operator; the scorer does not verify the installed model.

Validation:

```sh
python3 -B -m unittest test_wake_score -v
```
