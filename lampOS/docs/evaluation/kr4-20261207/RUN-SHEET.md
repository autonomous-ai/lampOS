# Recorded-build baseline: one operator sheet

For #9660, on either dbda (PM operates under the owner's played-test approval, reported 7 December) or 52e6
(Fifth operates, after its 07:00 gate and the approved slot). Fourth does not
contact either lamp. **Wait for the kit read and the lamp holder's approval.**
This sheet does not grant either. The commit containing this sheet and
`kit-lock.json` pins the local kit. Its archive/location and read are on #9660.

## Scope and time

The frozen `baseline-block.json` schedules 50 side-talk turns (20 idle, 15
post-wake, 15 conversation), 10 wake calls and 5 follow-ups. It selects cases by
fixed SHA-256 order before outcomes. This is the first partial baseline block,
not the full 200/100/50 sample. All unrun or failed-setup cases remain unknown.

Reserve up to 56 minutes for the run/cleanup and four minutes for final human checks. Playback has a
50-minute application deadline, including prompts and gaps. An independent
supervisor begins shutdown of its owned process group after a 55-minute wait,
with cumulative 10/3/3-second interrupt/terminate/kill budgets. It checks for
live members on normal exit too, keeps the leader unreaped until cleanup ends,
and ignores repeated cancellation during teardown. If termination cannot be
verified, it reports failure. These are application/cleanup budgets, not a
guarantee against a stalled OS, process creation or terminal I/O. Capture,
cleanup and final receipts normally finish within 55 minutes. Slow replies or operator pauses
can leave scheduled cases unrun. Never hurry a pending answer or replace a
failed case to reach the count. Capture stops on errors and preserves partial
files. No rate or device PASS is generated automatically.

Prepare the clips and verify the kit **before** the lamp slot. The program
changes no lamp settings or installed files. It opens read-only SSH commands
for receipts, clock samples and a bounded journal follower. It records from the
operator's Mac microphone and plays prepared clips from the Mac speaker.

## Before the slot

Use the existing Mac 2 Python environment, which has Python 3.12.10,
`sounddevice 0.5.6` and `cffi 2.1.1`. On another Mac, use an environment with
these dependencies and transfer the same hash-checked kit and prepared assets.
Do not substitute old `experience-eval/run.py`: it uses old scripts, reduces
verdict reasons and does not retain this continuous response recording.

```sh
PY=/Users/autonomous/lamp-tools/experience-eval/.venv-answer/bin/python
KIT=/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kr4-scoring-kit-20261207
DOC=/Users/autonomous/harnesses/worktrees/autonomous-os/brave-fjord/.harness/kr4-baseline-kit/lampOS/docs/evaluation/kr4-20261207
(cd "$KIT" && shasum -a 256 -c SHA256SUMS)
(cd "$KIT" && "$PY" -B -m unittest -q test_score test_run_baseline test_capture test_bounded_run review_probes watchdog_regressions)
"$PY" -B "$KIT/run_baseline.py" dry-run --corpus "$DOC/corpus.json" --lock "$DOC/corpus.lock.json" > /tmp/kr4-block-check.json
cmp "$DOC/baseline-block.json" /tmp/kr4-block-check.json
```

The 162 supplied clips contain 534.55 seconds of speech. Speech plus the
minimum observation gaps takes 41.41 minutes, before lamp replies, operator
confirmations and staging. That leaves limited slack; unrun cases stay unknown.
The assets were rendered locally to files, without playback, using
Samantha and Daniel at 170 words/minute. One voice stays fixed for every line
within a case; shifting recipient must not change speaker identity. Verify all
clip hashes against `assets/assets.json`. If assets are absent, the preparation
command is below; it refuses to overwrite a directory. Save the new manifest
and get it reviewed before use. Both lamps should use the same prepared bytes.

```sh
"$PY" -B "$KIT/run_baseline.py" prepare --corpus "$DOC/corpus.json" --lock "$DOC/corpus.lock.json" --assets "$KIT/assets" --voice Samantha --colleague-voice Daniel
```

The operator fills a private `rig.json` from the supplied `rig.template.json`.
Use a trusted lamp inventory/previous receipt for `expected_machine_id_sha256`,
not a guessed host label. The runner checks `/etc/machine-id` and the running
voice/name binaries against that identity and the matching pinned release, 18217 or 18263. New dbda
rounds are expected on 18263. `before.json` records the actual build before the
guard runs, including a refused build; a refusal starts no capture or playback.
Keep different builds as separate baselines. Use the operator's
existing pinned SSH alias/key; no credentials go in the kit.

Use the Mac's built-in speaker at a fixed recorded position, about 0.6 m from
the lamp microphone. Start at a recorded modest level, such as 30/100, and
verify conversational loudness without clipping. A slider number is not an SPL
measurement; record measured dBA if available, otherwise mark it unmetered.
Keep the level and placement unchanged. Select a known response microphone that
captures **both** the stimulus speaker and the lamp's own speaker. Check a short
retained sample through the operator's normal approved recording procedure;
do not mark `response_mic_checked` from device enumeration alone. Record the
microphone name/index, sample check and Mac audio route in the rig.

For staged side-talk context, two consenting people enact the primary-speaker
and colleague roles. Follow `CORPUS-AUDIT.md`: the primary actor faces Lamp for
a wake/setup and turns toward the colleague for side talk. The primary actor
stays silent while the synthetic clip represents their speech. Record this as
**synthetic acted speech**, not human speech. If people/facing are absent, label
it **audio-only diagnostic** and leave the unverified context unknown. Never
claim a visual or real-desk result from audio-only playback. Stop if an
unconsenting person enters. No private conversation is part of the script.

Record initial Mac speaker volume/mute, lamp light setting, and whether voice
is awake/unmuted. The lamp holder resolves a pre-existing mute/sleep problem
before starting; this kit will not toggle it. Keep at least 1 GB free. No other
program should play audio during the block.

## Run once in the approved slot

Set these six local values from the approved booking and rig. `$RUN` must be a
new directory under an existing private evidence directory. `$MIC` is the
verified numeric Mac input index; it is not the lamp's mic2 device.

```sh
LAMP_ID=lamp-dbda                 # or lamp-52e6
LAMP_SSH=YOUR_EXISTING_SSH_ALIAS
MIC=YOUR_VERIFIED_INPUT_INDEX
RIG=/local/private/rig.json
RUN=/local/private/kr4-baseline-block1
SLOT_URL=YOUR_APPROVED_SLOT_RECEIPT
"$PY" -B "$KIT/bounded_run.py" run --corpus "$DOC/corpus.json" --lock "$DOC/corpus.lock.json" --assets "$KIT/assets" --lamp "$LAMP_ID" --host "$LAMP_SSH" --mic "$MIC" --rig "$RIG" --out "$RUN" --approved-slot "$SLOT_URL" --consent-confirmed
```

Enter confirms a prompt, `s` retains an unknown/skipped case, and `q` stops.
Confirm each lamp setup only after its relevant spoken answer finishes. For
side talk, turn toward the colleague before the bridge/target. There is a
0.5-second gap after a colleague bridge. The target is followed by at least
30 seconds of continuous observation. If a reply is still pending, wait at
the prompt until it finishes or mark the window unknown. There is no automatic
claim that silence means a completed attempt. Verify idle/context timing as
specified in README; do not accept a prompt merely to keep the schedule moving.

The first recording is retained immediately, including partial runs:

- `response.wav`: continuous 16 kHz mono PCM from the Mac microphone;
- `audio-blocks.jsonl`: ADC/wall-clock stamps and frame offsets;
- `events.jsonl`: every setup/target start/end and operator confirmation;
- `journal.jsonl`: full local JSON voice/name/policy records, not reduced reasons;
- `before.json`, `after.json`: lamp/boot/service invocation, installed build,
  running executable hashes and environment/cmdline hashes;
- `clock-before.json`, `clock-after.json`: warm SSH clock brackets;
- rig, clip manifest, block, capture receipt and `SHA256SUMS.json`.

A wrong lamp/build is refused before starting. A missing journal stream, audio
overflow, discontinuity, clock failure or exhausted application budget stops
the round. Build, boot and service identity are checked again at the end:
a restart or build change invalidates continuity then; it is not a live restart
detector. If a restart/change is noticed, the operator must stop with Ctrl-C immediately
or `q` at the next prompt. A live journal follower alone does not prove service continuity. Keep the
records; do not rerun under the same name. Operator playback timestamps are
not acoustic endpoints. The later audit uses the recorded waveform and
strict boot/invocation/request joins. No recording has yet been made with
this kit on a lamp; the first approved run must check the recording chain.

## Put back and report

The runner stops only its own player, recording stream and SSH follower. The
supervisor owns the command's new process group and never selects processes by name.
It uses macOS exit notifications without reaping the leader, then checks exact
group IDs and process states. Zombies are terminated processes, not live
players. It verifies no live group members remain before the final reap; if
that check fails it does not claim cleanup success. Processes that deliberately
leave the group are outside this guarantee. Forced kill may leave no final
receipt/hash file; retain and audit partial artifacts.
The kit never changes system speaker volume, lamp light, voice mute or sleep, so it
has no hidden restoration writes. It checks the Mac volume/mute snapshot again.
The operator must still verify and record: original speaker level/mute restored,
light returned to its initial setting, voice awake and unmuted as agreed with
the holder, no audio left playing, and no test process still running. Restore
only changes you made, through the holder's normal controls. Do not kill by name.

Write `put-back.json` beside the receipt with time, those checks, changes made,
and any failure. Hash that file separately; do not rewrite the original capture
receipt. A false `put_back_operator_confirmed` in that original receipt is
intentional until the human's separate check exists.

Send only the directory location and receipt hash to the scorer/reader. Keep
response audio, journals and case maps local. On #9660 post attempted/unknown
counts per lamp, exact build and limits; do not post a side-talk percentage
until the independent audible/context audit is complete. The full sample and
the separate normal-desk hourly measure remain outstanding.
