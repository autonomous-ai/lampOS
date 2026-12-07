# Watchdog review follow-up

The HOLD on d034716821 found that waiting for a process-group leader did not
prove its children had stopped, and that another interrupt could escape
cleanup. It also found that the run sheet overstated live restart detection.
The watchdog fix kept the corpus, block, clips, scorer, recorder and runner
bytes unchanged. The subsequent approved-build update below changes the
scorer/runner pins and preflight receipt order; it changes no stimuli.

The supervisor now observes the child's exit without reaping it, using macOS's
[process-exit notification interface](https://developer.apple.com/library/archive/documentation/System/Conceptual/ManPages_iPhoneOS/man2/kqueue.2.html).
The unreaped leader reserves the PID/group ID while cleanup runs. This also
works with the pinned Python 3.12 environment, which lacks `os.waitid` on this
Mac. Unsupported platforms or a non-default SIGCHLD handler refuse before launch.

Cleanup runs on normal exit as well as timeout, cancellation and exceptional
exit. It checks numeric process/group IDs and states; only the exact owned
group can be signalled. It ignores repeated SIGINT/SIGTERM during teardown,
restores the previous handlers afterwards, and uses one cumulative 10/3/3-second
budget. An inspection failure does not prevent escalation or count as success.
Even an exhausted deadline sends a final kill to the still-reserved group and
reports cleanup unverified. The leader is reaped only after group signalling
has ended. No process name, unrelated group or lamp is selected.

The result distinguishes live group members from terminated zombies awaiting
OS reaping. It cannot promise termination of processes that deliberately leave
the group or override a stalled OS. Process creation, terminal output and native
OS scheduling do not have an absolute wall-clock guarantee. The run sheet
states those limits and the possible loss of a final receipt after forced kill.

Build/boot/service identity remains an endpoint check. The runner was not
changed into a live restart detector. An observed restart needs operator Ctrl-C
or `q` at the next prompt; the final identity receipt invalidates continuity.

## Verification

On Mac 2, using `experience-eval/.venv-answer/bin/python` (Python 3.12.10):

```sh
python -B -m unittest -v test_score test_run_baseline test_capture test_bounded_run review_probes watchdog_regressions
(cd admission && python -B -m unittest -q test_gate_verdicts)
```

The kit suite has 84 passes: 73 supplied tests, five unchanged earlier reviewer
regressions, and six watchdog regressions derived from the latest review.
The unchanged admission suite has 31 passes. No skips or device observations.
Run native watchdog tests outside the process-inspection sandbox; they spawn
only bounded local Python fixtures and read numeric process states.

The reviewer's four native descendant/PTY cases were first rerun unchanged
against the fix: normal exit and timeout leave no executing owned child, an
unrelated sentinel survives, terminal input works, and Ctrl-C is forwarded.
Those native cases are retained in `watchdog_regressions.py`; only their scratch
and source paths changed. The two old mock cases were adapted to the new exit
observer and membership check. Their original assertions about specific
`Popen.wait` calls no longer describe this implementation. They still verify
the default 3300-second wait, cumulative signal budgets and repeated cancellation.

Additional tests exercise actual repeated SIGINT/SIGTERM during cleanup,
unreaped identity reservation, reap ordering, repeated Python interruption,
persistent inspection failure and deadline exhaustion. These are host process
results, not audio latency, native audio-driver qualification or a lamp PASS.

Final commands/logs and the original probes are retained locally under
`/private/tmp/fourth-9701-watchdog-fix`. Earlier development checks exposed the
Python 3.12 API difference and sandbox denial of `ps`; those are not counted as
passing runs. The one remaining finite sleep fixture was identified by its
exact recorded PID/arguments and stopped. All final native checks passed.

The new `kit-lock.json` and archive receipt replace the old operator artifact.
Keep the old archive for provenance, but do not run it. Tests' restatement and
the lamp holder's approval remain required; no microphone, playback or lamp
contact occurred during this fix.

## Approved-build update

At the PM's request, the kit accepts the exact 18263 release as well as the
18217 historical pin. The downloaded 18263 manifest hash is
`7f1b2b2558ac86f107e509526d69fad193c49506b8ad313a632c0cfce110d522`;
its commit and voice/name hashes are recorded in README. The actual build
is written to `before.json` before validation, even if refused. No audio starts
on a refused build. Crossed sequence/commit/binary proofs still fail.

Three additional tests cover both approved pins, their actual per-run
provenance, mismatched proofs, and recording a refused build without capture.
The report is now `kr4-score/2`: `baseline_release_pins` replaces the misleading
single global baseline field. Each arm retains its actual build. Different
builds are never pooled into one baseline. No lamp was updated or contacted.
