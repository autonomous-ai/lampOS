# Runner-death recovery card — fresh renewal and owned fixture

14 December 2026, #10173. Core Loop. **Both lamp attempts stopped during
preparation. The 900-second recovery bound remains unmeasured.** The Lead's
helper runs this card on lamp-dbda in a booked 20-minute slot under the team
lock. Publishing these files does not start the card. Existing operational
runners stay pinned as before.

This first round kills the exact runner launched by its independent observer,
just after a successful normal renewal. It runs the found lamp-voice
executable with an empty test drop-in, restarts and verifies it, and temporarily holds the
updater with the reviewed `--apply off` drop-in. It does not select an old A/B
artifact or change a product setting. The lamp's own watcher must restore the
found product and prove fresh voice input. No goal score is collected.

**What the room may hear:** the single guarded scene-D fixture is due after
450 seconds and may say **“Time to drink some water.”** before the normal
600-second recovery lease expires. The host sends no playback request. This
card never changes volume, device selection or mute. It refuses a closed or
unknown lamp microphone and refuses a host speaker not already at volume 70
and unmuted. A person's changed controls are preserved and make the round
INCOMPLETE. They must never be reopened for this test.

## Seal and required files

The runner is [runner_death_drill.py](../core-loop-reads/runner_death_drill.py),
SHA-256 `a410f0411199a5005339b90c91e4853da6aa1e641fbaf46293ae263832b472d2`.
Its compiled manifest checks all 15 used kit files from
`5289c4efaaea7237ab904211617b5b4c106387f8` before copying or importing them.
It freezes those files, the two verified binaries and its own runner into a
new private output folder. Generated scripts and baseline evidence are kept;
nothing is adopted from an earlier output folder. The row source digest is
`71a278f0ff4672a58562587ec36a33f92b300658329064461169b479d338c94d`.

| Input | Exact pin |
| --- | --- |
| Timer source | `b253b431b53145ef865be2141a5f6c2ba698c3dc` |
| Timer executable | 3,168,408 bytes; `fc3e2024ad43d055f382fb85e9fb17b2cb7aee641b86642207876b5b52b523b0` |
| Readiness source | `716a12a634cbcfe72a3312d9dc3583c54ab8caf8` |
| Readiness executable | 1,015,344 bytes; `f34a933b0412929bbeea2f8a0c2d7f0824e70a7fdc567ab1845edeca04fd8991` |
| Saved-state comparator | `14d5cf71b40cc6dc0e5ee32cfc5ef523b7421d29934ccd9aaa3f5a82dca8883c` |
| Timer wrapper | `67bda2f6e2d5365bf0278f9889f2ab6060a9ea0af838700119aa78986efa83fb` |
| Timer dispatcher | `3cbe15357c2faa0d7a7c7f4a30b2f510873a71cc070804306c333e3a5810a140` |
| Readiness wrapper | `fe379b395c742b809ce64555fb4185d8292a52b9688898b55236a242b52a52aa` |
| Team lock helper | `e84eec158a976fc9b21ea2ea28d86243a7fac2ae4d3da10215a9cbe3f76528d4` |

The helper supplies the existing reviewed source-artifact manifests with the
two binaries; this card does not build, download or infer them. Missing bytes,
wrong hashes or unknown provenance refuse the run. The timer and readiness
artifact contracts remain the source-build receipts on #10173. Native ARM64,
real-systemd lifetime and native speaker behavior remain device validation;
host tests do not supply that evidence.

## Offline rehearsal and refusal evidence

Run from `lampOS/tools/experience-eval/core-loop-reads`:

```sh
python3 -B -I runner_death_drill.py verify --kit ../kit-9199
python3 -B -m unittest test_runner_death_drill test_drill_standin
```

The [process rehearsal](../core-loop-reads/test_drill_standin.py) runs the
observer and its runner in separate processes. It uses a real SIGKILL of
that child, the kit's upload generator, stage and arm scripts, renewal,
watchdog, restoration, speaker lease and final checks. It advances the
stand-in clocks by 601 seconds and invokes the watch script as the manager
would. Its host interval excludes the simulated wait and cannot establish
lamp timing. The operator executable has no simulation option.

The kit's private filesystem and command adapters replace SSH, Linux
ownership and service state, native binaries, schedule service, state and
readiness inputs, launchd and audio. The test uses zero-filled files of the
expected sizes with synthetic pins and a fixed two-card baseline. Its
negative control uses an invalid receipt format to stop before installation.
That control demonstrates diagnostics only. The 11:35 attempt recorded
insufficient detail to identify its failing command.

A preparation refusal writes the phase, exception class and deadline flag
to `runner-incomplete.json`. On a returned stage failure or unexpected
stderr, `stage-failure.json` records exit status, output byte counts and a
line number when exactly one Bash ERR marker was seen. Count from the
first line inside the generated STAGE_BODY here-document. Explicit exits
and transport failures can leave this field null. Never infer absence of a
stage from a missing reply. Keep the lock until the holder verifies
hand-back, including outstanding jobs. Check the host speaker owner
separately after expiry if preparation ended before normal observer cleanup.

## Operator commands

Use a private SSH configuration alias that already identifies **lamp-dbda**
with its verified host key and the helper's permitted login. Do not put an
address, identity-file value or credential in a public receipt. `TARGET` below
is that alias. `LOCK` is the existing team `lamp-test-lock.sh` with the hash
above. `TIMER_BIN` and `VOICE_BIN` name the exact reviewed local binaries.
`OUT` is a new private directory outside the checkout. `R` is this reviewed
checkout. Run the commands from one helper shell; do not run them in a
short-lived agent process group. The tool detaches its observer and gives the
runner its own process session.

```sh
K="$R/lampOS/tools/experience-eval/kit-9199"
D="$R/lampOS/tools/experience-eval/core-loop-reads/runner_death_drill.py"
python3 -B -I "$D" verify --kit "$K"
shasum -a 256 "$D" "$LOCK"
# Check both printed hashes against this card before taking the lock.
export LAMP_SSH="$TARGET"
OWNER=core-loop-runner-death
"$LOCK" take "$OWNER" 'runner death, 20-minute slot, no mute changes'
# Continue only after TAKEN, with the booked slot and unchanged privacy controls.
python3 -B -I "$D" launch --kit "$K" --timer "$TIMER_BIN" --voice "$VOICE_BIN" \
  --output "$OUT" --target "$TARGET" --lock-owner "$OWNER" \
  --lamp lamp-dbda --slot-confirmed
```

`verify` is local and read-only. `launch` is the explicit lamp-action command.
The observer checks the held owner on every remote request. The current team
lock at `/run/lampos-test-lock` is persistent, with no TTL or renewal operation;
killing the runner cannot free the slot after 600 seconds. The tool never
releases the team lock. A failed launch after taking it requires the helper
to inspect the private result and retain the slot until verified handback.

## Timing and completion

- **0–3 minutes:** prepare, capture/validate found state, arm the manager-owned
  watcher before changing a unit, stage the guarded fixture, and confirm one
  successful heartbeat. At 180 seconds the observer stops its own runner and
  reports INCOMPLETE; it never advances to another operation to rescue setup.
- **Up to 15 minutes after SIGKILL:** no observer heartbeat, put-back call,
  timer cancellation or service restart. The normal stale threshold remains
  600 seconds, watcher interval 30 seconds, timer accuracy one second and
  integrated restoration bound 200 seconds. Conditional arithmetic remains
  `600 + 30 + 1 + 200 + 5 = 836` seconds; it is not a result.
- **Final two minutes:** inspect the receipt and hand back the lamp, or keep
  the lock and hand the incomplete recovery to the helper's recovery lane.
  Do not begin another row or overrun the next booking.

The observer uses macOS `mach_continuous_time` (including sleep). It records
`t0` immediately before sending SIGKILL to its own unreaped child and confirms
that child's SIGKILL exit. It records `t1` after the final complete evidence is
collected and synced. PASS requires `t1 - t0 + 0.01 <= 900` seconds; the 0.01
seconds is clock rounding allowance, not a deduction or a claim to bound file
I/O. All polling, transport, native reads and complete-evidence persistence
count. `result.json` is a subsequent report of those saved boundaries.

The observer admits PASS only with all of these:

- The exact runner exited; the final lamp lease timestamp never exceeds the
  confirmed fresh pre-kill timestamp, including the moved-aside stage.
- That generation is closed and moved aside with a successful retained
  state-2 timer restoration receipt; no test drop-ins remain; watcher timer
  and service are inactive, with MainPID zero and no queued watcher job.
- A fresh full state snapshot equals the baseline, and the updater is in its
  found supported state. A newly progressing voice-input receipt passes the
  pinned collector's freshness/interval bounds.
- A bounded, complete and revision-consistent `Status`/`ListSet` snapshot on
  the same Schedule store proves the exact owned fixture ID absent. It sends
  no `Get`, Set, Cancel or Ack. Only numeric success leaves this observer.
- A final manager/cgroup observation proves the generation's jobs and the
  voice/updater restart queues idle after restoration, not just before it.
- The speaker owner closed with `reason=lease_expired`, unchanged settings,
  no active clip and its exact process group gone. A missing or different
  reason (including `settings_changed` or `owner_restart`) makes the round
  INCOMPLETE even when the output returns to baseline. On expiry with the
  group gone, the observer removes only the owner's idle
  launchd registration and re-reads the current native output state, which
  must still match the original device, volume and mute. Final evidence
  records `speaker_reason` and the observer's removal of the registration.

Read only `$OUT/result.json` for the compact result; keep all other evidence
private. PASS and INCOMPLETE both leave the team lock held. After a PASS and
ordinary-response/privacy confirmation, the helper releases its own lock:

```sh
"$LOCK" release "$OWNER"
```

An INCOMPLETE result, missing result, changed mute, lost connection or elapsed
bound never authorizes automatic cleanup, another timer, a reboot, journald
restart or a mute reversal. The watchdog retains its recovery obligation and
all evidence; assistance is separately reported and cannot turn the round
into an autonomous PASS.

## Limits and host validation

This card covers **fresh successful renewal plus an owned fixture** only.
Death during sampling/renewal, a pending or refused/lost create reply,
whole-player-tree death during native playback, repeated/slow dependency
rounds and the product's acoustic-response latency need separately sealed
rounds. Executable replacement remains untested: the voice binary stays
identical in this round. This card supplies no goal comparison and no blanket
recovery claim.

Host command from `core-loop-reads`:
`python3 -B -m unittest test_runner_death_drill`.
Sixteen tests cover source/alias admission, generated shell syntax and normal
bounds, exclusive evidence, own-child kill, transport timeout, strict final
evidence, complete Schedule paging/refusals, and mocked observer success,
non-expiry or missing closure reasons, changed final mute and pending-manager
refusal. There was no SSH, lamp,
systemd, launchd, native audio or artifact execution in these tests.
