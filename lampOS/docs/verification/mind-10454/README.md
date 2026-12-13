# Saturday SET-2B comparison on lamp-dbda · #10454

This measurement branch is for the holder of the exclusive night lock.
The [19:11 plan](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7671945210)
supersedes the earlier four blocks and both optional legs. No additional task,
image, calibration prompt or agent belongs in this run.

## Before the slot

Use Node 22, Git, Python 3.12 and macOS afplay and afconvert. The checkout
must have reader commit `d9bed9571c9967b63fbff33086333657d5819569`. The
lamp requires the pinned bus tool, systemd, jq, GNU coreutils and existing
noninteractive sudo access. Run `node --test *.test.mjs` here. The live tests
replace the transport and the player in disposable copies and use synthetic
inputs. They cannot reach a lamp.

Set MIND_KIT to Saturday's sealed kit directory and MIND_SET to SET-2B.json,
both absolute. Run `node verify.mjs` on the holder Mac. This offline check
verifies the set, both slot indexes, campaign seal and 244 AIFFs against
[Saturday's hashes](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7671980008).
It converts the 100 targets locally only for last-voiced measurements. The
actual plays use the original AIFFs at volume 1.0. Keep the reader’s 5020 ms
frame label for position 22. Its rounded file length is 5019 ms. Reject any
overrun beyond that one millisecond of tolerance. No check clip is added.

The holder verifies an empty desk, consent for made voices, correct host
and build, working mute and privacy gates, updating held (verify --apply is off if the updater is active), exclusive lock,
independent recovery timer, absent engine-default.json and an unchanged live
Hermes tasks default. Stop on any unexpected access or setting. The child
never sets a profile, starts an adapter, restarts a service or changes mute.

## Three separate calls to node live.mjs

Each call takes a new private MIND_RUN directory (0700), fresh RAM FOLLOW_DIR
and MIND_PHASE from the table. Use the same MIND_T0 at staging start and
MIND_END exactly 18,000 seconds later, both Unix seconds. The holder enforces
that common deadline independently. Also supply MIND_KIT, MIND_SET, LAMP_SSH
(verified lamp-dbda alias), MIND_BUS (pinned lamp-bus-lv), MIND_ROOT (bus root)
and MIND_SWIN (absolute stage_reads_window-v2.py with digest in live.mjs).

| MIND_PHASE | Voice and adapter | Set positions |
| --- | --- | --- |
| before | Installed 19938, direct, no adapter or temporary settings | 1–10 |
| paired | [19938 draft](https://github.com/autonomous-ai/lampOS/pull/10455), adapter on lamp | 1–10 twice, 11–20 twice, through 91–100 twice |
| after | Restored installed 19938, direct, no adapter or temporary settings | 1–10 |

The holder verifies the [binary](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7671417503)
and adapter independently. Paired uses only `LAMP_VOICE_LOOPBACK_SERVICES=on`
and `LAMP_SECOND_DEEPSEEK_BASE_URL=http://127.0.0.1:8791/v1`. Verify the
adapter's single-setting reader and readiness first. Keep its log private.

Within each pair, autonomous goes first with the file absent and an immediate
HTTP 503 to the original relay. Claude follows with the marked file present.
The child checks or changes the file as lampos and checks live tasks on each
switch. The switch time includes SSH and file readback. Direct only checks
absence. No app setter or service restart occurs between paired blocks.
Keep the task directories private (0700) and the temporary choice 0600.

## What is measured

Wait for 45 seconds of continuous rest at phase start. Follow the
[Saturday procedure](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7672002871)
for wake, optional context, target, response waits and quiet gap. Wait out
the reader's 25-second window before another case. Never replay a miss.
Reject stale state, mute or presence, a dead tap or changed publisher.
Faces do not stop the run. A reported voice holds the next wake. Only
voice/turn, voice/timing and voice/playout are recorded on the lamp.

The five live taps use SSH pipes. Heard words stay in memory and immediately
reduce to the best distinct-word overlap against the synthetic target
(minimum 0.3, higher request number breaks ties). Only a finished lamp answer
for that request enters the private judge.jsonl. Keep the file off GitHub.
A miss stays in the denominator. The judges' packager must hide identifiers,
arms and order, independently shuffle two forms and count a pass only when
both judges pass correctness, brevity and character. Direct controls are
separate. Never expose the private mapping to the judges.

The player measures a lamp clock offset per target using the shortest of
three round trips after the SSH handshake. Each end time is the last voiced
frame relative to the target play start. Score cue-inclusive first sound and
first positive answer playout separately. These are speaker events. Report
chat_first_ms from the voice line end, words_to_chat_ms from the final words,
and the adapter's first text from its request start. Keep misses, fallback,
unknown answers and incomplete replies visible. A verified route requires a
matching target request and voice and adapter evidence no later than answer
playout plus 10 ms for timestamp rounding and journal delivery. Direct relies
on the holder's proof of the unmodified profile.

## Handoff and scoring

The child writes progress-N.json per block. The private judge file grows
by one row per case. Use only completed blocks. At paired blocks 2 and 6
use through-2 and through-6 once collection.json appears there. A failed block 6
provisional read does not invalidate the final collection. Block 2 must pass the gate below. The holder supplies
a time-ordered requests.json in paired inputs, including 503s, one entry per
POST with at (lamp start Unix ms), arm, status, first_ms (or null), still
and tool (booleans). Direct phases need no adapter input.

With MIND_SET still set, run `node score.mjs INPUT_DIR NEW_OUTPUT_DIR`
offline for each snapshot or final phase. Use report.json for assigned and
verified counts, medians, nearest-rank p90, category counts and switch checks.
Compare both direct controls to the same ten autonomous positions only.
A provisional prefix is never a full result.

## Stop and restoration

An exit of 0 means collection finished. A 1 means incomplete with confirmed
cleanup or no start. A 2, signal or other exit means uncertainty. Hold on
uncertainty. Never continue automatically after a failed phase. The holder
owns the independent timer and final recovery. Use child.json for the
[unique names and finite reader commands](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7672031900).
Stop only this run's processes. Remove only the matching marked choice after
verifying identity and contents. Verify absent default, original voice,
tasks default, mute, no adapter, taps, players or recorder, and restore the
updater and timer according to the parent card. Keep raw data private.

### Follow-on answers

Apply the [post-Saturday correction](https://github.com/autonomous-ai/lampOS/issues/9695#issuecomment-7652400476)
to both arms. The target window opens 100 ms before the question and closes
after the final quiet wait. Keep apostrophes inside lowercase word tokens.
Join lamp pieces for each request in arrival order. Append completed lamp-only
continuations in ascending request order separated by one space. Keep the
numeric follow_on_requests in the timing ledger. No hearing anywhere in
the phase may name a continuation. Exclude speech from before the target,
speech interleaved with the primary and speech beyond another hearing.
An unfinished selected reply or continuation yields no judge text. Saturday's
historical 42/100 used the earlier driver and omitted two follow-on answers.

## First-pair gate

The [19:31 ruling](https://github.com/autonomous-ai/lampOS/issues/10454#issuecomment-7672234266)
allows 18,000 seconds total. Run Claude alone with the lamp's own declared
functions and no adapter web option. The holder binds adapter hashes,
verifies readiness and archives its run folder on restoration.

After block 2 the child pauses for at most 15 minutes within that same deadline.
The holder supplies through-2/adapter.jsonl, runs the separate offline
checkpoint reader and posts counts on #10454. The reader writes counts.json
with integer claude and collection_sha256 of the exact collection.json bytes.
Fewer than eight verified Claude answers immediately stops the comparison.
The PM gave advance release in #10454 c7672363929. At verified 8–10
the holder under lock must immediately and atomically
write decision.json there with those same values and decision set to
`continue`. A stop, mismatch, missing decision, failed snapshot or timeout
returns 1 after verified cleanup, or 2 on uncertainty. Never start block 3
without release. Block 6 has no pause.

### Holder evidence for #10454 c7672363929

The card never changes schedules. On each played tools row in collection.json
use target_start_ms and reply_wait_end_ms (lamp Unix milliseconds). Shrink
both ends by uncertainty_ms, which includes half the larger sampled RTT,
offset drift, wall versus monotonic skew and rounding. Require a strict
interior creation, a clean capture, tap_continuous true and heard_requests
exactly [target_request] with a non-null target. This distinct set includes
partial hearings from before sync through the trailing quiet gap. Tap exit,
sequence loss or changed boot aborts capture. Missing proof means hold.
The holder checks new IDs against both fingerprints and owns any final
product cancellation. Keep receipts private.
