# The lamp's experience eval (first builder, 30 Nov 2026)

> The scripts use the new-OS names: `pai-voice`, `pai-name`, `pai-policy`, `pai-actions`, `pai-controls`,
> `pai-schedule`, `pai-body` and `pai-skills`, and `PAI_` switches. The readers also take journals saved before the
> rename (`lamp-*`, `LAMP_`). Kept lines and scores keep the `lamp-*` program names, so old and new results compare.

The voice-arm reader accepts receipts saved under the former repository name
and preserves their original bytes. New receipts use `autonomous-ai/physical-ai`.

Scoring and recording were corrected on 1 Dec 2026 (`experience-score/2`).
The pre-change files are retained as `*.before-tests-0500`. This is local tooling;
no device run is needed to rescore saved evidence.

```sh
python3 -B -m unittest -v test_score test_recording
python3 -B rescore_all.py --output repairs/tests-20261201-0500/corrected-table.txt --evidence repairs/tests-20261201-0500/corrected-evidence.json
python3 -B rescore_b.py results/<run-base-without-extension>
```

The rescoring commands preserve original journals, JSON and logs. The table and
derived JSON must use new paths. A journal without playback metadata is listed
as journal-only; its scene counts and timings are unknown. The R5 run at 05:11
has this limitation after the earlier missing-`expect` integration error.

New recordings store a flat list of every utterance: warmup, C seeds, B call,
B question, and each scored line. Fixed roles, unique IDs, counts, `expect`, and
Mac `t0`/`t1` times replace text, truth answers and voice names. B's question also
records `call_start`, `call_end` and `question_start`. Non-scored utterances still
establish ownership boundaries. A `.plays.json` checkpoint is replaced after each
record, and the complete playback JSON is saved before scoring. A scoring or
restoration failure therefore does not erase already recorded times.

Scene C (Core Loop, 11 Dec, #10173) is 12 scored lines a block in every arm: the
2 seeds are scored, and every follow-up is played. One answered is followed 6 s
after the lamp's answer ends, as before; one after a miss is said as a fresh call,
its whole question with the name (`scenes.FOLLOW_NAMED`: "Hey Lamp, what is the
capital of Portugal?"), at least 9 s after the line before it ended (later when
the outcome wait ran its 14 s), with the same truth, and is marked `named` in the
plays and lines; `ab_report.py` prints each arm's named lines answered. Before, a seed not answered skipped its chain and
a miss ended it, so an arm's own misses set C's count and `compare` refused the
pair as `unmatched_opportunities` (coreb on lamp-dbda: C 4 against 0). `compare`
is unchanged. `ab_report.py` also prints each arm's known bad moments per
scene-hour (the scorer's exposure), every row's and the voice lane's
(`calls_not_answered + speaking_over_person + unprompted_room_answers`, with the
most its unknowns could add), whether or not the compare gives a verdict.

Which rule held a line meant for an answer (#10173): `journal_counts.py` keeps a held line's trailing rule tag
alone (`(PAI_SIMPLE_CALL)`, `(#4285)`: a switch name or an issue number the voice writes, never the reason's
words; anything after the tag keeps plain `held`), each scored line carries it as `held_by`, and `ab_report.py`
prints per arm `scene A held, by rule: PAI_SIMPLE_CALL n, …` (an untagged hold is `other`).
A name's join (`PAI_SECOND_NAME_CARRIES`) keeps its why whole, both `request N is said by the name of request M:
{why}` and `… is not said by …: {why}; it is judged as its own`, but only when the why is in the closed grammar of
the voice's own phrases (face counts, cosines, request numbers and ms; `journal_counts.CARRIES_WHY` / `_NOT`). Any
other said-by why keeps the count-only line, and any other not-said line is dropped. A line let out after a called
name held with the look (`… the call's line, let out (PAI_NAME_ALONE_LOOKS)`) is kept whole. It is that line's only
verdict, because the voice writes no `its answer is played` or `held back` line for it, so evaluation scores it as
answered, its reason `call` (#10671). Journals exported before this change lack the line, and such a line stays
`unknown` there.
It also prints, per arm, each bare call (B, G) the body moved for by 1 s after its end (`gesture called`, the
body's own line, not the voice's), and the A/B compared per scripted line with McNemar's exact sign test (#10173).
Its goal line counts a line meant for an answer bad when it is not answered within 5 s of its end (`ANSWER_WITHIN_S`:
held, not heard, late, or a first sound more than 5.0 s after it). An answer begun before its line ended
(`before_play_end`) is in time. Any other answered line with no `latency_s` (none measured, or `missing_question_start`)
is unknown, never guessed, unless the lamp spoke over it and did not yield. A hold line answered, at once or late, is bad.

Only validated pai-voice event grammars create request records; chat byte sizes
are not request IDs. Process IDs separate request epochs. Each request is owned
by at most one utterance, using its validated start diagnostic in the half-open
window from that utterance's start to the earlier of the next start or five
seconds after its end. There is no negative start allowance. Start lines are
conditional on stable, so a request with none starts at the end of its line, from
its `request N heard K words, the last M ms after the line ended` line
(`request_heard`); such a request sharing a play with a start-line request is
unknown, since a line end cannot be ordered against a request start. Verdicts
from the provider route (`pai-voice provider:`) count as the second route's do.
Requests with neither a start nor a heard line, overlapping plays, a boundary
within 1 ms (saved-offset rounding), and old gaps that contain unrecorded C
seeds remain unknown. A start within the clock uncertainty of a play's start is
that play's (`request_heard_in_play`) only when its heard line ended after the play
surely began and no other play could sound from the start to that line end
(#9784: play-at runs carry ~0.4 s, and start lines land 0.3-0.4 s after t0). A
request that heard 0 words with no verdict and no audio is nothing heard. This
allowance does not establish acoustic timing accuracy or bound clock drift.

The first attributable request's first verdict determines a direct answer or
hold. A subsequent answer after a hold is a separate later recovery. An earlier
request without a verdict makes the outcome unknown. B uses the recorded question
utterance; early call responses are separate. There is no inferred merged-call
success. Old B files have no component timestamps, so their automatic question
outcomes and early-call attribution remain unknown. The earlier manual B audit
is a different, qualified method and is not imported into automatic scores.

Latency reports A/C/E direct answers separately from B question answers. B needs
recorded question timing; negative intervals are excluded, never clamped. The
boundary is Mac play-process exit to the first journal speaker handoff, not a
measured microphone endpoint or acoustic onset. Interruptions use overlap with
individual speaker-piece intervals, including output already underway and
preserving gaps. Old B interruption membership is unknown because its combined
interval includes a silent pause. Original reminder due-to-speech estimates are
not copied into the corrected table because their output association was not
recorded. Future runs also keep the reminder's output association, latency and
overlap unknown until an event identifies its answer; the next speaker event is
only a candidate. No words, pictures, names or raw verdict explanations enter new score
output; verdict reasons become fixed classes.

The host runner uses the `LAMP` variable to select a lamp from the team’s lamp table. It plays a fixed scene near the lamp with `say`,
follows the lamp's journals (pai-voice, pai-name, pai-policy, pai-actions, pai-controls), puts the lamp back,
and scores. It works in counts and times only: pai-voice's journal carries word counts, not words, and nothing here
reads a person's words.

- `./run.sh` runs a played run (about 40 min); `./run.sh --real-use 24` scores the last 24 h of real use with
  nothing played. See `run.sh` for the flags and `hillclimb.md` for A/B.
- **Scenes** (`scenes.py`):
  - A: 20 calls;
  - B: 10 "Hey Lamp" and its question said as one line in one voice (20631+: a bare call is silent by design and the line must follow within 5 s in the caller's voice; `--pause` sets only G's pause);
  - C: 10 follow-ups in the 20 s window;
  - D: 15 min of room talk with a water timer due in the middle;
  - E: 6 room questions.
- **Rows:**
  - calls answered;
  - call-pause answered;
  - follow-ups answered;
  - unprompted answers to room talk an hour, with the window answers after the lamp's own speech shown apart;
  - interruptions (the lamp spoke over a played line);
  - reminder timing;
  - room questions answered (right or wrong is a human check);
  - speech end to first answer audio, p50 and p90.
- **Implicit rows** (played and real use), each a count, per hour and per active hour:
  - cut-ins;
  - stops;
  - pull-aways (slide closed or volume down within 30 s of the lamp speaking);
  - false starts (a wake with no answer or no words);
  - repeats (approximate: a line within 20 s of an answer with the same word count, ±1);
  - engagement (window follow-ups answered);
  - unprompted speech;
  - wakes;
  - Jev decisions.
- **On the lamp** (`lamp/`):
  - `call.sh` is sent ahead of each script: it brings `call()` for pai-actions' socket, so no helper file is kept on the lamp;
  - `precheck.sh [mark]` reads volume, softvol, drop-ins and pending reminders, and with `mark` refuses if one is due within 60 min;
  - `prepare.sh day-zone` binds a daytime zone over pai-voice for a night run;
  - `restore.sh` undoes it (moving the kit's own files aside, never `rm`) and cancels only what the run made;
  - `state.sh` reads what the team kit's put-back compares (`row-9784.sh`, README-FIRST.md).

  Never reboots, never touches journald.
- **If a run dies part-way:**
  ```
  cat lamp/call.sh lamp/restore.sh | ssh orangepi@<host from lamps.tsv> 'bash -s'
  ```

## Local answer judging and nightly comparison

Clock sampling opens one SSH ControlMaster in a private temporary directory for
each batch of five readings. Connection setup finishes before the measured
round trips; the fastest valid round trip still supplies the offset and half
its duration supplies the uncertainty. Samples cannot fall back to a fresh
connection if the master disappears. The master and directory are cleaned up
on success, failure, timeout, or interruption. No shared SSH configuration is
changed. The initial and final clock checks use separate batches.

The answer-judging limit remains **at most 0.1 seconds** of uncertainty, with
the existing final offset-drift check unchanged. `interleave.py` invokes the
same `run.sh`/`run.py` path for every block, so it inherits this fix without
changing arm transitions or the core-loop kit. Offline regression checks:

```sh
python3 -B -m unittest -v test_clock_sync test_recording test_answer_capture test_interleave test_core_loop_interleave
```

These checks simulate SSH; a lamp run is still needed to measure actual warm
round-trip latency and confirm that the 0.1-second gate passes on the device.

The architecture report and its measurement/95%-interval limits are documented
in [ARCHITECTURE_EVAL.md](ARCHITECTURE_EVAL.md). The interleaved output includes
this report; old saved recordings can be rescored offline without a device run.

See [ANSWER_CORRECTNESS.md](ANSWER_CORRECTNESS.md) for the optional empty-room
night capture, offline model and verification limits. `python3 -B interleave.py`
prints a four-block baseline/new plan without contacting the lamp. Execution
requires the explicit command flags described there; no live run was performed
during implementation. Missing measurements cannot produce a 100x claim.

## Optional host acoustic diagnostic (#9284)

See [ACOUSTIC_HOST.md](ACOUSTIC_HOST.md) for the opt-in `--acoustic-python`
command and bounded stopped-buffer analysis. Its column is labelled “acoustic,
qualification held (delayed-echo false positive), not room-validated”; the proxy headline and existing guards stay
unchanged. No room acoustic measurement has been performed by this integration.
