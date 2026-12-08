# HAT v2 reset protection: verification

Part 1 of #9865, based on `4a4279679e`. No lamp was accessed, no sound played
and no reset executed for the host checks. The product unit and pins files
are unchanged; startup filtering also applies to retained calibrated files.

## Required properties

| Case | Required acquisition and result |
| --- | --- |
| Exact ReSpeaker USB identity, with PL4 unavailable | V2; no legacy hand GPIO |
| PL4 low/low or high/high with USB absent | V2; no legacy hand GPIO |
| V2 signal plus C-Media or incomplete other evidence | V2 wins |
| Complete C-Media identity and PL4 low/high | V1; byte-identical pins/config and primary/reset events |
| Absent, incomplete, inconsistent or unreadable evidence | Unknown; reset omitted before any read, other v1 hand inputs retained |
| USB enumerates after the decision | No reclassification or newly armed reset in that run |
| Legacy aliases, probe or physical head discovery on V2 | No old-bank claim; discovery refused |
| Line 344, any board or device alias | Refused before GPIO acquisition/probe |
| Offline replay | No host USB/GPIO detection |

`board::tests` checks both signals, conflict/error precedence, exact bounded
sysfs identity parsing, frozen decisions, unchanged v1 serialization and
GPIO-to-TouchEngine event output. Unknown never requests line 100. V2 supplies
no hand source. `pins::tests::reserved_344_is_refused_before_acquisition_for_any_device_spelling`
checks both validation and, on Linux, direct open/probe refusal before a
nonexistent device could be opened. Line 97 remains input-only.

`board_startup_tests` exercises the production dispatch with an injected
classifier, available only to tests (no product override). V2 legacy/touch
startup must succeed without GPIO; privacy, missing privacy, no-slide and
selection-off cases remain separate. A gap must not publish fresh privacy
evidence. A `--touch-from` test file cannot reintroduce reset or head inputs:
it is refused after suppression. Physical discovery is refused before reading
the bank. Replays skip detection. Classification is invoked once per live run.

## Host gates

All builds use LampSSD, `nice -n 19`, Cargo jobs at most four (two here),
`TMPDIR=/tmp`, test threads two and numeric-library threads two. Commands run
from `lampOS/`. Final counts and CI links belong to the PR at its exact head.

Commands completed so far:

- `cargo fmt --all --check` and strict all-targets Controls clippy passed.
- `cargo test -p lamp-controls -- --test-threads=2`: 54 library and 6 binary
  tests passed; integration had 492 passes, one failure and one ignored test.
  The failed owner-lock test, `no_slide::no_slide_is_refused_beside_a_slide_reader`,
  passed its exact isolated rerun. The full run is not reported as green.
- `cargo test -p lamp-controls --test release_pair --test strip_worker`:
  11 passed, 2 ignored.
- The earlier integration run had six existing replay CLI tests exceed their
  five-second limit. All six passed in the later integration run. Retained
  output from one of those fixtures is byte-identical between the base
  Controls binary and the candidate: 1,052 strip samples, 54 events, zero
  faults. Separate wall times were 1.728 s and 0.999 s; these are host replay
  times, not a claimed latency improvement or hardware measurement.

`cargo build --workspace` passed. Controls doc tests passed (zero tests).
Consumer checks, final Controls build/clippy and native Linux/ARM64 CI are
recorded on the PR when completed. Local logs and retained
replay results are under `/private/tmp/fourth-9865-*` on the builder's Mac.

## Hardware bench check, not yet run

Hardware owns this check under [#7570](https://github.com/autonomous-ai/lampOS/issues/7570).
The Team Lead asked for tonight if the bench is staffed, otherwise Wednesday
9 December by 10:00 GMT+7. One non-author source read is required; there is no
new switch or DEFAULT-ON request. A source read is not a bench PASS.

### Exact candidate

Use only the native ARM64 artifact pinned in the **build receipt on
[#9874](https://github.com/autonomous-ai/lampOS/pull/9874)**. The receipt must
name the successful Actions run, full PR head, artifact
`lampos-arm64-<full-head>`, and the `lamp-controls` SHA256. Until that receipt
exists, no candidate is released for this check. Do not substitute stable,
the newest artifact, or a local rebuild. Retain `SHA256SUMS`, `TREE`, the
artifact download identity and the copied binary's verified SHA256.

The bench needs a confirmed v1 lamp and a confirmed v2 lamp. Retain the
hardware identity, USB IDs, current product build, effective Controls command,
config/pins hashes and original service states. Retained calibrated files stay
in place. The candidate uses those files, not replacement defaults.

### Isolate reset before any press

1. With the bench operator present, use Hardware's approved maintenance
   procedure to stop `lamp-setup-reset.service`, then `lamp-controls.service`.
   Retain `systemctl show` for both with `ActiveState=inactive` and `MainPID=0`.
   Check that no separately launched `lamp-setup watch-reset` or reset job is
   running. Do not press anything if reset inhibition is uncertain.
2. Use a fresh, private bus directory owned by `lampos`, separate from
   `/run/lampos-bus`. Only the candidate Controls process and the recorder use
   it. No `watch-reset`, `reset-now`, Voice, Body or other action consumer joins
   this bus. Stopping the product Controls owner releases its GPIO claims.
3. Before starting the candidate, start the recorder below as `lampos` and
   retain its PID and log. `BUS`, `CAPTURE`, `BUS_TOOL`, `CANDIDATE`, `CONFIG`
   and `PINS` are the retained bench paths. `BUS_TOOL` is the installed
   `lamp-bus`; `CANDIDATE` is the checksum-verified artifact binary. `CONFIG`
   and `PINS` are the lamp's existing product files.

```sh
"$BUS_TOOL" --root "$BUS" record "$CAPTURE" \
  controls/touch controls/touch_state controls/state \
  --seconds 940 --max-mb 64
```

Run the candidate in another operator terminal, as `lampos`, after confirming
that the recorder subscribed. These are the existing product selections:

```sh
env LAMP_PRIVACY_CONTROLS=on LAMP_HEAD_PET=on LAMP_SHUTDOWN=on \
  "$CANDIDATE" serve --touch --config "$CONFIG" --pins "$PINS" \
  --bus-root "$BUS" --enable --seconds 920
```

Retain stdout/stderr, the candidate PID and its executable checksum. Do not
start a reset consumer to test this fix. No app reset, GPIO drive, pin short,
amplifier or fan experiment belongs to this run.

### Scenes and PASS evidence

- **V1:** the single `hat_board` record must say `v1`, complete C-Media
  `0d8c:0014` evidence and `pl4=floating`. Keep reset released for at least
  1.5 seconds after startup. Make three 0.3–0.5 second primary presses, separated by
  at least one second. Then hold the actual reset button for six seconds
  and release it once. The private `controls/touch` capture must contain
  normal primary/Stop events and one reset/FactoryReset event. No reset
  executor is present, and no data is wiped. An unknown or v2 decision on
  this known v1 lamp is a failure, not permission to override detection.
- **V2:** the single record must say `v2`, with exact ReSpeaker `2886:0019`
  or `wired_low`/`wired_high` PL4 evidence. Retain GPIO consumer/request
  census snapshots after startup and during contact. Controls must never
  claim chip0 37/96/97/98/99/100 or 344. Record at least 900 seconds of
  continuous Controls state after startup, including one six-second head
  contact. There must be zero reset, primary or old-head events. Do not
  electrically drive the old lines; line 97 must remain read-only.
- **Privacy, both boards:** retain open/closed slide observations and the
  corresponding fresh privacy fields in `controls/state`. A stopped reader
  or missing/stale observation must not count as fresh evidence. V2's new
  privacy-switch mapping is outside this part; report any mismatch rather
  than changing its truth table here.
- **Startup:** retain `elapsed_us` from the first start and two repeated
  starts using the same binary/settings, after releasing the prior GPIO
  owner each time. The target is below 50 ms, including 20 ms probe settling.
  Keep the 900-second v2 observation in one uninterrupted start. Report any
  missed target; host replay times do not establish this latency.

A capture gap, dropped messages, truncated/capped file, unexpected restart,
wrong binary or incomplete observation is UNKNOWN, never a zero-event PASS.
Keep the original captures, GPIO census and exact board records with the ROW.
The hardware check does not prove new active-low input mappings (part 4).

### Restore and report

Stop only the recorder and candidate PIDs recorded for this check; verify that
they exited and released their claims. Restore the original product Controls
service and its normal privacy reporting first, then restore the original
`lamp-setup-reset.service` state. Keep reset physically released during
restoration. Retain restored executable/config hashes and service states.
Do not delete the bench evidence or alter the owner's data.

Post on #9874 and #7570: `ROW #9874 <full-head> <lamp> PASS|FAIL|UNKNOWN`,
with board identity, artifact/run/checksum, duration, observed event counts,
GPIO census, first/repeated detection times and restoration receipt. A v2 PASS
needs the full 15-minute zero-reset window; a v1 PASS needs both primary and
reset events. Fourth has run no part of this bench procedure.

Constants: `board.rs:57,133` selects and suppresses; `touch_pins.rs:20`
names the old head candidates; `touch.rs:115-125` defines primary debounce,
5-second reset hold and 1-second reset arming; `pins.rs:314-325` defines the
input-only bias probe and its 10 ms settling per pull.

[Board contract](../../hat-board.md).
