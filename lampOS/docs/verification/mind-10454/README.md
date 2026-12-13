# On-lamp mind comparison · #10454

This is a measurement branch for the lamp-dbda holder. Never install it as a product service.
The holder owns the exclusive lamp lock, the inactive updater, the temporary profile,
the adapter process, the independent recovery timer and the final proof of restoration.
The child never stages a unit, changes a sign-in, opens a tunnel, starts another recorder
for speech, or takes or releases the holder's lock.

## Before the slot

Use the reviewed commit of this folder with Node 22, Git and Python 3.12. Keep the
reviewed #9658 reader commit `d9bed9571c9967b63fbff33086333657d5819569` in the
checkout's object database. Run `node --test *.test.mjs` here. Tests use local
synthetic data only. No task or speech is sent to a lamp.

1. Verify the exact 19938-based voice binary in [#10455](https://github.com/autonomous-ai/lampOS/pull/10455).
   The 20165-based [#10469](https://github.com/autonomous-ai/lampOS/pull/10469) is separate.
   Pin the adapter and the two temporary voice environment values from the draft.
   Keep product hearing, eyes, permissions, privacy, volume and mute unchanged.
   Require an empty desk, permission to play, a known boot and stable service invocations.
2. Verify the default file is absent before staging. Do not call the app setter.
   A restart of lamp-tasks could load the temporary choice. Stop if its invocation
   changes. Record the original state and arm independent recovery before the child.
3. Use the frozen 9 Dec Scene A v2 files A0 through A14, each once at the same level
   in each block. The v2 inventory starts with a85941f7. The old inventory in Git is
   different. Keep `scene-a-inventory.tsv` and `clips/` alongside the private player.
   Each input must be mono 16 kHz 16-bit PCM matching the inventory. Last voiced frames
   come from the pinned last_voiced.py on the actual clips.
4. Render the optional fixed inputs offline once on the holder with
   `node render-task.mjs NEW_TASK_DIR` and `node render-look.mjs NEW_LOOK_DIR`.
   Move only their WAVs to clips and their task.tsv and look.tsv inventories to
   the run directory. Do not stage objects or save any camera frame. Omit a leg
   which is not ready. No extra leg can precede the four talk blocks.
5. A clean player directory, pilot receipt and the holder's safety timer are required.
   Run the child only with the reviewed holder wrapper. No live defaults exist.

## What runs

The adapter sees loopback chat with a dummy bearer. It reads engine-default.json.
The four talk blocks are autonomous, claude, codex, autonomous. Autonomous uses
the adapter's immediate 503 and the voice's original hosted client. Record that
extra local hop in any comparison. A 503 on an agent turn is a fallback.
Repeated autonomous blocks remain separate. Never infer the answering agent
from the file alone.

Each block begins with a timed file check or switch, a live Hermes target read
and an answered warm check. The score separates this first transaction from
the first measured question and first played reply. Time includes the control
round trip and readback. The selection check must use the same running tasks
and voice. An unknown choice, changed service, foreign file or missing evidence
cannot establish a clean switch.

The optional function probe runs after talk with claude selected. The lamp's
own target must still list Hermes first. A synthetic acoustic request asks for
one arithmetic task on the lamp without naming an engine. A second clip can
confirm only a fresh matching preparation with exactly one pending task.
The child never confirms through a privileged protocol. Require an accepted
Hermes dispatch and observation. Failure to get the proof is inconclusive.
The optional look leg then plays the same five L clips under each setting.
An agent look requires an image-bearing request. No picture or words belong
in the evidence.

## Measurement and recovery

Use the holder's 70-minute child cutoff from staging start, inside the 90-minute
reservation. Stop the group on timeout and verify the run-specific recorder
is gone. A 0 means collection completed, a 1 means incomplete after confirmed
stop and a 2 or any unrecognized exit means uncertain. Treat either an unexpected
signal or an uncertain recovery as a hold. Never resume the night queue on
uncertainty. The holder independently verifies the default file is absent,
the original voice, tasks default and mute are intact, the adapter and recorder
are gone, and the timer and updater are restored per the parent card.

Keep the three native topics voice/turn, voice/timing and voice/playout,
the numeric stage projection and fixed route receipts only. The scored clock
is the question's last voiced frame to the first positive answer playout,
excluding a wait cue. Report cue-inclusive first sound beside it. This measures a
speaker event. Acoustic arrival remains unmeasured. Pair each play using its own
lamp-minus-Mac offset and the voice request plus decision time within 2 ms.
The reported voice interval from words to first chat event and the agent's
own first event use different starts. Show missing evidence, fallback, misses,
counts, median and nearest-rank p90 per assigned block and per confirmed route.
Fifteen questions per agent cannot establish #9658's 30-reply goal.

## Handoff to the holder

Do a dry check of the private player contract before opening a slot. The current
contract needs confirmation from the holder and the adapter owner. Keep this
revision off the lamp until both have confirmed it and a reviewer has read it.

The wrapper invokes `node live.mjs` in this folder with the following environment.

| Names | Required values |
| --- | --- |
| MIND_T0, MIND_END | Integer Unix seconds at staging start and exactly 4200 seconds later |
| MIND_RUN, FOLLOW_DIR | Absolute paths to a new private run directory and a fresh RAM follow directory |
| MIND_SWIN | Absolute path of stage_reads_window-v2.py with the SHA-256 in live.mjs |
| LAMP_SSH | Holder's existing verified lamp-dbda SSH alias |
| MIND_BUS, MIND_ROOT | Lamp paths to lamp-bus-lv and its bus root |
| MIND_RULE | Observed words rule for the player |
| MIND_PLAYER_SHA, MIND_FOLLOW_SHA | Independently reviewed SHA-256 of live-play.sh and live_follow.py |

Use the player's local timezone. The playlist is a tab-separated live-playlist.tsv
with n, id, file and level. Use consecutive one-based rows, clips/ID.wav and a
positive level. The player handles ONLY=check separately. Measured segments
take inclusive START and END. Keep the check receipt and each segment's plays
table with n, id, start_ns, end_ns and lamp_minus_mac_ns. The lamp needs GNU
coreutils, systemd, jq and the existing noninteractive sudo rules. A switched
file is a link to the run's private marker. The holder can find its name and
recorder namespace in child.json. Never remove a foreign file in recovery.
Keep the device under exclusive control during all checks and changes.

After recovery, the holder supplies requests.json from the adapter's private
numeric receipts in the run folder. It is a time-ordered JSON array, one
entry per POST including 503s. Each entry has at (lamp Unix ms at request
start), arm (autonomous, claude or codex), status (200 or 503), first_ms
(first agent event delay or null), still and tool (booleans). Preserve all
rounds. Never rebuild these fields from the intended block order.

Run `node score.mjs RUN_DIR NEW_OUTPUT_DIR` offline. Read report.json together
with collection.json. A successful collection alone proves neither an agent
reply nor a task dispatch. A missing or ambiguous receipt cannot verify a
route. A tool round must precede a final answer. Report a task pass only if
the newly prepared task was accepted and observed on Hermes. Keep raw
material private. Share aggregate figures and exact code and binary hashes.

## Temporary profile and timing boundary

The holder sets `LAMP_VOICE_LOOPBACK_SERVICES=on` and
`LAMP_SECOND_DEEPSEEK_BASE_URL=http://127.0.0.1:8791/v1` for this arm.
Require both sessions ready at GET /health on port 8791. The tasks state
and store directories remain private to lampos (0700). Its temporary file
is 0600. Verify that the adapter can distinguish both choices and absence
without broadening access to the store. A permission failure may look like
autonomous. Stop if the setting cannot be read.

After the last clip in each block, keep the setting unchanged until the
pinned reader's 25-second window has closed on the lamp clock. Only the
remaining part of that window is waited out. This keeps a subsequent check
or task from being scored against the preceding question.

The last voiced frame time on the lamp plus the measured answer latency gives
the matched playout time. Every related POST, available first event and voice
marker must precede that playout with at most 10 ms allowance for timestamp
rounding and journal delivery. Later evidence leaves the assigned latency
intact and the speaker's identity unknown. The earlier wait cue is never used
as this boundary.
