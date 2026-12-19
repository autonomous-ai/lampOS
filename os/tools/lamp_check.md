# Check a development lamp across the rename

Fifth runs both commands from the same trusted computer with the same checkout.
Use the SSH alias of the booked development lamp and an unused private local path.
The alias needs an already verified host key and noninteractive sudo for Python 3.
Use `--root` only when the connection already runs as root.

```sh
python3 -B os/tools/lamp_check.py before "$LAMP" "$HOME/lamp-before.json"
```

Wait for **PASS baseline** before the switch. The checker never starts a task,
publishes a message, polls the update server, restarts a service or changes a
setting. It streams Python over SSH and saves the baseline only on your computer.
Keep the file private. It contains a comparison key, counts and keyed tags.
A second baseline will not overwrite it.

After the renamed target starts and the checks below have fresh evidence, run

```sh
python3 -B os/tools/lamp_check.py after "$LAMP" "$HOME/lamp-before.json"
```

**PASS comparison** exits 0. A difference, missing evidence or a read error
exits 1. Keep the original baseline if you need to repeat the second read.
Share only counts and failure labels. Never post the file or raw journal.

## What counts

- Enabled and active product units are separate sets. The comparison uses
  [the rename table](rename-installed.json), including template instances and
  the two old slices the fixed updater still uses. The table still maps 21233's
  `lamp-eyes-camera.socket` and its template, as the rename's record, but the
  move leaves them as found under their old names (#10152), and the comparison
  expects them so (`lamp_runtime.LEFT_AS_FOUND`). The unit the move adds,
  `pai-eyes-camera-helper.service`, is never counted as extra (`ADDED`). On installed lamps,
  `lamp-journal-setup.timer` and `lamp-journal-setup.service` keep their names.
  An active `lampos-voice.slice`
  must move to `pai-voice.slice`. Its old slice may remain active only if
  cgroup v2 confirms it and all descendants are empty. An enabled gateway that
  was stopped must stay stopped. For failures, the checker counts units from
  either side of the rename table, including instances of listed templates,
  plus the fixed updater units. Image setup and unrelated system failures
  do not block the check.
- In each phase, look for a name detection in the last five minutes and a
  name-related playback decision with matching answer audio within 30 seconds.
  This is software evidence. A person at the desk checks audibility.
  Never unmute the lamp for this test.
- For each installed Hermes and OpenClaw, have a permitted operator complete
  a separate new task through the lamp task service in each phase. For example,
  ask each to add 187 and 225 and check the answer is 412. The script checks
  for an idle answer, not its meaning. A direct CLI run, a joined session or
  an installer record alone cannot satisfy it. Baseline tasks must be from the
  last 30 minutes. Afterwards they need new IDs in the same store, created
  since the renamed target started.
- Allow the automatic updater to complete its next round. The round log
  must show a successful check (`up-to-date` or `switched`) and no failed
  or unresolved round in the window. The baseline window is 30 minutes.
  The comparison window starts when the renamed target becomes active.
- Per-person memory and face counts, voice prints, settings, mute and volume
  must match. A busy database or stale privacy reading can leave these
  unproven. Retry a read without changing the lamp.

## Offline guest

On a trusted host, pipe `python3 -B os/tools/lamp_check.py --bench-source`
through the bench relay to `python3 -I -B -` as root inside a disposable
pre-switch guest. Only counts, booleans and fixed diagnostics come back.
The guest run does not save a baseline. Expect FAIL where a guest lacks
live activity. It is a check of the collector, not clearance for a lamp.
