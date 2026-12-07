# Reply capture in the shared operator kit

This is #9695's reply profile for the #9701 capture runner. It adds no second
recording rig. The baseline kit at b0de5bc68f remains frozen and separately
cleared. This extension needs its own exact-head read before operator use.
Fourth does not contact a lamp. The PM operates dbda after the KR4 block;
the other lamp's holder assigns its slot. No new lamp access is granted here.

## Frozen input and blocks

The input is Builder #3's #9698 at `0c1d4325d8`,
`lampOS/tools/reply-eval/data/physical/slot-{1,2}.json`. Each slot has 100
requests, 20 each of facts, context, uncertainty, tools and social. Preserve
that order. Blocks 1–5 take the next 20 IDs; there is no random replacement,
category conversion or KR4 scoring. Each lock pins the raw playlist, canonical
playlist, request freeze, full render manifest and every planned ID.

Each request plays a separate `Hey Lamp.`, its context turns in order, then
its unchanged target. Samantha and Daniel alternate by request; one voice
speaks every line of an item, at 170 words/minute. Slot 1 has 244 clips and
slot 2 has 245, including wakes. The manifest binds every clip to its ID,
index, role, exact text hash, voice, rate and full PCM hash. Missing, extra,
changed or truncated clips refuse before any lamp contact. No speech is
rendered during a run. The original clips remain local and are not committed.

## Interaction and timing

Before each request, the operator records a short scene note: props,
prerequisites, conversation carryover and starting test state. Use no private
details. Follow #9698's physical sheet for the cup/card scene, disposable
notes/apps/tasks and permitted restoration. A missing prerequisite is `not_run`,
not a substituted request. The kit itself changes no setting or test state.

For a wake, `r` and Enter records positive observed readiness without speech.
Silence alone is insufficient; use the build’s normal cue from #9698
`7d4bed6246`, `PHYSICAL-RUN.md`. A spoken wake must finish before continuing.
For each spoken reply, type `a` and Enter at the first audible reply, then `d` and
Enter only when the reply has finished and the lamp is ready. `e` records an
error. The first reply has 30 seconds to start and the turn has 60 seconds to
finish, both measured from input end. No start becomes `no_reply`; unfinished
speech becomes `cutoff`. A failed wake/context stops that item's remaining
inputs. It remains the first attempted request, with target-attempted false.
The operator records the outcome, final state and item-specific put-back,
then confirms no output is pending before another request.

These are manual observation markers. They do not establish physical audio
latency or answer correctness. Continuous audio and journal evidence must be
independently attributed and transcribed. Preserve cut-ins and missed markers;
do not rewrite them as timely answers. Input polling is at most 250 ms between
health checks, with no network request on that path. OS stalls can exceed it.

Ctrl-C stops immediately through the shared supervisor, including during
playback. `q` stops in an input prompt. An unexpected movement, lost observer,
service restart or unresolved pending speech requires a stop. Live restart
detection is not claimed; before/after receipts invalidate changed continuity.

## Bounds and evidence

Each 20-request block retains the shared 50-minute application deadline and
55-minute supervisor wait, followed by the same cumulative 10/3/3-second
cleanup. No block extends those bounds for a long answer. A stopped block
keeps partial evidence and every unattempted ID. Start no next block without
its approved slot. Five blocks fitting 90 minutes is not demonstrated.

Preflight records the installed build as found and requires the exact 18263
sequence, commit and voice/name hashes. An 18217 or unknown build is recorded
and refused before capture for this profile. The shared microphone checks,
clock probes, journal follower, speaker receipts, endpoint continuity checks,
owned-process cleanup and independent put-back remain in force.

The private output folder is new for every run and cannot overwrite an older
one. It contains the playlist, lock, block, render manifest, timestamped events,
continuous audio/ADC marks, full journal and before/after receipts. Its receipt
is `reply-capture/1`, not `kr4-capture/1`. It lists scheduled IDs, first attempts,
target-attempted flags and unattempted IDs; IDs outside this block are explicitly
not run *by this receipt*. Builder #3 combines receipts by ID and keeps the
first attempt. A rerun is separate evidence, never a replacement for a miss.
No automatic quality score or audible transcript is produced.

A clean exit means capture completed, not that every request was answered well.
Manual onset markers, scene/outcome notes and audio still need review. Failed
wake/admission attempts count; only a target whose player successfully launched gets a
target-attempted flag. This is not proof of physical audibility. A stopped playback is retained as an interrupted attempt.

## Review and operator handoff

The new local kit is `reply-scoring-kit-20261207` beside the frozen baseline
kit. Use this profile only with its lock and source hashes; do not overlay it
onto the baseline artifact being operated. `kit-lock.json` pins the helpers,
tests, playlists, slot locks and render manifests. The archive receipt on the
PR pins the complete transferable kit and clips.

This offline check prints a fixed block and contacts no lamp:

```sh
"$PY" -B "$KIT/run_baseline.py" dry-run --profile reply \
  --corpus "$KIT/reply-inputs/slot-1.json" \
  --lock "$KIT/reply-inputs/slot-1.lock.json" --sub-block 1
```

The run contract adds `--profile reply` and `--sub-block 1..5` to the shared
runner. It uses the supplied slot's playlist, lock and `reply-assets/slot-N`
folder. `prepare` refuses for this profile. The executable operator command
is withheld until Tests clears this extension; the existing baseline clearance
does not cover it. No new supervisor, recorder or direct device path is added.

## Host verification and limits

The original reply extension at `8e4a16e744` passed 131 supplied methods, but
Tests found the three additional issues described in the replacement protocol.
It remains held. This replacement fixes launch accounting, partial-line input
and positive nonverbal wake readiness. The shared replacement has 134 host/identity
methods plus 31 unchanged admission methods. The previous read passed eight
independent reviewer probes and three
finite partial-input modes passing. The final runner delta passes 42 methods.
The missing-identity correction also passes 33 focused methods.
All 489 clips and both slots' ten fixed blocks pass mapping/hash/PCM validation.

The original ten CLI dry-runs took 129.2–175.4 ms on Mac 2 (first 171.4 ms), from
local process start to plan output. These are not physical feedback timings.
No microphone, playback, lamp or hardware latency was exercised. Native tests
use fake audio, synthetic receipts and finite owned processes at nice 10.

The replacement shared kit and its exact source lock are in
[agent-operator-20261207](../agent-operator-20261207/README.md). Agent mode is
audio-only diagnostic and never claims the human observations above. The old
reply archive remains held; the replacement needs its own exact read.
