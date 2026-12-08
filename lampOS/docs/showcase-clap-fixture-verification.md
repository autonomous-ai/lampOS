# One fake clap, two observations

For #9748, the showcase fake lamp now ties a loud clap's `ears/sudden`
event to the `ears/level` window actually sent. Previously `loud_clap()`
queued the level and started an independent 300 ms timer. A late timer
still said `ago_ms: 300`, so the two observations could describe different
apparent origins and the unchanged program could count them as two claps.

The fixture queues a marked level window. Its existing sensor thread records
the level send time and emits the sudden event on the first sensor tick at
least 300 ms later, with the actual elapsed age rounded to milliseconds.
This removes the additional timer thread. Closing or pausing the sensor
source also stops these pending observations; no timer fires independently.
Ordinary level windows do not generate sudden events. Direct `clap()` calls
retain their original payload and default age.

The intended source cadence remains 100 ms. At that cadence, observation
processing starts on the first tick after the 300 ms threshold; host stalls
can delay it further and are included in its age. This is a fixture timing
contract, not a measured device or end-to-end latency guarantee. A stalled
level stream or delayed child callback is not repaired by event timestamps.

All existing test files and the `clap-light` program remain byte-identical.
The program's 150 ms duplicate threshold, 0.2–1.2 second pair window, light
assertions, sound thresholds and SDK runtime are unchanged. No sound is
played or captured; tests use the fake bridge and Python programs.

## Evidence and limits

Historical run 48033909545 / job 147365661447 reported one loud clap turning
the light off. Its log does not retain the two observation times. Controlled
execution of the unchanged program AST reproduces that output both with a
delayed level stream and with a late sudden timer. It is a mechanism probe,
not proof of the historical run's schedule.

With a level at 1.0 s and the sudden event delivered at 1.65 s, the old
300 ms age estimates an origin of 1.35 s and switches the light. Observations
from the corrected fixture report 650 ms, retain the 1.0 s origin, and switch
nothing. Restoring a fixed 300 ms age in the same observations restores the
wrong switch. The ordinary two-real-clap control still switches once.

Six focused fixture tests cover queued versus sent sounds, the exact 300 ms
boundary, late ticks, two independent origins, slow level sends and unchanged
direct-clap defaults. The private evidence is in
`/tmp/tests-clap-double-count-audit/`: `probe.json`, `fixture-probe.json`,
`identity.json` and the test logs. Runtime source identity and the original
assertions are checked separately from timing results.

Local verification on macOS/Python 3.12:

- All 55 showcase cases pass in 416.09 seconds, using the installed kit
  0.1.57. Its 25 runtime files other than version, CLI and MCP entry point
  match this base; the original integration programs do not use those entry points.
- All 11 selected clap cases pass with this checkout's SDK source on
  `PYTHONPATH`, in 44.91 seconds; four unrelated reflex cases are deselected.
- The six new fixture cases pass independently in 0.15 seconds. Original
  SDK source files and all original tests are byte-identical to the base.
- `git diff --check` passes. No Go or web files change.

Commands from the repository root use the private Python 3.12 environment:
`python -m pytest -q lampOS/dev/showcase/tests` and, with
`PYTHONPATH=lampOS/dev/python/src`, `python -m pytest -q
lampOS/dev/showcase/tests/test_clap_fixture.py
lampOS/dev/showcase/tests/test_reflexes.py -k clap`.

The pending #9801 sensor-timer change touches the adjacent
level/class publication lines; its composition must retain both the new
level helper and #9801's elapsed-time class deadline. A green individual PR
does not qualify an untested combined train or prove the 95% CI goal.

An isolated composition with #9801 at `0d2aa2c9f` resolves that one hunk by
retaining both statements and passes the same 11 selected clap cases with
the current source SDK. This is focused composition evidence, not a full
combined-suite or hosted gate. The final train must use the resolved source.
